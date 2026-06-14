//! Noop client impls for the local-only build; cloud calls return errors. See ADR-0002 (zero-egress).

use std::sync::Arc;

use anyhow::Result;
use async_trait::async_trait;
use warp_graphql::mutations::create_simple_integration::CreateSimpleIntegrationOutput;
use warp_graphql::queries::get_integrations_using_environment::GetIntegrationsUsingEnvironmentOutput;
use warp_graphql::queries::get_oauth_connect_tx_status::OauthConnectTxStatus;
use warp_graphql::queries::get_simple_integrations::SimpleIntegrationsOutput;
use warp_graphql::queries::suggest_cloud_environment_image::SuggestCloudEnvironmentImageResult;
use warp_graphql::queries::user_github_info::UserGithubInfoResult;
use warp_graphql::queries::user_repo_auth_status::UserRepoAuthStatusOutput;

use super::harness_support::{
    ResolvePromptRequest, ResolvedHarnessPrompt, ReportArtifactResponse, SnapshotUploadRequest,
    UploadTarget, HarnessSupportClient,
};
use super::integrations::IntegrationsClient;
use super::team::TeamClient;
use super::workspace::WorkspaceClient;
use crate::ai::agent::conversation::AIConversationId;
use crate::ai::artifacts::Artifact;
use crate::auth::UserUid;
use crate::cloud_object::CloudObjectEventEntrypoint;
use crate::server::ids::ServerId;
use crate::workspaces::team::{DiscoverableTeam, MembershipRole};
use crate::workspaces::user_workspaces::{
    CreateTeamResponse, WorkspacesMetadataResponse, WorkspacesMetadataWithPricing,
};
use crate::workspaces::workspace::AiOverages;

// ---------------------------------------------------------------------------
// WorkspaceClient
// ---------------------------------------------------------------------------

pub struct NoopWorkspaceClient;

#[cfg_attr(not(target_family = "wasm"), async_trait)]
#[cfg_attr(target_family = "wasm", async_trait(?Send))]
impl WorkspaceClient for NoopWorkspaceClient {
    async fn generate_stripe_billing_portal_link(&self, _team_uid: ServerId) -> Result<String> {
        Err(anyhow::anyhow!(
            "local-only build: generate_stripe_billing_portal_link is unavailable (cloud feature removed)"
        ))
    }

    async fn update_usage_based_pricing_settings(
        &self,
        _team_uid: ServerId,
        _usage_based_pricing_enabled: bool,
        _max_monthly_spend_cents: Option<u32>,
    ) -> Result<WorkspacesMetadataResponse> {
        Err(anyhow::anyhow!(
            "local-only build: update_usage_based_pricing_settings is unavailable (cloud feature removed)"
        ))
    }

    async fn refresh_ai_overages(&self) -> Result<AiOverages> {
        Err(anyhow::anyhow!(
            "local-only build: refresh_ai_overages is unavailable (cloud feature removed)"
        ))
    }

    async fn purchase_addon_credits(
        &self,
        _team_uid: ServerId,
        _credits: i32,
    ) -> Result<WorkspacesMetadataResponse> {
        Err(anyhow::anyhow!(
            "local-only build: purchase_addon_credits is unavailable (cloud feature removed)"
        ))
    }

    async fn update_addon_credits_settings(
        &self,
        _team_uid: ServerId,
        _auto_reload_enabled: Option<bool>,
        _max_monthly_spend_cents: Option<i32>,
        _selected_auto_reload_credit_denomination: Option<i32>,
    ) -> Result<WorkspacesMetadataResponse> {
        Err(anyhow::anyhow!(
            "local-only build: update_addon_credits_settings is unavailable (cloud feature removed)"
        ))
    }
}

// ---------------------------------------------------------------------------
// TeamClient
// ---------------------------------------------------------------------------

pub struct NoopTeamClient;

#[cfg_attr(not(target_family = "wasm"), async_trait)]
#[cfg_attr(target_family = "wasm", async_trait(?Send))]
impl TeamClient for NoopTeamClient {
    async fn workspaces_metadata(&self) -> Result<WorkspacesMetadataWithPricing> {
        Err(anyhow::anyhow!(
            "local-only build: workspaces_metadata is unavailable (cloud feature removed)"
        ))
    }

    async fn add_invite_link_domain_restriction(
        &self,
        _team_uid: ServerId,
        _domain: String,
    ) -> Result<WorkspacesMetadataWithPricing> {
        Err(anyhow::anyhow!(
            "local-only build: add_invite_link_domain_restriction is unavailable (cloud feature removed)"
        ))
    }

    async fn delete_invite_link_domain_restriction(
        &self,
        _team_uid: ServerId,
        _domain_uid: ServerId,
    ) -> Result<WorkspacesMetadataWithPricing> {
        Err(anyhow::anyhow!(
            "local-only build: delete_invite_link_domain_restriction is unavailable (cloud feature removed)"
        ))
    }

    async fn create_team(
        &self,
        _name: String,
        _entrypoint: CloudObjectEventEntrypoint,
        _discoverable: Option<bool>,
    ) -> Result<CreateTeamResponse> {
        Err(anyhow::anyhow!(
            "local-only build: create_team is unavailable (cloud feature removed)"
        ))
    }

    async fn remove_user_from_team(
        &self,
        _user_uid: UserUid,
        _team_uid: ServerId,
        _entrypoint: CloudObjectEventEntrypoint,
    ) -> Result<WorkspacesMetadataWithPricing> {
        Err(anyhow::anyhow!(
            "local-only build: remove_user_from_team is unavailable (cloud feature removed)"
        ))
    }

    async fn leave_team(
        &self,
        _user_uid: UserUid,
        _team_uid: ServerId,
        _entrypoint: CloudObjectEventEntrypoint,
    ) -> Result<WorkspacesMetadataWithPricing> {
        Err(anyhow::anyhow!(
            "local-only build: leave_team is unavailable (cloud feature removed)"
        ))
    }

    async fn join_team_with_team_discovery(
        &self,
        _team_uid: ServerId,
    ) -> Result<WorkspacesMetadataWithPricing> {
        Err(anyhow::anyhow!(
            "local-only build: join_team_with_team_discovery is unavailable (cloud feature removed)"
        ))
    }

    async fn send_team_invite_email(
        &self,
        _team_uid: ServerId,
        _email: String,
    ) -> Result<WorkspacesMetadataWithPricing> {
        Err(anyhow::anyhow!(
            "local-only build: send_team_invite_email is unavailable (cloud feature removed)"
        ))
    }

    async fn delete_team_invite(
        &self,
        _team_uid: ServerId,
        _email: String,
    ) -> Result<WorkspacesMetadataWithPricing> {
        Err(anyhow::anyhow!(
            "local-only build: delete_team_invite is unavailable (cloud feature removed)"
        ))
    }

    async fn get_discoverable_teams(&self) -> Result<Vec<DiscoverableTeam>> {
        Err(anyhow::anyhow!(
            "local-only build: get_discoverable_teams is unavailable (cloud feature removed)"
        ))
    }

    async fn rename_team(
        &self,
        _new_name: String,
        _team_uid: ServerId,
    ) -> Result<WorkspacesMetadataWithPricing> {
        Err(anyhow::anyhow!(
            "local-only build: rename_team is unavailable (cloud feature removed)"
        ))
    }

    async fn reset_invite_links(
        &self,
        _team_uid: ServerId,
    ) -> Result<WorkspacesMetadataWithPricing> {
        Err(anyhow::anyhow!(
            "local-only build: reset_invite_links is unavailable (cloud feature removed)"
        ))
    }

    async fn set_is_invite_link_enabled(
        &self,
        _team_uid: ServerId,
        _new_value: bool,
    ) -> Result<WorkspacesMetadataWithPricing> {
        Err(anyhow::anyhow!(
            "local-only build: set_is_invite_link_enabled is unavailable (cloud feature removed)"
        ))
    }

    async fn set_team_discoverability(
        &self,
        _team_uid: ServerId,
        _discoverable: bool,
    ) -> Result<WorkspacesMetadataWithPricing> {
        Err(anyhow::anyhow!(
            "local-only build: set_team_discoverability is unavailable (cloud feature removed)"
        ))
    }

    async fn transfer_team_ownership(
        &self,
        _new_owner_email: String,
    ) -> Result<WorkspacesMetadataWithPricing> {
        Err(anyhow::anyhow!(
            "local-only build: transfer_team_ownership is unavailable (cloud feature removed)"
        ))
    }

    async fn set_team_member_role(
        &self,
        _user_uid: UserUid,
        _team_uid: ServerId,
        _role: MembershipRole,
    ) -> Result<WorkspacesMetadataWithPricing> {
        Err(anyhow::anyhow!(
            "local-only build: set_team_member_role is unavailable (cloud feature removed)"
        ))
    }
}

// ---------------------------------------------------------------------------
// IntegrationsClient
// ---------------------------------------------------------------------------

pub struct NoopIntegrationsClient;

// IntegrationsClientBounds is satisfied automatically by blanket impls in
// integrations.rs:
//   non-wasm: impl<T: 'static + Send + Sync> IntegrationsClientBounds for T {}
//   wasm:     impl<T: 'static>               IntegrationsClientBounds for T {}
// NoopIntegrationsClient is 'static + Send + Sync (unit struct), so no
// explicit impl is needed or allowed here.

#[cfg_attr(target_family = "wasm", allow(dead_code))]
#[cfg_attr(target_family = "wasm", async_trait(?Send))]
#[cfg_attr(not(target_family = "wasm"), async_trait)]
impl IntegrationsClient for NoopIntegrationsClient {
    async fn check_user_repo_auth_status(
        &self,
        _repos: Vec<(String, String)>,
    ) -> Result<UserRepoAuthStatusOutput> {
        Err(anyhow::anyhow!(
            "local-only build: check_user_repo_auth_status is unavailable (cloud feature removed)"
        ))
    }

    #[allow(clippy::too_many_arguments)]
    async fn create_or_update_simple_integration(
        &self,
        _integration_type: String,
        _is_update: bool,
        _environment_uid: Option<String>,
        _base_prompt: Option<String>,
        _model_id: Option<String>,
        _mcp_servers_json: Option<String>,
        _remove_mcp_server_names: Option<Vec<String>>,
        _worker_host: Option<String>,
        _enabled: bool,
    ) -> Result<CreateSimpleIntegrationOutput> {
        Err(anyhow::anyhow!(
            "local-only build: create_or_update_simple_integration is unavailable (cloud feature removed)"
        ))
    }

    async fn list_simple_integrations(
        &self,
        _providers: Vec<String>,
    ) -> Result<SimpleIntegrationsOutput> {
        Err(anyhow::anyhow!(
            "local-only build: list_simple_integrations is unavailable (cloud feature removed)"
        ))
    }

    async fn poll_oauth_connect_status(&self, _tx_id: String) -> Result<OauthConnectTxStatus> {
        Err(anyhow::anyhow!(
            "local-only build: poll_oauth_connect_status is unavailable (cloud feature removed)"
        ))
    }

    async fn get_integrations_using_environment(
        &self,
        _environment_id: String,
    ) -> Result<GetIntegrationsUsingEnvironmentOutput> {
        Err(anyhow::anyhow!(
            "local-only build: get_integrations_using_environment is unavailable (cloud feature removed)"
        ))
    }

    async fn get_user_github_info(&self) -> Result<UserGithubInfoResult> {
        Err(anyhow::anyhow!(
            "local-only build: get_user_github_info is unavailable (cloud feature removed)"
        ))
    }

    async fn suggest_cloud_environment_image(
        &self,
        _repos: Vec<(String, String)>,
    ) -> Result<SuggestCloudEnvironmentImageResult> {
        Err(anyhow::anyhow!(
            "local-only build: suggest_cloud_environment_image is unavailable (cloud feature removed)"
        ))
    }
}

// ---------------------------------------------------------------------------
// HarnessSupportClient
// ---------------------------------------------------------------------------

/// Holds an `Arc<http_client::Client>` because `HarnessSupportClient::http_client`
/// returns `&http_client::Client` (non-async, non-Result).
pub struct NoopHarnessSupportClient {
    pub client: Arc<http_client::Client>,
}

#[cfg_attr(not(target_family = "wasm"), async_trait)]
#[cfg_attr(target_family = "wasm", async_trait(?Send))]
impl HarnessSupportClient for NoopHarnessSupportClient {
    async fn create_external_conversation(&self, _format: &str) -> Result<AIConversationId> {
        Err(anyhow::anyhow!(
            "local-only build: create_external_conversation is unavailable (cloud feature removed)"
        ))
    }

    async fn get_transcript_upload_target(
        &self,
        _conversation_id: &AIConversationId,
    ) -> Result<UploadTarget> {
        Err(anyhow::anyhow!(
            "local-only build: get_transcript_upload_target is unavailable (cloud feature removed)"
        ))
    }

    async fn get_block_snapshot_upload_target(
        &self,
        _conversation_id: &AIConversationId,
    ) -> Result<UploadTarget> {
        Err(anyhow::anyhow!(
            "local-only build: get_block_snapshot_upload_target is unavailable (cloud feature removed)"
        ))
    }

    async fn resolve_prompt(
        &self,
        _request: ResolvePromptRequest,
    ) -> Result<ResolvedHarnessPrompt> {
        Err(anyhow::anyhow!(
            "local-only build: resolve_prompt is unavailable (cloud feature removed)"
        ))
    }

    async fn report_artifact(&self, _artifact: &Artifact) -> Result<ReportArtifactResponse> {
        Err(anyhow::anyhow!(
            "local-only build: report_artifact is unavailable (cloud feature removed)"
        ))
    }

    async fn notify_user(&self, _message: &str) -> Result<()> {
        Err(anyhow::anyhow!(
            "local-only build: notify_user is unavailable (cloud feature removed)"
        ))
    }

    async fn finish_task(&self, _success: bool, _summary: &str) -> Result<()> {
        Err(anyhow::anyhow!(
            "local-only build: finish_task is unavailable (cloud feature removed)"
        ))
    }

    async fn report_clean_shutdown(&self) -> Result<()> {
        Err(anyhow::anyhow!(
            "local-only build: report_clean_shutdown is unavailable (cloud feature removed)"
        ))
    }

    async fn report_error_shutdown(
        &self,
        _error_category: String,
        _error_message: String,
    ) -> Result<()> {
        Err(anyhow::anyhow!(
            "local-only build: report_error_shutdown is unavailable (cloud feature removed)"
        ))
    }

    async fn get_snapshot_upload_targets(
        &self,
        _request: &SnapshotUploadRequest,
    ) -> Result<Vec<UploadTarget>> {
        Err(anyhow::anyhow!(
            "local-only build: get_snapshot_upload_targets is unavailable (cloud feature removed)"
        ))
    }

    async fn fetch_transcript(&self) -> Result<bytes::Bytes> {
        Err(anyhow::anyhow!(
            "local-only build: fetch_transcript is unavailable (cloud feature removed)"
        ))
    }

    fn http_client(&self) -> &http_client::Client {
        &self.client
    }
}
