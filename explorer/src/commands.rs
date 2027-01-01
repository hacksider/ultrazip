use super::{CLASS, DllGetClassObject, ModuleRef};
mod drop_menu;
use drop_menu::DropMenu;
use std::{
    ffi::OsString,
    os::windows::ffi::OsStringExt,
    path::PathBuf,
    process,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU32, Ordering::Relaxed},
    },
};
use ultrazip::explorer::{Command, MAX_SELECTED_PATHS, pass_selection};
use windows::Win32::UI::Shell::{IContextMenu, IShellExtInit};
use windows::{
    Win32::{
        Foundation::{E_FAIL, E_INVALIDARG, E_NOTIMPL, E_POINTER, HMODULE, S_FALSE, S_OK},
        System::{
            Com::{CoTaskMemFree, IBindCtx},
            LibraryLoader::{
                GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS,
                GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, GetModuleFileNameW,
                GetModuleHandleExW,
            },
            SystemServices::{SFGAO_FOLDER, SFGAO_STREAM},
        },
        UI::Shell::{
            ECF_DEFAULT, ECF_HASSUBCOMMANDS, ECS_ENABLED, ECS_HIDDEN, IEnumExplorerCommand,
            IEnumExplorerCommand_Impl, IExplorerCommand, IExplorerCommand_Impl, IShellItem,
            IShellItemArray, SHStrDupW, SIGDN_FILESYSPATH,
        },
    },
    core::{BOOL, Error, GUID, HRESULT, HSTRING, PCWSTR, PWSTR, Ref, Result, implement},
};

fn desktop() -> Result<PathBuf> {
    let mut module = HMODULE::default();
    let mut buf = vec![0u16; 32768];
    // SAFETY: the address belongs to this loaded module. Its lifetime is held
    // by the calling COM object. No reference is acquired or released here.
    let size = unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            PCWSTR(DllGetClassObject as *const () as *const u16),
            &mut module,
        )?;
        GetModuleFileNameW(Some(module), &mut buf)
    } as usize;
    if size == 0 || size == buf.len() {
        return Err(E_FAIL.into());
    }
    let file = PathBuf::from(OsString::from_wide(&buf[..size]));
    Ok(file.with_file_name("ultrazip-desktop.exe"))
}

fn text(value: &str) -> Result<PWSTR> {
    // SAFETY: SHStrDup copies the entire string to COM-owned memory.
    unsafe { SHStrDupW(&HSTRING::from(value)) }
}

fn path_of(item: &IShellItem) -> Result<PathBuf> {
    // SAFETY: GetDisplayName returns an allocated, terminated string on success.
    // Copy the path before freeing it, preserving non-ASCII characters.
    let path = unsafe {
        let raw = item.GetDisplayName(SIGDN_FILESYSPATH)?;
        let name = OsString::from_wide(raw.as_wide());
        CoTaskMemFree(Some(raw.0.cast()));
        PathBuf::from(name)
    };
    if path.is_absolute() && path.file_name().is_some() {
        Ok(path)
    } else {
        Err(E_INVALIDARG.into())
    }
}

#[derive(Clone)]
struct Selection {
    first: PathBuf,
    directory: bool,
    count: u32,
}

impl Selection {
    fn read(items: &IShellItemArray) -> Result<Self> {
        // SAFETY: the shell owns this selection during the callback. Only
        // inspect the first item's metadata until the user selects a command.
        unsafe {
            let count = items.GetCount()?;
            if count == 0 {
                return Err(E_INVALIDARG.into());
            }
            let item = items.GetItemAt(0)?;
            let first = path_of(&item)?;
            let attrs = item.GetAttributes(SFGAO_FOLDER | SFGAO_STREAM)?;
            // ZIPs can be both shell folders and byte streams.
            let directory = attrs.contains(SFGAO_FOLDER) && !attrs.contains(SFGAO_STREAM);
            Ok(Self {
                first,
                directory,
                count,
            })
        }
    }

    fn visible(&self, cmd: Command) -> bool {
        cmd.visible(&self.first, self.directory, self.count)
    }
}

// Some Shell hosts only supply the selection to the parent when asking for
// labels. Never use this cache to launch the app or retain COM pointers.
type Context = Arc<Mutex<Option<Selection>>>;

#[implement(IExplorerCommand, IShellExtInit, IContextMenu)]
pub(super) struct Menu {
    _module: ModuleRef,
    command: Option<Command>,
    context: Context,
    drop_menu: std::cell::RefCell<Option<DropMenu>>,
}

impl Menu {
    pub(super) fn root() -> Self {
        Self {
            _module: ModuleRef::acquire(),
            command: None,
            context: Context::default(),
            drop_menu: Default::default(),
        }
    }

    fn selection(&self, items: Ref<IShellItemArray>) -> Option<Selection> {
        if let Some(items) = items.as_ref() {
            let data = Selection::read(items).ok();
            *self.context.lock().ok()? = data.clone();
            data
        } else {
            self.context.lock().ok()?.clone()
        }
    }
}

impl IExplorerCommand_Impl for Menu_Impl {
    fn GetTitle(&self, items: Ref<IShellItemArray>) -> Result<PWSTR> {
        let selection = self.selection(items);
        let Some(command) = self.command else {
            return text("UltraZip");
        };
        let selection = selection.ok_or(E_INVALIDARG)?;
        text(&command.title(&selection.first, selection.directory, selection.count > 1))
    }

    fn GetIcon(&self, _: Ref<IShellItemArray>) -> Result<PWSTR> {
        text(&format!("\"{}\",0", desktop()?.display()))
    }

    fn GetToolTip(&self, _: Ref<IShellItemArray>) -> Result<PWSTR> {
        Err(E_NOTIMPL.into())
    }

    fn GetCanonicalName(&self) -> Result<GUID> {
        Ok(GUID::from_u128(
            CLASS.to_u128() + self.command.map_or(0, |c| c as u128 + 1),
        ))
    }

    fn GetState(&self, items: Ref<IShellItemArray>, _: BOOL) -> Result<u32> {
        let visible = self
            .selection(items)
            .is_some_and(|s| self.command.is_none_or(|cmd| s.visible(cmd)));
        Ok(if visible { ECS_ENABLED } else { ECS_HIDDEN }.0 as u32)
    }

    fn Invoke(&self, items: Ref<IShellItemArray>, _: Ref<IBindCtx>) -> Result<()> {
        let command = self.command.ok_or(E_NOTIMPL)?;
        launch(command, items.ok()?, None)
    }

    fn GetFlags(&self) -> Result<u32> {
        Ok(if self.command.is_none() {
            ECF_HASSUBCOMMANDS
        } else {
            ECF_DEFAULT
        }
        .0 as u32)
    }

    fn EnumSubCommands(&self) -> Result<IEnumExplorerCommand> {
        if self.command.is_some() {
            return Err(E_NOTIMPL.into());
        }
        Ok(Commands::at(self.context.clone(), 0))
    }
}

fn launch(
    command: Command,
    items: &IShellItemArray,
    folder: Option<&std::path::Path>,
) -> Result<()> {
    let selected = Selection::read(items)?;
    if !selected.visible(command) || selected.count as usize > MAX_SELECTED_PATHS {
        return Err(E_INVALIDARG.into());
    }
    let exe = desktop()?;
    let mut app = process::Command::new(&exe);
    // Use absolute filenames and the OS argument encoder, never a command
    // interpreter. A path with quotes, '&' or '%' cannot change the action.
    app.current_dir(exe.parent().ok_or(E_FAIL)?)
        .arg(command.argument());
    if let Some(folder) = folder {
        app.arg(ultrazip::explorer::DESTINATION_FOLDER).arg(folder);
    }
    let mut paths = vec![selected.first];
    for index in 1..selected.count {
        // SAFETY: the index is in the array reported by GetCount.
        let item = unsafe { items.GetItemAt(index)? };
        paths.push(path_of(&item)?);
    }
    pass_selection(&mut app, paths)?;
    app.spawn()?;
    Ok(())
}

#[implement(IEnumExplorerCommand)]
struct Commands {
    _module: ModuleRef,
    context: Context,
    index: AtomicU32,
}

impl Commands {
    const LEN: u32 = Command::ALL.len() as u32;

    fn at(context: Context, index: u32) -> IEnumExplorerCommand {
        Self {
            _module: ModuleRef::acquire(),
            context,
            index: AtomicU32::new(index),
        }
        .into()
    }

    fn advance(&self, count: u32) -> (u32, u32) {
        let old = self
            .index
            .fetch_update(Relaxed, Relaxed, |n| {
                Some(n.saturating_add(count).min(Self::LEN))
            })
            .unwrap_or(Self::LEN);
        (old, count.min(Self::LEN - old))
    }
}

impl IEnumExplorerCommand_Impl for Commands_Impl {
    fn Next(&self, count: u32, out: *mut Option<IExplorerCommand>, fetched: *mut u32) -> HRESULT {
        if out.is_null() || (count != 1 && fetched.is_null()) {
            return E_POINTER;
        }
        let (start, available) = self.advance(count);
        for offset in 0..available {
            let menu = Menu {
                _module: ModuleRef::acquire(),
                command: Some(Command::ALL[(start + offset) as usize]),
                context: self.context.clone(),
                drop_menu: Default::default(),
            };
            // SAFETY: COM provides space for count interface pointers. The
            // destination may be uninitialized. Transfer one reference per item.
            unsafe { out.add(offset as usize).write(Some(menu.into())) };
        }
        if !fetched.is_null() {
            // SAFETY: the optional count is writable if provided.
            unsafe { fetched.write(available) };
        }
        if count == available { S_OK } else { S_FALSE }
    }

    fn Skip(&self, count: u32) -> Result<()> {
        if self.advance(count).1 == count {
            Ok(())
        } else {
            // The generated COM shim forwards the original S_FALSE HRESULT.
            Err(Error::from_hresult(S_FALSE))
        }
    }

    fn Reset(&self) -> Result<()> {
        self.index.store(0, Relaxed);
        Ok(())
    }

    fn Clone(&self) -> Result<IEnumExplorerCommand> {
        Ok(Commands::at(self.context.clone(), self.index.load(Relaxed)))
    }
}
