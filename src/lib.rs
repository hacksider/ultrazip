pub mod auth;
mod betlog;
mod cabinet;
mod containers;
pub mod explorer;
mod files;
mod format;
mod lz4;
mod rar;
mod streams;

pub use betlog::{BetlogReader, is_solid as is_solid_betlog};
pub use format::{Format, extracted_path};
pub use lz4::cuda_device;
pub use rar::parse_volume_size;

use anyhow::{Context, Result, ensure};
use clap::ValueEnum;
use files::{Contents, Source};
use std::{
    fs::{self, File},
    io::{self, BufWriter, Read, Write},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
    },
    time::{Duration, Instant},
};
use zeroize::Zeroizing;

pub const MIB: usize = 1024 * 1024;

fn available_mib() -> Option<u64> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
        let mut info = MEMORYSTATUSEX {
            dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        // SAFETY: the initialized length describes the entire writable structure.
        if unsafe { GlobalMemoryStatusEx(&mut info) } != 0 {
            return Some(info.ullAvailPhys / MIB as u64);
        }
    }
    None
}

pub fn betlog_batch_mib() -> usize {
    (lz4::BLOCK << betlog::batch_log(0)) / MIB
}
pub fn solid_batch_mib() -> usize {
    (lz4::BLOCK << betlog::batch_log(threads())) / MIB
}
const BUFFER: usize = 256 * 1024;
const MAX_ENTRIES: usize = 1_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, ValueEnum)]
pub enum Level {
    Fast,
    #[default]
    Balanced,
    Best,
}

impl Level {
    fn choose(self, fast: u32, balanced: u32, best: u32) -> u32 {
        match self {
            Self::Fast => fast,
            Self::Balanced => balanced,
            Self::Best => best,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, ValueEnum)]
pub enum Device {
    #[default]
    Auto,
    Cpu,
    Cuda,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Create,
    List,
    Test,
    Extract,
    /// A long-lived BETLOG session opened through BetlogReader::open.
    Mount,
}

/// Inspect the reader's error even when it has additional archive or path
/// context. A filename or a generic integrity diagnostic can mention passwords.
pub fn is_password_error(error: &anyhow::Error) -> bool {
    use sevenz_rust2::Error as SevenError;
    use zip::result::ZipError;
    error.is::<betlog::PasswordError>()
        || matches!(
            error.downcast_ref::<SevenError>(),
            Some(SevenError::PasswordRequired | SevenError::MaybeBadPassword(_))
        )
        || matches!(
            error.downcast_ref::<ZipError>(),
            Some(
                ZipError::InvalidPassword
                    | ZipError::UnsupportedArchive(ZipError::PASSWORD_REQUIRED)
            )
        )
        || matches!(
            error.downcast_ref::<rars::Error>().map(rars::Error::kind),
            Some(rars::ErrorKind::PasswordRequired | rars::ErrorKind::BadPassword)
        )
}

#[derive(Default)]
pub struct Progress {
    done: AtomicU64,
    total: AtomicU64,
    cancelled: Arc<AtomicBool>,
    rar_write: rars::WriteCancellation,
    gpu: AtomicBool,
}

impl Progress {
    pub fn cancel(&self) {
        self.cancelled.store(true, Relaxed);
        self.rar_write.cancel();
    }
    pub fn cancelled(&self) -> bool {
        self.cancelled.load(Relaxed)
    }
    pub fn bytes(&self) -> (u64, u64) {
        (self.done.load(Relaxed), self.total.load(Relaxed))
    }
    fn check(&self) -> io::Result<()> {
        if self.cancelled() {
            Err(io::Error::other("Operation cancelled"))
        } else {
            Ok(())
        }
    }
}

pub fn threads() -> usize {
    std::thread::available_parallelism().map_or(1, usize::from)
}

pub struct Job {
    pub action: Action,
    pub inputs: Vec<PathBuf>,
    pub output: Option<PathBuf>,
    pub password: Zeroizing<String>,
    /// Require a local authenticator profile in addition to the BETLOG password.
    pub authenticator: Option<Zeroizing<String>>,
    pub level: Level,
    /// Opt in to BETLOG v2's 4 MiB Zstandard groups during creation.
    pub solid: bool,
    /// Maximum bytes per part when creating a multipart RAR.
    pub volume_size: Option<usize>,
    pub workers: usize,
    pub device: Device,
    pub max_bytes: u64,
    /// Exact archive paths selected for testing or extraction. Empty means everything.
    pub include: std::collections::HashSet<String>,
    pub progress: Arc<Progress>,
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub name: String,
    pub size: Option<u64>,
    pub directory: bool,
    pub encrypted: bool,
}

#[derive(Debug)]
pub struct Report {
    pub format: Format,
    pub entries: Vec<Entry>,
    pub archive_bytes: u64,
    pub plain_bytes: u64,
    pub elapsed: Duration,
    pub cuda: bool,
    pub output: Option<PathBuf>,
    /// In creation order for a split RAR. The first part is also the output.
    pub volumes: Vec<PathBuf>,
}

impl Job {
    pub fn new(action: Action, inputs: Vec<PathBuf>, output: Option<PathBuf>) -> Self {
        Self {
            action,
            inputs,
            output,
            password: Zeroizing::default(),
            authenticator: None,
            level: Level::Balanced,
            solid: false,
            volume_size: None,
            workers: threads(),
            device: Device::Auto,
            max_bytes: 1024_u64.pow(4),
            include: Default::default(),
            progress: Arc::default(),
        }
    }

    fn secret(&self) -> Option<&str> {
        (!self.password.is_empty()).then(|| self.password.as_str())
    }

    pub fn run(self) -> Result<Report> {
        ensure!(
            self.action != Action::Mount,
            "Use BetlogReader::open for mounted access"
        );
        ensure!(
            (1..=256).contains(&self.workers),
            "Choose 1 to 256 worker threads"
        );
        let started = Instant::now();
        self.progress.check()?;
        ensure!(!self.inputs.is_empty(), "Select files or a folder first");
        let create = self.action == Action::Create;
        ensure!(
            self.include.is_empty() || matches!(self.action, Action::Extract | Action::Test),
            "Member selection applies to testing and extraction only"
        );
        ensure!(
            create || self.inputs.len() == 1,
            "Choose one archive to open"
        );
        let format = if create {
            Format::from_path(self.output.as_deref().context("Choose an output file")?)?
        } else {
            Format::detect(&self.inputs[0]).context("Cannot open archive")?
        };
        ensure!(
            self.secret().is_none() || format.supports_password(),
            "Password protection is available for ZIP, 7z, RAR and BETLOG"
        );
        ensure!(
            self.authenticator.is_none() || (format == Format::Betlog && self.secret().is_some()),
            "Authenticator codes require BETLOG and an archive password"
        );
        ensure!(
            !self.solid || (create && format == Format::Betlog),
            "Solid mode applies to BETLOG creation only"
        );
        if let Some(size) = self.volume_size {
            ensure!(
                create
                    && format == Format::Rar
                    && self
                        .output
                        .as_ref()
                        .unwrap()
                        .extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("rar")),
                "Splitting is available when creating a .rar archive"
            );
            ensure!(
                size >= rar::MIN_VOLUME,
                "Each RAR volume must be at least 64 KiB"
            );
        }
        ensure!(
            !self.solid || self.device != Device::Cuda,
            "Solid BETLOG uses the CPU. Choose --device auto or --device cpu."
        );
        ensure!(
            self.device != Device::Cuda
                || (create && format.lz4())
                || (format == Format::Betlog && self.action != Action::List),
            "CUDA is available for BETLOG jobs and LZ4 compression"
        );
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(self.workers)
            .stack_size(8 * MIB)
            .build()?;
        let mut volumes = Vec::new();
        let (entries, archive_bytes, plain_bytes) = pool
            .install(|| {
                if create {
                    self.create(format, &mut volumes)
                } else {
                    self.read(format)
                }
            })
            .map_err(|error| {
                if self.progress.cancelled() {
                    anyhow::anyhow!("Operation cancelled")
                } else {
                    error
                }
            })?;
        Ok(Report {
            format,
            entries,
            archive_bytes,
            plain_bytes,
            output: volumes.first().cloned().or(self.output),
            volumes,
            elapsed: started.elapsed(),
            cuda: self.progress.gpu.load(Relaxed),
        })
    }

    fn create(&self, format: Format, volumes: &mut Vec<PathBuf>) -> Result<(Vec<Entry>, u64, u64)> {
        let destination = self.output.as_ref().unwrap();
        let parent = output_parent(destination)?;
        let mut sources = files::scan(self)?;
        if format == Format::Cab {
            cabinet::prepare(&mut sources)?;
        }
        ensure!(
            !format.single() || (sources.len() == 1 && !sources[0].entry.directory),
            "A single stream needs one regular file. Choose .tar.{} for folders or multiple files.",
            format.suffix()
        );
        ensure!(
            format != Format::Zip
                || self.secret().is_none()
                || sources.iter().any(|s| !s.entry.directory),
            "ZIP can only encrypt file contents. Use RAR or 7z to protect an empty folder."
        );
        let total = sources
            .iter()
            .try_fold(0_u64, |total, s| total.checked_add(s.size()))
            .context("Input is too large")?;
        self.progress.total.store(total, Relaxed);
        if let Some(limit) = self.volume_size {
            let (bytes, paths) = rar::create_volumes(self, &sources, destination, parent, limit)?;
            *volumes = paths;
            return Ok((sources.into_iter().map(|s| s.entry).collect(), bytes, total));
        }
        let mut temp = tempfile::NamedTempFile::new_in(parent)?;
        let mut out = BufWriter::with_capacity(BUFFER, temp.as_file_mut());
        match format {
            Format::Zip => containers::zip_create(self, &sources, &mut out)?,
            Format::Seven => containers::seven_create(self, &sources, &mut out)?,
            Format::Rar => rar::create(self, &sources, &mut out)?,
            Format::Cab => cabinet::create(self, &sources, &mut out)?,
            Format::Betlog => betlog::create(self, &sources, &mut out)?,
            _ => streams::create(self, format, &sources, &mut out)?,
        }
        out.flush()?;
        drop(out);
        self.progress.check()?;
        let bytes = temp.as_file().metadata()?.len();
        temp.persist_noclobber(destination)
            .context("Cannot save archive")?;
        Ok((sources.into_iter().map(|s| s.entry).collect(), bytes, total))
    }

    fn read(&self, format: Format) -> Result<(Vec<Entry>, u64, u64)> {
        let input = &self.inputs[0];
        let bytes = fs::metadata(input)?.len();
        let stage = if self.action == Action::Extract {
            let dest = self.output.as_ref().context("Choose a new output folder")?;
            Some(
                tempfile::Builder::new()
                    .prefix(".ultrazip-")
                    .tempdir_in(output_parent(dest)?)?,
            )
        } else {
            None
        };
        let contents = Contents::new(self, stage.as_ref().map(|s| s.path()));
        let contents = contents.decode(format, |contents| match format {
            Format::Zip => containers::zip_read(input, contents),
            Format::Seven => containers::seven_read(input, contents),
            Format::Rar => rar::read(input, contents),
            Format::Cab => cabinet::read(input, contents),
            Format::Betlog => betlog::read(input, contents),
            _ => streams::read(input, format, contents),
        })?;
        self.progress.check()?;
        ensure!(
            contents.matched == self.include.len(),
            "One or more selected entries were not found"
        );
        let total = if self.action == Action::List {
            contents.declared
        } else if !self.include.is_empty() {
            contents
                .entries
                .iter()
                .filter(|e| self.selected(&e.name))
                .filter_map(|e| e.size)
                .sum()
        } else {
            self.progress.bytes().0
        };
        let bytes = bytes
            .checked_add(contents.extra_volume_bytes)
            .context("Invalid archive size")?;
        let entries = contents.entries;
        if let Some(stage) = stage {
            let dest = self.output.as_ref().unwrap();
            ensure!(!dest.try_exists()?, "Destination already exists");
            fs::rename(stage.path(), dest).context("Cannot publish the extracted folder")?;
            let _ = stage.keep();
        }
        Ok((entries, bytes, total))
    }

    pub fn selected(&self, name: &str) -> bool {
        if self.include.is_empty() {
            return true;
        }
        let mut path = name;
        loop {
            if self.include.contains(path) {
                return true;
            }
            let Some((parent, _)) = path.rsplit_once('/') else {
                return false;
            };
            path = parent;
        }
    }
}

fn output_parent(path: &Path) -> Result<&Path> {
    ensure!(
        path.file_name().is_some() && !path.try_exists()?,
        "Choose a new output path. {} already exists or is invalid.",
        path.display()
    );
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    Ok(parent)
}

fn copy(reader: &mut dyn Read, writer: &mut dyn Write) -> io::Result<u64> {
    // Reuse scratch space across small members of the same worker.
    thread_local! {
        static SCRATCH: std::cell::RefCell<Vec<u8>> = std::cell::RefCell::new(vec![0; BUFFER]);
    }
    SCRATCH.with_borrow_mut(|buffer| {
        let mut sum = 0;
        loop {
            let n = reader.read(buffer)?;
            if n == 0 {
                return Ok(sum);
            }
            writer.write_all(&buffer[..n])?;
            sum += n as u64;
        }
    })
}

type Output<'a> = BufWriter<&'a mut File>;
