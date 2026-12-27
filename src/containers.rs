use super::*;
use rayon::prelude::*;
use sevenz_rust2::{
    Archive, ArchiveEntry, ArchiveWriter, BlockDecoder, EncoderMethod, Password, SourceReader,
    encoder_options::{AesEncoderOptions, Lzma2Options},
    prepare_block,
};
use std::io::{BufReader, Cursor, Seek, SeekFrom};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

// Compress bounded groups independently, then join in source order. A single
// oversized file goes directly to the output instead of through a memory buffer.
fn groups(sources: &[Source], limit: u64, count: usize) -> Vec<&[Source]> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut size = 0;
    for (index, source) in sources.iter().enumerate() {
        if index > start && (size + source.size() > limit || index - start >= count) {
            parts.push(&sources[start..index]);
            start = index;
            size = 0;
        }
        size += source.size();
    }
    parts.push(&sources[start..]);
    parts
}

fn zip_batch(
    job: &Job,
    sources: &[Source],
    writer: &mut ZipWriter<impl Write + Seek>,
) -> Result<()> {
    for source in sources {
        let mut options = SimpleFileOptions::default().large_file(source.size() >= 0xff00_0000);
        if let Ok(modified) = source.metadata.modified() {
            let dt = time::OffsetDateTime::from(modified);
            if let Ok(time) =
                zip::DateTime::try_from(time::PrimitiveDateTime::new(dt.date(), dt.time()))
            {
                options = options.last_modified_time(time);
            }
        }
        if source.entry.directory {
            writer.add_directory(&source.entry.name, options)?;
        } else {
            options = options
                .compression_method(zip::CompressionMethod::Deflated)
                .compression_level(Some(job.level.choose(1, 5, 9) as i64));
            if let Some(secret) = job.secret() {
                options = options.with_aes_encryption(zip::AesMode::Aes256, secret);
            }
            writer.start_file(&source.entry.name, options)?;
            copy(&mut source.open(job)?, writer)?;
        }
    }
    Ok(())
}

pub(super) fn zip_create(job: &Job, sources: &[Source], out: &mut Output) -> Result<()> {
    let mut writer = ZipWriter::new(out);
    let limit = (8 * MIB) as u64;
    let target = (job.progress.bytes().1 / job.workers as u64).clamp(64 * 1024, limit);
    let groups = groups(
        sources,
        target,
        sources.len().div_ceil(job.workers).min(1024),
    );
    for batch in groups.chunks(job.workers.min(32)) {
        if batch.len() == 1 {
            zip_batch(job, batch[0], &mut writer)?;
            continue;
        }
        let buffers = batch
            .par_iter()
            .map(|group| -> Result<_> {
                if group[0].size() > limit {
                    return Ok(None);
                }
                let mut part = ZipWriter::new(Cursor::new(Vec::new()));
                zip_batch(job, group, &mut part)?;
                Ok(Some(part.finish()?))
            })
            .collect::<Result<Vec<_>>>()?;
        for (group, buffer) in batch.iter().zip(buffers) {
            if let Some(data) = buffer {
                writer.merge_archive(ZipArchive::new(data)?)?;
            } else {
                zip_batch(job, group, &mut writer)?;
            }
        }
    }
    writer.finish()?;
    Ok(())
}

// Cloned ZIP and 7z readers share the original file handle, but seek
// independently. No repeated header parsing or reopening by path.
#[derive(Clone)]
struct Positioned {
    file: Arc<File>,
    offset: u64,
}

impl Read for Positioned {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        #[cfg(windows)]
        let n = std::os::windows::fs::FileExt::seek_read(&*self.file, buf, self.offset)?;
        #[cfg(unix)]
        let n = std::os::unix::fs::FileExt::read_at(&*self.file, buf, self.offset)?;
        self.offset += n as u64;
        Ok(n)
    }
}

impl Seek for Positioned {
    fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
        self.offset = match from {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::End(n) => self.file.metadata()?.len().checked_add_signed(n),
            SeekFrom::Current(n) => self.offset.checked_add_signed(n),
        }
        .ok_or_else(|| io::Error::other("Invalid ZIP seek"))?;
        Ok(self.offset)
    }
}

pub(super) fn zip_read(path: &Path, out: &mut Contents) -> Result<()> {
    let archive = ZipArchive::new(Positioned {
        file: Arc::new(File::open(path)?),
        offset: 0,
    })?;
    ensure!(
        archive.len() <= MAX_ENTRIES && !archive.has_duplicate_names(),
        "Duplicate or excessive ZIP entries"
    );
    for i in 0..archive.len() {
        let file = archive.by_index_data(i)?;
        ensure!(!file.is_symlink(), "ZIP contains a symbolic link");
        out.add(
            &file.name()?,
            Some(file.size()),
            file.is_dir(),
            file.encrypted(),
        )?;
    }
    if out.listing() {
        return Ok(());
    }
    out.entries.par_iter().enumerate().try_for_each_init(
        || archive.clone(),
        |reader, (i, entry)| -> Result<()> {
            if entry.directory || !out.job.selected(&entry.name) {
                return Ok(());
            }
            let mut file = match out.job.secret() {
                Some(password) => reader.by_index_decrypt(i, password.as_bytes()),
                None => reader.by_index(i),
            }
            .with_context(|| format!("Cannot open {}. Check the password.", entry.name))?;
            let modified = file
                .last_modified()
                .and_then(|dt| time::PrimitiveDateTime::try_from(dt).ok())
                .map(|dt| dt.assume_utc().into());
            out.consume(&entry.name, entry.size, modified, &mut file)?;
            Ok(())
        },
    )
}

fn seven_entry(source: &Source) -> ArchiveEntry {
    let mut entry = if source.entry.directory {
        ArchiveEntry::new_directory(&source.entry.name)
    } else {
        ArchiveEntry::new_file(&source.entry.name)
    };
    entry.has_stream = source.size() > 0;
    if let Ok(time) = source.metadata.modified()
        && let Ok(nt) = time.try_into()
    {
        entry.has_last_modified_date = true;
        entry.last_modified_date = nt;
    }
    entry
}

pub(super) fn seven_create(job: &Job, sources: &[Source], out: &mut Output) -> Result<()> {
    let mut writer = ArchiveWriter::new(out)?;
    // Keep independent 4 MiB groups available to all cores at the two
    // faster presets. Reserve the larger LZMA dictionary for Best.
    let preset = job.level.choose(0, 3, 7);
    let limit = job.level.choose(4, 4, 32) as u64 * MIB as u64;
    let workers = job.workers.min(job.level.choose(24, 16, 2) as usize);
    let methods = |threads| {
        let mut methods = Vec::new();
        if let Some(secret) = job.secret() {
            methods.push(AesEncoderOptions::new(Password::from(secret)).into());
        }
        methods.push(Lzma2Options::from_level_mt(preset, threads, limit).into());
        methods
    };
    let single = Arc::new(methods(1));
    writer.set_content_methods(methods(workers as u32));
    for source in sources.iter().filter(|s| s.size() == 0) {
        writer.push_archive_entry::<File>(seven_entry(source), None)?;
    }
    let groups = groups(sources, limit, 96);
    for batch in groups.chunks(workers) {
        let parts = batch
            .par_iter()
            .map(|group| -> Result<_> {
                if group[0].size() > limit {
                    return Ok(None);
                }
                let mut readers = Vec::new();
                let mut entries = Vec::new();
                for source in group.iter().filter(|s| s.size() > 0) {
                    entries.push(seven_entry(source));
                    readers.push(SourceReader::new(BufReader::with_capacity(
                        64 * 1024,
                        source.open(job)?,
                    )));
                }
                if entries.is_empty() {
                    return Ok(None);
                }
                Ok(Some(prepare_block(single.clone(), entries, readers)?))
            })
            .collect::<Result<Vec<_>>>()?;
        for (group, part) in batch.iter().zip(parts) {
            if let Some(block) = part {
                writer.push_prepared_block(block)?;
            } else if group[0].size() > limit {
                let source = &group[0];
                writer.push_archive_entry(
                    seven_entry(source),
                    Some(BufReader::with_capacity(BUFFER, source.open(job)?)),
                )?;
            }
        }
    }
    writer.finish()?;
    Ok(())
}

pub(super) fn seven_read(path: &Path, out: &mut Contents) -> Result<()> {
    let password = out.job.secret().map(Password::from).unwrap_or_default();
    let source = Positioned {
        file: Arc::new(File::open(path)?),
        offset: 0,
    };
    let archive = Archive::read_with_memory_limit(
        &mut BufReader::new(source.clone()),
        &password,
        1024 * 1024,
    )
    .context("Cannot open 7z archive. Check the password and file integrity.")?;
    let mut needed = vec![false; archive.blocks.len()];
    for (i, entry) in archive.files.iter().enumerate() {
        ensure!(
            !entry.is_anti_item() && entry.windows_attributes() & 0x400 == 0,
            "Unsupported 7z deletion or link entry"
        );
        out.add(
            entry.name(),
            Some(entry.size()),
            entry.is_directory(),
            archive.is_file_encrypted(i),
        )?;
        if let Some(block) = archive.stream_map.file_block_index[i]
            && out.job.selected(&out.entries[i].name)
        {
            needed[block] = true;
        }
    }
    if out.listing() {
        return Ok(());
    }
    let consume =
        |entry: &ArchiveEntry, reader: &mut dyn Read| -> Result<bool, sevenz_rust2::Error> {
            if !entry.is_directory() {
                let time = entry.last_modified_date();
                let modified = (entry.has_last_modified_date && u64::from(time) <= i64::MAX as u64)
                    .then(|| time.into());
                out.consume(entry.name(), Some(entry.size()), modified, reader)?;
            }
            Ok(true)
        };
    // Files without an owner block have no data stream. Empty entries
    // between streamed files are already handled by their block decoder.
    for (i, entry) in archive.files.iter().enumerate() {
        if archive.stream_map.file_block_index[i].is_none() {
            consume(entry, &mut io::empty())?;
        }
    }
    let blocks = (0..needed.len()).filter(|&i| needed[i]).collect::<Vec<_>>();
    if !out.job.include.is_empty() {
        let total = archive
            .files
            .iter()
            .zip(&archive.stream_map.file_block_index)
            .filter(|(_, id)| id.is_some_and(|i| needed[i]))
            .map(|(file, _)| file.size())
            .sum();
        out.job.progress.total.store(total, Relaxed);
    }
    // Each independent LZMA2 stream needs its own dictionary. Property 26
    // means 32 MiB. Only fan out simple blocks at or below that limit. Keep
    // large dictionaries and arbitrary filter chains sequential.
    let small = blocks.iter().all(|&i| {
        let coders = &archive.blocks[i].coders;
        coders.len() <= 2
            && coders.iter().all(|coder| match coder.encoder_method_id() {
                EncoderMethod::ID_COPY | EncoderMethod::ID_AES256_SHA256 => true,
                EncoderMethod::ID_LZMA2 => matches!(coder.properties(), [0..=26]),
                _ => false,
            })
    });
    let width = if small { out.job.workers.min(8) } else { 1 };
    for batch in blocks.chunks(width) {
        batch.par_iter().try_for_each(|&i| -> Result<()> {
            out.job.progress.check()?;
            let mut file = BufReader::with_capacity(BUFFER, source.clone());
            let mut visit = consume;
            BlockDecoder::new(1, i, &archive, &password, &mut file)
                .for_each_entries(&mut visit)
                .context("7z extraction failed. Check the password and archive integrity.")?;
            Ok(())
        })?;
    }
    Ok(())
}
