use std::collections::HashMap;
use std::sync::Arc;

use ai::index::full_source_code_embedding::store_client::IntermediateNode;
use ai::index::full_source_code_embedding::{
    self, ContentHash, EmbeddingConfig, NodeHash, RepoMetadata,
};
use ai::local_backend::{LocalProviderBackend, ProviderStream, RequestParams};
use ai::local_client::LocalAIClient;
use async_trait::async_trait;
use futures::stream;

// Wave 2.2: replace with real provider adapters.
pub(crate) struct StubLocalProviderBackend;

#[cfg_attr(not(target_family = "wasm"), async_trait)]
#[cfg_attr(target_family = "wasm", async_trait(?Send))]
impl LocalProviderBackend for StubLocalProviderBackend {
    async fn stream_request(&self, _params: RequestParams) -> ProviderStream {
        Box::pin(stream::empty())
    }
}

pub(crate) fn new_stub_backend() -> Arc<dyn LocalProviderBackend> {
    Arc::new(StubLocalProviderBackend)
}
use warp_graphql::queries::get_conversation_usage::ConversationUsage;
use warp_graphql::queries::get_scheduled_agent_history::ScheduledAgentHistory;
use warp_multi_agent_api::ConversationData;

use crate::ai::agent::api::ServerConversationToken;
use crate::ai::agent::conversation::{
    AIAgentConversationFormat, ServerAIConversationMetadata,
};
use crate::ai::ambient_agents::task::TaskAttachment;
use crate::ai::generate_code_review_content::api::{
    GenerateCodeReviewContentRequest, GenerateCodeReviewContentResponse,
};
use crate::ai::harness_availability::HarnessAvailability;
use crate::ai::llms::ModelsByFeature;
use crate::ai::request_usage_model::{RequestLimitInfo, RequestUsageInfo};
use crate::ai_assistant::execution_context::WarpAiExecutionContext;
use crate::ai_assistant::requests::GenerateDialogueResult;
use crate::ai_assistant::utils::TranscriptPart;
use crate::ai_assistant::{AIGeneratedCommand, GenerateCommandsFromNaturalLanguageError};
use crate::drive::workflows::ai_assist::{GeneratedCommandMetadata, GeneratedCommandMetadataError};
use crate::server::server_api::ai::{
    AgentConfigSnapshot, AgentMessageHeader, AgentResponse, AgentRunClientEventRequest,
    AgentSkillItem, AmbientAgentTask, AmbientAgentTaskId, ArtifactDownloadResponse,
    AttachmentFileInfo, CreateAgentRequest, CreateFileArtifactUploadRequest,
    CreateFileArtifactUploadResponse, DownloadAttachmentsResponse, FileArtifactRecord,
    ForkConversationResponse, GitCredential, ListAgentMessagesRequest,
    ListConnectedSelfHostedWorkersResponse, PrepareAttachmentUploadsResponse,
    ReadAgentMessageResponse, ReportAgentEventRequest, ReportAgentEventResponse,
    RunFollowupRequest, SendAgentMessageRequest, SendAgentMessageResponse, SpawnAgentRequest,
    SpawnAgentResponse, TaskListFilter, TaskStatusUpdate, UpdateAgentRequest,
    UploadLocalHandoffSnapshotRequest, UploadLocalHandoffSnapshotResponse, AIClient,
};
use crate::terminal::model::block::serialized_block::SerializedBlock;

fn not_supported<T>() -> anyhow::Result<T> {
    Err(anyhow::anyhow!("not supported in local mode"))
}

#[cfg_attr(not(target_family = "wasm"), async_trait)]
#[cfg_attr(target_family = "wasm", async_trait(?Send))]
impl AIClient for LocalAIClient {
    async fn generate_commands_from_natural_language(
        &self,
        _prompt: String,
        _ai_execution_context: Option<WarpAiExecutionContext>,
    ) -> Result<Vec<AIGeneratedCommand>, GenerateCommandsFromNaturalLanguageError> {
        Err(GenerateCommandsFromNaturalLanguageError::Other)
    }

    async fn generate_dialogue_answer(
        &self,
        _transcript: Vec<TranscriptPart>,
        _prompt: String,
        _ai_execution_context: Option<WarpAiExecutionContext>,
    ) -> anyhow::Result<GenerateDialogueResult> {
        not_supported()
    }

    async fn generate_metadata_for_command(
        &self,
        _command: String,
    ) -> Result<GeneratedCommandMetadata, GeneratedCommandMetadataError> {
        Err(GeneratedCommandMetadataError::Other)
    }

    async fn get_request_limit_info(&self) -> Result<RequestUsageInfo, anyhow::Error> {
        Ok(RequestUsageInfo {
            request_limit_info: RequestLimitInfo {
                is_unlimited: true,
                ..RequestLimitInfo::default()
            },
            bonus_grants: vec![],
        })
    }

    async fn get_feature_model_choices(&self) -> Result<ModelsByFeature, anyhow::Error> {
        Ok(ModelsByFeature::default())
    }

    async fn get_available_harnesses(&self) -> Result<Vec<HarnessAvailability>, anyhow::Error> {
        use warp_cli::agent::Harness;
        // TODO(Wave 3): check CLI presence at runtime; for now all are enabled so selector is non-empty.
        Ok(vec![
            HarnessAvailability {
                harness: Harness::Claude,
                display_name: "Claude Code".to_string(),
                enabled: true,
                available_models: vec![],
            },
            HarnessAvailability {
                harness: Harness::OpenCode,
                display_name: "OpenCode".to_string(),
                enabled: true,
                available_models: vec![],
            },
            HarnessAvailability {
                harness: Harness::Codex,
                display_name: "Codex".to_string(),
                enabled: true,
                available_models: vec![],
            },
        ])
    }

    async fn get_conversation_usage_history(
        &self,
        _days: Option<i32>,
        _limit: Option<i32>,
        _last_updated_end_timestamp: Option<warp_graphql::scalars::Time>,
    ) -> Result<Vec<ConversationUsage>, anyhow::Error> {
        not_supported()
    }

    async fn list_connected_self_hosted_workers(
        &self,
    ) -> Result<ListConnectedSelfHostedWorkersResponse, anyhow::Error> {
        not_supported()
    }

    async fn get_free_available_models(
        &self,
        _referrer: Option<String>,
    ) -> Result<ModelsByFeature, anyhow::Error> {
        Ok(ModelsByFeature::default())
    }

    async fn update_merkle_tree(
        &self,
        _embedding_config: EmbeddingConfig,
        _nodes: Vec<IntermediateNode>,
    ) -> anyhow::Result<HashMap<NodeHash, bool>> {
        not_supported()
    }

    async fn generate_code_embeddings(
        &self,
        _embedding_config: EmbeddingConfig,
        _fragments: Vec<full_source_code_embedding::Fragment>,
        _root_hash: NodeHash,
        _repo_metadata: RepoMetadata,
    ) -> anyhow::Result<HashMap<ContentHash, bool>> {
        not_supported()
    }

    async fn provide_negative_feedback_response_for_ai_conversation(
        &self,
        _conversation_id: String,
        _request_ids: Vec<String>,
    ) -> anyhow::Result<i32, anyhow::Error> {
        not_supported()
    }

    async fn create_agent_task(
        &self,
        _prompt: String,
        _environment_uid: Option<String>,
        _parent_run_id: Option<String>,
        _config: Option<AgentConfigSnapshot>,
    ) -> anyhow::Result<AmbientAgentTaskId, anyhow::Error> {
        not_supported()
    }

    async fn update_agent_task(
        &self,
        _task_id: AmbientAgentTaskId,
        _task_state: Option<crate::ai::ambient_agents::AmbientAgentTaskState>,
        _session_id: Option<session_sharing_protocol::common::SessionId>,
        _conversation_id: Option<String>,
        _status_message: Option<TaskStatusUpdate>,
    ) -> anyhow::Result<(), anyhow::Error> {
        not_supported()
    }

    async fn spawn_agent(
        &self,
        _request: SpawnAgentRequest,
    ) -> anyhow::Result<SpawnAgentResponse, anyhow::Error> {
        not_supported()
    }

    async fn upload_local_handoff_snapshot(
        &self,
        _request: UploadLocalHandoffSnapshotRequest,
    ) -> anyhow::Result<UploadLocalHandoffSnapshotResponse, anyhow::Error> {
        not_supported()
    }

    async fn fork_conversation(
        &self,
        _conversation_id: String,
        _title: Option<String>,
    ) -> anyhow::Result<ForkConversationResponse, anyhow::Error> {
        not_supported()
    }

    async fn list_ambient_agent_tasks(
        &self,
        _limit: i32,
        _filter: TaskListFilter,
    ) -> anyhow::Result<Vec<AmbientAgentTask>, anyhow::Error> {
        not_supported()
    }

    async fn list_agent_runs_raw(
        &self,
        _limit: i32,
        _filter: TaskListFilter,
    ) -> anyhow::Result<serde_json::Value, anyhow::Error> {
        not_supported()
    }

    async fn get_ambient_agent_task(
        &self,
        _task_id: &AmbientAgentTaskId,
    ) -> anyhow::Result<AmbientAgentTask, anyhow::Error> {
        not_supported()
    }

    async fn get_agent_run_raw(
        &self,
        _task_id: &AmbientAgentTaskId,
    ) -> anyhow::Result<serde_json::Value, anyhow::Error> {
        not_supported()
    }

    async fn submit_run_followup(
        &self,
        _run_id: &AmbientAgentTaskId,
        _request: RunFollowupRequest,
    ) -> anyhow::Result<(), anyhow::Error> {
        not_supported()
    }

    async fn get_scheduled_agent_history(
        &self,
        _schedule_id: &str,
    ) -> anyhow::Result<ScheduledAgentHistory, anyhow::Error> {
        not_supported()
    }

    async fn get_ai_conversation(
        &self,
        _server_conversation_token: ServerConversationToken,
    ) -> anyhow::Result<(ConversationData, ServerAIConversationMetadata), anyhow::Error> {
        not_supported()
    }

    async fn list_ai_conversation_metadata(
        &self,
        _conversation_ids: Option<Vec<String>>,
    ) -> anyhow::Result<Vec<ServerAIConversationMetadata>> {
        not_supported()
    }

    async fn get_ai_conversation_format(
        &self,
        _server_conversation_token: ServerConversationToken,
    ) -> anyhow::Result<AIAgentConversationFormat, anyhow::Error> {
        not_supported()
    }

    async fn get_block_snapshot(
        &self,
        _server_conversation_token: ServerConversationToken,
    ) -> anyhow::Result<SerializedBlock, anyhow::Error> {
        not_supported()
    }

    async fn delete_ai_conversation(
        &self,
        _server_conversation_token: String,
    ) -> anyhow::Result<(), anyhow::Error> {
        not_supported()
    }

    async fn list_skills(
        &self,
        _repo: Option<String>,
    ) -> anyhow::Result<Vec<AgentSkillItem>, anyhow::Error> {
        not_supported()
    }

    async fn list_agents(&self) -> anyhow::Result<Vec<AgentResponse>, anyhow::Error> {
        not_supported()
    }

    async fn list_agents_raw(&self) -> anyhow::Result<serde_json::Value, anyhow::Error> {
        not_supported()
    }

    async fn get_agent(&self, _uid: &str) -> anyhow::Result<AgentResponse, anyhow::Error> {
        not_supported()
    }

    async fn get_agent_raw(
        &self,
        _uid: &str,
    ) -> anyhow::Result<serde_json::Value, anyhow::Error> {
        not_supported()
    }

    async fn create_agent(
        &self,
        _request: CreateAgentRequest,
    ) -> anyhow::Result<AgentResponse, anyhow::Error> {
        not_supported()
    }

    async fn create_agent_raw(
        &self,
        _request: CreateAgentRequest,
    ) -> anyhow::Result<serde_json::Value, anyhow::Error> {
        not_supported()
    }

    async fn update_agent(
        &self,
        _uid: &str,
        _request: UpdateAgentRequest,
    ) -> anyhow::Result<AgentResponse, anyhow::Error> {
        not_supported()
    }

    async fn update_agent_raw(
        &self,
        _uid: &str,
        _request: UpdateAgentRequest,
    ) -> anyhow::Result<serde_json::Value, anyhow::Error> {
        not_supported()
    }

    async fn delete_agent(&self, _uid: &str) -> anyhow::Result<(), anyhow::Error> {
        not_supported()
    }

    async fn cancel_ambient_agent_task(
        &self,
        _task_id: &AmbientAgentTaskId,
    ) -> anyhow::Result<(), anyhow::Error> {
        not_supported()
    }

    async fn get_task_git_credentials(
        &self,
        _task_id: String,
        _workload_token: String,
    ) -> anyhow::Result<Vec<GitCredential>, anyhow::Error> {
        not_supported()
    }

    async fn get_task_attachments(
        &self,
        _task_id: String,
    ) -> anyhow::Result<Vec<TaskAttachment>, anyhow::Error> {
        not_supported()
    }

    async fn create_file_artifact_upload_target(
        &self,
        _request: CreateFileArtifactUploadRequest,
    ) -> anyhow::Result<CreateFileArtifactUploadResponse, anyhow::Error> {
        not_supported()
    }

    async fn confirm_file_artifact_upload(
        &self,
        _artifact_uid: String,
        _checksum: String,
    ) -> anyhow::Result<FileArtifactRecord, anyhow::Error> {
        not_supported()
    }

    async fn get_artifact_download(
        &self,
        _artifact_uid: &str,
    ) -> anyhow::Result<ArtifactDownloadResponse, anyhow::Error> {
        not_supported()
    }

    async fn prepare_attachments_for_upload(
        &self,
        _task_id: &AmbientAgentTaskId,
        _files: &[AttachmentFileInfo],
    ) -> anyhow::Result<PrepareAttachmentUploadsResponse, anyhow::Error> {
        not_supported()
    }

    async fn download_task_attachments(
        &self,
        _task_id: &AmbientAgentTaskId,
        _attachment_ids: &[String],
    ) -> anyhow::Result<DownloadAttachmentsResponse, anyhow::Error> {
        not_supported()
    }

    async fn get_handoff_snapshot_attachments(
        &self,
        _task_id: &AmbientAgentTaskId,
    ) -> anyhow::Result<Vec<TaskAttachment>, anyhow::Error> {
        not_supported()
    }

    async fn send_agent_message(
        &self,
        _request: SendAgentMessageRequest,
    ) -> anyhow::Result<SendAgentMessageResponse, anyhow::Error> {
        not_supported()
    }

    async fn list_agent_messages(
        &self,
        _run_id: &str,
        _request: ListAgentMessagesRequest,
    ) -> anyhow::Result<Vec<AgentMessageHeader>, anyhow::Error> {
        not_supported()
    }

    async fn update_event_sequence_on_server(
        &self,
        _run_id: &str,
        _sequence: i64,
    ) -> anyhow::Result<(), anyhow::Error> {
        not_supported()
    }

    async fn report_agent_event(
        &self,
        _run_id: &str,
        _request: ReportAgentEventRequest,
    ) -> anyhow::Result<ReportAgentEventResponse, anyhow::Error> {
        not_supported()
    }

    async fn post_agent_run_client_event(
        &self,
        _run_id: &AmbientAgentTaskId,
        _request: AgentRunClientEventRequest,
    ) -> anyhow::Result<(), anyhow::Error> {
        not_supported()
    }

    async fn mark_message_delivered(
        &self,
        _message_id: &str,
    ) -> anyhow::Result<(), anyhow::Error> {
        not_supported()
    }

    async fn read_agent_message(
        &self,
        _message_id: &str,
    ) -> anyhow::Result<ReadAgentMessageResponse, anyhow::Error> {
        not_supported()
    }

    async fn get_public_conversation(
        &self,
        _conversation_id: &str,
    ) -> anyhow::Result<serde_json::Value, anyhow::Error> {
        not_supported()
    }

    async fn get_run_conversation(
        &self,
        _run_id: &str,
    ) -> anyhow::Result<serde_json::Value, anyhow::Error> {
        not_supported()
    }

    async fn generate_code_review_content(
        &self,
        _request: GenerateCodeReviewContentRequest,
    ) -> Result<GenerateCodeReviewContentResponse, anyhow::Error> {
        not_supported()
    }
}
