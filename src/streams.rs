use super::*;
use Format::*;
use lzma_rust2::{LzmaOptions, LzmaReader, LzmaWriter, XzOptions, XzReader, XzWriterMt};
use rayon::prelude::*;
use std::io::BufReader;

// Each job emits one complete gzip/bzip2 member. Concatenated members form
// a standard stream and can be decoded sequentially by Multi* readers.
struct Members<'a> {
    buf: Vec<u8>,
    out: &'a mut dyn Write,
    gzip: bool,
    level: u32,
    capacity: usize,
}

impl Members<'_> {
    fn emit(&mut self) -> io::Result<()> {
        let gzip = self.gzip;
        let level = self.level;
        let compress = |input: &[u8]| {
            if gzip {
                let mut w =
                    flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::new(level));
                w.write_all(input)?;
                w.finish()
            } else {
                let mut w =
                    bzip2::write::BzEncoder::new(Vec::new(), bzip2::Compression::new(level));
                w.write_all(input)?;
                w.finish()
            }
        };
        if self.buf.is_empty() {
            self.out.write_all(&compress(&[])?)?;
        } else {
            let parts = self
                .buf
                .par_chunks(2 * MIB)
                .map(compress)
                .collect::<io::Result<Vec<_>>>()?;
            for part in parts {
                self.out.write_all(&part)?;
            }
        }
        self.buf.clear();
        Ok(())
    }
}

impl Write for Members<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.buf.len() == self.capacity {
            self.emit()?;
        }
        let n = buf.len().min(self.capacity - self.buf.len());
        self.buf.extend_from_slice(&buf[..n]);
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        if !self.buf.is_empty() {
            self.emit()?;
        }
        self.out.flush()
    }
}

pub(super) fn create(
    job: &Job,
    format: Format,
    sources: &[Source],
    out: &mut Output,
) -> Result<()> {
    let pack = |writer: &mut dyn Write| -> Result<()> {
        if format.single() {
            copy(&mut sources[0].open(job)?, writer)?;
        } else {
            let mut tar = tar::Builder::new(writer);
            for source in sources {
                job.progress.check()?;
                let mut header = tar::Header::new_gnu();
                header.set_metadata(&source.metadata);
                if source.entry.directory {
                    header.set_size(0);
                    tar.append_data(&mut header, &source.entry.name, io::empty())?;
                } else {
                    tar.append_data(&mut header, &source.entry.name, source.open(job)?)?;
                }
            }
            tar.finish()?;
        }
        Ok(())
    };
    match format {
        Tar => pack(out)?,
        Gz | TarGz | Bz2 | TarBz2 => {
            let mut encoder = Members {
                buf: Vec::new(),
                capacity: job.workers.min(32) * 2 * MIB,
                out,
                gzip: matches!(format, Gz | TarGz),
                level: job.level.choose(1, 5, 9),
            };
            pack(&mut encoder)?;
            encoder.emit()?;
        }
        Xz | TarXz => {
            let mut opts = XzOptions::with_preset(job.level.choose(1, 4, 7));
            opts.set_block_size(std::num::NonZeroU64::new(
                job.level.choose(4, 8, 32) as u64 * MIB as u64,
            ));
            let workers = job.workers.min(job.level.choose(16, 8, 2) as usize);
            let mut encoder = XzWriterMt::new(out, opts, workers as u32)?;
            pack(&mut encoder)?;
            encoder.finish()?;
        }
        Zst | TarZst => {
            let mut encoder = zstd::Encoder::new(out, job.level.choose(1, 3, 15) as i32)?;
            encoder.multithread(job.workers.min(job.level.choose(64, 32, 4) as usize) as u32)?;
            encoder.include_checksum(true)?;
            pack(&mut encoder)?;
            encoder.finish()?;
        }
        Lz4 | TarLz4 => lz4::encode(job, out, pack)?,
        Br | TarBr => {
            let mut encoder =
                brotli::CompressorWriter::new(out, BUFFER, job.level.choose(1, 4, 10), 22);
            pack(&mut encoder)?;
            encoder.finish()?;
        }
        Lzma | TarLzma => {
            let options = LzmaOptions::with_preset(job.level.choose(1, 4, 7));
            let mut encoder = LzmaWriter::new_use_header(out, &options, None)?;
            pack(&mut encoder)?;
            encoder.finish()?;
        }
        _ => unreachable!(),
    }
    Ok(())
}

pub(super) fn read(input: &Path, format: Format, out: &mut Contents) -> Result<()> {
    let source = BufReader::with_capacity(BUFFER, File::open(input)?);
    let mut reader: Box<dyn Read> = match format {
        Tar => Box::new(source),
        Gz | TarGz => Box::new(flate2::read::MultiGzDecoder::new(source)),
        Bz2 | TarBz2 => Box::new(bzip2::read::MultiBzDecoder::new(source)),
        Xz | TarXz => Box::new(XzReader::new_mem_limit(source, true, 1024 * 1024)),
        Zst | TarZst => {
            let mut decoder = zstd::Decoder::with_buffer(source)?;
            decoder.window_log_max(30)?;
            Box::new(decoder)
        }
        Lz4 | TarLz4 => lz4::decoder(source)?,
        Br | TarBr => Box::new(brotli::Decompressor::new(source, BUFFER)),
        Lzma | TarLzma => Box::new(LzmaReader::new_mem_limit(source, 1024 * 1024, None)?),
        _ => unreachable!(),
    };
    if format.single() {
        let name = input
            .file_stem()
            .and_then(|n| n.to_str())
            .context("Invalid file name")?;
        out.add(name, None, false, false)?;
        if !out.listing() {
            let size = out.consume(name, None, None, &mut reader)?;
            out.entries[0].size = Some(size);
        }
        return Ok(());
    }
    // TAR reaches its zero blocks before the outer codec reaches the checksum.
    // Drain the remaining padding so a truncated gzip trailer is still reported.
    let mut archive = tar::Archive::new(&mut reader);
    for item in archive.entries()? {
        let mut entry = item?;
        let kind = entry.header().entry_type();
        ensure!(
            kind.is_file() || kind.is_dir(),
            "TAR links and special files are not supported"
        );
        let name =
            String::from_utf8(entry.path_bytes().into_owned()).context("Invalid TAR name")?;
        let size = Some(entry.size());
        out.add(&name, size, kind.is_dir(), false)?;
        if !out.listing() && kind.is_file() {
            let modified = entry
                .header()
                .mtime()
                .ok()
                .and_then(|n| std::time::UNIX_EPOCH.checked_add(Duration::from_secs(n)));
            out.consume(&name, size, modified, &mut entry)?;
        }
    }
    let mut tail = [0; 8192];
    loop {
        out.job.progress.check()?;
        let n = reader.read(&mut tail)?;
        if n == 0 {
            break;
        }
        ensure!(
            tail[..n].iter().all(|&b| b == 0),
            "Unexpected data after TAR end marker"
        );
    }
    Ok(())
}
