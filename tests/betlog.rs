use std::{fs, io::Write, path::Path};
use tempfile::tempdir;
use ultrazip::{Action, BetlogReader, Device, Job, Level, MIB};

#[test]
fn mounted_ranges_stop_at_file_boundaries_and_resolve_duplicates() {
    let dir = tempdir().unwrap();
    for solid in [false, true] {
        let width = if solid { 4 * MIB } else { 65536 };
        let archive = dir.path().join(format!("{solid}.betlog"));
        let paths = ["first", "empty", "last"].map(|name| dir.path().join(name));
        let mut raw: Vec<u8> = (0..width).map(|i| (i % 241) as u8).collect();
        raw.extend_from_within(..);
        raw.extend_from_slice(b"trailer");
        fs::write(&paths[0], &raw[..13]).unwrap();
        fs::write(&paths[1], []).unwrap();
        fs::write(&paths[2], &raw[13..]).unwrap();
        let mut create = Job::new(Action::Create, paths.into(), Some(archive.clone()));
        create.solid = solid;
        create.password.push_str("sample test passphrase");
        create.run().unwrap();
        assert!(BetlogReader::open(&work(Action::Mount, &archive, None, false)).is_err());
        let job = work(Action::Mount, &archive, None, true);
        let reader = BetlogReader::open(&job).unwrap();
        let mut buf = [0u8; 61];
        assert_eq!(
            reader.read_at(2, (width - 18) as u64, &mut buf).unwrap(),
            61
        );
        assert_eq!(buf, raw[width - 5..width + 56]);
        assert_eq!(reader.read_at(0, 10, &mut buf).unwrap(), 3);
        assert_eq!(buf[..3], raw[10..13]);
        assert_eq!(reader.read_at(1, 0, &mut buf).unwrap(), 0);
        assert_eq!(reader.read_at(2, u64::MAX, &mut buf).unwrap(), 0);
        assert_eq!(
            reader
                .read_at(2, (2 * width - 13) as u64, &mut buf)
                .unwrap(),
            7
        );
        assert_eq!(&buf[..7], b"trailer");
        assert!(reader.read_at(3, 0, &mut buf).is_err());
    }
}

#[test]
fn a_damaged_block_is_checked_only_on_access() {
    let temp = tempdir().unwrap();
    let path = temp.path().join("input");
    let archive = temp.path().join("test.betlog");
    let mut data = vec![7; 65536];
    data.extend([8; 65536]);
    fs::write(&path, data).unwrap();
    work(Action::Create, &path, Some(&archive), true)
        .run()
        .unwrap();
    let mut bytes = fs::read(&archive).unwrap();
    let start = 48 + u32::from_le_bytes(bytes[44..48].try_into().unwrap()) as usize;
    bytes[start + 4] ^= 1;
    fs::write(&archive, &bytes).unwrap();
    let job = work(Action::Mount, &archive, None, true);
    let reader = BetlogReader::open(&job).unwrap();
    let mut buf = [0; 8];
    assert_eq!(reader.read_at(0, 65536, &mut buf).unwrap(), 8);
    assert_eq!(buf, [8; 8]);
    assert!(reader.read_at(0, 0, &mut buf).is_err());
    drop(reader);
    bytes.pop();
    fs::write(&archive, bytes).unwrap();
    assert!(BetlogReader::open(&job).is_err());
}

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

#[test]
fn solid_groups_span_members_and_windows_and_keep_original_data() {
    let dir = tempdir().unwrap();
    let source = dir.path().join("large");
    fs::create_dir_all(source.join("empty")).unwrap();
    let prefix = b"solid header";
    fs::write(source.join("a"), prefix).unwrap();
    let group: Vec<u8> = (0..4 * MIB)
        .map(|i| ((i * 29 + i / 511) % 251) as u8)
        .collect();
    let mut raw = group.repeat(9);
    raw.truncate(raw.len() - prefix.len());
    raw.extend_from_slice(b"last short record");
    fs::write(source.join("b"), &raw).unwrap();
    fs::write(source.join("c"), b"").unwrap();
    for (level, encrypted) in [
        (Level::Fast, false),
        (Level::Balanced, true),
        (Level::Best, false),
    ] {
        let archive = dir.path().join(format!("{level:?}.betlog"));
        let out = dir.path().join(format!("out-{level:?}"));
        let mut pack = work(Action::Create, &source, Some(&archive), encrypted);
        pack.solid = true;
        pack.level = level;
        let report = pack.run().unwrap();
        assert!(!report.cuda);
        assert!(report.archive_bytes < report.plain_bytes);
        assert!(ultrazip::is_solid_betlog(&archive));
        assert_eq!(&fs::read(&archive).unwrap()[..8], b"BETLOG\x1a\x02");
        let renamed = dir.path().join(format!("{level:?}.unknown"));
        fs::rename(&archive, &renamed).unwrap();
        let listing = work(Action::List, &renamed, None, encrypted).run().unwrap();
        assert_eq!(listing.entries.len(), 5);
        assert_eq!(listing.plain_bytes, (raw.len() + prefix.len()) as u64);
        let mut extract = work(Action::Extract, &renamed, Some(&out), encrypted);
        if encrypted {
            let mut bad = work(Action::Extract, &renamed, Some(&out), false);
            bad.password.push_str("different password");
            assert!(bad.run().is_err() && !out.exists());
            extract.include.insert("large/b".to_owned());
        }
        extract.run().unwrap();
        assert!(fs::read(out.join("large/b")).unwrap() == raw);
        assert_eq!(out.join("large/a").exists(), !encrypted);
        assert_eq!(out.join("large/empty").is_dir(), !encrypted);
        assert_eq!(out.join("large/c").is_file(), !encrypted);
    }
}

#[test]
fn solid_settings_and_revision_are_validated() {
    let temp = tempdir().unwrap();
    let source = temp.path().join("a");
    fs::write(&source, b"example").unwrap();
    for (extension, device) in [("rar", Device::Cpu), ("betlog", Device::Cuda)] {
        let path = temp.path().join(format!("out.{extension}"));
        let mut job = work(Action::Create, &source, Some(&path), false);
        job.device = device;
        job.solid = true;
        assert!(job.run().is_err());
        assert!(!path.exists());
    }
    let archive = temp.path().join("v2.betlog");
    let mut job = work(Action::Create, &source, Some(&archive), false);
    job.solid = true;
    job.run().unwrap();
    let mut bad = work(Action::Test, &archive, None, false);
    bad.device = Device::Cuda;
    assert!(bad.run().is_err());
    let original = fs::read(&archive).unwrap();
    for i in [7, original.len() - 9] {
        let mut corrupt = original.clone();
        corrupt[i] = 3; // Unknown revision, or an invalid LZ4 method in a solid group.
        fs::write(&archive, corrupt).unwrap();
        assert!(work(Action::Test, &archive, None, false).run().is_err());
    }
}
