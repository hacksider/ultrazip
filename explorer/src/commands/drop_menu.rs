//! Explorer supplies the target PIDL and source data object on a right-drag.
use super::*;
use windows::{
    Win32::{
        System::{Com::IDataObject, Registry::HKEY},
        UI::{
            Shell::{
                CMF_DEFAULTONLY, CMINVOKECOMMANDINFO, Common::ITEMIDLIST, GPFIDL_DEFAULT,
                IContextMenu_Impl, IShellExtInit_Impl, SHCreateShellItemArrayFromDataObject,
                SHGetPathFromIDListEx,
            },
            WindowsAndMessaging::{
                AppendMenuW, CreatePopupMenu, DestroyMenu, HMENU, InsertMenuW, MF_BYPOSITION,
                MF_POPUP, MF_STRING,
            },
        },
    },
    core::{PSTR, w},
};

pub(super) struct DropMenu {
    folder: PathBuf,
    items: IShellItemArray,
    commands: Vec<Command>,
}

impl IShellExtInit_Impl for Menu_Impl {
    fn Initialize(&self, target: *const ITEMIDLIST, data: Ref<IDataObject>, _: HKEY) -> Result<()> {
        self.drop_menu.try_borrow_mut().map_err(|_| E_FAIL)?.take();
        let mut buf = vec![0; 32768];
        // SAFETY: Explorer provides an absolute PIDL and a borrowed data object.
        // The array retains its own references for the lifetime of this menu.
        let items = unsafe {
            if target.is_null()
                || !SHGetPathFromIDListEx(target, &mut buf, GPFIDL_DEFAULT).as_bool()
            {
                return Err(E_INVALIDARG.into());
            }
            SHCreateShellItemArrayFromDataObject(data.ok()?)?
        };
        let end = buf.iter().position(|&c| c == 0).ok_or(E_INVALIDARG)?;
        let folder = PathBuf::from(OsString::from_wide(&buf[..end]));
        if !folder.is_absolute() {
            return Err(E_INVALIDARG.into());
        }
        *self.drop_menu.try_borrow_mut().map_err(|_| E_FAIL)? = Some(DropMenu {
            folder,
            items,
            commands: Vec::new(),
        });
        Ok(())
    }
}

impl DropMenu {
    fn insert(
        &mut self,
        parent: HMENU,
        index: u32,
        first: u32,
        last: u32,
        flags: u32,
    ) -> Result<i32> {
        self.commands.clear();
        if flags & CMF_DEFAULTONLY != 0 || first > last {
            return Ok(0);
        }
        let selection = Selection::read(&self.items)?;
        if selection.count as usize > MAX_SELECTED_PATHS {
            return Ok(0);
        }
        let commands: Vec<_> = Command::ALL
            .into_iter()
            .filter(|&command| command != Command::Mount && selection.visible(command))
            .take((last - first) as usize + 1)
            .collect();
        // SAFETY: Explorer owns the parent and the assigned ID range. On
        // successful insertion it also takes ownership of the new submenu.
        unsafe {
            let menu = CreatePopupMenu()?;
            let result = commands
                .iter()
                .enumerate()
                .try_for_each(|(offset, command)| {
                    let title =
                        command.title(&selection.first, selection.directory, selection.count > 1);
                    AppendMenuW(
                        menu,
                        MF_STRING,
                        first as usize + offset,
                        &HSTRING::from(title),
                    )
                })
                .and_then(|_| {
                    InsertMenuW(
                        parent,
                        index,
                        MF_BYPOSITION | MF_POPUP,
                        menu.0 as usize,
                        w!("UltraZip"),
                    )
                });
            if let Err(error) = result {
                let _ = DestroyMenu(menu);
                return Err(error);
            }
        }
        self.commands = commands;
        Ok(self.commands.len() as i32)
    }
}

impl IContextMenu_Impl for Menu_Impl {
    fn QueryContextMenu(
        &self,
        parent: HMENU,
        index: u32,
        first: u32,
        last: u32,
        flags: u32,
    ) -> HRESULT {
        let Ok(mut state) = self.drop_menu.try_borrow_mut() else {
            return E_FAIL;
        };
        let Some(menu) = state.as_mut() else {
            return E_INVALIDARG;
        };
        menu.insert(parent, index, first, last, flags)
            .map_or_else(|error| error.code(), HRESULT)
    }

    fn InvokeCommand(&self, info: *const CMINVOKECOMMANDINFO) -> Result<()> {
        // SAFETY: the Shell passes a command descriptor. Only accept numeric
        // offsets we actually inserted, never dereference string verbs.
        let info = unsafe { info.as_ref() }.ok_or(E_POINTER)?;
        let state = self.drop_menu.try_borrow().map_err(|_| E_FAIL)?;
        let menu = state.as_ref().ok_or(E_INVALIDARG)?;
        let command = menu
            .commands
            .get(info.lpVerb.0 as usize)
            .ok_or(E_INVALIDARG)?;
        launch(*command, &menu.items, Some(&menu.folder))
    }

    fn GetCommandString(&self, _: usize, _: u32, _: *const u32, _: PSTR, _: u32) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
}
