mod codec;
mod crypto;
mod device;
mod numbers;
mod reader;
pub use reader::BetlogReader;

use super::*;
use crate::lz4::BLOCK;
use crypto::Records;
use device::Engine;
use rayon::prelude::*;
use std::{
    collections::HashMap,
    io::{BufReader, Cursor, Seek, SeekFrom},
    time::{SystemTime, UNIX_EPOCH},
};
use xxhash_rust::xxh3::xxh3_64;

const MAGIC: &[u8; 8] = b"BETLOG\x1a\x01";
const SOLID_MAGIC: &[u8; 8] = b"BETLOG\x1a\x02";
const SOLID_BLOCK: usize = 4 * MIB;
const PREFIX: usize = 48;
const ENCRYPTED: u8 = 1;
pub(crate) const PROTECTED: u8 = ENCRYPTED | 2;
const MANIFEST_LIMIT: usize = 128 * MIB;

#[derive(Debug)]
pub(super) struct PasswordError(&'static str);

impl std::fmt::Display for PasswordError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

pub(crate) fn signature(bytes: &[u8]) -> bool {
    bytes == MAGIC || bytes == SOLID_MAGIC
}

/// An inexpensive public-header check for the desktop's device chooser.
pub fn is_solid(path: &Path) -> bool {
    File::open(path)
        .and_then(|mut input| {
            let mut prefix = [0; 8];
            input.read_exact(&mut prefix)?;
            Ok(&prefix == SOLID_MAGIC)
        })
        .unwrap_or(false)
}

// The batch size determines the backward-reference window. Store its log
// in the file so another machine can decode it with a fixed upper bound.
pub(crate) fn batch_log(solid_workers: usize) -> u8 {
    match available_mib() {
        Some(0..=511) => 6,
        Some(512..=2047) => 7,
        Some(2048..=4095) | None => 8,
        Some(16384..) if solid_workers >= 12 => 11,
        Some(8192..) if solid_workers >= 6 => 10,
        _ => 9,
    }
}

fn take_hash(data: &mut Vec<u8>) -> Result<u64> {
    let start = data
        .len()
        .checked_sub(8)
        .context("Truncated BETLOG checksum")?;
    let hash = u64::from_le_bytes(data[start..].try_into()?);
    data.truncate(start);
    Ok(hash)
}

fn number<const N: usize>(reader: &mut impl Read) -> Result<[u8; N]> {
    let mut bytes = [0; N];
    reader.read_exact(&mut bytes)?;
    Ok(bytes)
}

fn write_manifest(job: &Job, sources: &[Source], out: &mut Output, log: u8) -> Result<Records> {
    let mut meta = Vec::new();
    meta.extend((sources.len() as u32).to_le_bytes());
    for source in sources {
        let name = source.entry.name.as_bytes();
        ensure!(
            meta.len() + name.len() + 21 <= MANIFEST_LIMIT,
            "BETLOG directory is too large"
        );
        let stamp = source
            .metadata
            .modified()
            .ok()
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .and_then(|time| u64::try_from(time.as_nanos()).ok())
            .unwrap_or(u64::MAX);
        meta.push(u8::from(source.entry.directory));
        meta.extend(source.size().to_le_bytes());
        meta.extend(stamp.to_le_bytes());
        meta.extend((name.len() as u32).to_le_bytes());
        meta.extend_from_slice(name);
    }
    let mut data = Vec::from((meta.len() as u32).to_le_bytes());
    data.extend(zstd::bulk::compress(&meta, 3)?);
    let mut prefix = [0; PREFIX];
    prefix[..8].copy_from_slice(if job.solid { SOLID_MAGIC } else { MAGIC });
    prefix[9] = log;
    let overhead = if job.secret().is_some() {
        prefix[8] = ENCRYPTED;
        if job.authenticator.is_some() {
            let id = auth::current()?.context("Set up an authenticator profile first")?;
            prefix[8] = PROTECTED;
            prefix[28..44].copy_from_slice(&id.0);
        }
        getrandom::fill(&mut prefix[12..28]).context("Cannot generate archive salt")?;
        16
    } else {
        8
    };
    prefix[44..].copy_from_slice(&((data.len() + overhead) as u32).to_le_bytes());
    let records = Records::new(job, prefix)?;
    records.seal(0, &mut data)?;
    out.write_all(&prefix)?;
    out.write_all(&data)?;
    Ok(records)
}

type Times = Vec<Option<SystemTime>>;

fn read_manifest(out: &mut Contents, input: &mut impl Read) -> Result<(Records, usize, Times)> {
    let prefix: [u8; PREFIX] = number(input)?;
    let max_log = if &prefix[..8] == SOLID_MAGIC { 11 } else { 9 };
    ensure!(
        signature(&prefix[..8])
            && matches!(prefix[8], 0 | ENCRYPTED | PROTECTED)
            && (6..=max_log).contains(&prefix[9])
            && prefix[10..12] == [0; 2]
            && (prefix[8] == PROTECTED || prefix[28..44] == [0; 16]),
        "Unsupported BETLOG header"
    );
    let encrypted = prefix[8] & ENCRYPTED != 0;
    let count = u32::from_le_bytes(prefix[44..].try_into()?) as usize;
    ensure!(
        (12..=MANIFEST_LIMIT + MIB).contains(&count),
        "Invalid BETLOG directory size"
    );
    let records = Records::new(out.job, prefix)?;
    let mut data = vec![0; count];
    input.read_exact(&mut data)?;
    records.open(0, &mut data)?;
    ensure!(data.len() >= 4, "Missing BETLOG directory");
    let expected = u32::from_le_bytes(data[..4].try_into()?) as usize;
    ensure!(
        (4..=MANIFEST_LIMIT).contains(&expected),
        "Invalid BETLOG directory"
    );
    let mut decoder = zstd::bulk::Decompressor::new()?;
    decoder.window_log_max(27)?;
    let meta = decoder.decompress(&data[4..], expected)?;
    ensure!(meta.len() == expected, "Truncated BETLOG directory");
    let mut cursor = Cursor::new(meta.as_slice());
    let entries = u32::from_le_bytes(number(&mut cursor)?) as usize;
    ensure!(
        (1..=MAX_ENTRIES).contains(&entries) && entries <= expected / 22,
        "Invalid BETLOG file count"
    );
    let mut times = Vec::with_capacity(entries);
    for _ in 0..entries {
        let [kind] = number(&mut cursor)?;
        let size = u64::from_le_bytes(number(&mut cursor)?);
        let stamp = u64::from_le_bytes(number(&mut cursor)?);
        let len = u32::from_le_bytes(number(&mut cursor)?) as usize;
        ensure!(
            kind <= 1 && (kind == 0 || size == 0) && len > 0,
            "Invalid directory entry"
        );
        let start = cursor.position() as usize;
        let name = meta
            .get(start..start + len)
            .context("Invalid BETLOG path length")?;
        cursor.set_position((start + len) as u64);
        out.add(std::str::from_utf8(name)?, Some(size), kind == 1, encrypted)?;
        times.push(if stamp == u64::MAX {
            None
        } else {
            UNIX_EPOCH.checked_add(Duration::from_nanos(stamp))
        });
    }
    ensure!(
        cursor.position() == meta.len() as u64,
        "Unexpected BETLOG metadata"
    );
    let count = (BLOCK << prefix[9]) / records.block_size();
    Ok((records, count, times))
}

fn encode_batch(
    job: &Job,
    engine: &mut Engine,
    records: &Records,
    solid_effort: Option<i32>,
    raw: &[u8],
    first: u64,
    out: &mut Output,
) -> Result<()> {
    let width = records.block_size();
    let hashes: Vec<_> = raw.par_chunks(width).map(xxh3_64).collect();
    let count = hashes.len();
    let block = |i: usize| &raw[i * width..raw.len().min((i + 1) * width)];
    let mut seen = HashMap::with_capacity(count);
    let mut repeats = vec![None; count];
    for (i, &hash) in hashes.iter().enumerate() {
        let original = *seen.entry(hash).or_insert(i);
        // A hash is a lookup hint only. Reuse requires an exact byte match.
        if original != i && block(original) == block(i) {
            repeats[i] = Some(original);
        }
    }
    let encode = |i: usize, packed: Option<&device::Packed>| -> Result<Vec<u8>> {
        job.progress.check()?;
        let chunk = block(i);
        let (kind, mut payload) = if let Some(index) = repeats[i] {
            (codec::REPEAT, (index as u16).to_le_bytes().to_vec())
        } else if let Some(effort) = solid_effort {
            codec::solid(chunk, effort)?
        } else if let Some(gpu) = packed {
            let compressed = gpu.block(i);
            if chunk.iter().all(|&b| b == chunk[0]) {
                (codec::RUN, vec![chunk[0]])
            } else if job.level == Level::Best {
                let cpu = codec::encode(chunk, job.level)?;
                if !compressed.is_empty() && compressed.len() < cpu.1.len() {
                    (codec::LZ4, codec::copy_payload(compressed))
                } else {
                    cpu
                }
            } else if compressed.is_empty() {
                (codec::STORE, codec::copy_payload(chunk))
            } else {
                (codec::LZ4, codec::copy_payload(compressed))
            }
        } else {
            codec::encode(chunk, job.level)?
        };
        payload.push(kind);
        payload.extend(hashes[i].to_le_bytes());
        records.seal(first + i as u64, &mut payload)?;
        Ok(payload)
    };
    // While CUDA processes a contiguous prefix, the CPU compresses and
    // authenticates the remaining blocks. Only the final writes are ordered.
    let started = Instant::now();
    let split = engine.share(count, job.workers);
    let (packed, tail) = rayon::join(
        || engine.compress(job, &raw[..(split * BLOCK).min(raw.len())]),
        || {
            (split..count)
                .into_par_iter()
                .map(|i| encode(i, None))
                .collect::<Result<Vec<_>>>()
        },
    );
    let packed = packed?;
    let tail = tail?;
    let head = (0..split)
        .into_par_iter()
        .map(|i| encode(i, packed.as_ref()))
        .collect::<Result<Vec<_>>>()?;
    engine.observe(
        started.elapsed(),
        raw.len(),
        repeats.iter().filter(|r| r.is_none()).count() * 2 >= count,
    );
    for payload in head.into_iter().chain(tail) {
        out.write_all(&(payload.len() as u32).to_le_bytes())?;
        out.write_all(&payload)?;
    }
    Ok(())
}

pub(super) fn create(job: &Job, sources: &[Source], out: &mut Output) -> Result<()> {
    let log = batch_log(if job.solid { job.workers } else { 0 });
    let records = write_manifest(job, sources, out, log)?;
    let total = job.progress.bytes().1;
    let mut engine = Engine::new(job, total, job.solid)?;
    let solid_effort = job
        .solid
        .then(|| codec::solid_effort(job.level, job.workers, available_mib()));
    let capacity = total.min((BLOCK << log) as u64) as usize;
    if capacity == 0 {
        return Ok(());
    }
    let mut files = sources.iter().filter(|s| s.size() > 0).peekable();
    let mut offset = 0;
    let mut continued = None;
    let mut fill = |raw: &mut [u8]| -> Result<usize> {
        // Read disjoint file ranges directly into the batch. Files may span
        // batches and short files share blocks without any alignment padding.
        let mut slices = Vec::new();
        let mut spare = raw;
        while !spare.is_empty()
            && let Some(&source) = files.peek()
        {
            let n = (source.size() - offset).min(spare.len() as u64) as usize;
            let (dest, next) = spare.split_at_mut(n);
            slices.push((source, offset, dest, continued.take()));
            spare = next;
            offset += n as u64;
            if offset == source.size() {
                files.next();
                offset = 0;
            }
        }
        let used = capacity - spare.len();
        let read = |source: &Source,
                    offset,
                    dest: &mut [u8],
                    handle: Option<File>|
         -> Result<Option<File>> {
            job.progress.check()?;
            let mut file = if let Some(file) = handle {
                file
            } else {
                let mut file = File::open(&source.path)?;
                if offset != 0 {
                    file.seek(SeekFrom::Start(offset))?;
                }
                file
            };
            for chunk in dest.chunks_mut(MIB) {
                job.progress.check()?;
                file.read_exact(chunk)?;
                job.progress.done.fetch_add(chunk.len() as u64, Relaxed);
            }
            if offset + dest.len() as u64 == source.size() {
                ensure!(file.read(&mut [0])? == 0, "File changed during compression");
                Ok(None)
            } else {
                Ok(Some(file))
            }
        };
        // Only the first file can be a continuation from the previous
        // batch. Only the last one can continue into the next batch.
        continued = slices
            .into_par_iter()
            .map(|(source, offset, dest, handle)| read(source, offset, dest, handle))
            .collect::<Result<Vec<_>>>()?
            .pop()
            .flatten();
        Ok(used)
    };
    let mut raw = vec![0; capacity];
    let mut spare = if total > capacity as u64 {
        vec![0; capacity]
    } else {
        Vec::new()
    };
    let mut first = 1;
    let mut left = total;
    let mut used = fill(&mut raw)?;
    while used > 0 {
        left -= used as u64;
        if left == 0 {
            encode_batch(
                job,
                &mut engine,
                &records,
                solid_effort,
                &raw[..used],
                first,
                out,
            )?;
            break;
        }
        // The next batch can be read while the pool compresses and seals
        // this one. No unbounded queue can form behind a slow output disk.
        let (packed, next) = rayon::join(
            || {
                encode_batch(
                    job,
                    &mut engine,
                    &records,
                    solid_effort,
                    &raw[..used],
                    first,
                    out,
                )
            },
            || fill(&mut spare),
        );
        packed?;
        first += used.div_ceil(records.block_size()) as u64;
        used = next?;
        std::mem::swap(&mut raw, &mut spare);
    }
    ensure!(left == 0, "Incomplete BETLOG input");
    Ok(())
}

struct Part {
    kind: u8,
    hash: u64,
    size: usize,
    data: Vec<u8>,
}

impl Part {
    fn open(&mut self, records: &Records, id: u64) -> Result<()> {
        records.open(id, &mut self.data)?;
        self.hash = take_hash(&mut self.data)?;
        self.kind = self.data.pop().context("Missing BETLOG block type")?;
        ensure!(
            records.block_size() == BLOCK || codec::solid_method(self.kind),
            "Unsupported solid BETLOG method"
        );
        Ok(())
    }

    fn decode(&mut self, packed: Option<&[u8]>) -> Result<()> {
        match self.kind {
            codec::REPEAT => {
                ensure!(self.data.len() == 2, "Invalid BETLOG reference");
                return Ok(());
            }
            codec::STORE => ensure!(self.data.len() == self.size, "Invalid raw block size"),
            codec::LZ4 if packed.is_some() => self.data = packed.unwrap()[..self.size].to_vec(),
            _ => self.data = codec::decode(self.kind, &self.data, self.size)?,
        }
        ensure!(
            xxh3_64(&self.data) == self.hash,
            "BETLOG block checksum mismatch"
        );
        Ok(())
    }
}

fn decode_batch(
    job: &Job,
    engine: &mut Engine,
    records: &Records,
    parts: &mut [Part],
    first: u64,
) -> Result<()> {
    let started = Instant::now();
    let split = engine.share(parts.len(), job.workers);
    let (head, tail) = parts.split_at_mut(split);
    head.par_iter_mut()
        .enumerate()
        .try_for_each(|(i, part)| part.open(records, first + i as u64))?;
    let inputs: Vec<_> = head
        .iter()
        .filter(|p| p.kind == codec::LZ4)
        .map(|p| (p.data.as_slice(), p.size))
        .collect();
    let (result, rest) = rayon::join(
        || engine.decompress(job, &inputs),
        || {
            tail.par_iter_mut()
                .enumerate()
                .try_for_each(|(index, part)| {
                    job.progress.check()?;
                    part.open(records, first + (split + index) as u64)?;
                    part.decode(None)
                })
        },
    );
    rest?;
    let gpu = result?;
    let mut blocks = gpu.as_ref().map(|data| data.chunks(BLOCK));
    let slots: Vec<_> = head
        .iter()
        .map(|part| {
            if part.kind == codec::LZ4 {
                blocks.as_mut().and_then(Iterator::next)
            } else {
                None
            }
        })
        .collect();
    head.par_iter_mut()
        .zip(slots)
        .try_for_each(|(part, slot)| part.decode(slot))?;
    engine.observe(
        started.elapsed(),
        parts.len() * records.block_size(),
        parts.iter().filter(|p| p.kind == codec::LZ4).count() * 4 >= parts.len(),
    );
    Ok(())
}

pub(super) fn read(path: &Path, out: &mut Contents) -> Result<()> {
    let mut input = BufReader::with_capacity(BUFFER, File::open(path)?);
    let (records, count, times) = read_manifest(out, &mut input)?;
    if out.listing() {
        return Ok(());
    }
    let job = out.job;
    let width = records.block_size();
    let mut engine = Engine::new(job, out.declared, width == SOLID_BLOCK)?;
    let mut remaining = out.declared;
    let mut first = 1;
    let mut members = out
        .entries
        .iter()
        .zip(times)
        .filter(|(entry, _)| !entry.directory);
    let mut active: Option<(Box<dyn Write + Send>, u64)> = None;
    let mut consume = |blocks: &[&[u8]]| -> Result<()> {
        let total: usize = blocks.iter().map(|b| b.len()).sum();
        let write = |target: &mut dyn Write, mut pos: usize, mut count: usize| -> io::Result<()> {
            while count != 0 {
                let src = &blocks[pos / width][pos % width..];
                let n = count.min(src.len());
                target.write_all(&src[..n])?;
                count -= n;
                pos += n;
            }
            Ok(())
        };
        let mut pos = 0;
        // At most one file crosses a batch boundary. Stream it in order.
        // All complete members can be written independently from borrowed
        // block slices, including duplicate data, without concatenating.
        if let Some((writer, left)) = &mut active {
            pos = (*left).min(total as u64) as usize;
            write(writer, 0, pos)?;
            *left -= pos as u64;
            if *left > 0 {
                return Ok(());
            }
            writer.flush()?;
            active = None;
        }
        let mut complete = Vec::new();
        for (entry, modified) in members.by_ref() {
            let size = entry.size.unwrap();
            if size > (total - pos) as u64 {
                let mut writer = out.writer(&entry.name, modified)?;
                write(&mut writer, pos, total - pos)?;
                active = Some((writer, size - (total - pos) as u64));
                pos = total;
                break;
            }
            complete.push((&entry.name, modified, pos, size as usize));
            pos += size as usize;
        }
        ensure!(pos == total, "Surplus BETLOG data");
        complete
            .into_par_iter()
            .try_for_each(|(name, time, pos, size)| {
                let mut writer = out.writer(name, time)?;
                write(&mut writer, pos, size)?;
                writer.flush()
            })?;
        Ok(())
    };
    let mut unpack = || -> Result<Vec<Part>> {
        job.progress.check()?;
        let mut batch = Vec::with_capacity(count);
        while batch.len() < count && remaining > 0 {
            let len = u32::from_le_bytes(number(&mut input)?) as usize;
            let size = remaining.min(width as u64) as usize;
            ensure!(
                (10..=size.max(2) + 25).contains(&len),
                "Invalid BETLOG record length"
            );
            let mut data = vec![0; len];
            input.read_exact(&mut data)?;
            batch.push(Part {
                kind: 0,
                hash: 0,
                size,
                data,
            });
            remaining -= size as u64;
        }
        decode_batch(job, &mut engine, &records, &mut batch, first)?;
        first += batch.len() as u64;
        Ok(batch)
    };
    let mut write_batch = |batch: &[Part]| -> Result<()> {
        let mut blocks = Vec::with_capacity(batch.len());
        for (i, part) in batch.iter().enumerate() {
            if part.kind == codec::REPEAT {
                let index = u16::from_le_bytes(part.data.as_slice().try_into()?) as usize;
                ensure!(
                    index < i
                        && batch[index].kind != codec::REPEAT
                        && batch[index].size == part.size
                        && batch[index].hash == part.hash,
                    "Invalid BETLOG backward reference"
                );
                blocks.push(batch[index].data.as_slice());
            } else {
                blocks.push(part.data.as_slice());
            }
        }
        consume(&blocks)
    };
    let batches = out.declared.div_ceil((width * count) as u64);
    if batches != 0 {
        let mut batch = unpack()?;
        for _ in 1..batches {
            // Write the previous verified data while the next batch is
            // read, authenticated and decompressed. Keep two windows at most.
            let (next, written) = rayon::join(&mut unpack, || write_batch(&batch));
            written?;
            batch = next?;
        }
        write_batch(&batch)?;
    }
    consume(&[])?;
    ensure!(
        active.is_none() && input.read(&mut [0])? == 0,
        "Incomplete or trailing BETLOG data"
    );
    Ok(())
}
