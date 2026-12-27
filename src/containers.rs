use super::*;
use rayon::prelude::*;
use sevenz_rust2::{
    Archive, ArchiveEntry, ArchiveWriter, BlockDecoder, EncoderMethod, Password, SourceReader,
    encoder_options::{AesEncoderOptions, Lzma2Options},
    prepare_block,
};
use std::io::{BufReader, Cursor, Seek, SeekFrom};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

// Keep headroom for I/O buffers, other applications, and encoder state.
// This limits independent encoders. A codec can still use helper threads.
fn worker_limit(requested: usize, free_mib: Option<u64>, budget_mib: u64) -> usize {
    free_mib.map_or(requested, |free| {
        requested.min((free / budget_mib).max(1) as usize)
    })
}

// Keep the existing small-file groups. With enough free RAM, an individual
// file larger than one group can also be prepared independently. Reserve
// headroom for encoder dictionaries, growth of output Vecs and other apps.
fn buffer_limit(group_bytes: u64, workers: usize, free_mib: Option<u64>) -> u64 {
    let per_file_mib = (free_mib.unwrap_or(0) / 32 / workers as u64).min(64);
    group_bytes.max(per_file_mib * MIB as u64)
}

// A folder containing one large file may have many directory entries.
// Only retain a large output buffer if another stream can run alongside it.
fn parallel_files(batch: &[&[Source]], max_file: u64) -> usize {
    batch
        .iter()
        .filter(|group| {
            group[0].size() <= max_file && group.iter().any(|source| source.size() != 0)
        })
        .count()
}

// Leave one worker for every other active group. A large LZMA2 stream can
// use spare threads, up to the number of independent chunks it contains.
fn lzma_threads(sizes: &[u64], spare: usize, chunk: u64) -> Vec<u32> {
    let mut threads = vec![1_u32; sizes.len()];
    for _ in 0..spare {
        let next = (0..sizes.len())
            .filter(|&i| sizes[i] > chunk * u64::from(threads[i]))
            .max_by_key(|&i| sizes[i].div_ceil(u64::from(threads[i])));
        let Some(i) = next else { break };
        threads[i] += 1;
    }
    threads
}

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
    let free = available_mib();
    let workers = worker_limit(job.workers.min(32), free, 32);
    let target = (job.progress.bytes().1 / workers as u64).clamp(64 * 1024, limit);
    let groups = groups(sources, target, sources.len().div_ceil(workers).min(1024));
    let max_file = buffer_limit(limit, workers, free);
    for batch in groups.chunks(workers) {
        if batch.len() == 1 || parallel_files(batch, max_file) < 2 {
            for group in batch {
                zip_batch(job, group, &mut writer)?;
            }
            continue;
        }
        let buffers = batch
            .par_iter()
            .map(|group| -> Result<_> {
                if group[0].size() > max_file {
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
    let free = available_mib();
    let balanced = if free.is_some_and(|mib| mib >= 16384) {
        24
    } else {
        16
    };
    let max_workers = job.workers.min(job.level.choose(24, balanced, 2) as usize);
    let workers = worker_limit(max_workers, free, job.level.choose(96, 192, 1024) as u64);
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
    let max_file = buffer_limit(limit, workers, free);
    for batch in groups.chunks(workers) {
        let active = parallel_files(batch, max_file);
        let buffered = if active > 1 { max_file } else { limit };
        let sizes: Vec<_> = batch
            .iter()
            .map(|g| {
                let size = g[0].size();
                if size <= buffered { size } else { 0 }
            })
            .collect();
        let threads = lzma_threads(&sizes, workers - active, limit);
        let parts = batch
            .par_iter()
            .zip(threads)
            .map(|(group, threads)| -> Result<_> {
                if group[0].size() > buffered {
                    return Ok(None);
                }
                let config = if threads > 1 {
                    Arc::new(methods(threads))
                } else {
                    single.clone()
                };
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
                Ok(Some(prepare_block(config, entries, readers)?))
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

#[cfg(test)]
mod memory_tests {
    use super::*;

    #[test]
    fn low_memory_caps_the_worker_budget() {
        assert_eq!(worker_limit(24, Some(768), 192), 4);
        assert_eq!(worker_limit(2, Some(64), 1024), 1);
        assert_eq!(worker_limit(8, Some(32768), 32), 8);
        assert_eq!(worker_limit(8, None, 32), 8);
    }

    #[test]
    fn lzma_spare_threads_follow_the_largest_remaining_chunks() {
        assert_eq!(lzma_threads(&[52, 28, 1], 5, 4), [4, 3, 1]);
        assert_eq!(lzma_threads(&[8, 4, 0], 18, 4), [2, 1, 1]);
        assert_eq!(lzma_threads(&[52, 28, 1], 0, 4), [1, 1, 1]);
    }

    #[test]
    fn parallel_file_size_obeys_memory_and_worker_limits() {
        let mib = MIB as u64;
        assert_eq!(buffer_limit(8 * mib, 32, None), 8 * mib);
        assert_eq!(buffer_limit(4 * mib, 16, Some(512)), 4 * mib);
        assert_eq!(buffer_limit(4 * mib, 8, Some(8192)), 32 * mib);
        assert_eq!(buffer_limit(4 * mib, 16, Some(8192)), 16 * mib);
        assert_eq!(buffer_limit(8 * mib, 8, Some(65536)), 64 * mib);
    }
}
