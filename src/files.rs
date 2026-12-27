use super::*;
use std::{
    collections::HashSet,
    sync::{
        Mutex,
        mpsc::{SyncSender, sync_channel},
    },
};

pub(super) struct Source {
    pub path: PathBuf,
    pub entry: Entry,
    pub metadata: fs::Metadata,
}

impl Source {
    pub fn size(&self) -> u64 {
        self.entry.size.unwrap_or(0)
    }

    pub fn open<'a>(&self, job: &'a Job) -> io::Result<impl Read + 'a> {
        let file = File::open(&self.path)?;
        Ok(Reader {
            file,
            progress: &job.progress,
            remaining: self.size(),
        })
    }
}

struct Reader<'a> {
    file: File,
    progress: &'a Progress,
    remaining: u64,
}

impl Read for Reader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.progress.check()?;
        let n = self.file.read(buf)?;
        if (n == 0 && !buf.is_empty() && self.remaining > 0) || n as u64 > self.remaining {
            return Err(io::Error::other("Input size changed during compression"));
        }
        self.remaining -= n as u64;
        self.progress.done.fetch_add(n as u64, Relaxed);
        Ok(n)
    }
}

// Also validate Windows separators, device names, drive prefixes and alternate
// streams on Unix, so an archive we create can be safely moved across systems.
pub(super) fn checked_name(raw: &str, directory: bool) -> Result<String> {
    let canonical = raw.replace('\\', "/");
    ensure!(
        !canonical.starts_with('/'),
        "Absolute archive path rejected"
    );
    let mut parts = Vec::new();
    for part in canonical.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        let stem = part
            .split('.')
            .next()
            .unwrap()
            .trim_end()
            .to_ascii_uppercase();
        let device = matches!(
            stem.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        ) || ["LPT", "COM"].iter().any(|prefix| {
            stem.strip_prefix(prefix)
                .is_some_and(|s| s.chars().count() == 1 && "0123456789¹²³".contains(s))
        });
        ensure!(
            !device
                && !part.ends_with(['.', ' '])
                && !part
                    .chars()
                    .any(|c| c.is_control() || r#":*?"<>|"#.contains(c)),
            "Unsafe archive path rejected: {raw:?}"
        );
        parts.push(part);
    }
    ensure!(
        directory || (!parts.is_empty() && !canonical.ends_with('/')),
        "Invalid file name"
    );
    ensure!(parts.len() <= 512, "Archive path is too deep");
    Ok(parts.join("/"))
}

pub(super) fn scan(job: &Job) -> Result<Vec<Source>> {
    let mut sources = Vec::new();
    let mut names = HashSet::new();
    for input in &job.inputs {
        let root = std::path::absolute(input)?;
        let base = root
            .parent()
            .context("Choose files or a folder below the drive root")?;
        for child in walkdir::WalkDir::new(&root)
            .follow_links(false)
            .follow_root_links(false)
            .sort_by_file_name()
        {
            job.progress.check()?;
            let child = child?;
            let metadata = child.metadata()?;
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                ensure!(
                    metadata.file_attributes() & 0x400 == 0,
                    "Reparse point rejected: {}",
                    child.path().display()
                );
            }
            let directory = metadata.is_dir();
            ensure!(
                directory || metadata.is_file(),
                "Link or special input rejected: {}",
                child.path().display()
            );
            let path = child.into_path();
            let relative = path
                .strip_prefix(base)?
                .to_str()
                .context("File names must be valid Unicode")?;
            ensure!(
                cfg!(windows) || !relative.contains('\\'),
                "Backslash in file name"
            );
            let name = checked_name(relative, directory)?;
            ensure!(
                names.insert(name.to_lowercase()),
                "Duplicate archive name: {name}"
            );
            ensure!(sources.len() < MAX_ENTRIES, "Too many files");
            let size = Some(if directory { 0 } else { metadata.len() });
            let entry = Entry {
                name,
                size,
                directory,
                encrypted: job.secret().is_some() && !directory,
            };
            sources.push(Source {
                path,
                entry,
                metadata,
            });
        }
    }
    Ok(sources)
}

pub(super) struct Contents<'a> {
    pub job: &'a Job,
    root: Option<&'a Path>,
    names: HashSet<String>,
    pub entries: Vec<Entry>,
    pub declared: u64,
    pub matched: usize,
    pub extra_volume_bytes: u64,
    closing: Option<SyncSender<Sink>>,
}

impl<'a> Contents<'a> {
    pub fn new(job: &'a Job, root: Option<&'a Path>) -> Self {
        Self {
            job,
            root,
            names: HashSet::new(),
            entries: Vec::new(),
            declared: 0,
            matched: 0,
            extra_volume_bytes: 0,
            closing: None,
        }
    }

    // Closing a freshly written file can block on filesystem filters on
    // Windows. Keep a small bounded queue of already flushed writers, then
    // join the workers before publishing or removing the staging directory.
    pub fn decode(
        mut self,
        format: Format,
        decode: impl FnOnce(&mut Self) -> Result<()>,
    ) -> Result<Self> {
        if self.root.is_none()
            || !cfg!(windows)
            || self.job.workers == 1
            || format.single()
            || format == Format::Zip
        {
            decode(&mut self)?;
            return Ok(self);
        }
        let workers = self.job.workers.min(12);
        let (sender, receiver) = sync_channel::<Sink>(workers);
        let receiver = Mutex::new(receiver);
        std::thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(|| {
                    loop {
                        let next = receiver.lock().unwrap().recv();
                        match next {
                            Ok(writer) => drop(writer),
                            Err(_) => break,
                        }
                    }
                });
            }
            self.closing = Some(sender);
            decode(&mut self)?;
            self.closing = None;
            Ok(self)
        })
    }

    pub fn listing(&self) -> bool {
        self.job.action == Action::List
    }

    pub fn add(
        &mut self,
        name: &str,
        size: Option<u64>,
        directory: bool,
        encrypted: bool,
    ) -> Result<()> {
        self.job.progress.check()?;
        ensure!(self.entries.len() < MAX_ENTRIES, "Too many archive entries");
        let name = checked_name(name, directory)?;
        ensure!(
            self.names.insert(name.to_lowercase()),
            "Duplicate archive name: {name}"
        );
        self.declared = self
            .declared
            .checked_add(size.unwrap_or(0))
            .context("Invalid expanded size")?;
        ensure!(
            self.listing() || self.declared <= self.job.max_bytes,
            "Archive exceeds the extraction limit"
        );
        self.job.progress.total.store(self.declared, Relaxed);
        if self.job.include.contains(&name) {
            self.matched += 1;
        }
        if directory
            && self.job.selected(&name)
            && let Some(root) = self.root
        {
            fs::create_dir_all(root.join(&name))?;
        }
        self.entries.push(Entry {
            name,
            size,
            directory,
            encrypted,
        });
        Ok(())
    }

    pub fn writer(
        &self,
        raw: &str,
        modified: Option<std::time::SystemTime>,
    ) -> io::Result<Box<dyn Write + Send>> {
        let name = checked_name(raw, false).map_err(io::Error::other)?;
        let inner = if let Some(root) = self.root.filter(|_| self.job.selected(&name)) {
            let path = root.join(name);
            fs::create_dir_all(path.parent().unwrap())?;
            Some(BufWriter::with_capacity(BUFFER, File::create_new(path)?))
        } else {
            None
        };
        Ok(Box::new(CheckedWriter {
            inner,
            modified,
            closing: self.closing.clone(),
            progress: self.job.progress.clone(),
            max: self.job.max_bytes,
        }))
    }

    pub fn consume(
        &self,
        raw: &str,
        size: Option<u64>,
        modified: Option<std::time::SystemTime>,
        reader: &mut dyn Read,
    ) -> io::Result<u64> {
        let mut out = self.writer(raw, modified)?;
        let actual = copy(reader, &mut out)?;
        out.flush()?;
        if size.is_some_and(|n| n != actual) {
            return Err(io::Error::other(
                "Wrong password or damaged data: expanded size mismatch",
            ));
        }
        Ok(actual)
    }
}

type Sink = BufWriter<File>;

struct CheckedWriter {
    inner: Option<Sink>,
    modified: Option<std::time::SystemTime>,
    closing: Option<SyncSender<Sink>>,
    progress: Arc<Progress>,
    max: u64,
}

impl Write for CheckedWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.progress.check()?;
        self.progress
            .done
            .fetch_update(Relaxed, Relaxed, |n| {
                n.checked_add(buf.len() as u64)
                    .filter(|total| *total <= self.max)
            })
            .map_err(|_| io::Error::other("Archive exceeds the extraction limit"))?;
        if let Some(writer) = &mut self.inner {
            writer.write_all(buf)?;
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        if let Some(writer) = &mut self.inner {
            writer.flush()?;
            if let Some(time) = self.modified {
                writer.get_ref().set_modified(time)?;
            }
        }
        Ok(())
    }
}

impl Drop for CheckedWriter {
    fn drop(&mut self) {
        if let (Some(queue), Some(writer)) = (&self.closing, self.inner.take()) {
            let _ = queue.send(writer);
        }
    }
}
