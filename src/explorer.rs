//! File Explorer and the desktop app share these commands and suggested names.
//! Shell menu callbacks must never open an archive or probe for free filenames.
use crate::Format;
use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Command {
    ExtractTo,
    Extract,
    Add,
    Betlog,
    Zip,
    Rar,
    Seven,
    Mount,
}

impl Command {
    pub const ALL: [Self; 8] = [
        Self::ExtractTo,
        Self::Extract,
        Self::Mount,
        Self::Add,
        Self::Betlog,
        Self::Zip,
        Self::Rar,
        Self::Seven,
    ];

    pub fn argument(self) -> &'static str {
        match self {
            Self::ExtractTo => "--extract-to-folder",
            Self::Extract => "--extract",
            Self::Mount => "--mount",
            Self::Add => "--add",
            Self::Betlog => "--add-betlog",
            Self::Zip => "--add-zip",
            Self::Rar => "--add-rar",
            Self::Seven => "--add-7z",
        }
    }

    pub fn parse(arg: &OsStr) -> Option<Self> {
        Self::ALL.into_iter().find(|cmd| arg == cmd.argument())
    }

    pub fn archive_format(self) -> Option<Format> {
        match self {
            Self::Add | Self::Betlog => Some(Format::Betlog),
            Self::Zip => Some(Format::Zip),
            Self::Rar => Some(Format::Rar),
            Self::Seven => Some(Format::Seven),
            Self::Extract | Self::ExtractTo | Self::Mount => None,
        }
    }

    pub fn visible(self, first: &Path, directory: bool, count: u32) -> bool {
        if self == Self::Mount {
            return count == 1
                && !directory
                && Format::from_path(first).ok() == Some(Format::Betlog);
        }
        count > 0
            && (self.archive_format().is_some()
                || (count == 1 && !directory && Format::from_path(first).is_ok()))
    }

    pub fn title(self, first: &Path, directory: bool, multiple: bool) -> String {
        let text = match self {
            Self::Extract => return "Extract files…".into(),
            Self::Mount => return "Mount as drive".into(),
            Self::ExtractTo => return "Extract here".into(),
            Self::Add => return "Add to archive…".into(),
            _ => {
                let format = self.archive_format().unwrap_or(Format::Betlog);
                let stem = archive_stem(first, directory, multiple, format);
                format!("Add to \"{}.{}\"", menu_stem(&stem), format.suffix())
            }
        };
        // Explorer renders a single ampersand as a keyboard accelerator.
        text.replace('&', "&&")
    }
}

fn menu_stem(stem: &str) -> String {
    let mut name: String = stem
        .chars()
        .filter(|c| {
            !c.is_control() && !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
        .take(42)
        .collect();
    if name.len() < stem.len() {
        name.push('…');
    }
    name
}

fn archive_stem(first: &Path, directory: bool, multiple: bool, format: Format) -> String {
    let name = if multiple {
        first.parent().and_then(Path::file_name)
    } else if directory || format.single() {
        first.file_name()
    } else {
        first.file_stem()
    };
    let name = name
        .and_then(OsStr::to_str)
        .unwrap_or_default()
        .trim_end_matches(['.', ' ']);
    if name.is_empty() {
        "Archive".to_owned()
    } else {
        name.to_owned()
    }
}

/// Choose a new sibling in the desktop process. The engine independently refuses
/// to replace a file created after this check.
pub fn suggested_archive(paths: &[PathBuf], format: Format) -> Option<PathBuf> {
    let first = paths.first()?;
    suggested_archive_in(paths, format, first.parent()?)
}

pub fn suggested_archive_in(paths: &[PathBuf], format: Format, folder: &Path) -> Option<PathBuf> {
    let first = paths.first()?;
    let stem = archive_stem(first, first.is_dir(), paths.len() > 1, format);
    Some(available_archive(folder, &stem, format.suffix()))
}

pub fn available_archive(folder: &Path, stem: &str, suffix: &str) -> PathBuf {
    let mut output = folder.join(format!("{stem}.{suffix}"));
    for n in 1..10_000 {
        if !output.exists() {
            break;
        }
        output = folder.join(format!("{stem} ({n}).{suffix}"));
    }
    output
}

pub const DESTINATION_FOLDER: &str = "--destination-folder";

/// Large Explorer selections can exceed CreateProcessW's 32,767 UTF-16 units.
/// Use an inherited, delete-on-close file handle for those launches. Names are
/// never interpreted as a shell command or accepted from a user-specified file.
pub const PATHS_STDIN: &str = "--selection-stdin";
pub const MAX_SELECTED_PATHS: usize = crate::MAX_ENTRIES;
const MAX_SELECTION: usize = 64 * crate::MIB;
const INVALID: &str = "File Explorer sent an incomplete or invalid selection.";

pub fn pass_selection(app: &mut std::process::Command, paths: Vec<PathBuf>) -> std::io::Result<()> {
    use std::io::{BufWriter, Error, Seek, Write};
    if paths.is_empty() || paths.len() > MAX_SELECTED_PATHS {
        return Err(Error::other(INVALID));
    }
    // Encoded byte lengths bound UTF-16 counts. Allow room for quotes and
    // escaped backslashes, including around the application name.
    let estimate = std::iter::once(app.get_program())
        .chain(app.get_args())
        .chain(paths.iter().map(|p| p.as_os_str()))
        .map(|a| a.len() * 2 + 3)
        .sum::<usize>();
    if estimate < 32_767 {
        app.args(paths);
        return Ok(());
    }
    let mut output = BufWriter::new(tempfile::tempfile()?);
    let mut total = 1;
    for path in paths {
        let name = path.to_str().ok_or_else(|| Error::other(INVALID))?;
        total += name.len() + 1;
        if total > MAX_SELECTION {
            return Err(Error::other("File Explorer selection exceeds 64 MiB."));
        }
        output.write_all(name.as_bytes())?;
        output.write_all(&[0])?;
    }
    // Double NUL ends the list. Do not compress a prefix of a truncated list.
    output.write_all(&[0])?;
    output.rewind()?;
    app.arg(PATHS_STDIN).stdin(output.into_inner()?);
    Ok(())
}

pub fn read_selection(input: impl std::io::Read) -> std::io::Result<Vec<PathBuf>> {
    use std::io::{Error, Read};
    let mut names = String::new();
    input
        .take(MAX_SELECTION as u64 + 1)
        .read_to_string(&mut names)?;
    if names.len() > MAX_SELECTION {
        return Err(Error::other(INVALID));
    }
    names
        .strip_suffix("\0\0")
        .ok_or_else(|| Error::other(INVALID))?
        .split('\0')
        .enumerate()
        .map(|(index, name)| {
            let path = Path::new(name);
            if index >= MAX_SELECTED_PATHS || !path.is_absolute() || path.file_name().is_none() {
                return Err(Error::other(INVALID));
            }
            Ok(path.to_owned())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inherited_selection_must_be_complete_and_absolute() {
        let path = std::env::temp_dir().join("a & b% 資料.txt");
        let input = format!("{}\0\0", path.display());
        assert_eq!(read_selection(input.as_bytes()).unwrap(), [path]);
        for bad in [
            "",
            "\0\0",
            "relative.zip\0\0",
            "--add\0\0",
            &input[..input.len() - 1],
        ] {
            assert!(read_selection(bad.as_bytes()).is_err());
        }
        assert!(read_selection(&[0xff_u8, 0, 0][..]).is_err());
    }

    #[test]
    fn large_selection_reaches_child_process_in_order() {
        use std::process::Command as Process;
        const MARKER: &str = "ULTRAZIP_TEST_INHERITED_SELECTION";
        let paths: Vec<_> = (0..1500)
            .map(|n| {
                std::env::temp_dir().join(format!("selected files & images 100% 資料 {n}.png"))
            })
            .collect();
        if std::env::var_os(MARKER).is_some() {
            assert_eq!(read_selection(std::io::stdin().lock()).unwrap(), paths);
            return;
        }
        let mut app = Process::new(std::env::current_exe().unwrap());
        // libtest takes the marker as a filter after --. A matching name is
        // already specified, so the extra nonmatching filter has no effect.
        app.env(MARKER, "1").args([
            "--exact",
            "explorer::tests::large_selection_reaches_child_process_in_order",
            "--",
        ]);
        pass_selection(&mut app, paths).unwrap();
        assert!(app.get_args().eq([
            "--exact",
            "explorer::tests::large_selection_reaches_child_process_in_order",
            "--",
            PATHS_STDIN
        ]));
        let result = app.output().unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stdout)
        );
        assert!(String::from_utf8_lossy(&result.stdout).contains("1 passed"));
    }

    #[test]
    fn small_selection_stays_on_command_line() {
        let mut app = std::process::Command::new("ultrazip-desktop.exe");
        let paths = [PathBuf::from("one file"), PathBuf::from("test & more")];
        pass_selection(&mut app, paths.to_vec()).unwrap();
        assert!(app.get_args().eq(paths.iter().map(|p| p.as_os_str())));
    }

    #[test]
    fn commands_round_trip_and_only_offer_to_extract_one_archive() {
        for cmd in Command::ALL {
            assert_eq!(Command::parse(OsStr::new(cmd.argument())), Some(cmd));
            for fmt in Format::ALL {
                let file = PathBuf::from(format!("project.{}", fmt.suffix()));
                assert_eq!(
                    cmd.visible(&file, false, 1),
                    cmd != Command::Mount || fmt == Format::Betlog
                );
                assert_eq!(cmd.visible(&file, true, 1), cmd.archive_format().is_some());
                assert_eq!(cmd.visible(&file, false, 2), cmd.archive_format().is_some());
            }
            assert!(!cmd.visible(Path::new("file.zip"), false, 0));
        }
        assert!(!Command::Extract.visible(Path::new("readme.txt"), false, 1));
        assert!(Command::Extract.visible(Path::new("picture.CBR"), false, 1));
        assert_eq!(Command::parse(OsStr::new("file.rar")), None);
    }

    #[test]
    fn labels_match_filenames_and_compound_extensions() {
        let title = |cmd: Command, path: &str| cmd.title(Path::new(path), false, false);
        assert_eq!(title(Command::Zip, "a&b.txt"), "Add to \"a&&b.zip\"");
        assert_eq!(title(Command::ExtractTo, "资料.TAR.GZ"), "Extract here");
        assert_eq!(
            title(Command::ExtractTo, "data.part001.rar"),
            "Extract here"
        );
        assert_eq!(
            Command::Betlog.title(Path::new("tests.2026"), true, false),
            "Add to \"tests.2026.betlog\""
        );
        assert_eq!(
            Command::Rar.title(Path::new("work/a.txt"), false, true),
            "Add to \"work.rar\""
        );
        assert!(!title(Command::Seven, "text\u{202e}exe.txt").contains('\u{202e}'));
    }
}
