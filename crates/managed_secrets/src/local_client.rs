use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;

use crate::local_store::{LocalSecretsStore, StoreError, StoreKey};
use crate::secret_value::ManagedSecretValue;

/// Thread-safe via an internal `Mutex`; all mutations serialize through it.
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

    pub fn insert(
        &self,
        name: String,
        value: ManagedSecretValue,
        description: Option<String>,
    ) -> Result<(), StoreError> {
        self.store.lock().unwrap().insert(name, value, description)
    }

    pub fn remove(&self, name: &str) -> Result<(), StoreError> {
        self.store.lock().unwrap().remove(name)
    }

    pub fn update(
        &self,
        name: &str,
        new_value: Option<ManagedSecretValue>,
        new_description: Option<String>,
    ) -> Result<(), StoreError> {
        self.store
            .lock()
            .unwrap()
            .update(name, new_value, new_description)
    }

    pub fn list(&self) -> Result<Vec<String>, StoreError> {
        self.store.lock().unwrap().list()
    }

    pub fn get_all(&self) -> Result<HashMap<String, ManagedSecretValue>, StoreError> {
        let store = self.store.lock().unwrap();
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
        let store = self.store.lock().unwrap();
        Ok(store.get(name)?.map(|e| e.value.clone()))
    }
}
