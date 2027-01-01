//! Read-only Windows drive. WinFsp dispatches concurrent reads. Indexing and
//! startup run on the archive worker, never on the UI or Explorer threads.
use super::*;
use anyhow::{Result, ensure};
use std::{ffi::c_void, ptr::NonNull, time::UNIX_EPOCH};
use ultrazip::BetlogReader;

type Read = unsafe extern "C" fn(*mut c_void, usize, u64, *mut u8, u32, *mut u32) -> i32;

unsafe extern "C" {
    fn uz_drive_new(reader: *mut c_void, read: Read) -> *mut c_void;
    fn uz_drive_add(
        drive: *mut c_void,
        index: usize,
        name: *const u16,
        len: usize,
        directory: i32,
        size: u64,
        time: u64,
    ) -> i32;
    fn uz_drive_start(drive: *mut c_void, letter: *mut u16) -> i32;
    fn uz_drive_idle(drive: *mut c_void) -> u64;
    fn uz_drive_free(drive: *mut c_void);
}

unsafe extern "C" fn read(
    reader: *mut c_void,
    index: usize,
    offset: u64,
    buffer: *mut u8,
    len: u32,
    transferred: *mut u32,
) -> i32 {
    // SAFETY: WinFsp supplies an exclusive buffer and byte count for this
    // request. Drop joins every dispatcher before releasing the shared reader.
    let result = std::panic::catch_unwind(|| {
        let reader = unsafe { &*reader.cast::<BetlogReader>() };
        let dest = unsafe { std::slice::from_raw_parts_mut(buffer, len as usize) };
        reader.read_at(index, offset, dest).ok()
    });
    if let Ok(Some(n)) = result {
        unsafe { *transferred = n as u32 };
        1
    } else {
        0
    }
}

#[derive(Debug)]
pub(super) struct MissingRuntime;
impl std::fmt::Display for MissingRuntime {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Install WinFsp to mount a BETLOG drive, then try again.")
    }
}
impl std::error::Error for MissingRuntime {}

pub(super) struct Drive {
    handle: NonNull<c_void>,
    reader: Arc<BetlogReader>,
    pub letter: char,
}

// SAFETY: The only cross-thread operations on a running host are an atomic
// activity check and teardown. The stable reader is Send + Sync.
unsafe impl Send for Drive {}

impl Drop for Drive {
    fn drop(&mut self) {
        // SAFETY: This is the sole owner, including on partial setup failure.
        unsafe { uz_drive_free(self.handle.as_ptr()) };
    }
}

impl Drive {
    pub fn mount(job: &Job) -> Result<(Self, Vec<Entry>)> {
        let reader = Arc::new(BetlogReader::open(job)?);
        // SAFETY: The pointee stays allocated until all dispatcher threads stop.
        let ptr = Arc::as_ptr(&reader).cast_mut().cast();
        let handle = NonNull::new(unsafe { uz_drive_new(ptr, read) }).ok_or(MissingRuntime)?;
        let mut drive = Self {
            handle,
            reader,
            letter: '?',
        };
        let entries = {
            let source = &drive.reader;
            for (index, entry) in source.entries().iter().enumerate() {
                ensure!(!job.progress.cancelled(), "Mount cancelled");
                let name: Vec<_> = entry.name.encode_utf16().collect();
                let time = source
                    .modified(index)
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map_or(0, |t| (t.as_nanos() / 100) as u64 + 116_444_736_000_000_000);
                // SAFETY: The host copies the UTF-16 name during this call.
                let ok = unsafe {
                    uz_drive_add(
                        handle.as_ptr(),
                        index,
                        name.as_ptr(),
                        name.len(),
                        entry.directory.into(),
                        entry.size.unwrap_or_default(),
                        time,
                    )
                };
                ensure!(
                    ok != 0,
                    "Cannot represent this path on a Windows drive: {}",
                    entry.name
                );
            }
            source.entries().to_vec()
        };
        ensure!(!job.progress.cancelled(), "Mount cancelled");
        let mut letter = 0;
        // SAFETY: The namespace is complete and immutable once the dispatcher starts.
        let status = unsafe { uz_drive_start(handle.as_ptr(), &mut letter) };
        ensure!(
            status >= 0,
            "WinFsp could not mount the drive (0x{status:08X}). Check for a free drive letter."
        );
        drive.letter = char::from_u32(letter.into())
            .filter(char::is_ascii_alphabetic)
            .ok_or_else(|| anyhow::anyhow!("WinFsp did not assign a drive letter"))?;
        Ok((drive, entries))
    }

    pub fn idle(&self) -> bool {
        // SAFETY: The host remains alive for the duration of this call.
        unsafe { uz_drive_idle(self.handle.as_ptr()) >= 15 * 60 * 1000 }
    }

    pub fn root(&self) -> PathBuf {
        PathBuf::from(format!("{}:\\", self.letter))
    }
}

impl App {
    pub(super) fn eject(&mut self, idle: bool) {
        self.drive = None;
        self.reset_status();
        self.password.zeroize();
        self.session_password.zeroize();
        if self.protection.is_some() || self.contents.iter().any(|e| e.encrypted) {
            self.clear_listing();
        }
        self.status = if idle {
            "Drive ejected after 15 minutes of inactivity."
        } else {
            "Drive ejected."
        }
        .into();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        io::{Read, Seek, SeekFrom},
    };

    #[test]
    #[ignore = "Requires WinFsp and mounts a temporary read-only drive"]
    fn live_drive() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("Photos");
        fs::create_dir_all(dir.join("empty")).unwrap();
        let data: Vec<_> = (0..5 * MIB).map(|n| (n % 251) as u8).collect();
        fs::write(dir.join("日本語.bin"), &data).unwrap();
        for i in 0..510 {
            fs::write(dir.join(format!("item-{i}.txt")), i.to_string()).unwrap();
        }
        for solid in [false, true] {
            let archive = temp.path().join(format!("test-{solid}.betlog"));
            let mut create = Job::new(Action::Create, vec![dir.clone()], Some(archive.clone()));
            create.solid = solid;
            create.password.push_str("sample");
            create.run().unwrap();
            let mut job = Job::new(Action::Mount, vec![archive.clone()], None);
            job.password.push_str("sample");
            let (drive, _) = Drive::mount(&job).unwrap();
            let root = drive.root();
            let photos = root.join("PHOTOS");
            println!("Mounted {} (solid={solid})", root.display());
            assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
            let names: Vec<_> = fs::read_dir(&photos)
                .unwrap()
                .collect::<std::io::Result<_>>()
                .unwrap();
            assert_eq!(names.len(), 512);
            assert!(photos.join("Empty").is_dir());
            assert_eq!(fs::read(photos.join("item-43.txt")).unwrap(), b"43");
            let mut video = fs::File::open(photos.join("日本語.bin")).unwrap();
            for offset in [4 * MIB - 123, 65500, 0, data.len() - 5] {
                video.seek(SeekFrom::Start(offset as u64)).unwrap();
                let mut buf = [0; 4096];
                let n = video.read(&mut buf).unwrap();
                assert_eq!(n, buf.len().min(data.len() - offset));
                assert_eq!(buf[..n], data[offset..offset + n]);
            }
            assert!(fs::write(root.join("new"), b"no").is_err());
            assert!(fs::write(photos.join("item-43.txt"), b"no").is_err());
            std::thread::scope(|scope| {
                for i in 0..4 {
                    let path = photos.join("日本語.bin");
                    let expected = &data;
                    scope.spawn(move || {
                        let mut f = fs::File::open(path).unwrap();
                        let start = i * MIB + 1;
                        f.seek(SeekFrom::Start(start as u64)).unwrap();
                        let mut buf = vec![0; MIB];
                        f.read_exact(&mut buf).unwrap();
                        assert_eq!(buf, expected[start..start + MIB]);
                    });
                }
            });
            assert!(!drive.idle());
            drop(video);
            drop(drive);
            assert!(!root.exists());
            job.action = Action::Test;
            job.run().unwrap();
        }
    }

    #[test]
    #[ignore = "Local speed comparison with a real WinFsp mount"]
    fn compare_reads() {
        const LEN: usize = 128 * MIB;
        const CHUNK: usize = MIB;
        let temp = tempfile::tempdir().unwrap();
        let input = temp.path().join("sample.bin");
        let archive = temp.path().join("sample.betlog");
        let mut original = vec![0; LEN];
        // A distinct, partly compressible payload for every 64 KiB block.
        for block in original.as_chunks_mut::<65536>().0 {
            getrandom::fill(&mut block[..32768]).unwrap();
        }
        fs::write(&input, &original).unwrap();
        let mut create = Job::new(Action::Create, vec![input], Some(archive.clone()));
        create.password.push_str("sample");
        create.run().unwrap();
        let mut job = Job::new(Action::Mount, vec![archive], None);
        job.password.push_str("sample");
        let mut output = vec![0; LEN];
        for round in 0..6 {
            for mounted in [round % 2 == 0, round % 2 != 0] {
                output.fill(0);
                let start = Instant::now();
                let drive = mounted.then(|| Drive::mount(&job).unwrap().0);
                let mut file = drive
                    .as_ref()
                    .map(|d| fs::File::open(d.root().join("sample.bin")).unwrap());
                let mut reader = (!mounted).then(|| BetlogReader::open(&job).unwrap());
                let setup = start.elapsed();
                let start = Instant::now();
                for (i, chunk) in output.chunks_mut(CHUNK).enumerate() {
                    if let Some(ref mut file) = file {
                        file.read_exact(chunk).unwrap();
                    } else {
                        assert_eq!(
                            reader
                                .as_mut()
                                .unwrap()
                                .read_at(0, (i * CHUNK) as u64, chunk)
                                .unwrap(),
                            CHUNK
                        );
                    }
                }
                let elapsed = start.elapsed();
                assert_eq!(original, output);
                println!(
                    "round {round}, mounted {mounted}, setup {:.1} ms, read {:.1} ms, {:.1} MiB/s",
                    setup.as_secs_f64() * 1000.,
                    elapsed.as_secs_f64() * 1000.,
                    128. / elapsed.as_secs_f64()
                );
            }
        }
    }
}
