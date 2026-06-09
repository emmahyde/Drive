use std::collections::HashMap;
use std::future::Future;
use std::path::PathBuf;
use std::sync::Arc;

use crate::local_client::LocalSecretsClient;
use crate::local_store::StoreKey;
use crate::secret_value::ManagedSecretValue;

/// Async wrappers over a synchronous store; safe to share via `Arc`.
pub struct LocalSecretManager {
    client: Arc<LocalSecretsClient>,
}

impl LocalSecretManager {
    pub fn new(path: PathBuf, key: StoreKey) -> anyhow::Result<Self> {
        let client = LocalSecretsClient::new(path, key)?;
        Ok(Self {
            client: Arc::new(client),
        })
    }

    pub fn insert(
        &self,
        name: String,
        value: ManagedSecretValue,
        description: Option<String>,
    ) -> impl Future<Output = anyhow::Result<()>> + use<> {
        let client = self.client.clone();
        async move {
            client.insert(name, value, description)?;
            Ok(())
        }
    }

    pub fn remove(&self, name: String) -> impl Future<Output = anyhow::Result<()>> + use<> {
        let client = self.client.clone();
        async move {
            client.remove(&name)?;
            Ok(())
        }
    }

    pub fn update(
        &self,
        name: String,
        value: Option<ManagedSecretValue>,
        description: Option<String>,
    ) -> impl Future<Output = anyhow::Result<()>> + use<> {
        let client = self.client.clone();
        async move {
            client.update(&name, value, description)?;
            Ok(())
        }
    }

    pub fn list(&self) -> impl Future<Output = anyhow::Result<Vec<String>>> + use<> {
        let client = self.client.clone();
        async move { Ok(client.list()?) }
    }

    pub fn get_all(
        &self,
    ) -> impl Future<Output = anyhow::Result<HashMap<String, ManagedSecretValue>>> + use<> {
        let client = self.client.clone();
        async move { Ok(client.get_all()?) }
    }

    pub fn get_one(
        &self,
        name: String,
    ) -> impl Future<Output = anyhow::Result<Option<ManagedSecretValue>>> + use<> {
        let client = self.client.clone();
        async move { Ok(client.get_one(&name)?) }
    }
}
