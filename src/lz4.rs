use super::*;
use rayon::prelude::*;
use std::io::{BufRead, BufReader};
use twox_hash::XxHash32;

pub(crate) const BLOCK: usize = 64 * 1024;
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
pub(crate) mod cuda;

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
    pack: impl FnOnce(&mut dyn Write) -> Result<()> + Send,
) -> Result<()> {
    #[cfg(ultrazip_ptx)]
    let gpu = (job.device == Device::Cuda)
        .then(cuda::Gpu::new)
        .transpose()?;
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
    let capacity = job.progress.bytes().1.min(BATCH as u64) as usize;
    let fill = |submit: &mut dyn FnMut(Vec<u8>) -> io::Result<Vec<u8>>| -> Result<()> {
        let mut buffer = Batches {
            input: Vec::with_capacity(capacity),
            submit,
        };
        pack(&mut buffer)?;
        buffer.flush()?;
        Ok(())
    };
    let mut encoder = Encoder {
        scratch: Vec::new(),
        writer,
        #[cfg(ultrazip_ptx)]
        gpu,
        #[cfg(ultrazip_ptx)]
        probe: job.device == Device::Auto
            && job.workers <= 4
            && job.progress.bytes().1 >= 256 * MIB as u64,
        job,
    };

    if job.progress.bytes().1 >= (2 * BATCH) as u64 {
        // While the worker pool compresses the current batch, one I/O thread
        // fills the next. Only two input buffers circulate, even on huge files.
        std::thread::scope(|scope| -> Result<()> {
            use std::sync::mpsc::sync_channel;
            let (send, receive) = sync_channel(0);
            let (recycle, spare) = sync_channel(1);
            recycle.send(Vec::with_capacity(BATCH))?;
            let reader = scope.spawn(move || {
                fill(&mut |data| {
                    send.send(data).map_err(|_| io::ErrorKind::BrokenPipe)?;
                    spare.recv().map_err(|_| io::ErrorKind::BrokenPipe.into())
                })
            });
            for data in receive {
                encoder.emit(&data)?;
                let _ = recycle.send(data);
            }
            reader
                .join()
                .map_err(|_| io::Error::other("LZ4 input worker stopped"))?
        })?;
    } else {
        fill(&mut |data| {
            encoder.emit(&data)?;
            Ok(data)
        })?;
    }
    writer.write_all(&[0; 4])?;
    Ok(())
}

struct Encoder<'a> {
    writer: &'a mut dyn Write,
    scratch: Vec<u8>,
    #[cfg(ultrazip_ptx)]
    gpu: Option<cuda::Gpu>,
    #[cfg(ultrazip_ptx)]
    probe: bool,
    job: &'a Job,
}

const SLOT: usize = lz4_flex::block::get_maximum_output_size(BLOCK);
const STORED: u32 = 1 << 31;

impl Encoder<'_> {
    fn emit(&mut self, input: &[u8]) -> io::Result<()> {
        self.job.progress.check()?;
        let count = input.len().div_ceil(BLOCK);
        // Reuse one slab for packed CUDA output or CPU compression slots.
        self.scratch.resize(count * SLOT, 0);
        let mut lengths = vec![0_u32; count];
        #[cfg(ultrazip_ptx)]
        let start = Instant::now();
        let offsets = self.compress(input, &mut lengths)?;
        #[cfg(ultrazip_ptx)]
        let cpu_time = start.elapsed();
        let checksums = offsets
            .par_iter()
            .zip(input.par_chunks(BLOCK))
            .zip(lengths.par_iter_mut())
            .map(|((&offset, raw), len)| {
                let data = if *len == 0 || *len as usize >= raw.len() {
                    *len = STORED | raw.len() as u32;
                    raw
                } else {
                    &self.scratch[offset..][..*len as usize]
                };
                XxHash32::oneshot(0, data)
            })
            .collect::<Vec<_>>();
        for (i, len) in lengths.iter().copied().enumerate() {
            let n = (len & !STORED) as usize;
            let data = if len & STORED != 0 {
                &input[i * BLOCK..][..n]
            } else {
                &self.scratch[offsets[i]..][..n]
            };
            self.writer.write_all(&len.to_le_bytes())?;
            self.writer.write_all(data)?;
            self.writer.write_all(&checksums[i].to_le_bytes())?;
        }
        #[cfg(ultrazip_ptx)]
        if std::mem::take(&mut self.probe) {
            self.choose_device(input, &mut lengths, cpu_time);
        }
        Ok(())
    }

    #[cfg(ultrazip_ptx)]
    fn choose_device(&mut self, input: &[u8], lengths: &mut [u32], cpu_time: Duration) {
        // Avoid paying driver startup when CPU compression already beats
        // the measured transfer and launch cost for a full batch.
        if cpu_time < Duration::from_millis(12) || self.job.progress.cancelled() {
            return;
        }
        let start = Instant::now();
        let Ok(mut gpu) = cuda::Gpu::new() else {
            return;
        };
        let init = start.elapsed();
        // Reuse the just-written CPU batch as a representative sample.
        // Include both PCIe transfers, the trial itself and driver startup
        // when estimating whether there is enough work left to benefit.
        let start = Instant::now();
        if gpu
            .compress(input, &mut self.scratch[..input.len()], lengths)
            .is_ok()
        {
            let gpu_time = start.elapsed();
            let remaining =
                (self.job.progress.bytes().1 - input.len() as u64) as f64 / input.len() as f64;
            if (init + gpu_time).as_secs_f64() + remaining * gpu_time.as_secs_f64()
                < remaining * cpu_time.as_secs_f64()
            {
                self.gpu = Some(gpu);
            }
        }
    }

    fn compress(&mut self, input: &[u8], lengths: &mut [u32]) -> io::Result<Vec<usize>> {
        #[cfg(ultrazip_ptx)]
        if let Some(gpu) = &mut self.gpu {
            match gpu.compress(input, &mut self.scratch[..input.len()], lengths) {
                Ok(offsets) => {
                    self.job.progress.gpu.store(true, Relaxed);
                    return Ok(offsets);
                }
                Err(e) if self.job.device == Device::Cuda => return Err(io::Error::other(e)),
                Err(_) => self.gpu = None,
            }
        }
        self.scratch
            .par_chunks_mut(SLOT)
            .zip(input.par_chunks(BLOCK))
            .zip(lengths.par_iter_mut())
            .try_for_each(|((dest, raw), len)| -> io::Result<()> {
                *len = lz4_flex::block::compress_into(raw, dest).map_err(io::Error::other)? as u32;
                Ok(())
            })?;
        Ok((0..lengths.len()).map(|i| i * SLOT).collect())
    }
}

struct Batches<'a> {
    input: Vec<u8>,
    submit: &'a mut dyn FnMut(Vec<u8>) -> io::Result<Vec<u8>>,
}

impl Write for Batches<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.input.len() == BATCH {
            self.flush()?;
        }
        let n = (BATCH - self.input.len()).min(buf.len());
        self.input.extend_from_slice(&buf[..n]);
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        if !self.input.is_empty() {
            self.input = (self.submit)(std::mem::take(&mut self.input))?;
            self.input.clear();
        }
        Ok(())
    }
}
