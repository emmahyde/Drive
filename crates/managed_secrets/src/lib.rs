mod envelope;
mod gcp;
pub(crate) mod local_client;
pub(crate) mod local_store;
mod manager;
mod secret_value;
pub mod types;

pub use envelope::{UploadKey, init as init_envelope};
pub use gcp::{
    GcpCredentials, GcpFederationConfig, GcpWorkloadIdentityFederationError,
    GcpWorkloadIdentityFederationToken, PrepareGcpCredentialsError, TaskIdentityToken,
};
pub use local_store::StoreKey;
pub use manager::LocalSecretManager;
pub use secret_value::ManagedSecretValue;
pub use types::SecretType;
