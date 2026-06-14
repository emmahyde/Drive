use std::collections::HashMap;
use std::ffi::OsString;
use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

use anyhow::Context;
use tempfile::{Builder, NamedTempFile};
use warpui::ModelSpawner;

use super::super::terminal::TerminalDriver;
use super::{CloudProvider, CloudProviderSetupError, Result};
use crate::ai::cloud_environments::AwsProviderConfig;

/// Default duration for OIDC identity tokens issued for cloud provider auth.
/// The AWS CLI doesn't offer a mechanism for refreshing web identity tokens, so we
/// set this to the current maximum task duration.
const IDENTITY_TOKEN_DURATION: Duration = Duration::from_hours(3);

/// AWS STS audience for Warp Oz OIDC federation.
const AWS_AUDIENCE: &str = "sts.amazonaws.com";

/// Stub — GCP OIDC federation for AWS is not supported in Drive.
fn aws_role_session_name(run_id: &str) -> String {
    format!("drive-aws-{run_id}")
}

/// Provides AWS Web Identity credentials for the agent session.
pub(crate) struct AwsCloudProvider {
    /// ARN of the role to assume.
    role_arn: String,
    session_name: String,
    /// File containing the OIDC token that the AWS CLI will use to assume the role.
    token_file: NamedTempFile,
}

impl AwsCloudProvider {
    const PROVIDER_NAME: &'static str = "aws";

    pub fn new(config: &AwsProviderConfig, run_id: &str) -> Result<Self> {
        // The `tempfile` crate defaults to creating temporary files with user-only permissions.
        let token_file = Builder::new()
            .prefix(&format!("oz_aws_oidc_{run_id}_"))
            .suffix(".token")
            .tempfile()
            .context("Failed to create temporary AWS OIDC token file")
            .map_err(|error| CloudProviderSetupError::new(Self::PROVIDER_NAME, error))?;

        Ok(Self {
            role_arn: config.role_arn.clone(),
            session_name: aws_role_session_name(run_id),
            token_file,
        })
    }
}

impl CloudProvider for AwsCloudProvider {
    fn env_vars(&self) -> Result<HashMap<OsString, OsString>> {
        // Set variables that the AWS CLI and SDKs check for assuming a role with web identity:
        // https://docs.aws.amazon.com/cli/latest/userguide/cli-configure-role.html#cli-configure-role-oidc
        let mut vars = HashMap::new();
        vars.insert(
            OsString::from("AWS_ROLE_ARN"),
            OsString::from(&self.role_arn),
        );
        vars.insert(
            OsString::from("AWS_ROLE_SESSION_NAME"),
            OsString::from(&self.session_name),
        );
        vars.insert(
            OsString::from("AWS_WEB_IDENTITY_TOKEN_FILE"),
            self.token_file.path().as_os_str().to_owned(),
        );
        Ok(vars)
    }

    fn setup(
        &mut self,
        spawner: ModelSpawner<TerminalDriver>,
    ) -> Pin<Box<dyn Future<Output = Result<()>> + Send + '_>> {
        let _ = spawner;
        Box::pin(async {
            Err(CloudProviderSetupError::new(
                Self::PROVIDER_NAME,
                anyhow::anyhow!("AWS cloud provider via GCP OIDC federation is not supported in Drive"),
            ))
        })
    }

    fn cleanup(self: Box<Self>) -> Pin<Box<dyn Future<Output = Result<()>> + Send>> {
        Box::pin(async move {
            let Self { token_file, .. } = *self;
            token_file
                .close()
                .context("Failed to remove AWS OIDC token file")
                .map_err(|err| CloudProviderSetupError::new(Self::PROVIDER_NAME, err))
        })
    }
}
