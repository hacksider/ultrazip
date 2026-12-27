use std::{fs, io::Write, path::Path};
use tempfile::tempdir;
use ultrazip::{Action, Device, Job, Level, MIB};

fn work(kind: Action, source: &Path, target: Option<&Path>, encrypted: bool) -> Job {
    let mut job = Job::new(kind, vec![source.to_owned()], target.map(Path::to_owned));
    job.workers = 4;
    if encrypted {
        job.password.push_str("sample test passphrase");
    }
    job
}

#[test]
fn novel_rows_dedup_and_all_effort_levels() {
    let temp = tempdir().unwrap();
    let source = temp.path().join("rows");
    let mut raw = Vec::new();
    for i in 0..18000 {
        writeln!(
            raw,
            "2026-01-{:02} count={} section={}",
            i % 30 + 1,
            i,
            i % 73
        )
        .unwrap();
    }
    raw.resize(12 * 65536, b'!');
    raw.extend_from_within(..);
    raw.extend(b"tail");
    fs::write(&source, &raw).unwrap();
    for level in [Level::Fast, Level::Balanced, Level::Best] {
        let archive = temp.path().join(format!("{level:?}.betlog"));
        let output = temp.path().join(format!("{level:?}"));
        let mut create = work(Action::Create, &source, Some(&archive), false);
        create.level = level;
        let result = create.run().unwrap();
        assert!(result.archive_bytes < result.plain_bytes / 2);
        let data = fs::read(&archive).unwrap();
        assert_eq!(&data[..8], b"BETLOG\x1a\x01");
        work(Action::Extract, &archive, Some(&output), false)
            .run()
            .unwrap();
        assert!(fs::read(output.join("rows")).unwrap() == raw);
    }
}

#[test]
fn metadata_and_data_tampering_never_publish() {
    let temp = tempdir().unwrap();
    let source = temp.path().join("confidential filename.txt");
    fs::write(&source, "not for disclosure".repeat(12000)).unwrap();
    let archive = temp.path().join("locked.betlog");
    let dest = temp.path().join("restore");
    for encrypted in [false, true] {
        work(Action::Create, &source, Some(&archive), encrypted)
            .run()
            .unwrap();
        let original = fs::read(&archive).unwrap();
        if encrypted {
            assert!(!original.windows(12).any(|w| w == b"confidential"));
            assert!(work(Action::List, &archive, None, false).run().is_err());
        }
        for pos in [48, original.len() - 1] {
            let mut data = original.clone();
            data[pos] ^= 0x40;
            fs::write(&archive, &data).unwrap();
            assert!(
                work(Action::Extract, &archive, Some(&dest), encrypted)
                    .run()
                    .is_err()
            );
            assert!(!dest.exists());
        }
        fs::write(&archive, &original[..original.len() - 1]).unwrap();
        assert!(
            work(Action::Extract, &archive, Some(&dest), encrypted)
                .run()
                .is_err()
        );
        let mut appended = original;
        appended.push(0);
        fs::write(&archive, appended).unwrap();
        assert!(work(Action::Test, &archive, None, encrypted).run().is_err());
        assert!(!dest.exists());
        fs::remove_file(&archive).unwrap();
    }
}

#[test]
fn encrypted_cpu_and_cuda_interoperate_in_both_directions() {
    if ultrazip::cuda_device().is_none() {
        return;
    }
    let temp = tempdir().unwrap();
    let source = temp.path().join("blocks");
    let bytes: Vec<u8> = (0..(33 * MIB + 175))
        .map(|i| {
            let b = i / 65536;
            ((i % 67 + b * 3 + i / 1024) % 251) as u8
        })
        .collect();
    fs::write(&source, &bytes).unwrap();
    for (codec, reader) in [(Device::Cpu, Device::Cuda), (Device::Cuda, Device::Cpu)] {
        let archive = temp.path().join(format!("{codec:?}.betlog"));
        let dest = temp.path().join(format!("out-{codec:?}"));
        let mut create = work(Action::Create, &source, Some(&archive), true);
        create.level = Level::Fast;
        create.device = codec;
        assert_eq!(create.run().unwrap().cuda, codec == Device::Cuda);
        let mut unpack = work(Action::Extract, &archive, Some(&dest), true);
        unpack.device = reader;
        assert_eq!(unpack.run().unwrap().cuda, reader == Device::Cuda);
        assert!(fs::read(dest.join("blocks")).unwrap() == bytes);
    }
}

#[test]
fn encrypted_records_cannot_be_reordered() {
    let temp = tempdir().unwrap();
    let source = temp.path().join("file");
    let archive = temp.path().join("data.betlog");
    let mut bytes = vec![7_u8; 2 * 65536];
    bytes[..65536].fill(1);
    fs::write(&source, &bytes).unwrap();
    work(Action::Create, &source, Some(&archive), true)
        .run()
        .unwrap();
    let mut data = fs::read(&archive).unwrap();
    let start = 48 + u32::from_le_bytes(data[44..48].try_into().unwrap()) as usize;
    let size = 4 + u32::from_le_bytes(data[start..start + 4].try_into().unwrap()) as usize;
    assert_eq!(data.len(), start + 2 * size);
    data[start..].rotate_left(size);
    fs::write(&archive, data).unwrap();
    assert!(work(Action::Test, &archive, None, true).run().is_err());
}

#[test]
fn invalid_lz4_sequences_fail_without_publishing() {
    let temp = tempdir().unwrap();
    let source = temp.path().join("pattern");
    fs::write(&source, b"abcdefg".repeat(12000)).unwrap();
    let archive = temp.path().join("pattern.betlog");
    let mut create = work(Action::Create, &source, Some(&archive), false);
    create.device = Device::Cpu;
    create.level = Level::Fast;
    create.run().unwrap();
    let mut bytes = fs::read(&archive).unwrap();
    let start = 48 + u32::from_le_bytes(bytes[44..48].try_into().unwrap()) as usize;
    let len = u32::from_le_bytes(bytes[start..start + 4].try_into().unwrap()) as usize;
    assert_eq!(bytes[start + 4 + len - 9], 3); // First block is LZ4.
    bytes[start + 4..start + 7].fill(0);
    fs::write(&archive, bytes).unwrap();
    for device in [Device::Cpu, Device::Cuda] {
        if device == Device::Cuda && ultrazip::cuda_device().is_none() {
            continue;
        }
        let dest = temp.path().join("restored");
        let mut unpack = work(Action::Extract, &archive, Some(&dest), false);
        unpack.device = device;
        assert!(unpack.run().is_err());
        assert!(!dest.exists());
    }
}

#[test]
fn files_cross_batch_boundaries_with_empty_and_selected_members() {
    let tmp = tempdir().unwrap();
    let tree = tmp.path().join("tree");
    fs::create_dir_all(tree.join("empty")).unwrap();
    let size = ultrazip::betlog_batch_mib() * MIB;
    for (name, n, byte) in [
        ("a", 0, 0),
        ("b", 17, 11),
        ("c", 2 * size + 1, 22),
        ("d", size - 18, 33),
        ("e", 0, 0),
        ("f", 65537, 44),
        ("g", 0, 0),
    ] {
        fs::write(tree.join(name), vec![byte; n]).unwrap();
    }
    let archive = tmp.path().join("tree.betlog");
    work(Action::Create, &tree, Some(&archive), false)
        .run()
        .unwrap();
    for partial in [false, true] {
        let dest = tmp.path().join(if partial { "some" } else { "all" });
        let mut unpack = work(Action::Extract, &archive, Some(&dest), false);
        if partial {
            unpack
                .include
                .extend(["tree/d".to_owned(), "tree/g".to_owned()]);
        }
        unpack.run().unwrap();
        assert_eq!(dest.join("tree/empty").is_dir(), !partial);
        for name in ["a", "b", "c", "d", "e", "f", "g"] {
            let file = dest.join("tree").join(name);
            if !partial || matches!(name, "d" | "g") {
                assert!(fs::read(file).unwrap() == fs::read(tree.join(name)).unwrap());
            } else {
                assert!(!file.exists());
            }
        }
    }
}
