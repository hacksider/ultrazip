use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};
use tempfile::tempdir;
use ultrazip::{Action, Device, Format, Job, Level, MIB};

fn job(action: Action, input: &Path, output: Option<&Path>, secret: &str) -> Job {
    let mut job = Job::new(action, vec![input.to_owned()], output.map(Path::to_owned));
    job.password.push_str(secret);
    job.workers = 3;
    job.level = Level::Fast;
    job
}

fn round_trip(format: Format, secret: &str) {
    let root = tempdir().unwrap();
    let input = root.path().join("sample");
    let archive = root.path().join(format!("data.{}", format.suffix()));
    let output = root.path().join("restored");
    let data = "abcd€0123456789".repeat(24000);
    if format.single() {
        fs::write(&input, &data).unwrap();
    } else {
        fs::create_dir_all(input.join("目录")).unwrap();
        if format != Format::Cab {
            fs::create_dir(input.join("目录/empty")).unwrap();
        }
        fs::write(input.join("目录/hello world.txt"), &data).unwrap();
        fs::write(input.join("zero"), []).unwrap();
        fs::write(input.join("text"), "second file").unwrap();
    }
    let created = job(Action::Create, &input, Some(&archive), secret)
        .run()
        .unwrap();
    assert_eq!(created.format, format);
    let list = job(Action::List, &archive, None, secret).run().unwrap();
    assert_eq!(list.entries.len(), created.entries.len());
    let test = job(Action::Test, &archive, None, secret).run().unwrap();
    assert_eq!(test.plain_bytes, created.plain_bytes);
    let mut small = job(Action::Extract, &archive, Some(&output), secret);
    small.max_bytes = 256;
    assert!(small.run().is_err());
    assert!(!output.exists());
    if !secret.is_empty() {
        assert!(list.entries.iter().any(|e| e.encrypted));
        for wrong in ["", "incorrect"] {
            assert!(
                job(Action::Extract, &archive, Some(&output), wrong)
                    .run()
                    .is_err()
            );
            assert!(!output.exists());
        }
    }
    let extracted = job(Action::Extract, &archive, Some(&output), secret)
        .run()
        .unwrap();
    assert_eq!(created.plain_bytes, extracted.plain_bytes);
    if format.single() {
        assert_eq!(fs::read_to_string(output.join("data")).unwrap(), data);
    } else {
        assert_eq!(
            fs::read_to_string(output.join("sample/目录/hello world.txt")).unwrap(),
            data
        );
        assert_eq!(
            fs::read_to_string(output.join("sample/text")).unwrap(),
            "second file"
        );
        if format != Format::Cab {
            assert!(output.join("sample/目录/empty").is_dir());
        }
        assert!(output.join("sample/zero").is_file());
    }
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 3);
}

#[test]
fn all_formats_round_trip() {
    for format in Format::ALL {
        eprintln!("{format:?}");
        round_trip(format, "");
    }
}

#[test]
fn password_round_trip_and_rollback() {
    for format in [Format::Rar, Format::Zip, Format::Seven, Format::Betlog] {
        eprintln!("{format:?}");
        round_trip(format, " sp@ce / 密碼 🔑 ");
    }
}

#[test]
fn reject_dangerous_names_and_duplicate_destinations() {
    let temp = tempdir().unwrap();
    let archive = temp.path().join("unsafe.zip");
    let dest = temp.path().join("unpacked");
    for name in [
        "../oops",
        "..\\oops",
        "/oops",
        "C:\\oops",
        "stream:ads",
        "NUL.txt",
        "abc/COM1",
        "OK",
    ] {
        let mut zip = zip::ZipWriter::new(fs::File::create(&archive).unwrap());
        for entry in ["ok", name] {
            zip.start_file(entry, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(b"bad").unwrap();
        }
        zip.finish().unwrap();
        assert!(
            job(Action::Extract, &archive, Some(&dest), "")
                .run()
                .is_err(),
            "{name}"
        );
        assert!(!dest.exists());
        assert!(!temp.path().join("oops").exists());
    }
}

#[test]
fn reject_links_and_rollback_on_bad_zip_checksum() {
    let temp = tempdir().unwrap();
    let archive = temp.path().join("test.zip");
    let dest = temp.path().join("out");
    let mut zip = zip::ZipWriter::new(fs::File::create(&archive).unwrap());
    zip.add_symlink(
        "link",
        "../elsewhere",
        zip::write::SimpleFileOptions::default(),
    )
    .unwrap();
    zip.finish().unwrap();
    assert!(
        job(Action::Extract, &archive, Some(&dest), "")
            .run()
            .is_err()
    );
    let mut zip = zip::ZipWriter::new(fs::File::create(&archive).unwrap());
    for file in ["a", "b"] {
        zip.start_file(
            file,
            zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored),
        )
        .unwrap();
        zip.write_all(b"original data").unwrap();
    }
    zip.finish().unwrap();
    let mut bytes = fs::read(&archive).unwrap();
    let pos = bytes.windows(8).rposition(|b| b == b"original").unwrap();
    bytes[pos] ^= 1;
    fs::write(&archive, bytes).unwrap();
    assert!(job(Action::Test, &archive, None, "").run().is_err());
    assert!(
        job(Action::Extract, &archive, Some(&dest), "")
            .run()
            .is_err()
    );
    assert!(!dest.exists());
    assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 1);
}

#[test]
fn never_overwrite_or_silently_ignore_password() {
    let dir = tempdir().unwrap();
    let input = dir.path().join("input");
    let output = dir.path().join("archive.tar.gz");
    fs::write(&input, "data").unwrap();
    assert!(
        job(Action::Create, &input, Some(&output), "no")
            .run()
            .is_err()
    );
    assert!(!output.exists());
    let cancelled = job(Action::Create, &input, Some(&output), "");
    cancelled.progress.cancel();
    assert!(cancelled.run().is_err());
    assert!(!output.exists());
    job(Action::Create, &input, Some(&output), "")
        .run()
        .unwrap();
    let bytes = fs::read(&output).unwrap();
    assert!(
        job(Action::Create, &input, Some(&output), "")
            .run()
            .is_err()
    );
    assert_eq!(fs::read(&output).unwrap(), bytes);
    assert!(
        job(Action::Extract, &output, Some(dir.path()), "")
            .run()
            .is_err()
    );
    fs::write(&output, &bytes[..bytes.len() - 2]).unwrap();
    assert!(job(Action::Test, &output, None, "").run().is_err());
}

#[test]
fn cli_password_input_and_errors() {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("plain"), "hello").unwrap();
    let run = |args: &[&str], secret: &str| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_ultrazip"))
            .args(args)
            .arg("--password-stdin")
            .current_dir(dir.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(secret.as_bytes())
            .unwrap();
        let result = child.wait_with_output().unwrap();
        assert!(!String::from_utf8_lossy(&result.stderr).contains("test-secret"));
        result.status.success()
    };
    assert!(!run(&["a", "test.rar", "plain"], "\n"));
    assert!(run(&["a", "test.rar", "plain"], "test-secret\r\n"));
    assert!(!run(&["x", "test.rar"], "test-secret-wrong\n"));
    assert!(run(&["x", "test.rar"], "test-secret\n"));
    assert_eq!(fs::read(dir.path().join("test/plain")).unwrap(), b"hello");
}

#[test]
fn concurrent_medium_files_retain_names_sizes_and_passwords() {
    let root = tempdir().unwrap();
    let source = root.path().join("mixed");
    fs::create_dir_all(source.join("empty")).unwrap();
    fs::write(source.join("zero.dat"), []).unwrap();
    fs::write(source.join("note.txt"), b"small last group").unwrap();
    let mut payload = vec![0u8; 9 * MIB + 21];
    for (i, byte) in payload.iter_mut().enumerate() {
        *byte = (i / 1021 + i % 59) as u8;
    }
    fs::write(source.join("a.bin"), &payload).unwrap();
    payload.reverse();
    fs::write(source.join("b.bin"), &payload).unwrap();

    for ext in ["7z", "zip"] {
        let archive = root.path().join(format!("medium.{ext}"));
        let mut create = job(Action::Create, &source, Some(&archive), "example");
        create.workers = 8;
        create.level = Level::Balanced;
        let report = create.run().unwrap();
        assert_eq!(report.entries.len(), 6);
        assert!(
            job(Action::Test, &archive, None, "incorrect")
                .run()
                .is_err()
        );
        let dest = root.path().join(ext);
        job(Action::Extract, &archive, Some(&dest), "example")
            .run()
            .unwrap();
        assert!(dest.join("mixed/empty").is_dir());
        for file in ["a.bin", "b.bin", "zero.dat", "note.txt"] {
            let restored = fs::read(dest.join("mixed").join(file)).unwrap();
            assert!(restored == fs::read(source.join(file)).unwrap());
        }
    }
}

#[test]
fn multiblock_streams_and_large_7z() {
    let temp = tempdir().unwrap();
    let input = temp.path().join("data");
    let payload = (0..(5 * MIB + 11))
        .map(|i| ((i / 500 + i % 251) % 256) as u8)
        .collect::<Vec<_>>();
    fs::write(&input, &payload).unwrap();
    for ext in ["gz", "bz2", "xz", "zst", "lz4", "7z", "br", "lzma", "cab"] {
        let archive = temp.path().join(format!("large.{ext}"));
        let dest = temp.path().join(ext);
        job(Action::Create, &input, Some(&archive), "")
            .run()
            .unwrap();
        job(Action::Extract, &archive, Some(&dest), "")
            .run()
            .unwrap();
        let name = if matches!(ext, "7z" | "cab") {
            "data"
        } else {
            "large"
        };
        assert!(fs::read(dest.join(name)).unwrap() == payload, "{ext}");
    }
}

#[test]
fn cuda_lz4_round_trip_when_available() {
    if ultrazip::cuda_device().is_none() {
        return;
    }
    let temp = tempdir().unwrap();
    let input = temp.path().join("data");
    let archive = temp.path().join("blocks.lz4");
    let dest = temp.path().join("decoded");
    let mut rng = 98765_u32;
    let data = (0..(65 * MIB + 13))
        .map(|i| {
            rng ^= rng << 13;
            rng ^= rng >> 17;
            rng ^= rng << 5;
            match i / 65536 % 4 {
                0 => rng as u8,
                1 => 0,
                2 => (i % 251) as u8,
                _ => ((i / 70) % 37) as u8,
            }
        })
        .collect::<Vec<_>>();
    fs::write(&input, &data).unwrap();
    let mut create = job(Action::Create, &input, Some(&archive), "");
    create.device = Device::Cuda;
    let report = create.run().unwrap();
    assert!(report.cuda && report.archive_bytes < report.plain_bytes);
    job(Action::Extract, &archive, Some(&dest), "")
        .run()
        .unwrap();
    assert!(fs::read(dest.join("blocks")).unwrap() == data);
}

#[test]
fn cpu_lz4_recycles_batches_and_handles_a_short_tail() {
    use std::io::Read;
    let dir = tempdir().unwrap();
    let input = dir.path().join("input");
    let archive = dir.path().join("data.lz4");
    let output = dir.path().join("restored");
    let mut file = fs::File::create_new(&input).unwrap();
    let mut bytes = vec![0; MIB];
    for i in 0..64 {
        bytes.fill(i);
        file.write_all(&bytes).unwrap();
    }
    file.write_all(b"end").unwrap();
    drop(file);
    let mut create = job(Action::Create, &input, Some(&archive), "");
    create.device = Device::Cpu;
    assert!(!create.run().unwrap().cuda);
    job(Action::Extract, &archive, Some(&output), "")
        .run()
        .unwrap();
    let mut restored = fs::File::open(output.join("data")).unwrap();
    for i in 0..64 {
        restored.read_exact(&mut bytes).unwrap();
        assert!(bytes.iter().all(|&n| n == i));
    }
    bytes.clear();
    restored.read_to_end(&mut bytes).unwrap();
    assert_eq!(bytes, b"end");
}

#[test]
fn selected_files_folders_and_modified_times() {
    let dir = tempdir().unwrap();
    let input = dir.path().join("source");
    fs::create_dir_all(input.join("sub")).unwrap();
    let mtime = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_600_000_000);
    let mut file = fs::File::create_new(input.join("sub/item")).unwrap();
    file.write_all(b"chosen").unwrap();
    file.set_modified(mtime).unwrap();
    drop(file);
    fs::write(input.join("other"), b"skip").unwrap();
    for ext in ["rar", "7z", "zip", "tar.zst", "betlog"] {
        let archive = dir.path().join(format!("archive.{ext}"));
        let dest = dir.path().join(ext);
        job(Action::Create, &input, Some(&archive), "")
            .run()
            .unwrap();
        let mut wrong = job(Action::Extract, &archive, Some(&dest), "");
        wrong.include.insert("missing".into());
        assert!(wrong.run().is_err());
        assert!(!dest.exists());
        let mut extract = job(Action::Extract, &archive, Some(&dest), "");
        extract.include.insert("source/sub".into());
        let report = extract.run().unwrap();
        assert_eq!(report.plain_bytes, 6);
        assert!(!dest.join("source/other").exists());
        let restored = dest.join("source/sub/item");
        assert_eq!(fs::read(&restored).unwrap(), b"chosen");
        assert_eq!(
            fs::metadata(restored).unwrap().modified().unwrap(),
            mtime,
            "{ext}"
        );
    }
}

#[test]
fn reject_truncated_lz4_and_read_concatenated_frames() {
    let dir = tempdir().unwrap();
    let input = dir.path().join("source");
    let archive = dir.path().join("pair.lz4");
    fs::write(&input, "a frame").unwrap();
    job(Action::Create, &input, Some(&archive), "")
        .run()
        .unwrap();
    let bytes = fs::read(&archive).unwrap();
    fs::write(&archive, &bytes[..bytes.len() - 4]).unwrap();
    assert!(job(Action::Test, &archive, None, "").run().is_err());
    fs::write(&archive, bytes.repeat(2)).unwrap();
    assert_eq!(
        job(Action::Test, &archive, None, "")
            .run()
            .unwrap()
            .plain_bytes,
        14
    );
}

#[test]
fn split_rar_creation_and_encrypted_round_trip() {
    let temp = tempdir().unwrap();
    let input = temp.path().join("data");
    let base = temp.path().join("my backup.rar");
    let mut data = vec![0; 780_000];
    getrandom::fill(&mut data).unwrap();
    fs::write(&input, &data).unwrap();
    let mut create = job(Action::Create, &input, Some(&base), "test");
    create.volume_size = Some(65_536);
    let result = create.run().unwrap();
    assert!(!base.exists());
    assert!(result.volumes.len() > 10);
    assert_eq!(result.output.as_ref(), result.volumes.first());
    let mut bytes = 0;
    for (index, part) in result.volumes.iter().enumerate() {
        assert_eq!(
            *part,
            temp.path().join(format!("my backup.part{}.rar", index + 1))
        );
        let len = fs::metadata(part).unwrap().len();
        assert!((1..=65_536).contains(&len));
        bytes += len;
    }
    assert_eq!(result.archive_bytes, bytes);
    let first = &result.volumes[0];
    assert!(job(Action::List, first, None, "wrong").run().is_err());
    assert_eq!(
        job(Action::List, first, None, "test")
            .run()
            .unwrap()
            .archive_bytes,
        bytes
    );
    let out = temp.path().join("out");
    job(Action::Extract, first, Some(&out), "test")
        .run()
        .unwrap();
    assert!(fs::read(out.join("data")).unwrap() == data);
    fs::remove_file(&result.volumes[1]).unwrap();
    assert!(job(Action::Test, first, None, "test").run().is_err());
}

#[test]
fn volume_size_validation_and_no_partial_outputs_on_collision() {
    use ultrazip::parse_volume_size;
    for (text, bytes) in [
        ("100 MB", 100_000_000),
        ("500", 500_000_000),
        ("4gb", 4_000_000_000),
        ("1 MiB", MIB),
    ] {
        assert_eq!(parse_volume_size(text), Ok(bytes));
    }
    for bad in [
        "",
        "0",
        "1 KB",
        "-2",
        "1.5GB",
        "99999999999999999999GB",
        "10MBx",
    ] {
        assert!(parse_volume_size(bad).is_err());
    }
    let temp = tempdir().unwrap();
    let input = temp.path().join("input");
    let mut data = vec![0; 200_000];
    getrandom::fill(&mut data).unwrap();
    fs::write(&input, data).unwrap();
    let existing = temp.path().join("set.part2.rar");
    fs::write(&existing, "original").unwrap();
    for (name, size) in [("set.rar", 100_000), ("small.rar", 0), ("set.zip", 100_000)] {
        let mut create = job(Action::Create, &input, Some(&temp.path().join(name)), "");
        create.volume_size = Some(size);
        assert!(create.run().is_err());
        assert_eq!(fs::read(&existing).unwrap(), b"original");
        assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 2);
    }
}

#[test]
fn split_rar_requires_all_parts() {
    let temp = tempdir().unwrap();
    let mut builder = rars::Builder::new(rars::ArchiveVersion::Rar50)
        .store(true)
        .volume_size(Some(100_000));
    let data = vec![7; 250_000];
    builder
        .add_bytes(b"multi".to_vec(), data.clone(), None, None)
        .unwrap();
    let volumes = builder.build_volumes(None).unwrap();
    assert!(volumes.len() >= 3);
    let archive = temp.path().join("set.part1.rar");
    let dest = temp.path().join("restored");
    fs::write(&archive, &volumes[0]).unwrap();
    assert!(
        job(Action::Extract, &archive, Some(&dest), "")
            .run()
            .is_err()
    );
    assert!(!dest.exists());
    for (i, bytes) in volumes.iter().enumerate().skip(1) {
        fs::write(temp.path().join(format!("set.part{}.rar", i + 1)), bytes).unwrap();
    }
    job(Action::Extract, &archive, Some(&dest), "")
        .run()
        .unwrap();
    assert!(fs::read(dest.join("multi")).unwrap() == data);
}

#[test]
fn select_one_encrypted_file_by_name() {
    let dir = tempdir().unwrap();
    let src = dir.path().join("src");
    fs::create_dir(&src).unwrap();
    fs::write(src.join("keep"), b"important").unwrap();
    fs::write(src.join("skip"), vec![42; MIB]).unwrap();
    for ext in ["rar", "zip", "7z", "betlog"] {
        let archive = dir.path().join(format!("protected.{ext}"));
        let dest = dir.path().join(ext);
        job(Action::Create, &src, Some(&archive), "key")
            .run()
            .unwrap();
        let mut extract = job(Action::Extract, &archive, Some(&dest), "key");
        extract.include.insert("src/keep".to_owned());
        let result = extract.run().unwrap();
        assert_eq!(result.plain_bytes, 9);
        assert_eq!(fs::read(dest.join("src/keep")).unwrap(), b"important");
        assert!(!dest.join("src/skip").exists());
    }
}

#[test]
fn independent_7z_blocks_restore_in_parallel_and_skip_unselected_groups() {
    let dir = tempdir().unwrap();
    let src = dir.path().join("src");
    fs::create_dir(&src).unwrap();
    fs::write(src.join("zero"), []).unwrap();
    for i in 0..7 {
        fs::write(src.join(format!("{i}.bin")), vec![i; 2 * MIB]).unwrap();
    }
    let archive = dir.path().join("multi.7z");
    job(Action::Create, &src, Some(&archive), "pass")
        .run()
        .unwrap();
    let full = dir.path().join("full");
    job(Action::Extract, &archive, Some(&full), "pass")
        .run()
        .unwrap();
    for i in 0..7 {
        assert!(fs::read(full.join(format!("src/{i}.bin"))).unwrap() == vec![i; 2 * MIB]);
    }
    assert_eq!(fs::metadata(full.join("src/zero")).unwrap().len(), 0);
    let selected = dir.path().join("partial");
    let mut extract = job(Action::Extract, &archive, Some(&selected), "pass");
    extract
        .include
        .extend(["src/4.bin".to_owned(), "src/zero".to_owned()]);
    let progress = extract.progress.clone();
    let report = extract.run().unwrap();
    assert_eq!(report.plain_bytes, 2 * MIB as u64);
    assert_eq!(progress.bytes(), (4 * MIB as u64, 4 * MIB as u64));
    assert!(fs::read(selected.join("src/4.bin")).unwrap() == vec![4; 2 * MIB]);
    assert!(selected.join("src/zero").is_file());
    assert_eq!(fs::read_dir(selected.join("src")).unwrap().count(), 2);
}

#[test]
fn empty_files_round_trip_through_all_streams() {
    let dir = tempdir().unwrap();
    let plain = dir.path().join("empty");
    fs::write(&plain, []).unwrap();
    for format in Format::ALL {
        let archive = dir.path().join(format!("empty.{}", format.suffix()));
        let dest = dir.path().join(format.suffix());
        job(Action::Create, &plain, Some(&archive), "")
            .run()
            .unwrap();
        job(Action::Extract, &archive, Some(&dest), "")
            .run()
            .unwrap();
        assert_eq!(
            fs::metadata(dest.join("empty")).unwrap().len(),
            0,
            "{format:?}"
        );
    }
}

#[test]
fn cabinet_rejects_empty_folders_and_unsafe_paths() {
    let temp = tempdir().unwrap();
    let input = temp.path().join("input");
    fs::create_dir_all(input.join("nested/empty")).unwrap();
    fs::write(input.join("file"), b"test").unwrap();
    let archive = temp.path().join("data.cab");
    assert!(
        job(Action::Create, &input, Some(&archive), "")
            .run()
            .is_err()
    );
    assert!(!archive.exists());

    let mut builder = cab::CabinetBuilder::new();
    builder
        .add_folder(cab::CompressionType::MsZip)
        .add_file("..\\outside");
    let mut cabinet = builder
        .build(fs::File::create_new(&archive).unwrap())
        .unwrap();
    cabinet
        .next_file()
        .unwrap()
        .unwrap()
        .write_all(b"bad")
        .unwrap();
    cabinet.finish().unwrap();
    let output = temp.path().join("out");
    assert!(
        job(Action::Extract, &archive, Some(&output), "")
            .run()
            .is_err()
    );
    assert!(!output.exists());
    assert!(!temp.path().join("outside").exists());
}

#[test]
fn compression_aliases_preserve_tar_semantics() {
    for (ext, format) in [
        ("TAR.ZSTD", Format::TarZst),
        ("tlz", Format::TarLzma),
        ("tar.br", Format::TarBr),
        ("tgz", Format::TarGz),
        ("tbz2", Format::TarBz2),
        ("txz", Format::TarXz),
        ("tzst", Format::TarZst),
    ] {
        assert_eq!(
            Format::from_path(Path::new(&format!("data.{ext}"))).unwrap(),
            format
        );
    }
}
