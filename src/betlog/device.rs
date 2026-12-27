use super::*;

pub(super) struct Engine {
    #[cfg(ultrazip_ptx)]
    gpu: Option<crate::lz4::cuda::Gpu>,
    #[cfg(ultrazip_ptx)]
    automatic: bool,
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
    pub fn new(job: &Job, bytes: u64) -> Result<Self> {
        #[cfg(ultrazip_ptx)]
        {
            let automatic = job.device == Device::Auto;
            let gpu = match job.device {
                Device::Cuda => Some(crate::lz4::cuda::Gpu::new()?),
                Device::Auto if bytes >= 256 * MIB as u64 => crate::lz4::cuda::Gpu::new().ok(),
                _ => None,
            };
            Ok(Self {
                active: gpu.is_some(),
                automatic,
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
