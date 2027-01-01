//! Seekable reader for both revisions. Only record lengths are needed to
//! locate blocks, even when their contents and the directory are encrypted.
use super::*;
use std::sync::Mutex;

type CacheSlot = Mutex<Option<(usize, Zeroizing<Vec<u8>>)>>;

// Use positional I/O so concurrent Windows requests can't race the file cursor.
#[cfg(windows)]
fn read_from(file: &File, mut pos: u64, mut buf: &mut [u8]) -> io::Result<()> {
    use std::os::windows::fs::FileExt;
    while !buf.is_empty() {
        let n = file.seek_read(buf, pos)?;
        if n == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        pos += n as u64;
        buf = &mut buf[n..];
    }
    Ok(())
}

#[cfg(unix)]
fn read_from(file: &File, pos: u64, buf: &mut [u8]) -> io::Result<()> {
    use std::os::unix::fs::FileExt;
    file.read_exact_at(buf, pos)
}

pub struct BetlogReader {
    file: File,
    records: Records,
    window: usize,
    entries: Vec<Entry>,
    times: Times,
    starts: Vec<u64>,
    total: u64,
    // First byte of each length prefix, followed by the end of the last record.
    offsets: Vec<u64>,
    cache: Vec<CacheSlot>,
}

impl BetlogReader {
    /// Index the directory and record boundaries without decoding file data.
    /// Keep the same handle for the lifetime of the drive.
    pub fn open(job: &Job) -> Result<Self> {
        let [path] = job.inputs.as_slice() else {
            anyhow::bail!("Choose one BETLOG archive");
        };
        let mut options = File::options();
        options.read(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            options.share_mode(1); // FILE_SHARE_READ: no replacement or edits during a mount.
        }
        let mut file = options.open(path)?;
        let length = file.metadata()?.len();
        let mut out = Contents::new(job, None);
        let (records, window, times) = read_manifest(&mut out, &mut file)?;
        let total = out.declared;
        ensure!(total <= job.max_bytes, "Archive exceeds the mount limit");
        let mut pos = 0;
        let starts = out
            .entries
            .iter()
            .map(|entry| {
                let start = pos;
                pos += entry.size.unwrap_or(0);
                start
            })
            .collect();
        let width = records.block_size() as u64;
        let blocks = total.div_ceil(width);
        let mut cursor = file.stream_position()?;
        ensure!(
            blocks <= length.saturating_sub(cursor) / 14,
            "Truncated BETLOG records"
        );
        let mut offsets = Vec::new();
        offsets.try_reserve_exact(
            usize::try_from(blocks)?
                .checked_add(1)
                .context("Index too large")?,
        )?;
        offsets.push(cursor);
        for i in 0..blocks {
            job.progress.check()?;
            let size = width.min(total - i * width);
            let mut header = [0; 4];
            read_from(&file, cursor, &mut header)?;
            let stored = u32::from_le_bytes(header) as u64;
            ensure!(
                (10..=size.max(2) + 25).contains(&stored),
                "Invalid BETLOG record length"
            );
            cursor = cursor
                .checked_add(4 + stored)
                .filter(|&end| end <= length)
                .context("Truncated BETLOG record")?;
            offsets.push(cursor);
            job.progress.done.store(total.min((i + 1) * width), Relaxed);
        }
        ensure!(cursor == length, "Trailing BETLOG data");
        let cache = (0..8 * MIB / records.block_size())
            .map(|_| Mutex::default())
            .collect();
        Ok(Self {
            file,
            records,
            window,
            entries: out.entries,
            times,
            starts,
            total,
            offsets,
            cache,
        })
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn modified(&self, index: usize) -> Option<SystemTime> {
        self.times.get(index).copied().flatten()
    }

    pub fn total_bytes(&self) -> u64 {
        self.total
    }

    fn part(&self, index: usize) -> Result<Part> {
        let start = self.offsets[index] + 4;
        let len = (self.offsets[index + 1] - start) as usize;
        let width = self.records.block_size() as u64;
        let mut part = Part {
            kind: 0,
            hash: 0,
            size: width.min(self.total - index as u64 * width) as usize,
            data: vec![0; len],
        };
        read_from(&self.file, start, &mut part.data)?;
        part.open(&self.records, index as u64 + 1)?;
        part.decode(None)?;
        Ok(part)
    }

    fn copy_block(&self, index: usize, offset: usize, dest: &mut [u8]) -> Result<usize> {
        // Lock only the requested slot. Independent files can decode concurrently.
        let mut slot = self.cache[index % self.cache.len()]
            .lock()
            .map_err(|_| anyhow::anyhow!("BETLOG cache unavailable"))?;
        if slot.as_ref().is_none_or(|(id, _)| *id != index) {
            let mut part = self.part(index)?;
            if part.kind == codec::REPEAT {
                let local = u16::from_le_bytes(part.data.as_slice().try_into()?) as usize;
                let within = index % self.window;
                ensure!(local < within, "Invalid BETLOG backward reference");
                let source = self.part(index - within + local)?;
                ensure!(
                    source.kind != codec::REPEAT
                        && source.size == part.size
                        && source.hash == part.hash,
                    "Invalid BETLOG backward reference"
                );
                part = source;
            }
            *slot = Some((index, Zeroizing::new(part.data)));
        }
        let data = &slot.as_ref().unwrap().1[offset..];
        let n = dest.len().min(data.len());
        dest[..n].copy_from_slice(&data[..n]);
        Ok(n)
    }

    /// Return at most the requested bytes, stopping exactly at the member's EOF.
    pub fn read_at(&self, index: usize, offset: u64, buffer: &mut [u8]) -> Result<usize> {
        let entry = self.entries.get(index).context("Unknown BETLOG entry")?;
        ensure!(!entry.directory, "Cannot read a directory");
        let size = entry.size.unwrap_or(0);
        let len = size.saturating_sub(offset).min(buffer.len() as u64) as usize;
        let width = self.records.block_size() as u64;
        let mut done = 0;
        while done < len {
            let pos = self.starts[index] + offset + done as u64;
            done += self.copy_block(
                (pos / width) as usize,
                (pos % width) as usize,
                &mut buffer[done..len],
            )?;
        }
        Ok(len)
    }
}
