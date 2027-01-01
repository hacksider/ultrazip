use totp_rs::Totp;
use ultrazip::auth::Enrollment;

#[test]
fn setup_data_round_trips_with_independent_totp_parser() {
    let enrollment = Enrollment::generate().unwrap();
    let uri = enrollment.provisioning_uri().unwrap();
    let phone = Totp::from_url(uri.as_str()).unwrap();
    assert_eq!(phone.issuer(), Some("UltraZip"));
    assert!(phone.secret().to_base32() == enrollment.manual_key().as_str());
    let recovery = enrollment.recovery_key();
    let restored = Enrollment::recover(&recovery.to_lowercase().replace('-', " ")).unwrap();
    assert_eq!(enrollment.id(), restored.id());
    assert!(restored.provisioning_uri().unwrap().as_str() == uri.as_str());
    let mut broken = recovery.as_bytes().to_vec();
    broken[3] = if broken[3] == b'Q' { b'W' } else { b'Q' };
    assert!(Enrollment::recover(std::str::from_utf8(&broken).unwrap()).is_err());
    assert!(Enrollment::recover(&recovery[1..]).is_err());
}

#[cfg(windows)]
#[test]
fn isolated_windows_profile_round_trip() {
    use std::{
        fs,
        io::Write,
        path::PathBuf,
        process::{Command, Stdio},
    };
    use ultrazip::auth;

    // Run provisioning in a child with its own LOCALAPPDATA. Never touch a
    // developer's real profiles or mutate the test harness environment.
    if std::env::var_os("ULTRAZIP_TEST_AUTH_CHILD").is_none() {
        let dir = tempfile::tempdir().unwrap();
        let result = Command::new(std::env::current_exe().unwrap())
            .current_dir(dir.path())
            .env("ULTRAZIP_TEST_AUTH_CHILD", dir.path())
            .env("LOCALAPPDATA", dir.path())
            .args([
                "--exact",
                "isolated_windows_profile_round_trip",
                "--nocapture",
            ])
            .status()
            .unwrap();
        assert!(result.success());
        assert!(dir.path().join("UltraZip/Keys/default").is_file());
        return;
    }

    let root = PathBuf::from(std::env::var_os("ULTRAZIP_TEST_AUTH_CHILD").unwrap());
    assert_eq!(
        std::env::current_dir().unwrap().canonicalize().unwrap(),
        root.canonicalize().unwrap()
    );
    assert_eq!(std::env::var_os("LOCALAPPDATA").unwrap(), root.as_os_str());
    let exec = |args: &[&str], input: &str, success: bool| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_ultrazip"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .args(args)
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        let output = child.wait_with_output().unwrap();
        assert_eq!(
            output.status.success(),
            success,
            "{args:?} {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(!String::from_utf8_lossy(&output.stdout).contains("test-password"));
        assert!(!String::from_utf8_lossy(&output.stderr).contains("test-password"));
    };
    assert!(auth::current().unwrap().is_none());
    let enrollment = Enrollment::generate().unwrap();
    let recovery = enrollment.recovery_key();
    let phone = Totp::from_url(enrollment.provisioning_uri().unwrap().as_str()).unwrap();
    let code = || phone.generate_current().to_string();
    let input = || format!("test-password\n{}\n", code());
    assert!(enrollment.install("wrong").is_err());
    assert!(auth::current().unwrap().is_none());
    enrollment.install(&code()).unwrap();
    assert_eq!(auth::current().unwrap(), Some(enrollment.id()));
    exec(&["auth", "status"], "", true);
    fs::write("file", b"protected payload").unwrap();
    let create = [
        "create",
        "archive.betlog",
        "file",
        "--authenticator",
        "--password-stdin",
    ];
    exec(&create, "test-password\n", false);
    exec(&create, &input(), true);
    exec(
        &[
            "create",
            "solid.betlog",
            "file",
            "--solid",
            "--authenticator",
            "--password-stdin",
        ],
        &input(),
        true,
    );
    assert_eq!(
        auth::required(&root.join("solid.betlog")),
        Some(enrollment.id())
    );
    for name in ["archive.betlog", "solid.betlog"] {
        use ultrazip::{Action, BetlogReader, Job};
        let mut job = Job::new(Action::Mount, vec![root.join(name)], None);
        job.password.push_str("test-password");
        assert!(BetlogReader::open(&job).is_err());
        job.authenticator = Some(code().into());
        let mounted = BetlogReader::open(&job).unwrap();
        let mut buffer = [0; 7];
        assert_eq!(mounted.read_at(0, 10, &mut buffer).unwrap(), 7);
        assert_eq!(&buffer, b"payload");
    }
    exec(
        &[
            "test",
            "solid.betlog",
            "--authenticator",
            "--password-stdin",
        ],
        &input(),
        true,
    );
    assert_eq!(
        auth::required(root.join("archive.betlog").as_path()),
        Some(enrollment.id())
    );
    exec(
        &["test", "archive.betlog", "--password-stdin"],
        "test-password\n",
        false,
    );
    exec(
        &[
            "list",
            "archive.betlog",
            "--authenticator",
            "--password-stdin",
        ],
        &input(),
        true,
    );
    exec(
        &[
            "create",
            "no.zip",
            "file",
            "--authenticator",
            "--password-stdin",
        ],
        &input(),
        false,
    );
    let extract = [
        "extract",
        "archive.betlog",
        "-o",
        "out",
        "--authenticator",
        "--password-stdin",
    ];
    exec(&extract, "test-password\nxyz\n", false);
    exec(&extract, &format!("different\n{}\n", code()), false);
    assert!(!root.join("out").exists());

    // Changing the default retains old archives. Moving to a fresh key
    // directory requires the saved recovery key, not just a valid code.
    let other = Enrollment::generate().unwrap();
    let other_phone = Totp::from_url(other.provisioning_uri().unwrap().as_str()).unwrap();
    other
        .install(&other_phone.generate_current().to_string())
        .unwrap();
    assert_eq!(auth::current().unwrap(), Some(other.id()));
    exec(
        &[
            "test",
            "archive.betlog",
            "--authenticator",
            "--password-stdin",
        ],
        &input(),
        true,
    );
    fs::rename(root.join("UltraZip/Keys"), root.join("previous-keys")).unwrap();
    exec(&extract, &input(), false);
    assert!(!root.join("out").exists());
    Enrollment::recover(&recovery)
        .unwrap()
        .install(&code())
        .unwrap();
    exec(&extract, &input(), true);
    assert_eq!(fs::read("out/file").unwrap(), b"protected payload");
}
