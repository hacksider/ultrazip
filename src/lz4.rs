use super::*;
use rayon::prelude::*;
use std::io::{BufRead, BufReader};
use twox_hash::XxHash32;

const BLOCK: usize = 64 * 1024;
const BATCH: usize = 32 * MIB;

// The upstream decoder accepts EOF instead of a block header for legacy
// streams. Modern frames must reach a real end marker, even if all preceding
// blocks passed their checksums.
struct FramedInput(BufReader<File>);

impl Read for FramedInput {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let n = self.0.read(buffer)?;
        if n == 0 && !buffer.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Truncated LZ4 frame",
            ));
        }
        Ok(n)
    }
}

pub(super) fn decoder(mut input: BufReader<File>) -> io::Result<Box<dyn Read>> {
    use lz4_flex::frame::FrameDecoder;
    if input.fill_buf()?.starts_with(&[2, 0x21, 0x4c, 0x18]) {
        return Ok(Box::new(FrameDecoder::new(input)));
    }
    struct Frames(FrameDecoder<FramedInput>);
    impl Read for Frames {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            loop {
                let n = self.0.read(buffer)?;
                if n != 0 || buffer.is_empty() || self.0.get_mut().0.fill_buf()?.is_empty() {
                    return Ok(n);
                }
            }
        }
    }
    Ok(Box::new(Frames(FrameDecoder::new(FramedInput(input)))))
}

#[cfg(ultrazip_ptx)]
mod cuda;

pub fn cuda_device() -> Option<String> {
    #[cfg(ultrazip_ptx)]
    {
        cuda::device()
    }
    #[cfg(not(ultrazip_ptx))]
    {
        None
    }
}

pub(super) fn encode(
    job: &Job,
    writer: &mut Output,
    pack: impl FnOnce(&mut dyn Write) -> Result<()>,
) -> Result<()> {
    #[cfg(ultrazip_ptx)]
    let gpu = match job.device {
        Device::Cpu => None,
        // A wide CPU pool beats the PCIe round trip on our 24-thread host.
        Device::Auto if job.workers > 4 || job.progress.bytes().1 < 256 * MIB as u64 => None,
        Device::Auto => cuda::Gpu::new().ok(),
        Device::Cuda => Some(cuda::Gpu::new()?),
    };
    #[cfg(not(ultrazip_ptx))]
    ensure!(
        job.device != Device::Cuda,
        "This build does not contain the CUDA kernel"
    );
    // Standard LZ4 frame: independent 64 KiB blocks with block checksums.
    let flags = [0x70, 0x40];
    writer.write_all(&[
        4,
        0x22,
        0x4d,
        0x18,
        flags[0],
        flags[1],
        (XxHash32::oneshot(0, &flags) >> 8) as u8,
    ])?;
    let mut encoder = Encoder {
        writer,
        input: Vec::new(),
        #[cfg(ultrazip_ptx)]
        gpu,
        #[cfg(ultrazip_ptx)]
        job,
    };
    pack(&mut encoder)?;
    encoder.flush()?;
    writer.write_all(&[0; 4])?;
    Ok(())
}

struct Encoder<'a> {
    writer: &'a mut dyn Write,
    input: Vec<u8>,
    #[cfg(ultrazip_ptx)]
    gpu: Option<cuda::Gpu>,
    #[cfg(ultrazip_ptx)]
    job: &'a Job,
}

impl Encoder<'_> {
    fn emit(&mut self) -> io::Result<()> {
        if self.input.is_empty() {
            return Ok(());
        }
        #[cfg(ultrazip_ptx)]
        let mut compressed = None;
        #[cfg(not(ultrazip_ptx))]
        let compressed: Option<Vec<Vec<u8>>> = None;
        #[cfg(ultrazip_ptx)]
        if let Some(gpu) = &mut self.gpu {
            match gpu.compress(&self.input) {
                Ok(data) => {
                    self.job.progress.gpu.store(true, Relaxed);
                    compressed = Some(data);
                }
                Err(e) if self.job.device == Device::Cuda => return Err(io::Error::other(e)),
                Err(_) => self.gpu = None,
            }
        }
        let blocks = compressed.unwrap_or_else(|| {
            self.input
                .par_chunks(BLOCK)
                .map(lz4_flex::block::compress)
                .collect()
        });
        let checksums = blocks
            .par_iter()
            .zip(self.input.par_chunks(BLOCK))
            .map(|(block, raw)| {
                let data = if block.is_empty() || block.len() >= raw.len() {
                    raw
                } else {
                    block
                };
                XxHash32::oneshot(0, data)
            })
            .collect::<Vec<_>>();
        for ((block, raw), sum) in blocks.iter().zip(self.input.chunks(BLOCK)).zip(checksums) {
            let (data, flag) = if block.is_empty() || block.len() >= raw.len() {
                (raw, 1 << 31)
            } else {
                (block.as_slice(), 0)
            };
            self.writer
                .write_all(&(data.len() as u32 | flag).to_le_bytes())?;
            self.writer.write_all(data)?;
            self.writer.write_all(&sum.to_le_bytes())?;
        }
        self.input.clear();
        Ok(())
    }
}

impl Write for Encoder<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.input.len() == BATCH {
            self.emit()?;
        }
        let n = (BATCH - self.input.len()).min(buf.len());
        self.input.extend_from_slice(&buf[..n]);
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.emit()?;
        self.writer.flush()
    }
}
