use super::*;
use std::{fs, path::Path};
use windows::Win32::{
    System::Com::IDataObject,
    UI::{
        Shell::{BHID_DataObject, CMF_DEFAULTONLY, IContextMenu, IShellExtInit},
        WindowsAndMessaging::{
            CreatePopupMenu, DestroyMenu, GetMenuItemCount, GetMenuItemID, GetSubMenu,
        },
    },
};
use windows::{
    Win32::{
        System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize},
        UI::Shell::{
            ECF_HASSUBCOMMANDS, ECS_ENABLED, IShellItemArray, SHCreateShellItemArrayFromIDLists,
            SHParseDisplayName,
        },
    },
    core::{HSTRING, PWSTR},
};

fn selection(files: &[&Path]) -> Result<IShellItemArray> {
    let mut ids = Vec::new();
    // SAFETY: parsing yields absolute PIDLs. The array constructor copies
    // them, so we can free all allocated PIDLs immediately afterwards.
    unsafe {
        for file in files {
            let mut pidl = null_mut();
            SHParseDisplayName(&HSTRING::from(file.as_os_str()), None, &mut pidl, 0, None)?;
            ids.push(pidl.cast_const());
        }
        let result = SHCreateShellItemArrayFromIDLists(&ids);
        for pidl in ids {
            CoTaskMemFree(Some(pidl.cast()));
        }
        result
    }
}

fn string(raw: PWSTR) -> String {
    // SAFETY: GetTitle and GetIcon return COM-owned strings.
    unsafe {
        let string = raw.to_string().unwrap();
        CoTaskMemFree(Some(raw.0.cast()));
        string
    }
}

fn check_commands() -> Result<()> {
    use ultrazip::explorer::Command;
    let temp = tempfile::tempdir()?;
    let folder = temp.path().join("tests");
    let named_folder = temp.path().join("folder.zip");
    let document = temp.path().join("a & b.txt");
    let archive = temp.path().join("資料.TAR.GZ");
    let zip = temp.path().join("data.zip");
    let betlog = temp.path().join("backup.betlog");
    fs::write(&betlog, [])?;
    fs::create_dir(&folder)?;
    fs::create_dir(&named_folder)?;
    fs::write(&document, "data")?;
    fs::write(&archive, [])?;
    fs::write(&zip, b"PK\x05\x06\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0")?;
    let mut raw = null_mut();
    // SAFETY: the calling thread initialized COM. Each returned interface is
    // adopted once and released before the apartment is torn down.
    unsafe {
        assert_eq!(
            DllGetClassObject(&GUID::zeroed(), &IClassFactory::IID, &mut raw),
            CLASS_E_CLASSNOTAVAILABLE
        );
        assert!(raw.is_null());
        DllGetClassObject(&CLASS, &IClassFactory::IID, &mut raw).ok()?;
        let factory = IClassFactory::from_raw(raw);
        let root: IExplorerCommand = factory.CreateInstance(None)?;
        let drop_init: IShellExtInit = factory.CreateInstance(None)?;
        let drop_menu: IContextMenu = drop_init.cast()?;
        drop(factory);
        assert_eq!(DllCanUnloadNow(), S_FALSE);
        assert_eq!(root.GetFlags()?, ECF_HASSUBCOMMANDS.0 as u32);
        assert_eq!(root.GetCanonicalName()?, CLASS);
        for (paths, can_extract) in [
            (vec![folder.as_path()], false),
            (vec![named_folder.as_path()], false),
            (vec![document.as_path()], false),
            (vec![archive.as_path()], true),
            (vec![zip.as_path()], true),
            (vec![betlog.as_path()], true),
            (vec![zip.as_path(), document.as_path()], false),
        ] {
            let items = selection(&paths)?;
            let data: IDataObject = items.BindToHandler(None, &BHID_DataObject)?;
            let mut target = null_mut();
            SHParseDisplayName(
                &HSTRING::from(folder.as_os_str()),
                None,
                &mut target,
                0,
                None,
            )?;
            let result = drop_init.Initialize(Some(target), &data, None);
            CoTaskMemFree(Some(target.cast()));
            result?;
            let popup = CreatePopupMenu()?;
            let count = if can_extract { 7 } else { 5 };
            assert_eq!(
                drop_menu.QueryContextMenu(popup, 0, 80, 99, CMF_DEFAULTONLY),
                S_OK
            );
            assert_eq!(GetMenuItemCount(Some(popup)), 0);
            assert_eq!(
                drop_menu.QueryContextMenu(popup, 0, 80, 99, 0),
                HRESULT(count)
            );
            let submenu = GetSubMenu(popup, 0);
            assert_eq!(GetMenuItemCount(Some(submenu)), count);
            assert_eq!(GetMenuItemID(submenu, 0), 80);
            DestroyMenu(popup)?;
            assert_eq!(string(root.GetTitle(&items)?), "UltraZip");
            assert_eq!(root.GetState(&items, false)?, ECS_ENABLED.0 as u32);
            assert!(string(root.GetIcon(&items)?).ends_with("ultrazip-desktop.exe\",0"));
            let commands = root.EnumSubCommands()?;
            let mut fetched = 0;
            let mut children = vec![None; Command::ALL.len() + 1];
            assert_eq!(commands.Next(&mut children, Some(&mut fetched)), S_FALSE);
            assert_eq!(fetched as usize, Command::ALL.len());
            let mut visible = Vec::new();
            for child in children.iter().flatten() {
                if child.GetState(&items, false)? == ECS_ENABLED.0 as u32 {
                    visible.push(string(child.GetTitle(None)?));
                } else {
                    assert!(child.Invoke(&items, None).is_err());
                }
            }
            assert_eq!(
                visible.len(),
                if paths[0] == betlog {
                    8
                } else if can_extract {
                    7
                } else {
                    5
                },
                "{paths:?} {visible:?}"
            );
            assert!(visible.contains(&"Add to archive…".to_owned()));
            assert_eq!(
                visible.contains(&"Mount as drive".to_owned()),
                paths[0] == betlog
            );
            if paths[0] == folder {
                assert_eq!(visible[1], "Add to \"tests.betlog\"");
            }
            if paths[0] == archive {
                assert_eq!(visible[0], "Extract here");
            }
            commands.Reset()?;
            commands.Skip(3)?;
            let clone = commands.Clone()?;
            for iter in [&commands, &clone] {
                let mut one = [None];
                assert_eq!(iter.Next(&mut one, None), S_OK);
                assert_eq!(
                    string(one[0].as_ref().unwrap().GetTitle(&items)?),
                    "Add to archive…"
                );
            }
        }
    }
    Ok(())
}

#[test]
fn actual_windows_shell_items_and_com_lifetimes() {
    // SAFETY: a successful apartment initialization is balanced on this thread.
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
        assert_eq!(DllCanUnloadNow(), S_OK);
        let outcome = check_commands();
        assert_eq!(DllCanUnloadNow(), S_OK);
        CoUninitialize();
        outcome.unwrap();
    }
}
