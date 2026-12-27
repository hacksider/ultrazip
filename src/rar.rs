use super::*;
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

pub(super) fn create(job: &Job, sources: &[Source], out: &mut Output) -> Result<()> {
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
    builder.write_to(out, &resources, Some(&*job.progress))?;
    Ok(())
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
        ensure!(volumes.len() < 4096, "Too many RAR volumes");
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
