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
            // Never retry an unlock automatically. With encrypted names the list
            // fails or prompts immediately. With visible names inspect the entries.
            self.extract_when_listed = command == Command::ExtractTo && self.running.is_some();
        } else {
            self.fail("Select one archive to extract.");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
        let deadline = Instant::now() + Duration::from_secs(30);
        while app.running.is_some() {
            assert!(
                Instant::now() < deadline,
                "Desktop command did not complete"
            );
            app.poll(&ctx);
            std::thread::yield_now();
        }
        app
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
    fn quick_extract_pauses_for_encryption_with_visible_or_hidden_names() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("notes");
        fs::write(&file, "data").unwrap();
        for filename in ["locked.zip", "locked.betlog", "locked.rar", "locked.7z"] {
            let archive = temp.path().join(filename);
            let mut create = Job::new(Action::Create, vec![file.clone()], Some(archive.clone()));
            create.password.push_str("temporary test password");
            create.run().unwrap();
            let app = launch(Some(Command::ExtractTo), &[&archive]);
            assert!(app.extracting && app.completed.is_none() && !app.extract_when_listed);
            assert!(app.error || app.contents.iter().any(|e| e.encrypted));
            assert!(!Path::new(&app.destination).exists());
        }
    }
}
