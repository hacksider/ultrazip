//! Optional local authenticator for BETLOG. A time-dependent code gates
//! access to a separate random secret kept outside the archive. Neither the
//! code nor the phone's TOTP seed is used as an archive encryption key.
#[cfg(windows)]
mod windows;

use anyhow::{Context, Result, ensure};
use data_encoding::BASE32_NOPAD;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
};
use totp_rs::{Builder, Totp};
use zeroize::Zeroizing;

#[cfg(windows)]
use windows::dpapi;

#[cfg(not(windows))]
fn dpapi(_bytes: &[u8], _protect: bool) -> Result<Zeroizing<Vec<u8>>> {
    anyhow::bail!("Authenticator profiles require Windows DPAPI")
}

const KEY: usize = 32;
const TOTAL: usize = KEY + 20;
const LIMIT: usize = 16384;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProfileId(pub(crate) [u8; 16]);

impl ProfileId {
    pub fn label(self) -> String {
        format!("BETLOG {}", &BASE32_NOPAD.encode(&self.0)[..8])
    }

    fn path(self, dir: &Path) -> PathBuf {
        dir.join(format!("{}.key", BASE32_NOPAD.encode(&self.0)))
    }
}

fn directory() -> Result<PathBuf> {
    ensure!(
        cfg!(windows),
        "Authenticator profiles require Windows DPAPI"
    );
    let root = PathBuf::from(std::env::var_os("LOCALAPPDATA").context("Missing LOCALAPPDATA")?);
    ensure!(root.is_absolute(), "Invalid local profile directory");
    Ok(root.join("UltraZip").join("Keys"))
}

fn load_default(dir: &Path) -> Result<Option<ProfileId>> {
    let path = dir.join("default");
    if !path.try_exists()? {
        return Ok(None);
    }
    let mut file = File::open(path)?;
    let mut id = [0; 16];
    file.read_exact(&mut id)?;
    ensure!(file.read(&mut [0])? == 0, "Invalid profile identifier");
    Ok(Some(ProfileId(id)))
}

/// The current profile for new archives. Older archives specify their own ID.
pub fn current() -> Result<Option<ProfileId>> {
    load_default(&directory()?)
}

/// Read the public profile identifier for a password prompt. The archive
/// engine always checks the full header again when it authenticates records.
pub fn required(path: &Path) -> Option<ProfileId> {
    let mut header = [0; 44];
    File::open(path).ok()?.read_exact(&mut header).ok()?;
    if crate::betlog::signature(&header[..8]) && header[8] == crate::betlog::PROTECTED {
        Some(ProfileId(header[28..44].try_into().ok()?))
    } else {
        None
    }
}

fn persist(path: &Path, data: &[u8]) -> Result<()> {
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().context("No profile directory")?)?;
    tmp.write_all(data)?;
    tmp.as_file().sync_all()?;
    tmp.persist(path)?;
    Ok(())
}

/// Sensitive enrollment data. Only the enrollment screen and recovery flow
/// expose the Base32 secrets, and only after an explicit user action.
pub struct Enrollment {
    data: Zeroizing<Vec<u8>>,
}

impl Enrollment {
    pub fn generate() -> Result<Self> {
        let mut data = Zeroizing::new(vec![0; TOTAL]);
        getrandom::fill(&mut data).context("Cannot generate a new authenticator profile")?;
        Ok(Self { data })
    }

    pub fn recover(text: &str) -> Result<Self> {
        ensure!(text.len() <= 160, "Invalid recovery key");
        let clean = Zeroizing::new(
            text.bytes()
                .filter(|b| !b.is_ascii_whitespace() && *b != b'-')
                .map(|b| b.to_ascii_uppercase())
                .collect::<Vec<_>>(),
        );
        let mut data = Zeroizing::new(
            BASE32_NOPAD
                .decode(&clean)
                .context("Invalid recovery key")?,
        );
        ensure!(
            data.len() == TOTAL + 4 && Sha256::digest(&data[..TOTAL])[..4] == data[TOTAL..],
            "Check the recovery key for missing or mistyped characters"
        );
        data.truncate(TOTAL);
        Ok(Self { data })
    }

    pub fn id(&self) -> ProfileId {
        let mut id = [0; 16];
        id.copy_from_slice(&Sha256::digest(&self.data)[..16]);
        ProfileId(id)
    }

    pub fn recovery_key(&self) -> Zeroizing<String> {
        let mut bytes = Zeroizing::new(Vec::with_capacity(TOTAL + 4));
        bytes.extend_from_slice(&self.data);
        bytes.extend_from_slice(&self.id().0[..4]);
        let encoded = Zeroizing::new(BASE32_NOPAD.encode(&bytes));
        let mut result = Zeroizing::new(String::with_capacity(108));
        for (index, c) in encoded.chars().enumerate() {
            if index != 0 && index.is_multiple_of(5) {
                result.push('-');
            }
            result.push(c);
        }
        result
    }

    fn totp(&self) -> Result<Totp> {
        Builder::new()
            .with_secret(self.data[KEY..].to_vec())
            .with_issuer(Some("UltraZip"))
            .with_account_name(self.id().label())
            .with_digits(6)
            .with_step_duration(30)
            .with_skew(1)
            .build()
            .map_err(|_| anyhow::anyhow!("Cannot initialize the authenticator"))
    }

    pub fn manual_key(&self) -> Zeroizing<String> {
        Zeroizing::new(BASE32_NOPAD.encode(&self.data[KEY..]))
    }

    pub fn provisioning_uri(&self) -> Result<Zeroizing<String>> {
        self.totp()?
            .to_url()
            .map(Zeroizing::new)
            .map_err(|_| anyhow::anyhow!("Cannot prepare the authenticator QR code"))
    }

    fn verify(&self, code: &str) -> Result<()> {
        ensure!(
            code.len() == 6
                && code.bytes().all(|c| c.is_ascii_digit())
                && self.totp()?.check_current(code).is_some(),
            "Invalid or expired authenticator code for {}. Check the device clocks and try again.",
            self.id().label()
        );
        Ok(())
    }

    fn save(&self, dir: &Path, code: &str) -> Result<()> {
        self.verify(code)?;
        let blob = dpapi(&self.data, true)?;
        fs::create_dir_all(dir)?;
        let id = self.id();
        persist(&id.path(dir), &blob)?;
        persist(&dir.join("default"), &id.0)
    }

    /// Confirm enrollment before updating the active profile. Keep all older
    /// profile files so restoring a second key cannot strand earlier backups.
    pub fn install(&self, code: &str) -> Result<()> {
        self.save(&directory()?, code)
    }
}

fn read_key(dir: &Path, id: ProfileId, code: &str) -> Result<Zeroizing<Vec<u8>>> {
    let mut blob = Vec::new();
    let file = File::open(id.path(dir)).with_context(|| {
        format!(
            "Restore the {} profile from its recovery key on this Windows account first",
            id.label()
        )
    })?;
    file.take(LIMIT as u64 + 1).read_to_end(&mut blob)?;
    ensure!(
        !blob.is_empty() && blob.len() <= LIMIT,
        "Invalid authenticator key file"
    );
    let profile = Enrollment {
        data: dpapi(&blob, false)?,
    };
    ensure!(
        profile.data.len() == TOTAL && profile.id() == id,
        "Wrong authenticator profile"
    );
    profile.verify(code)?;
    Ok(Zeroizing::new(profile.data[..KEY].to_vec()))
}

pub(crate) fn unlock(id: ProfileId, code: &str) -> Result<Zeroizing<Vec<u8>>> {
    read_key(&directory()?, id, code)
}
