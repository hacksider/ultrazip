use super::*;
use cudarc::{
    driver::{CudaContext, CudaFunction, CudaSlice, CudaStream, LaunchConfig, PushKernelArg, sys},
    nvrtc::Ptx,
};

fn context() -> Result<Arc<CudaContext>> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::LibraryLoader::{
            LOAD_LIBRARY_SEARCH_SYSTEM32, SetDefaultDllDirectories,
        };
        // CUDA's driver is in System32. Never pick up a DLL beside an
        // untrusted archive when the command is run from that directory.
        // SAFETY: the function takes only a documented search flag.
        ensure!(
            unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) } != 0,
            "Cannot restrict CUDA driver search"
        );
    }
    // SAFETY: only probe for the system's CUDA driver. The bindings are
    // dynamically loaded, so machines without CUDA can run the CPU path.
    ensure!(
        unsafe { sys::is_culib_present() },
        "NVIDIA CUDA driver unavailable"
    );
    Ok(CudaContext::new(0)?)
}

pub(super) fn device() -> Option<String> {
    context().ok()?.name().ok()
}

pub(super) struct Gpu {
    stream: Arc<CudaStream>,
    kernel: CudaFunction,
    input: CudaSlice<u8>,
    output: CudaSlice<u8>,
    lengths: CudaSlice<u32>,
    host: Vec<u8>,
}

impl Gpu {
    pub(super) fn new() -> Result<Self> {
        let ctx = context()?;
        let stream = ctx.new_stream()?;
        let module = ctx.load_module(Ptx::from_src(include_str!(concat!(
            env!("OUT_DIR"),
            "/compress.ptx"
        ))))?;
        Ok(Self {
            kernel: module.load_function("compress_lz4")?,
            input: stream.alloc_zeros(BATCH)?,
            output: stream.alloc_zeros(BATCH)?,
            lengths: stream.alloc_zeros(BATCH / BLOCK)?,
            host: vec![0; BATCH],
            stream,
        })
    }

    pub(super) fn compress(&mut self, data: &[u8]) -> Result<Vec<Vec<u8>>> {
        ensure!(
            !data.is_empty() && data.len() <= BATCH,
            "Invalid CUDA batch"
        );
        let blocks = data.len().div_ceil(BLOCK);
        self.stream.memcpy_htod(data, &mut self.input)?;
        let bytes = data.len() as i32;
        let mut args = self.stream.launch_builder(&self.kernel);
        args.arg(&self.input)
            .arg(&mut self.output)
            .arg(&mut self.lengths)
            .arg(&bytes);
        let config = LaunchConfig {
            grid_dim: (blocks.div_ceil(4) as u32, 1, 1),
            block_dim: (128, 1, 1),
            shared_mem_bytes: 0,
        };
        // SAFETY: compress.cu accepts two disjoint byte buffers of BATCH
        // bytes and one u32 per 64 KiB block. Each of four warps in a CTA
        // owns one block, checks the last block's size and bounds its writes.
        unsafe {
            args.launch(config)?;
        }
        let lengths = self.stream.clone_dtoh(&self.lengths)?;
        let result = &mut self.host[..data.len()];
        self.stream
            .memcpy_dtoh(&self.output.slice(..data.len()), result)?;
        self.stream.synchronize()?;
        result
            .chunks(BLOCK)
            .zip(lengths)
            .map(|(slot, n)| {
                ensure!((n as usize) < slot.len(), "Invalid CUDA output size");
                Ok(slot[..n as usize].to_vec())
            })
            .collect()
    }
}
