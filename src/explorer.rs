//! File Explorer and the desktop app share these commands and suggested names.
//! Shell menu callbacks must never open an archive or probe for free filenames.
use crate::{Format, format::extracted_stem};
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
}

impl Command {
    pub const ALL: [Self; 7] = [
        Self::ExtractTo,
        Self::Extract,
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
            Self::Extract | Self::ExtractTo => None,
        }
    }

    pub fn visible(self, first: &Path, directory: bool, count: u32) -> bool {
        count > 0
            && (self.archive_format().is_some()
                || (count == 1 && !directory && Format::from_path(first).is_ok()))
    }

    pub fn title(self, first: &Path, directory: bool, multiple: bool) -> String {
        let text = match self {
            Self::Extract => return "Extract files…".into(),
            Self::ExtractTo => format!("Extract to \"{}\\\"", menu_stem(&extracted_stem(first))),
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
    let stem = archive_stem(first, first.is_dir(), paths.len() > 1, format);
    let suffix = format.suffix();
    let mut output = first.with_file_name(format!("{stem}.{suffix}"));
    for n in 1..10_000 {
        if !output.exists() {
            break;
        }
        output = first.with_file_name(format!("{stem} ({n}).{suffix}"));
    }
    Some(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_round_trip_and_only_offer_to_extract_one_archive() {
        for cmd in Command::ALL {
            assert_eq!(Command::parse(OsStr::new(cmd.argument())), Some(cmd));
            for fmt in Format::ALL {
                let file = PathBuf::from(format!("project.{}", fmt.suffix()));
                assert!(cmd.visible(&file, false, 1));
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
        assert_eq!(
            title(Command::ExtractTo, "资料.TAR.GZ"),
            "Extract to \"资料\\\""
        );
        assert_eq!(
            title(Command::ExtractTo, "data.part001.rar"),
            "Extract to \"data\\\""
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
