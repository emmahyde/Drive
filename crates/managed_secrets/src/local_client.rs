use std::collections::HashMap;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use crate::local_store::{LocalSecretsStore, StoreError, StoreKey};
use crate::secret_value::ManagedSecretValue;

/// Thread-safe via an internal `Mutex`; all mutations serialize through it.
///
/// NOTE: uses `std::sync::Mutex` (not `tokio::sync::Mutex`). The async futures
/// in `LocalSecretManager` hold no `MutexGuard` across an await point, so single-
/// threaded usage is safe. If promoted to a multi-threaded tokio runtime, switch to
/// `tokio::sync::Mutex` and make the methods async.
pub struct LocalSecretsClient {
    store: Mutex<LocalSecretsStore>,
}

impl LocalSecretsClient {
    pub fn new(path: impl AsRef<Path>, key: StoreKey) -> Result<Self, StoreError> {
        let store = LocalSecretsStore::open(path, key)?;
        Ok(Self {
            store: Mutex::new(store),
        })
    }

    /// Acquires the store lock; recovers from mutex poison rather than panicking.
    fn lock_store(&self) -> Result<MutexGuard<'_, LocalSecretsStore>, StoreError> {
        Ok(self
            .store
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()))
    }

    pub fn insert(
        &self,
        name: String,
        value: ManagedSecretValue,
        description: Option<String>,
    ) -> Result<(), StoreError> {
        self.lock_store()?.insert(name, value, description)
    }

    pub fn remove(&self, name: &str) -> Result<(), StoreError> {
        self.lock_store()?.remove(name)
    }

    pub fn update(
        &self,
        name: &str,
        new_value: Option<ManagedSecretValue>,
        new_description: Option<String>,
    ) -> Result<(), StoreError> {
        self.lock_store()?.update(name, new_value, new_description)
    }

    pub fn list(&self) -> Result<Vec<String>, StoreError> {
        self.lock_store()?.list()
    }

    pub fn get_all(&self) -> Result<HashMap<String, ManagedSecretValue>, StoreError> {
        let store = self.lock_store()?;
        let names = store.list()?;
        let mut out = HashMap::with_capacity(names.len());
        for name in names {
            if let Some(entry) = store.get(&name)? {
                out.insert(name, entry.value.clone());
            }
        }
        Ok(out)
    }

    pub fn get_one(&self, name: &str) -> Result<Option<ManagedSecretValue>, StoreError> {
        let store = self.lock_store()?;
        Ok(store.get(name)?.map(|e| e.value.clone()))
    }
}
