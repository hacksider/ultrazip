//! File associations pass a path. Explorer menu items pass an explicit command
//! first, so an existing archive can itself be selected for compression.
use super::{Action, App, Context, PathBuf};
use std::ffi::OsString;
use ultrazip::explorer::{Command, PATHS_STDIN, read_selection};

impl App {
    pub(super) fn launch(&mut self, ctx: &Context, args: impl Iterator<Item = OsString>) {
        let mut args = args.peekable();
        let Some(first) = args.peek() else { return };
        let Some(command) = Command::parse(first) else {
            self.drop_paths(ctx, args.map(PathBuf::from).collect());
            return;
        };
        args.next();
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
            if command != Command::Add {
                self.start(ctx, Action::Create);
            }
        } else if paths.len() == 1 && paths[0].is_file() {
            self.load(ctx, paths[0].clone());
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
    fn quick_commands_handle_multi_selection_and_preserve_existing_files() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("Work & 資料");
        fs::create_dir(&root).unwrap();
        let a = root.join("a.txt");
        let b = root.join("b #1.txt");
        fs::write(&a, "one").unwrap();
        fs::write(&b, "two").unwrap();
        for cmd in [Command::Betlog, Command::Zip, Command::Rar, Command::Seven] {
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
            assert_eq!(fs::read(folder.join("a.txt")).unwrap(), b"one");
            assert_eq!(fs::read(folder.join("b #1.txt")).unwrap(), b"two");
        }
    }

    #[test]
    fn quick_extract_prompts_then_resumes_with_visible_or_hidden_names() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("notes");
        fs::write(&file, "data").unwrap();
        for filename in ["locked.zip", "locked.betlog", "locked.rar", "locked.7z"] {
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
            assert!(!Path::new(&app.destination).exists());
            answer(&ctx, &mut app, "temporary test password", Key::Enter);
            assert!(
                app.unlock.is_none() && !app.error,
                "{filename}: {}",
                app.status
            );
            assert_eq!(
                fs::read(app.completed.unwrap().join("notes")).unwrap(),
                b"data"
            );
            assert!(app.password.is_empty());
        }
    }

    #[test]
    fn locked_7z_prompts_on_open_and_allows_cancel_and_retry() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("sample.txt");
        fs::write(&file, "data").unwrap();
        let archive = temp.path().join("001-035.7z");
        let mut create = Job::new(Action::Create, vec![file], Some(archive.clone()));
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
        assert!(!Path::new(&app.destination).exists());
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
        assert_eq!(app.contents[0].name, "sample.txt");
        assert!(app.password.is_empty());
        app.start(&ctx, Action::Extract);
        assert_eq!(app.unlock.as_ref().unwrap().action, Action::Extract);
        assert!(!Path::new(&app.destination).exists());
        answer(&ctx, &mut app, "test pass", Key::Enter);
        assert_eq!(
            fs::read(app.completed.unwrap().join("sample.txt")).unwrap(),
            b"data"
        );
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
        assert!(!Path::new(&app.destination).exists());
        answer(&ctx, &mut app, "test pass", Key::Enter);
        assert_eq!(
            fs::read(app.completed.unwrap().join("sample.txt")).unwrap(),
            b"data"
        );
    }

    #[test]
    fn public_zip_headers_prompt_before_open_and_again_for_each_operation() {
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
        assert!(!Path::new(&app.destination).exists());
        app.start(&ctx, Action::Test);
        assert_eq!(app.unlock.as_ref().unwrap().action, Action::Test);
        answer(&ctx, &mut app, "test pass", Key::Enter);
        assert!(!app.error && app.password.is_empty());
        let output = temp.path().join("custom");
        app.destination = output.display().to_string();
        app.selected.insert("b.txt".into());
        app.start(&ctx, Action::Extract);
        assert_eq!(app.unlock.as_ref().unwrap().action, Action::Extract);
        answer(&ctx, &mut app, "wrong", Key::Enter);
        assert!(app.unlock.is_some() && !output.exists());
        answer(&ctx, &mut app, "test pass", Key::Enter);
        assert!(!output.join("a.txt").exists());
        assert_eq!(fs::read(output.join("b.txt")).unwrap(), b"data");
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
