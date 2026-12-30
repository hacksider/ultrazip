use super::*;
use aes_gcm::{Aes256Gcm, KeyInit, Nonce, aead::AeadInPlace};
use argon2::{Algorithm, Argon2, Params, Version};
use xxhash_rust::xxh3::xxh3_64_with_seed;

// Independent authenticated records allow parallel work without sharing
// cipher state. A fresh random salt derives a new key for each archive.
// Sequence 0 protects the manifest. The payload sequence starts at 1.
pub(super) struct Records {
    cipher: Option<Box<Aes256Gcm>>,
    prefix: [u8; PREFIX],
}

impl Records {
    pub fn block_size(&self) -> usize {
        if &self.prefix[..8] == SOLID_MAGIC {
            SOLID_BLOCK
        } else {
            BLOCK
        }
    }

    pub fn new(job: &Job, prefix: [u8; PREFIX]) -> Result<Self> {
        ensure!(
            job.authenticator.is_none() || prefix[8] == PROTECTED,
            "This BETLOG archive does not use an authenticator"
        );
        let cipher = if prefix[8] & ENCRYPTED != 0 {
            let password = job
                .secret()
                .context(PasswordError("Password required to open BETLOG"))?;
            let mut key = Zeroizing::new([0_u8; 32]);
            let params =
                Params::new(64 * 1024, 3, 4, Some(32)).map_err(|e| anyhow::anyhow!("{e}"))?;
            let external;
            let derivation = if prefix[8] == PROTECTED {
                let profile = auth::ProfileId(prefix[28..44].try_into()?);
                let code = job.authenticator.as_ref().with_context(|| {
                    format!("Authenticator code required for {}. Use --authenticator with your password.", profile.label())
                })?;
                external = auth::unlock(profile, code)?;
                Argon2::new_with_secret(&external, Algorithm::Argon2id, Version::V0x13, params)
                    .map_err(|_| anyhow::anyhow!("Cannot use the authenticator key"))?
            } else {
                Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
            };
            derivation
                .hash_password_into(password.as_bytes(), &prefix[12..28], key.as_mut())
                .map_err(|e| anyhow::anyhow!("Key derivation failed: {e}"))?;
            Some(Box::new(Aes256Gcm::new((&*key).into())))
        } else {
            None
        };
        Ok(Self { cipher, prefix })
    }

    fn nonce(id: u64) -> Nonce<aes_gcm::aead::consts::U12> {
        let mut nonce = Nonce::default();
        nonce[4..].copy_from_slice(&id.to_be_bytes());
        nonce
    }

    pub fn seal(&self, id: u64, data: &mut Vec<u8>) -> Result<()> {
        if let Some(cipher) = &self.cipher {
            cipher
                .encrypt_in_place(&Self::nonce(id), &self.prefix, data)
                .map_err(|_| anyhow::anyhow!("Cannot encrypt BETLOG record"))?;
        } else if id == 0 {
            let checksum = xxh3_64_with_seed(data, xxh3_64(&self.prefix));
            data.extend(checksum.to_le_bytes());
        }
        Ok(())
    }

    pub fn open(&self, id: u64, data: &mut Vec<u8>) -> Result<()> {
        if let Some(cipher) = &self.cipher {
            cipher
                .decrypt_in_place(&Self::nonce(id), &self.prefix, data)
                .map_err(|_| {
                    let msg = "Incorrect password or damaged BETLOG record";
                    if id == 0 {
                        anyhow::Error::msg(PasswordError(msg))
                    } else {
                        // The password already opened the directory.
                        anyhow::Error::msg(msg)
                    }
                })?;
        } else if id == 0 {
            let checksum = take_hash(data)?;
            ensure!(
                xxh3_64_with_seed(data, xxh3_64(&self.prefix)) == checksum,
                "Invalid BETLOG directory checksum"
            );
        }
        Ok(())
    }
}
