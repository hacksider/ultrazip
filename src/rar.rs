use super::*;
use rars::rar50::{ReadableVolumeOutput, VolumeOutput, VolumeSink};
use rars::{
    ArchiveReadOptions, ArchiveReader, ArchiveVersion, Builder, EntrySource, WriteOperation,
    WriteProgressEvent, WriterResources,
};

impl rars::WriteProgress for Progress {
    fn report(&self, event: WriteProgressEvent<'_>) {
        if let WriteProgressEvent::Advanced {
            operation: WriteOperation::Compression,
            completed_bytes,
            ..
        } = event
        {
            self.done.fetch_max(completed_bytes, Relaxed);
        }
    }

    fn is_cancelled(&self) -> bool {
        self.cancelled()
    }
}

pub(super) const MIN_VOLUME: usize = 64 * 1024;
const MAX_VOLUMES: usize = 4096;

/// Accept both decimal and binary units. Bare numbers in the size box are MB.
pub fn parse_volume_size(value: &str) -> Result<usize, &'static str> {
    let text = value.trim();
    let (digits, unit) = text.split_at(text.bytes().take_while(u8::is_ascii_digit).count());
    let scale = match unit.trim().to_ascii_lowercase().as_str() {
        "b" => 1,
        "kb" => 1_000,
        "" | "mb" => 1_000_000,
        "gb" => 1_000_000_000,
        "kib" => 1024,
        "mib" => MIB,
        "gib" => 1024 * MIB,
        _ => return Err("Enter a whole number with a unit such as 250 MB or 2 GB."),
    };
    let size = digits
        .parse::<usize>()
        .ok()
        .and_then(|n| n.checked_mul(scale))
        .ok_or("Enter a valid volume size, such as 250 MB.")?;
    if size < MIN_VOLUME {
        return Err("Each RAR volume must be at least 64 KiB.");
    }
    Ok(size)
}

fn builder(job: &Job, sources: &[Source]) -> Result<(Builder, WriterResources)> {
    let mut builder = Builder::new(ArchiveVersion::Rar50)
        .compression_level(Some(job.level.choose(1, 2, 5) as u8))
        .filter_policy((job.level != Level::Best).then_some(rars::FilterPolicy::None))
        .password(job.secret().map(|p| p.as_bytes().to_vec()))
        .header_encryption(job.secret().is_some());
    for source in sources {
        let name = source.entry.name.as_bytes().to_vec();
        let mtime = source
            .metadata
            .modified()
            .ok()
            .and_then(|t| rars::Timestamp::try_from(t).ok())
            .map(|t| rars::Timestamp::from_unix_seconds(t.unix_seconds()));
        if source.entry.directory {
            builder.add_directory(name, mtime, None)?;
        } else {
            builder.add_source(name, EntrySource::from_path(&source.path), mtime, None)?;
        }
    }
    let resources = WriterResources::default().with_cancellation(job.progress.rar_write.clone());
    Ok((builder, resources))
}

pub(super) fn create(job: &Job, sources: &[Source], out: &mut Output) -> Result<()> {
    let (builder, resources) = builder(job, sources)?;
    builder.write_to(out, &resources, Some(&*job.progress))?;
    Ok(())
}

// Stage on the destination drive. Keep only paths, so even a large set
// needs neither a second full archive nor thousands of open file handles.
struct Parts<'a> {
    base: &'a Path,
    parent: &'a Path,
    staged: Vec<tempfile::TempPath>,
    paths: Vec<PathBuf>,
}

impl Parts<'_> {
    fn open(&mut self, index: u64) -> io::Result<File> {
        if index >= MAX_VOLUMES as u64 {
            return Err(io::Error::other(
                "More than 4096 parts needed. Choose a larger volume size.",
            ));
        }
        if index != self.paths.len() as u64 {
            return Err(io::Error::other("Unexpected RAR volume order"));
        }
        let path = rars::volume_name::part_style(self.base, index as usize, 1)
            .ok_or_else(|| io::Error::other("Invalid RAR volume name"))?;
        if path.try_exists()? {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                format!("Volume already exists: {}", path.display()),
            ));
        }
        let (file, temp) = tempfile::NamedTempFile::new_in(self.parent)?.into_parts();
        self.staged.push(temp);
        self.paths.push(path);
        Ok(file)
    }
}

impl VolumeSink for Parts<'_> {
    fn start_volume(&mut self, index: u64) -> rars::Result<Box<dyn VolumeOutput>> {
        Ok(Box::new(self.open(index)?))
    }

    fn start_readable_volume(
        &mut self,
        index: u64,
    ) -> rars::Result<Option<Box<dyn ReadableVolumeOutput>>> {
        Ok(Some(Box::new(self.open(index)?)))
    }
}

pub(super) fn create_volumes(
    job: &Job,
    sources: &[Source],
    base: &Path,
    parent: &Path,
    limit: usize,
) -> Result<(u64, Vec<PathBuf>)> {
    let (builder, resources) = builder(job, sources)?;
    let mut parts = Parts {
        base,
        parent,
        staged: vec![],
        paths: vec![],
    };
    builder.volume_size(Some(limit)).write_volumes_to(
        &mut parts,
        &resources,
        Some(&*job.progress),
    )?;
    let mut bytes = 0;
    for temp in &parts.staged {
        let size = fs::metadata(temp)?.len();
        ensure!(size <= limit as u64, "RAR part exceeds the requested size");
        bytes += size;
    }
    // Publish the first part last. If a destination appeared during encoding
    // or cancellation wins, roll back only those parts we already published.
    for (i, temp) in parts.staged.into_iter().enumerate().rev() {
        let result = job.progress.check().and_then(|()| {
            temp.persist_noclobber(&parts.paths[i])
                .map_err(|err| err.error)
        });
        if let Err(error) = result {
            for path in &parts.paths[i + 1..] {
                let _ = fs::remove_file(path);
            }
            return Err(error).with_context(|| format!("Cannot save {}", parts.paths[i].display()));
        }
    }
    Ok((bytes, parts.paths))
}

pub(super) fn read(path: &Path, out: &mut Contents) -> Result<()> {
    let job = out.job;
    let cancel = rars::ReadCancellation::from(job.progress.cancelled.clone());
    let options = ArchiveReadOptions::with_optional_password(job.secret().map(str::as_bytes))
        .with_cancellation(&cancel)
        .with_threads(job.workers)
        .with_max_header_count((MAX_ENTRIES + 256) as u64)
        .with_max_header_bytes(256 * MIB as u64)
        .with_max_rar50_dictionary_bytes(1024 * MIB as u64)
        .with_max_rar50_buffered_member_bytes(128 * MIB as u64)
        .with_max_reader_workspace_bytes(2048 * MIB as u64)
        .with_strict_member_sizes(true);
    let archive = ArchiveReader::read_path_with_options(path, options)
        .context("Cannot open RAR. Check the password and archive integrity.")?;
    ensure!(archive.truncation().is_none(), "Incomplete RAR archive");
    ensure!(
        archive.is_first_volume() != Some(false),
        "Open the first volume of this RAR set"
    );
    let mut volumes = vec![archive];
    while volumes[0].is_volume() {
        let last = volumes.last().unwrap();
        if last.has_next_volume() == Some(false) {
            break;
        }
        ensure!(volumes.len() < MAX_VOLUMES, "Too many RAR volumes");
        job.progress.check()?;
        let next = volumes[0]
            .volume_path(path, volumes.len())
            .context("Cannot infer next volume name")?;
        if last.has_next_volume().is_none() && !next.try_exists()? {
            break;
        }
        let part = ArchiveReader::read_path_with_options(&next, options)
            .with_context(|| format!("Cannot read volume {}", next.display()))?;
        out.extra_volume_bytes = out
            .extra_volume_bytes
            .checked_add(fs::metadata(&next)?.len())
            .context("Invalid RAR volume sizes")?;
        ensure!(
            part.truncation().is_none(),
            "Incomplete volume: {}",
            next.display()
        );
        volumes.push(part);
    }
    let archive = &volumes[0];
    let encoding = rars::detect_volume_legacy_name_encoding(&volumes);
    let mut add = |member: rars::ArchiveMember| -> Result<()> {
        let meta = &member.meta;
        ensure!(
            !meta.is_redirection,
            "RAR link or file redirection rejected"
        );
        let bytes = member.decoded_name(encoding)?;
        let name = std::str::from_utf8(&bytes).context("Invalid RAR name")?;
        out.add(
            name,
            Some(meta.unpacked_size),
            meta.is_directory,
            meta.is_encrypted,
        )
    };
    if archive.is_volume() {
        rars::volume_members(&volumes)?
            .into_iter()
            .try_for_each(add)?;
    } else {
        archive.members().try_for_each(&mut add)?;
    }
    if out.listing() {
        return Ok(());
    }
    // Skip unrelated independent members. The codec maintains any solid
    // history needed to reach the final selected file, then we stop.
    if !job.include.is_empty() && !archive.is_volume() {
        use rars::ExtractionDecision::{Extract, Skip, Stop};
        let mut remaining = 0;
        let mut selected = 0;
        for entry in &out.entries {
            if !entry.directory && job.selected(&entry.name) {
                remaining += 1;
                selected += entry.size.unwrap_or_default();
            }
        }
        job.progress.total.store(selected, Relaxed);
        archive.extract_with_control(
            options
                .with_max_total_output_bytes(selected)
                .with_solid_skip_budget(job.max_bytes - selected),
            |member| {
                if remaining == 0 {
                    return Ok(Stop);
                }
                if member.meta.is_directory {
                    return Ok(Skip);
                }
                let bytes = member.decoded_name(encoding)?;
                let raw = std::str::from_utf8(&bytes).map_err(io::Error::other)?;
                let name = files::checked_name(raw, false).map_err(io::Error::other)?;
                if !job.selected(&name) {
                    return Ok(Skip);
                }
                remaining -= 1;
                let modified = member
                    .meta
                    .modification_time()
                    .and_then(|t| t.try_into().ok());
                Ok(Extract(out.writer(&name, modified)?))
            },
        )?;
        ensure!(
            remaining == 0 && job.progress.bytes().0 == selected,
            "RAR has missing or unsupported entries"
        );
        return Ok(());
    }
    let open = |meta: &rars::ExtractedEntryMeta| -> rars::Result<Box<dyn Write>> {
        if meta.is_directory {
            return Ok(Box::new(io::sink()));
        }
        let bytes = rars::filename::decoded_name(&meta.name, meta.name_is_unicode, encoding)?;
        let name = std::str::from_utf8(&bytes).map_err(io::Error::other)?;
        Ok(out.writer(name, meta.modified.and_then(|t| t.try_into().ok()))?)
    };
    // RAR 5 bounds buffered batches by bytes and streams oversized files.
    // For legacy RAR, only batch small archives. CheckedWriter enforces
    // the actual aggregate limit on both paths.
    if archive.is_volume() {
        rars::extract_volumes_to_with_options(
            &volumes,
            options.with_max_total_output_bytes(job.max_bytes),
            open,
        )?;
    } else if job.workers > 1 && (archive.as_rar50().is_some() || out.declared <= 256 * MIB as u64)
    {
        archive.extract_to_parallel_buffered_with_options(
            options.with_max_member_output_bytes(out.declared),
            open,
        )?;
    } else {
        archive
            .extract_to_with_options(options.with_max_total_output_bytes(job.max_bytes), open)?;
    }
    ensure!(
        job.progress.bytes().0 == out.declared,
        "RAR has missing or unsupported entries"
    );
    Ok(())
}
