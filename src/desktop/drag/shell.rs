//! Resolve a captured mouse release to the Explorer view under it. No
//! temporary files (including decrypted data) are offered to other apps.
use super::*;
use windows::{
    Win32::{
        Foundation::{HWND, POINT},
        System::Com::{
            CLSCTX_ALL, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance,
            CoInitializeEx, CoUninitialize, IDispatch, IServiceProvider,
        },
        UI::{
            Accessibility::{
                CUIAutomation, IUIAutomation, UIA_ListControlTypeId, UIA_ListItemControlTypeId,
            },
            Shell::{
                Folder2, IShellBrowser, IShellFolderViewDual, IShellWindows, SID_STopLevelBrowser,
                SVGIO_BACKGROUND, SWC_DESKTOP, SWFO_NEEDDISPATCH, ShellWindows,
            },
            WindowsAndMessaging::{GetCursorPos, IsChild, WindowFromPoint},
        },
    },
    core::Interface,
};

pub(super) fn cursor() -> Option<Pos2> {
    let mut point = POINT::default();
    // SAFETY: GetCursorPos writes to a valid POINT.
    unsafe { GetCursorPos(&mut point) }.ok()?;
    Some(pos2(point.x as f32, point.y as f32))
}

pub(super) fn folder_at(pos: Pos2) -> Option<PathBuf> {
    let point = POINT {
        x: pos.x.round() as i32,
        y: pos.y.round() as i32,
    };
    // SAFETY: all Shell references are created and released on this worker.
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().ok()?;
        let folder = resolve(point);
        CoUninitialize();
        folder
    }
}

fn view_folder(window: IDispatch, target: HWND) -> Option<Folder2> {
    // SAFETY: QueryActiveShellView returns the tab's view. Check the actual
    // child window, since multiple Explorer tabs can share a top-level HWND.
    unsafe {
        let provider = window.cast::<IServiceProvider>().ok()?;
        let browser: IShellBrowser = provider.QueryService(&SID_STopLevelBrowser).ok()?;
        let view = browser.QueryActiveShellView().ok()?;
        let hwnd = view.GetWindow().ok()?;
        if target != hwnd && !IsChild(hwnd, target).as_bool() {
            return None;
        }
        let dispatch: IDispatch = view.GetItemObject(SVGIO_BACKGROUND).ok()?;
        let background = dispatch.cast::<IShellFolderViewDual>().ok()?;
        background.Folder().ok()?.cast().ok()
    }
}

fn resolve(point: POINT) -> Option<PathBuf> {
    // SAFETY: the worker owns its apartment. The window handle is used only
    // for comparison and the Shell provides the filesystem paths.
    unsafe {
        let target = WindowFromPoint(point);
        if target.is_invalid() {
            return None;
        }
        let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL).ok()?;
        let folder = (0..windows.Count().ok()?)
            .find_map(|i| view_folder(windows.Item(&i.into()).ok()?, target))
            .or_else(|| {
                let desktop = windows
                    .FindWindowSW(
                        &Default::default(),
                        &Default::default(),
                        SWC_DESKTOP,
                        &mut 0,
                        SWFO_NEEDDISPATCH,
                    )
                    .ok()?;
                view_folder(desktop, target)
            })?;

        // Distinguish the list background from a folder icon. Never fall
        // back to the parent for a file, toolbar, or an unrecognized hit.
        let automation: IUIAutomation =
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
        let walker = automation.ControlViewWalker().ok()?;
        let mut element = automation.ElementFromPoint(point).ok()?;
        for _ in 0..6 {
            let kind = element.CurrentControlType().ok()?;
            let item = if kind == UIA_ListItemControlTypeId {
                let name = element.CurrentName().ok()?;
                let label = name.to_string();
                if Path::new(&label).file_name()?.to_str()? != label {
                    return None;
                }
                folder.ParseName(&name).ok()?
            } else if kind == UIA_ListControlTypeId {
                folder.Self_().ok()?
            } else {
                element = walker.GetParentElement(&element).ok()?;
                continue;
            };
            let path = PathBuf::from(item.Path().ok()?.to_string());
            return (WindowFromPoint(point) == target && path.is_absolute() && path.is_dir())
                .then_some(path);
        }
        None
    }
}

#[cfg(test)]
#[test]
#[ignore = "requires a visible Explorer window and physical test coordinates"]
fn explorer_hit_test() {
    let coords = std::env::var("ULTRAZIP_TEST_POINTS").unwrap();
    for sample in coords.split('|') {
        let mut values = sample.splitn(3, ',');
        let x = values.next().unwrap().parse().unwrap();
        let y = values.next().unwrap().parse().unwrap();
        let path = values.next().unwrap();
        let actual = folder_at(pos2(x, y));
        assert_eq!(
            actual,
            (!path.is_empty()).then(|| PathBuf::from(path)),
            "at {x}, {y}"
        );
    }
}
