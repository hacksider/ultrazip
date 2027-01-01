//! Desktop extraction works with both a new output directory and an existing
//! Explorer folder. Always let the engine verify the complete selection first.
use super::*;
use anyhow::{Context as _, Result, ensure};
use std::{fs, io};

pub(super) fn suggest(archive: &Path) -> String {
    archive
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
        .display()
        .to_string()
}

fn children(folder: &Path) -> io::Result<Vec<PathBuf>> {
    fs::read_dir(folder)?
        .map(|entry| entry.map(|e| e.path()))
        .collect()
}

// Use only the top-level names produced by the engine. Never merge into an
// existing directory, which could contain links or unrelated user files.
fn publish(source: &Path, folder: &Path) -> Result<PathBuf> {
    let mut target = folder.join(source.file_name().unwrap());
    let mut temp = tempfile::TempPath::try_from_path(source)?;
    for number in 1..=10_000 {
        match temp.persist_noclobber(&target) {
            Ok(()) => return Ok(target),
            Err(e) if e.error.kind() == io::ErrorKind::AlreadyExists || target.try_exists()? => {
                temp = e.path;
            }
            Err(e) => {
                return Err(e.error)
                    .with_context(|| format!("Cannot extract {}", target.display()));
            }
        }
        let name = if source.is_dir() {
            format!(
                "{} ({number})",
                source.file_name().unwrap().to_string_lossy()
            )
        } else {
            let mut name = format!(
                "{} ({number})",
                source.file_stem().unwrap().to_string_lossy()
            );
            if let Some(ext) = source.extension() {
                name.push('.');
                name.push_str(&ext.to_string_lossy());
            }
            name
        };
        target = folder.join(name);
    }
    anyhow::bail!("Too many files with the same name in {}", folder.display())
}

pub(super) fn run(mut job: Job, scope: &str) -> Result<(Report, Vec<PathBuf>)> {
    let folder = job
        .output
        .as_ref()
        .context("Choose an extraction folder")?
        .clone();
    // Scope comes from the current validated archive folder, never a path
    // supplied by Explorer. Only strip ancestors above the dragged items.
    ensure!(
        Path::new(scope)
            .components()
            .all(|p| matches!(p, std::path::Component::Normal(_))),
        "Invalid archive folder"
    );
    let existing = folder.is_dir();
    if !existing && scope.is_empty() {
        let report = job.run()?;
        let items = children(&folder).unwrap_or_default();
        return Ok((report, items));
    }
    // For a typed new destination, publish just the current view as that
    // directory. Its archive ancestors stay in the temporary tree.
    let staging_parent = if existing {
        &folder
    } else {
        ensure!(!folder.try_exists()?, "Choose a folder for extraction");
        let parent = folder
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        fs::create_dir_all(parent)?;
        parent
    };
    let stage = tempfile::Builder::new()
        .prefix(".ultrazip-")
        .tempdir_in(staging_parent)?;
    let root = stage.path().join("contents");
    job.output = Some(root.clone());
    let progress = job.progress.clone();
    let mut report = job.run()?;
    let view = root.join(scope);
    if !existing {
        ensure!(!progress.cancelled(), "Operation cancelled");
        tempfile::TempPath::try_from_path(view)?
            .persist_noclobber(&folder)
            .context("Cannot save the extracted files")?;
        let items = children(&folder).unwrap_or_default();
        report.output = Some(folder);
        return Ok((report, items));
    }
    let sources = children(&view)?;
    let mut items = Vec::with_capacity(sources.len());
    for source in &sources {
        let result = if progress.cancelled() {
            Err(anyhow::anyhow!("Operation cancelled"))
        } else {
            publish(source, &folder)
        };
        match result {
            Ok(path) => items.push(path),
            Err(error) => {
                // Return previously published siblings to the private staging area.
                for (path, original) in items.iter().zip(&sources) {
                    fs::rename(path, original)
                        .with_context(|| format!("Could not roll back {}", path.display()))?;
                }
                return Err(error);
            }
        }
    }
    report.output = Some(folder);
    Ok((report, items))
}

impl App {
    pub(super) fn show_output(&mut self) {
        let Some(folder) = &self.completed else {
            return;
        };
        #[cfg(windows)]
        if self
            .drive
            .as_ref()
            .is_some_and(|drive| drive.root() == *folder)
        {
            // Pass Explorer the assigned drive letter directly. Canonicalizing
            // a virtual root can produce a device path that the Shell ignores.
            let windows = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
            if let Err(e) = std::process::Command::new(PathBuf::from(windows).join("explorer.exe"))
                .arg(folder)
                .spawn()
            {
                self.fail(format!(
                    "Mounted {} but could not open Explorer. {e}",
                    folder.display()
                ));
            }
            return;
        }
        #[cfg(windows)]
        if !self.extracted_items.is_empty() {
            let items = self.extracted_items.clone();
            let folder = folder.clone();
            std::thread::spawn(move || {
                if reveal::select(&items).is_err() {
                    let _ = open::that(folder);
                }
            });
            return;
        }
        if let Err(e) = folder.canonicalize().and_then(open::that) {
            self.fail(e);
        }
    }
}

#[cfg(windows)]
mod reveal {
    use super::*;
    use windows::{
        Win32::{
            System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize},
            UI::Shell::{
                Common::ITEMIDLIST, ILCreateFromPathW, ILFindLastID, ILFree,
                SHOpenFolderAndSelectItems,
            },
        },
        core::HSTRING,
    };

    struct ShellPath(*mut ITEMIDLIST);
    impl ShellPath {
        fn new(path: &Path) -> Result<Self> {
            let path = HSTRING::from(std::path::absolute(path)?.as_os_str());
            // SAFETY: the Shell allocates a PIDL for the null-terminated path.
            let id = unsafe { ILCreateFromPathW(&path) };
            ensure!(
                !id.is_null(),
                "Cannot locate the extracted item in Explorer"
            );
            Ok(Self(id))
        }
    }
    impl Drop for ShellPath {
        fn drop(&mut self) {
            // SAFETY: we own exactly one allocation from ILCreateFromPathW.
            unsafe { ILFree(Some(self.0)) };
        }
    }

    fn open(items: &[PathBuf]) -> Result<()> {
        let parent = items[0].parent().context("Missing output folder")?;
        let folder = ShellPath::new(parent)?;
        let paths = items
            .iter()
            .map(|p| ShellPath::new(p))
            .collect::<Result<Vec<_>>>()?;
        // SAFETY: all children belong to this folder. Keep their absolute
        // PIDLs alive until Explorer has consumed the relative child IDs.
        unsafe {
            let children: Vec<_> = paths
                .iter()
                .map(|p| ILFindLastID(p.0).cast_const())
                .collect();
            SHOpenFolderAndSelectItems(folder.0, Some(&children), 0)?;
        }
        Ok(())
    }

    pub(super) fn select(items: &[PathBuf]) -> Result<()> {
        // SAFETY: this worker owns the apartment and releases the Shell
        // allocations before uninitializing it, including on errors.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()? };
        let result = open(items);
        unsafe { CoUninitialize() };
        result
    }

    #[test]
    #[ignore = "opens a temporary Explorer folder to check the real selection"]
    fn select_in_explorer() {
        let folder = PathBuf::from(std::env::var_os("ULTRAZIP_REVEAL_TEST").unwrap());
        select(&[
            folder.join("unknown (1).mp4"),
            folder.join("Photos & notes"),
        ])
        .unwrap();
    }
}
