//! File associations pass a path. Explorer menu items pass an explicit command
//! first, so an existing archive can itself be selected for compression.
use super::{Action, App, Context, PathBuf};
use std::ffi::OsString;
use ultrazip::explorer::{Command, DESTINATION_FOLDER, PATHS_STDIN, read_selection};

impl App {
    pub(super) fn launch(&mut self, ctx: &Context, args: impl Iterator<Item = OsString>) {
        let mut args = args.peekable();
        let Some(first) = args.peek() else { return };
        let Some(command) = Command::parse(first) else {
            self.drop_paths(ctx, args.map(PathBuf::from).collect());
            return;
        };
        args.next();
        let folder = if args.peek().is_some_and(|arg| arg == DESTINATION_FOLDER) {
            args.next();
            let Some(folder) = args
                .next()
                .map(PathBuf::from)
                .filter(|p| p.is_absolute() && p.to_str().is_some() && p.is_dir())
            else {
                self.fail("Choose an existing destination folder.");
                return;
            };
            Some(folder)
        } else {
            None
        };
        let paths = if args.peek().is_some_and(|arg| arg == PATHS_STDIN) {
            if args.nth(1).is_some() {
                self.fail("Unexpected additional filenames after the Explorer selection.");
                return;
            }
            match read_selection(std::io::stdin().lock()) {
                Ok(paths) => paths,
                Err(error) => {
                    self.fail(format!("Cannot read the File Explorer selection. {error}"));
                    return;
                }
            }
        } else {
            args.map(PathBuf::from).collect()
        };
        if paths.is_empty()
            || paths
                .iter()
                .any(|p| p.as_os_str().is_empty() || p.to_str().is_none())
        {
            self.fail("Select files or folders with valid Unicode names.");
            return;
        }
        if let Some(format) = command.archive_format() {
            self.format = Some(format);
            self.add(paths);
            if let Some(folder) = folder {
                self.destination.clear();
                if !self.set_folder(&folder) {
                    return;
                }
            }
            if command != Command::Add {
                self.start(ctx, Action::Create);
            }
        } else if paths.len() == 1 && paths[0].is_file() {
            if command == Command::Mount {
                if folder.is_some() || !command.visible(&paths[0], false, 1) {
                    self.fail("Choose a BETLOG archive to mount.");
                    return;
                }
                self.open_archive(ctx, paths[0].clone(), Action::Mount);
                return;
            }
            self.load(ctx, paths[0].clone());
            if let Some(folder) = folder
                && !self.set_folder(&folder)
            {
                return;
            }
            if command == Command::ExtractTo {
                // Authenticator archives prompt immediately, other readers
                // discover encryption while listing the archive.
                if let Some(prompt) = &mut self.unlock {
                    prompt.action = Action::Extract;
                } else {
                    self.extract_when_listed = self.running.is_some();
                }
            }
        } else {
            self.fail("Select one archive to extract.");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Event, Id, Key, Modifiers, RawInput};
    use std::{
        fs,
        path::Path,
        time::{Duration, Instant},
    };
    use ultrazip::{Format, Job};

    fn launch(cmd: Option<Command>, paths: &[&Path]) -> App {
        let ctx = Context::default();
        let args = cmd
            .into_iter()
            .map(|c| OsString::from(c.argument()))
            .chain(paths.iter().map(|p| p.as_os_str().to_owned()));
        let mut app = App::default();
        app.launch(&ctx, args);
        finish(&ctx, &mut app);
        app
    }

    fn finish(ctx: &Context, app: &mut App) {
        let deadline = Instant::now() + Duration::from_secs(30);
        while app.running.is_some() {
            assert!(
                Instant::now() < deadline,
                "Desktop command did not complete"
            );
            app.poll(ctx);
            std::thread::yield_now();
        }
    }

    fn answer(ctx: &Context, app: &mut App, text: &str, key: Key) {
        for events in [
            vec![],
            vec![Event::Text(text.into())],
            vec![Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
            vec![Event::Key {
                key,
                physical_key: None,
                pressed: false,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
        ] {
            let _ = ctx.run(
                RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| app.password_dialog(ctx),
            );
        }
        finish(ctx, app);
    }

    #[test]
    #[cfg(windows)]
    #[ignore = "Requires WinFsp and mounts a temporary read-only drive"]
    fn live_drive_from_explorer_unlocks_only_once_and_locks_on_eject() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("document.txt");
        fs::write(&file, "hello").unwrap();
        let archive = file.with_extension("betlog");
        let mut job = Job::new(Action::Create, vec![file], Some(archive.clone()));
        job.password.push_str("passphrase");
        job.run().unwrap();
        let ctx = Context::default();
        crate::ui::setup(&ctx);
        let mut app = launch(Some(Command::Mount), &[&archive]);
        assert_eq!(app.unlock.as_ref().unwrap().action, Action::Mount);
        answer(&ctx, &mut app, "passphrase", Key::Enter);
        assert!(!app.error, "{}", app.status);
        let root = app.drive.as_ref().unwrap().root();
        assert_eq!(fs::read(root.join("document.txt")).unwrap(), b"hello");
        assert!(app.session_password.as_str() == "passphrase");
        app.eject(true);
        assert!(!root.exists());
        assert!(!app.loaded && app.contents.is_empty() && app.session_password.is_empty());
        app.start(&ctx, Action::Mount);
        assert!(app.unlock.is_some());
        answer(&ctx, &mut app, "", Key::Escape);
        assert!(app.drive.is_none());
    }

    #[test]
    fn open_and_add_are_distinct_even_for_a_recognized_archive() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("test & 100%.txt");
        fs::write(&file, "first").unwrap();
        let quick = launch(Some(Command::Betlog), &[&file]);
        assert!(!quick.error, "{}", quick.status);
        let archive = file.with_extension("betlog");
        for cmd in [None, Some(Command::Extract)] {
            let app = launch(cmd, &[&archive]);
            assert!(
                app.extracting && app.loaded && app.completed.is_none(),
                "{}",
                app.status
            );
        }
        let app = launch(Some(Command::Add), &[&archive]);
        assert_eq!(app.sources, [archive]);
        assert!(!app.extracting && app.completed.is_none());
        assert!(app.destination.ends_with("test & 100% (1).betlog"));
    }

    #[test]
    fn adding_overlapping_selections_preserves_order() {
        let temp = tempfile::tempdir().unwrap();
        let files: Vec<_> = (0..2000)
            .map(|n| temp.path().join(format!("file {n}.bin")))
            .collect();
        let initial: Vec<_> = files[..1500].iter().map(PathBuf::as_path).collect();
        let mut app = launch(Some(Command::Add), &initial);
        app.add(files[500..].to_vec());
        assert_eq!(app.sources, files);
        assert!(app.destination.ends_with(".betlog"));
    }

    #[test]
    fn extracting_a_folder_keeps_it_but_extracting_inside_it_skips_the_parent() {
        use std::io::Write;
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("test.zip");
        let mut zip = zip::ZipWriter::new(fs::File::create(&path).unwrap());
        for name in ["資料/one", "資料/more/two", "資料2/one", "one"] {
            zip.start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(name.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
        let ctx = Context::default();
        let mut app = launch(None, &[&path]);
        assert_eq!(app.folder.len(), 3);
        assert_eq!(Path::new(&app.destination), temp.path());
        app.selected.insert("資料".into());
        app.start(&ctx, Action::Extract);
        finish(&ctx, &mut app);
        assert!(!app.error, "{}", app.status);
        let output = app.completed.as_ref().unwrap();
        assert_eq!(output, temp.path());
        assert!(output.join("資料/one").is_file());
        assert!(output.join("資料/more/two").is_file());
        assert!(!output.join("資料2").exists() && !output.join("one").exists());

        app.navigate("資料".into());
        app.destination = temp.path().join("nested").display().to_string();
        app.selected.insert("資料/one".into());
        app.start(&ctx, Action::Extract);
        finish(&ctx, &mut app);
        let output = app.completed.as_ref().unwrap();
        assert_eq!(fs::read_to_string(output.join("one")).unwrap(), "資料/one");
        assert!(!output.join("資料").exists() && !output.join("more").exists());
        assert_eq!(app.folder.path, "資料");
        app.load(&ctx, path);
        finish(&ctx, &mut app);
        assert!(app.folder.path.is_empty() && app.selected.is_empty());
    }

    #[test]
    fn extract_all_uses_visible_names_without_an_archive_folder() {
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let archive = root.join("bundle.zip");
        let mut zip = zip::ZipWriter::new(fs::File::create(&archive).unwrap());
        for name in ["first.txt", "second.txt", "photo.jpg"] {
            zip.start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(name.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
        let ctx = Context::default();
        let mut app = launch(None, &[&archive]);
        app.start(&ctx, Action::Extract);
        finish(&ctx, &mut app);
        assert!(!app.error, "{}", app.status);
        assert_eq!(app.completed.as_deref(), Some(root));
        assert!(!root.join("bundle").exists());
        for name in ["first.txt", "second.txt", "photo.jpg"] {
            assert_eq!(fs::read_to_string(root.join(name)).unwrap(), name);
            assert!(app.extracted_items.contains(&root.join(name)));
        }
        app.search = "NO-MATCH".into();
        app.start(&ctx, Action::Extract);
        assert!(app.error && app.running.is_none());
        app.search = ".TXT".into();
        app.start(&ctx, Action::Extract);
        finish(&ctx, &mut app);
        assert!(!app.error, "{}", app.status);
        assert_eq!(app.extracted_items.len(), 2);
        assert!(root.join("first (1).txt").is_file());
        assert!(root.join("second (1).txt").is_file());
        assert!(!root.join("photo (1).jpg").exists());
    }

    #[test]
    fn single_file_7z_lands_beside_archive_and_reveals_actual_copy() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let file = root.join("unknown.mp4");
        let archive = root.join("unkown.7z");
        fs::write(&file, "video").unwrap();
        let mut create = Job::new(Action::Create, vec![file.clone()], Some(archive.clone()));
        create.password.push_str("test");
        create.run().unwrap();
        fs::remove_file(&file).unwrap();
        let ctx = Context::default();
        crate::ui::setup(&ctx);
        let mut app = launch(None, &[&archive]);
        answer(&ctx, &mut app, "test", Key::Enter);
        assert_eq!(Path::new(&app.destination), root);
        app.selected.insert("unknown.mp4".into());
        app.start(&ctx, Action::Extract);
        finish(&ctx, &mut app);
        assert!(!app.error, "{}", app.status);
        assert_eq!(app.extracted_items, std::slice::from_ref(&file));
        assert_eq!(fs::read(&file).unwrap(), b"video");
        assert!(!root.join("unkown").exists());

        fs::write(&file, "keep").unwrap();
        app.start(&ctx, Action::Extract);
        finish(&ctx, &mut app);
        let copy = root.join("unknown (1).mp4");
        assert_eq!(app.extracted_items, std::slice::from_ref(&copy));
        assert_eq!(fs::read(copy).unwrap(), b"video");
        assert_eq!(fs::read(file).unwrap(), b"keep");
    }

    #[test]
    fn existing_target_receives_visible_items_and_keeps_selected_folder_contents() {
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        let archive = dir.path().join("photos.zip");
        let mut zip = zip::ZipWriter::new(fs::File::create(&archive).unwrap());
        for name in [
            "photos/a.jpg",
            "photos/trip.2026/b.jpg",
            "photos/unselected",
        ] {
            zip.start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(name.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
        let ctx = Context::default();
        let mut app = launch(None, &[&archive]);
        app.navigate("photos".into());
        app.selected
            .extend(["photos/a.jpg".into(), "photos/trip.2026".into()]);
        let target = dir.path().join("drop");
        fs::create_dir_all(target.join("trip.2026")).unwrap();
        assert!(app.set_folder(&target));
        app.start(&ctx, Action::Extract);
        finish(&ctx, &mut app);
        assert!(!app.error, "{}", app.status);
        app.extracted_items.sort();
        assert_eq!(
            app.extracted_items,
            [target.join("a.jpg"), target.join("trip.2026 (1)")]
        );
        assert!(target.join("trip.2026 (1)/b.jpg").is_file());
        assert!(!target.join("trip.2026/b.jpg").exists());
        assert!(!target.join("photos").exists() && !target.join("unselected").exists());
        assert_eq!(fs::read_dir(&target).unwrap().count(), 3);
    }

    #[test]
    fn right_drag_uses_the_target_for_both_quick_and_interactive_commands() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("source.txt");
        fs::write(&source, "original").unwrap();
        let folder = temp.path().join("Output & 資料");
        fs::create_dir(&folder).unwrap();
        let drop = |cmd: Command, path: &Path, folder: &Path| {
            let ctx = Context::default();
            let mut app = App::default();
            app.launch(
                &ctx,
                [
                    OsString::from(cmd.argument()),
                    DESTINATION_FOLDER.into(),
                    folder.as_os_str().to_owned(),
                    path.as_os_str().to_owned(),
                ]
                .into_iter(),
            );
            finish(&ctx, &mut app);
            app
        };
        assert!(drop(Command::Zip, &source, &folder.join("missing")).error);
        let add = drop(Command::Add, &source, &folder);
        assert_eq!(Path::new(&add.destination), folder.join("source.betlog"));
        assert!(add.completed.is_none());
        fs::write(source.with_extension("zip"), "sibling").unwrap();
        let existing = folder.join("source.zip");
        fs::write(&existing, "keep").unwrap();
        let create = drop(Command::Zip, &source, &folder);
        let archive = folder.join("source (1).zip");
        assert_eq!(Path::new(&create.destination), archive);
        assert_eq!(fs::read(&existing).unwrap(), b"keep");
        assert!(create.completed.is_some(), "{}", create.status);
        let open = drop(Command::Extract, &archive, temp.path());
        assert!(open.loaded && open.completed.is_none());
        assert_eq!(Path::new(&open.destination), temp.path());
        let extract = drop(Command::ExtractTo, &archive, temp.path());
        assert_eq!(
            fs::read(temp.path().join("source (1).txt")).unwrap(),
            b"original"
        );
        assert_eq!(extract.completed.as_deref(), Some(temp.path()));
        assert!(!temp.path().join("source (1)").exists());
        assert_eq!(fs::read(source).unwrap(), b"original");
    }

    #[test]
    fn folder_drops_distinguish_inputs_destinations_and_actions() {
        use crate::{MIN_SIZE, workspace};
        use eframe::egui::{Pos2, Rect};
        let temp = tempfile::tempdir().unwrap();
        let input = temp.path().join("input");
        let output = temp.path().join("output");
        fs::create_dir(&input).unwrap();
        fs::create_dir(&output).unwrap();
        fs::write(input.join("one"), "one").unwrap();
        fs::write(input.join("two"), "two").unwrap();
        let ctx = Context::default();
        let full = Rect::from_min_size(Pos2::ZERO, MIN_SIZE);
        let _ = ctx.run(
            RawInput {
                screen_rect: Some(full),
                ..Default::default()
            },
            |_| {},
        );
        let mut app = App::default();
        app.receive_drop(&ctx, vec![input.clone()], Some(full.center()));
        app.change_format(Format::TarGz);
        app.destination = "project.tar.gz".into();
        fs::write(output.join("project.tar.gz"), "keep").unwrap();
        app.receive_drop(
            &ctx,
            vec![output.clone()],
            Some(workspace::output_row(full).center()),
        );
        assert_eq!(app.sources, [input]);
        let archive = output.join("project (1).tar.gz");
        assert_eq!(Path::new(&app.destination), archive);
        assert!(!archive.exists() && app.running.is_none());
        let action = Some(workspace::action_rect(full).center());
        app.receive_drop(&ctx, vec![output.clone()], action);
        finish(&ctx, &mut app);
        assert!(archive.is_file(), "{}", app.status);
        assert_eq!(fs::read(output.join("project.tar.gz")).unwrap(), b"keep");
        app.load(&ctx, archive);
        finish(&ctx, &mut app);
        app.selected.insert("input/two".into());
        app.receive_drop(&ctx, vec![temp.path().to_owned()], Some(full.center()));
        assert_eq!(Path::new(&app.destination), temp.path());
        assert!(app.running.is_none());
        app.receive_drop(&ctx, vec![output.clone()], action);
        finish(&ctx, &mut app);
        let restored = output.join("input");
        assert_eq!(fs::read(restored.join("two")).unwrap(), b"two");
        assert!(!restored.join("one").exists());
    }

    #[test]
    fn quick_commands_handle_multi_selection_and_preserve_existing_files() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("Work & 資料");
        fs::create_dir(&root).unwrap();
        let a = root.join("a.txt");
        let b = root.join("b #1.txt");
        fs::write(&a, "one").unwrap();
        fs::write(&b, "two").unwrap();
        for (index, cmd) in [Command::Betlog, Command::Zip, Command::Rar, Command::Seven]
            .into_iter()
            .enumerate()
        {
            let format = cmd.archive_format().unwrap();
            let existing = root.join(format!("Work & 資料.{}", format.suffix()));
            fs::write(&existing, "keep").unwrap();
            let app = launch(Some(cmd), &[&a, &b]);
            assert!(!app.error, "{}", app.status);
            assert_eq!(fs::read(&existing).unwrap(), b"keep");
            let created = Path::new(&app.destination);
            assert_eq!(Format::detect(created).unwrap(), format);
            let extracted = launch(Some(Command::ExtractTo), &[created]);
            assert!(!extracted.error, "{}", extracted.status);
            let folder = extracted.completed.unwrap();
            assert_eq!(folder, root);
            let n = index + 1;
            assert_eq!(
                fs::read(folder.join(format!("a ({n}).txt"))).unwrap(),
                b"one"
            );
            assert_eq!(
                fs::read(folder.join(format!("b #1 ({n}).txt"))).unwrap(),
                b"two"
            );
        }
    }

    #[test]
    fn quick_extract_prompts_then_resumes_with_visible_or_hidden_names() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("notes");
        fs::write(&file, "data").unwrap();
        for (index, filename) in ["locked.zip", "locked.betlog", "locked.rar", "locked.7z"]
            .into_iter()
            .enumerate()
        {
            let archive = temp.path().join(filename);
            let mut create = Job::new(Action::Create, vec![file.clone()], Some(archive.clone()));
            create.password.push_str("temporary test password");
            create.run().unwrap();
            let ctx = Context::default();
            crate::ui::setup(&ctx);
            let mut app = App::default();
            app.launch(
                &ctx,
                [
                    OsString::from(Command::ExtractTo.argument()),
                    archive.into_os_string(),
                ]
                .into_iter(),
            );
            finish(&ctx, &mut app);
            assert!(app.extracting && app.completed.is_none() && !app.extract_when_listed);
            assert_eq!(
                app.unlock.as_ref().map(|p| p.action),
                Some(Action::Extract),
                "{filename}: {}",
                app.status
            );
            let copy = temp.path().join(format!("notes ({})", index + 1));
            assert!(!copy.exists());
            answer(&ctx, &mut app, "temporary test password", Key::Enter);
            assert!(
                app.unlock.is_none() && !app.error,
                "{filename}: {}",
                app.status
            );
            assert_eq!(app.completed.as_deref(), Some(temp.path()));
            assert_eq!(fs::read(copy).unwrap(), b"data");
            assert!(app.password.is_empty());
        }
    }

    #[test]
    fn locked_7z_prompts_on_open_and_allows_cancel_and_retry() {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("documents");
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("sample.txt"), "data").unwrap();
        let other = temp.path().join("other.txt");
        fs::write(&other, "other").unwrap();
        let archive = temp.path().join("001-035.7z");
        let mut create = Job::new(Action::Create, vec![folder, other], Some(archive.clone()));
        create.password.push_str("test pass");
        create.run().unwrap();

        let ctx = Context::default();
        crate::ui::setup(&ctx);
        let mut app = App::default();
        app.load(&ctx, archive);
        finish(&ctx, &mut app);
        assert!(app.protection.is_some() && !app.error && !app.loaded);
        assert_eq!(app.unlock.as_ref().unwrap().action, Action::List);
        for _ in 0..2 {
            let _ = ctx.run(RawInput::default(), |ctx| app.password_dialog(ctx));
        }
        assert!(ctx.memory(|m| m.has_focus(Id::new("unlock-password"))));
        answer(&ctx, &mut app, "cancelled", Key::Escape);
        assert!(app.unlock.is_none() && app.password.is_empty());
        assert!(!temp.path().join("sample.txt").exists());
        app.start(&ctx, Action::List);
        answer(&ctx, &mut app, "", Key::Enter);
        assert!(app.unlock.is_some() && !app.loaded);
        answer(&ctx, &mut app, "wrong", Key::Enter);
        assert!(
            app.password.is_empty() && app.unlock.is_some(),
            "{}",
            app.status
        );
        answer(&ctx, &mut app, "test pass", Key::Enter);
        assert!(app.loaded && app.unlock.is_none() && app.completed.is_none());
        assert_eq!(app.folder.len(), 2);
        assert_eq!(app.folder.item(&app.contents, 0).name, "documents");
        app.navigate("documents".into());
        assert_eq!(app.folder.len(), 1);
        assert_eq!(
            app.folder.item(&app.contents, 0).name,
            "documents/sample.txt"
        );
        assert!(app.password.is_empty());
        app.start(&ctx, Action::Extract);
        assert!(app.unlock.is_none());
        finish(&ctx, &mut app);
        let output = app.completed.unwrap();
        assert_eq!(output, temp.path());
        assert_eq!(fs::read(output.join("sample.txt")).unwrap(), b"data");
        assert!(!output.join("other (1).txt").exists());
        assert!(!output.join("documents (1)").exists());
        assert_eq!(app.folder.path, "documents");
    }

    #[test]
    fn public_7z_headers_allow_cancel_then_direct_extraction() {
        use sevenz_rust2::{
            ArchiveEntry, ArchiveWriter, Password,
            encoder_options::{AesEncoderOptions, Lzma2Options},
        };
        let temp = tempfile::tempdir().unwrap();
        let archive = temp.path().join("public.7z");
        let mut writer = ArchiveWriter::new(fs::File::create(&archive).unwrap()).unwrap();
        writer.set_content_methods(vec![
            AesEncoderOptions::new(Password::from("test pass")).into(),
            Lzma2Options::from_level_mt(0, 1, 4 * 1024 * 1024).into(),
        ]);
        writer.set_encrypt_header(false);
        let mut entry = ArchiveEntry::new_file("sample.txt");
        entry.has_stream = true;
        writer
            .push_archive_entry(entry, Some(&b"data"[..]))
            .unwrap();
        writer.finish().unwrap();

        let ctx = Context::default();
        crate::ui::setup(&ctx);
        let mut app = launch(Some(Command::Extract), &[&archive]);
        assert!(matches!(
            app.protection,
            Some(crate::Protection::Contents(_))
        ));
        assert_eq!(app.unlock.as_ref().unwrap().action, Action::List);
        assert!(app.contents.is_empty() && !app.loaded);
        answer(&ctx, &mut app, "test pass", Key::Enter);
        assert!(app.loaded && app.password.is_empty());
        assert_eq!(app.contents[0].name, "sample.txt");
        app.load(&ctx, archive);
        finish(&ctx, &mut app);
        answer(&ctx, &mut app, "", Key::Escape);
        assert!(app.contents.is_empty() && !app.loaded);
        app.start(&ctx, Action::Extract);
        assert_eq!(app.unlock.as_ref().unwrap().action, Action::Extract);
        assert!(!temp.path().join("sample.txt").exists());
        answer(&ctx, &mut app, "test pass", Key::Enter);
        assert_eq!(
            fs::read(app.completed.unwrap().join("sample.txt")).unwrap(),
            b"data"
        );
    }

    #[test]
    fn public_zip_headers_validate_once_then_reuse_for_test_and_extraction() {
        let temp = tempfile::tempdir().unwrap();
        let files = ["a.txt", "b.txt"].map(|name| temp.path().join(name));
        for file in &files {
            fs::write(file, "data").unwrap();
        }
        let archive = temp.path().join("archive.zip");
        let mut create = Job::new(Action::Create, files.into(), Some(archive.clone()));
        create.password.push_str("test pass");
        create.run().unwrap();
        let ctx = Context::default();
        crate::ui::setup(&ctx);
        let mut app = launch(None, &[&archive]);
        assert_eq!(app.unlock.as_ref().unwrap().action, Action::List);
        assert!(!app.loaded && app.contents.is_empty());
        answer(&ctx, &mut app, "wrong", Key::Enter);
        assert_eq!(app.unlock.as_ref().unwrap().action, Action::List);
        assert!(app.contents.is_empty() && app.password.is_empty());
        answer(&ctx, &mut app, "test pass", Key::Enter);
        assert!(app.loaded && app.unlock.is_none() && app.password.is_empty());
        assert_eq!(app.contents.len(), 2);
        assert!(!temp.path().join("a (1).txt").exists());
        app.start(&ctx, Action::Test);
        assert!(app.unlock.is_none());
        finish(&ctx, &mut app);
        assert!(!app.error && app.password.is_empty());
        let output = temp.path().join("custom");
        app.destination = output.display().to_string();
        app.selected.insert("b.txt".into());
        app.start(&ctx, Action::Extract);
        assert!(app.unlock.is_none());
        finish(&ctx, &mut app);
        assert!(!output.join("a.txt").exists());
        assert_eq!(fs::read(output.join("b.txt")).unwrap(), b"data");

        app.password.push_str("wrong");
        app.start(&ctx, Action::Test);
        finish(&ctx, &mut app);
        assert_eq!(app.unlock.as_ref().unwrap().action, Action::Test);
        assert!(app.session_password.is_empty());
        answer(&ctx, &mut app, "test pass", Key::Enter);
        assert!(!app.error && !app.session_password.is_empty());
        app.switch(false);
        assert!(app.session_password.is_empty() && app.password.is_empty());
    }

    #[test]
    fn unlocking_is_scoped_to_the_open_archive_even_with_identical_passwords() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("notes");
        fs::write(&file, "data").unwrap();
        let ctx = Context::default();
        crate::ui::setup(&ctx);
        let mut app = App::default();
        for filename in ["locked.rar", "other.betlog"] {
            let archive = temp.path().join(filename);
            let mut create = Job::new(Action::Create, vec![file.clone()], Some(archive.clone()));
            create.password.push_str("test pass");
            create.run().unwrap();
            app.load(&ctx, archive);
            finish(&ctx, &mut app);
            assert!(app.session_password.is_empty() && app.unlock.is_some());
            answer(&ctx, &mut app, "test pass", Key::Enter);
            for action in [Action::List, Action::Extract, Action::Test] {
                app.start(&ctx, action);
                finish(&ctx, &mut app);
                assert!(app.unlock.is_none() && !app.error, "{}", app.status);
                if action == Action::Extract {
                    assert_eq!(fs::read(&app.extracted_items[0]).unwrap(), b"data");
                }
            }
        }
    }

    #[test]
    fn damaged_7z_does_not_request_credentials() {
        let temp = tempfile::tempdir().unwrap();
        let archive = temp.path().join("PasswordRequired.7z");
        fs::write(&archive, b"7z\xBC\xAF\x27\x1C").unwrap();
        let app = launch(None, &[&archive]);
        assert!(app.error && app.unlock.is_none());
    }
}
