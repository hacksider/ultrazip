use super::*;

#[cfg(ultrazip_ptx)]
enum Trial {
    Cpu {
        total: u64,
    },
    Hybrid {
        cpu: Duration,
        init: Duration,
        batches: u64,
    },
}

pub(super) struct Engine {
    #[cfg(ultrazip_ptx)]
    gpu: Option<crate::lz4::cuda::Gpu>,
    #[cfg(ultrazip_ptx)]
    automatic: bool,
    #[cfg(ultrazip_ptx)]
    trial: Option<Trial>,
    active: bool,
}

pub struct Packed {
    data: Vec<u8>,
    offsets: Vec<usize>,
    lengths: Vec<u32>,
}

impl Packed {
    pub fn block(&self, index: usize) -> &[u8] {
        &self.data[self.offsets[index]..][..self.lengths[index] as usize]
    }
}

impl Engine {
    pub fn new(job: &Job, bytes: u64, solid: bool) -> Result<Self> {
        ensure!(
            !solid || job.device != Device::Cuda,
            "Solid BETLOG uses the CPU. Choose --device auto or --device cpu."
        );
        #[cfg(ultrazip_ptx)]
        {
            let automatic = job.device == Device::Auto;
            let gpu = (job.device == Device::Cuda)
                .then(crate::lz4::cuda::Gpu::new)
                .transpose()?;
            // A fast multi-core CPU can finish a medium archive before the
            // driver is ready. Do not trade the default Zstd ratio for LZ4.
            let trial = (automatic
                && !solid
                && job.workers <= 4
                && bytes >= 1024 * MIB as u64
                && (job.action != Action::Create || job.level == Level::Fast))
                .then_some(Trial::Cpu { total: bytes });
            Ok(Self {
                active: gpu.is_some(),
                automatic,
                trial,
                gpu,
            })
        }
        #[cfg(not(ultrazip_ptx))]
        {
            let _ = bytes;
            ensure!(
                job.device != Device::Cuda,
                "CUDA support is disabled in this build"
            );
            Ok(Self { active: false })
        }
    }

    // Time real batches, including transfers and CPU cryptography. Trial
    // output is retained. Initialization must pay for itself over the job.
    pub fn observe(&mut self, elapsed: Duration, bytes: usize, eligible: bool) {
        #[cfg(ultrazip_ptx)]
        match self.trial.take() {
            Some(Trial::Cpu { total })
                if eligible && elapsed.as_secs_f64() * 1800.0 >= bytes as f64 / MIB as f64 =>
            {
                let start = Instant::now();
                if let Ok(gpu) = crate::lz4::cuda::Gpu::new() {
                    self.gpu = Some(gpu);
                    self.active = true;
                    self.trial = Some(Trial::Hybrid {
                        cpu: elapsed,
                        init: start.elapsed(),
                        batches: total / bytes as u64 - 1,
                    });
                }
            }
            Some(Trial::Hybrid { cpu, init, batches }) => {
                let saved = cpu.saturating_sub(elapsed).as_secs_f64() * batches as f64;
                if !eligible
                    || saved <= init.as_secs_f64()
                    || elapsed.as_secs_f64() > 0.9 * cpu.as_secs_f64()
                {
                    self.gpu = None;
                    self.active = false;
                }
            }
            _ => {}
        }
        #[cfg(not(ultrazip_ptx))]
        let _ = (elapsed, bytes, eligible);
    }

    pub fn share(&self, count: usize, workers: usize) -> usize {
        if self.active {
            count.div_ceil(if workers >= 8 { 4 } else { 2 })
        } else {
            0
        }
    }

    pub fn compress(&mut self, job: &Job, data: &[u8]) -> Result<Option<Packed>> {
        #[cfg(ultrazip_ptx)]
        if let Some(gpu) = &mut self.gpu
            && !data.is_empty()
        {
            let mut lengths = vec![0; data.len().div_ceil(BLOCK)];
            let mut output = vec![0; data.len()];
            match gpu.compress(data, &mut output, &mut lengths) {
                Ok(offsets) => {
                    job.progress.gpu.store(true, Relaxed);
                    return Ok(Some(Packed {
                        data: output,
                        offsets,
                        lengths,
                    }));
                }
                Err(error) if !self.automatic => return Err(error),
                Err(_) => {
                    self.gpu = None;
                    self.active = false;
                }
            }
        }
        #[cfg(not(ultrazip_ptx))]
        let _ = (job, data);
        Ok(None)
    }

    pub fn decompress(&mut self, job: &Job, blocks: &[(&[u8], usize)]) -> Result<Option<Vec<u8>>> {
        #[cfg(ultrazip_ptx)]
        if let Some(gpu) = &mut self.gpu
            && !blocks.is_empty()
        {
            match gpu.decompress(blocks) {
                Ok(data) => {
                    job.progress.gpu.store(true, Relaxed);
                    return Ok(Some(data));
                }
                Err(error) if !self.automatic => return Err(error),
                Err(_) => {
                    self.gpu = None;
                    self.active = false;
                }
            }
        }
        #[cfg(not(ultrazip_ptx))]
        let _ = (job, blocks);
        Ok(None)
    }
}
