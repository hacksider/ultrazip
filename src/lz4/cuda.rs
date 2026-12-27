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
    pack: CudaFunction,
    input: CudaSlice<u8>,
    output: CudaSlice<u8>,
    lengths: CudaSlice<u32>,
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
            pack: module.load_function("pack_lz4")?,
            input: stream.alloc_zeros(BATCH)?,
            output: stream.alloc_zeros(BATCH)?,
            lengths: stream.alloc_zeros(BATCH / BLOCK)?,
            stream,
        })
    }

    pub(super) fn compress(
        &mut self,
        data: &[u8],
        result: &mut [u8],
        lengths: &mut [u32],
    ) -> Result<Vec<usize>> {
        ensure!(
            !data.is_empty() && data.len() <= BATCH,
            "Invalid CUDA batch"
        );
        let blocks = data.len().div_ceil(BLOCK);
        ensure!(
            result.len() == data.len() && lengths.len() == blocks,
            "Invalid CUDA buffers"
        );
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
        self.stream
            .memcpy_dtoh(&self.lengths.slice(..blocks), lengths)?;
        self.stream.synchronize()?;
        let mut offsets = Vec::with_capacity(blocks);
        let mut total = 0;
        for (slot, &len) in data.chunks(BLOCK).zip(lengths.iter()) {
            ensure!((len as usize) < slot.len(), "Invalid CUDA output size");
            offsets.push(total);
            total += len as usize;
        }
        if total > 0 {
            // The original input is still on the CPU. Reuse its device
            // buffer for the packed result once compression completes.
            let mut args = self.stream.launch_builder(&self.pack);
            args.arg(&self.output)
                .arg(&self.lengths)
                .arg(&mut self.input);
            let config = LaunchConfig {
                grid_dim: (blocks as u32, 1, 1),
                block_dim: (128, 1, 1),
                shared_mem_bytes: 0,
            };
            // SAFETY: there is one CTA per validated length. Their exclusive
            // prefixes yield nonoverlapping ranges totalling at most BATCH.
            unsafe {
                args.launch(config)?;
            }
            self.stream
                .memcpy_dtoh(&self.input.slice(..total), &mut result[..total])?;
            self.stream.synchronize()?;
        }
        Ok(offsets)
    }
}
