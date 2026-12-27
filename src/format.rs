use anyhow::{Result, bail};
use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Zip,
    Rar,
    Seven,
    Tar,
    TarGz,
    TarBz2,
    TarXz,
    TarZst,
    TarLz4,
    Gz,
    Bz2,
    Xz,
    Zst,
    Lz4,
}

impl Format {
    pub const ALL: [Self; 14] = [
        Self::Zip,
        Self::Rar,
        Self::Seven,
        Self::Tar,
        Self::TarGz,
        Self::TarBz2,
        Self::TarXz,
        Self::TarZst,
        Self::TarLz4,
        Self::Gz,
        Self::Bz2,
        Self::Xz,
        Self::Zst,
        Self::Lz4,
    ];

    pub fn suffix(self) -> &'static str {
        use Format::*;
        match self {
            Zip => "zip",
            Rar => "rar",
            Seven => "7z",
            Tar => "tar",
            TarGz => "tar.gz",
            TarBz2 => "tar.bz2",
            TarXz => "tar.xz",
            TarZst => "tar.zst",
            TarLz4 => "tar.lz4",
            Gz => "gz",
            Bz2 => "bz2",
            Xz => "xz",
            Zst => "zst",
            Lz4 => "lz4",
        }
    }

    pub fn supports_password(self) -> bool {
        matches!(self, Self::Zip | Self::Rar | Self::Seven)
    }

    pub fn single(self) -> bool {
        matches!(
            self,
            Self::Gz | Self::Bz2 | Self::Xz | Self::Zst | Self::Lz4
        )
    }

    pub fn lz4(self) -> bool {
        matches!(self, Self::Lz4 | Self::TarLz4)
    }

    pub fn from_path(path: &Path) -> Result<Self> {
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_ascii_lowercase();
        for format in Self::ALL {
            if name.ends_with(&format!(".{}", format.suffix())) {
                return Ok(format);
            }
        }
        Ok(match name.rsplit('.').next().unwrap_or("") {
            "tgz" => Self::TarGz,
            "tbz" | "tbz2" => Self::TarBz2,
            "txz" => Self::TarXz,
            "tzst" => Self::TarZst,
            "zstd" => Self::Zst,
            "jar" | "apk" | "epub" | "cbz" | "zipx" => Self::Zip,
            "cbr" => Self::Rar,
            _ => bail!("Unknown archive extension. Try .rar, .zip, .7z or .tar.zst."),
        })
    }

    pub fn detect(path: &Path) -> Result<Self> {
        let mut header = [0; 8];
        let n = File::open(path)?.read(&mut header)?;
        let bytes = &header[..n];
        if bytes.starts_with(b"Rar!\x1a\x07") || bytes.starts_with(b"RE~^") {
            Ok(Self::Rar)
        } else if bytes.starts_with(b"7z\xbc\xaf\x27\x1c") {
            Ok(Self::Seven)
        } else if bytes.starts_with(b"PK\x03\x04") || bytes.starts_with(b"PK\x05\x06") {
            Ok(Self::Zip)
        } else {
            Self::from_path(path)
        }
    }
}

pub fn extracted_path(path: &Path) -> PathBuf {
    let mut stem = path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    if stem.to_ascii_lowercase().ends_with(".tar") {
        stem.truncate(stem.len() - 4);
    }
    if stem.is_empty() || stem == "." || stem == ".." {
        stem = "Archive".to_owned();
    }
    let base = path.with_file_name(&stem);
    if !base.exists() {
        return base;
    }
    for i in 1..10000 {
        let candidate = path.with_file_name(format!("{stem} ({i})"));
        if !candidate.exists() {
            return candidate;
        }
    }
    path.with_file_name(format!("{stem} (extracted)"))
}
