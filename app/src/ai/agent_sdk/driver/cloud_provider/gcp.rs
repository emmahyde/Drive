use std::collections::HashMap;
use std::ffi::OsString;
use std::future::Future;
use std::pin::Pin;

use super::{CloudProvider, CloudProviderSetupError, Result};
use crate::ai::cloud_environments::GcpProviderConfig;

pub(crate) struct GcpCloudProvider;

impl GcpCloudProvider {
    const PROVIDER_NAME: &'static str = "gcp";

    pub fn new(_config: &GcpProviderConfig, _run_id: &str) -> Result<Self> {
        Err(CloudProviderSetupError::new(
            Self::PROVIDER_NAME,
            anyhow::anyhow!("GCP cloud provider not supported in Drive"),
        ))
    }
}

// new() always errors, so these methods are unreachable — kept to satisfy the trait bound.
impl CloudProvider for GcpCloudProvider {
    fn env_vars(&self) -> Result<HashMap<OsString, OsString>> {
        Err(CloudProviderSetupError::new(
            Self::PROVIDER_NAME,
            anyhow::anyhow!("GCP cloud provider not supported in Drive"),
        ))
    }

    fn cleanup(self: Box<Self>) -> Pin<Box<dyn Future<Output = Result<()>> + Send>> {
        Box::pin(async { Ok(()) })
    }
}
