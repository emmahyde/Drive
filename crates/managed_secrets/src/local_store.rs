use std::collections::HashMap;
use std::path::{Path, PathBuf};

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::aead::rand_core::RngCore as _;
use aes_gcm::aead::OsRng;
use aes_gcm::{Aes256Gcm, Key, Nonce};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::secret_value::ManagedSecretValue;

pub type StoreKey = [u8; 32];

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("serialization error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("decryption failed (wrong key or corrupted store)")]
    Decrypt(#[source] aes_gcm::Error),
    #[error("encryption failed")]
    Encrypt(#[source] aes_gcm::Error),
    #[error("secret not found: {0}")]
    NotFound(String),
    #[error("mutex poisoned — lock was held by a panicking thread")]
    Poisoned,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct SecretEntry {
    pub(crate) value: ManagedSecretValue,
    pub(crate) description: Option<String>,
    /// RFC 3339 creation timestamp.
    pub(crate) created_at: String,
    /// RFC 3339 last-updated timestamp.
    pub(crate) updated_at: String,
}

#[derive(Debug, Serialize, Deserialize, Default)]
struct StoreContents {
    entries: HashMap<String, SecretEntry>,
}

/// Wire format: `nonce (12 bytes) || AES-256-GCM ciphertext`.
const NONCE_LEN: usize = 12;
#[derive(Debug)]
pub(crate) struct LocalSecretsStore {
    path: PathBuf,
    key: Zeroizing<StoreKey>,
    contents: StoreContents,
}

impl LocalSecretsStore {
    pub fn generate_key() -> StoreKey {
        let mut key = [0u8; 32];
        OsRng.fill_bytes(&mut key);
        key
    }

    /// Opens or lazily creates the store; a missing file is not written until the first mutation. Wrong key → `StoreError::Decrypt`.
    pub fn open(path: impl AsRef<Path>, key: StoreKey) -> Result<Self, StoreError> {
        let path = path.as_ref().to_path_buf();
        let contents = if path.exists() {
            let ciphertext = std::fs::read(&path)?;
            decrypt(&ciphertext, &key)?
        } else {
            StoreContents::default()
        };
        Ok(Self {
            path,
            key: Zeroizing::new(key),
            contents,
        })
    }

    pub fn list(&self) -> Result<Vec<String>, StoreError> {
        Ok(self.contents.entries.keys().cloned().collect())
    }

    pub fn get(&self, name: &str) -> Result<Option<&SecretEntry>, StoreError> {
        Ok(self.contents.entries.get(name))
    }

    pub(crate) fn entries(&self) -> impl Iterator<Item = (&str, &SecretEntry)> {
        self.contents.entries.iter().map(|(k, v)| (k.as_str(), v))
    }

    /// Overwrites any existing entry with the same name.
    pub fn insert(
        &mut self,
        name: String,
        value: ManagedSecretValue,
        description: Option<String>,
    ) -> Result<(), StoreError> {
        let now = now_rfc3339();
        self.contents.entries.insert(
            name,
            SecretEntry {
                value,
                description,
                created_at: now.clone(),
                updated_at: now,
            },
        );
        self.flush()
    }

    /// Returns `StoreError::NotFound` if the name is absent.
    pub fn remove(&mut self, name: &str) -> Result<(), StoreError> {
        if self.contents.entries.remove(name).is_none() {
            return Err(StoreError::NotFound(name.to_owned()));
        }
        self.flush()
    }

    /// `new_value = None` preserves the current value; absent name → `StoreError::NotFound`.
    pub fn update(
        &mut self,
        name: &str,
        new_value: Option<ManagedSecretValue>,
        new_description: Option<String>,
    ) -> Result<(), StoreError> {
        let entry = self
            .contents
            .entries
            .get_mut(name)
            .ok_or_else(|| StoreError::NotFound(name.to_owned()))?;
        if let Some(v) = new_value {
            entry.value = v;
        }
        if let Some(d) = new_description {
            entry.description = Some(d);
        }
        entry.updated_at = now_rfc3339();
        self.flush()
    }

    fn flush(&self) -> Result<(), StoreError> {
        use std::io::Write as _;

        let plaintext = Zeroizing::new(serde_json::to_vec(&self.contents)?);
        let ciphertext = encrypt(&*plaintext, &self.key)?;

        let parent = self.path.parent().unwrap_or_else(|| std::path::Path::new("."));
        let mut tmp = tempfile::NamedTempFile::new_in(parent)?;

        // Permissions must be set before write_all so key material is never visible at 0644.
        #[cfg(unix)]
        {
            let mut perms = tmp.as_file().metadata()?.permissions();
            use std::os::unix::fs::PermissionsExt as _;
            perms.set_mode(0o600);
            tmp.as_file().set_permissions(perms)?;
        }

        tmp.write_all(&ciphertext)?;
        tmp.persist(&self.path).map_err(|e| StoreError::Io(e.error))?;
        Ok(())
    }
}

fn encrypt(plaintext: &[u8], key: &[u8; 32]) -> Result<Vec<u8>, StoreError> {
    let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(key));
    let mut nonce_bytes = [0u8; NONCE_LEN];
    OsRng.fill_bytes(&mut nonce_bytes);
    let nonce = Nonce::from_slice(&nonce_bytes);
    let ciphertext = cipher
        .encrypt(nonce, plaintext)
        .map_err(StoreError::Encrypt)?;
    let mut out = Vec::with_capacity(NONCE_LEN + ciphertext.len());
    out.extend_from_slice(&nonce_bytes);
    out.extend_from_slice(&ciphertext);
    Ok(out)
}

fn decrypt(data: &[u8], key: &[u8; 32]) -> Result<StoreContents, StoreError> {
    if data.len() < NONCE_LEN {
        return Err(StoreError::Decrypt(aes_gcm::Error));
    }
    let (nonce_bytes, ciphertext) = data.split_at(NONCE_LEN);
    let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(key));
    let nonce = Nonce::from_slice(nonce_bytes);
    let plaintext = cipher
        .decrypt(nonce, ciphertext)
        .map_err(StoreError::Decrypt)?;
    let contents: StoreContents = serde_json::from_slice(&plaintext)?;
    Ok(contents)
}

fn now_rfc3339() -> String {
    chrono::Utc::now().to_rfc3339()
}

#[cfg(test)]
#[path = "local_store_tests.rs"]
mod tests;
