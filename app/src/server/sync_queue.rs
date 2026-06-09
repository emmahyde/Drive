use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Utc};
// Re-exported from cloud_objects.
pub use cloud_objects::cloud_object::SerializedModel;
use derivative::Derivative;
use http::StatusCode;
use lazy_static::lazy_static;
use uuid::Uuid;
use warp_graphql::scalars::time::ServerTimestamp;
use warpui::r#async::FutureId;
use warpui::{Entity, ModelContext, RequestState, RetryOption, SingletonEntity};

use super::graphql::GraphQLError;
use super::ids::{ClientId, HashableId, ObjectUid, ServerId, SyncId, ToServerId};
use super::server_api::auth::UserAuthenticationError;
use super::server_api::object::ObjectClient;
use crate::ai::ambient_agents::scheduled::CloudScheduledAmbientAgentModel;
use crate::ai::cloud_agent_config::CloudAgentConfigModel;
use crate::ai::cloud_environments::CloudAmbientAgentEnvironmentModel;
use crate::ai::execution_profiles::CloudAIExecutionProfileModel;
use crate::ai::facts::CloudAIFactModel;
use crate::ai::mcp::templatable::CloudTemplatableMCPServerModel;
use crate::ai::mcp::CloudMCPServerModel;
use crate::cloud_object::model::actions::{
    ObjectAction, ObjectActionHistory, ObjectActionSubtype, ObjectActionType,
};
use crate::cloud_object::model::generic_string_model::GenericStringObjectId;
use crate::cloud_object::{
    BulkCreateCloudObjectResult, BulkCreateGenericStringObjectsRequest, CloudModelType,
    CloudObject, CloudObjectEventEntrypoint, CreateCloudObjectResult, CreateObjectRequest,
    GenericCloudObject, GenericStringObjectFormat, GenericStringObjectUniqueKey, JsonObjectType,
    ObjectType, Owner, Revision, RevisionAndLastEditor, ServerCloudObject, ServerCreationInfo,
    UpdateCloudObjectResult,
};
use crate::drive::folders::CloudFolderModel;
use crate::drive::CloudObjectTypeAndId;
use crate::env_vars::CloudEnvVarCollectionModel;
use crate::notebooks::CloudNotebookModel;
use crate::server::cloud_objects::update_manager::InitiatedBy;
use crate::settings::cloud_preferences::CloudPreferenceModel;
use crate::workflows::workflow_enum::CloudWorkflowEnumModel;
use crate::workflows::CloudWorkflowModel;

lazy_static! {
    static ref DEFAULT_RETRY_OPTION: RetryOption =
        RetryOption::exponential(Duration::from_secs(1), 2., 3);
}

/// Type of successful update response from server.
#[allow(clippy::large_enum_variant)]
enum ResponseType {
    Creation {
        creation_result: CreationResponseType,
    },
    Update {
        update_result: UpdateResponseType,
    },
    ObjectAction {
        action_timestamp: DateTime<Utc>,
        action_history: ObjectActionHistory,
    },
}

/// Allow large enum variant because success is the most common by far
#[allow(clippy::large_enum_variant)]
enum CreationResponseType {
    Success {
        client_id: ClientId,
        revision_and_editor: RevisionAndLastEditor,
        metadata_ts: ServerTimestamp,
        server_creation_info: ServerCreationInfo,
    },
    UserFacingError {
        message: String,
        client_id: ClientId,
    },
}

enum UpdateResponseType {
    Success {
        revision_and_editor: RevisionAndLastEditor,
    },
    /// The update was rejected because the update was not sent from the current revision in
    /// storage. The object and revision in storage are returned.
    Rejected { object: Box<ServerCloudObject> },
}

#[derive(Debug, PartialEq, Clone)]
pub struct GenericStringObjectToCreate {
    pub id: ClientId,
    pub format: GenericStringObjectFormat,
    pub serialized_model: Arc<SerializedModel>,
    pub initial_folder_id: Option<SyncId>,
    pub entrypoint: CloudObjectEventEntrypoint,
    pub uniqueness_key: Option<GenericStringObjectUniqueKey>,
    pub initiated_by: InitiatedBy,
}

/// An ID for a `QueueItem` in the sync queue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct QueueItemId(Uuid);

impl QueueItemId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum QueueDependency {
    QueueItem(QueueItemId),
    BulkCreateGenericStringObject {
        queue_item_id: QueueItemId,
        client_id: ClientId,
    },
}

/// Item that sync queue supports.
#[derive(Derivative, Debug)]
#[derivative(PartialEq, Eq, Clone)]
pub enum QueueItem {
    CreateObject {
        object_type: ObjectType,
        owner: Owner,
        id: ClientId,
        title: Option<Arc<String>>,
        serialized_model: Option<Arc<SerializedModel>>,
        initial_folder_id: Option<SyncId>,
        entrypoint: CloudObjectEventEntrypoint,
        initiated_by: InitiatedBy,
    },
    // Separate CreateWorkflow type that should be removed when we do the SyncId refactor.
    // Stores a reference to a CloudWorkflowModel, rather than a SerializedModel, which is needed
    // for updating an enqueued workflow with the server IDs of enums it references as they are created.
    CreateWorkflow {
        object_type: ObjectType,
        owner: Owner,
        id: ClientId,
        #[derivative(PartialEq = "ignore")]
        model: Arc<CloudWorkflowModel>,
        initial_folder_id: Option<SyncId>,
        entrypoint: CloudObjectEventEntrypoint,
        initiated_by: InitiatedBy,
    },
    BulkCreateGenericStringObjects {
        owner: Owner,
        objects: Vec<GenericStringObjectToCreate>,
    },
    // Note, we continue to do UpdateXXX items per object type here
    // because it's the most type safe way to handle the different id types
    // and the different update payloads.  Most of the logic is still shared
    // via a single update_object method.
    UpdateNotebook {
        model: Arc<CloudNotebookModel>,
        id: SyncId,
        revision: Option<Revision>,
    },
    UpdateWorkflow {
        model: Arc<CloudWorkflowModel>,
        id: SyncId,
        revision: Option<Revision>,
    },
    UpdateFolder {
        id: SyncId,
        model: Arc<CloudFolderModel>,
    },
    UpdateCloudPreferences {
        model: Arc<CloudPreferenceModel>,
        id: SyncId,
        revision: Option<Revision>,
    },
    UpdateEnvVarCollection {
        model: Arc<CloudEnvVarCollectionModel>,
        id: SyncId,
        revision: Option<Revision>,
    },
    UpdateWorkflowEnum {
        model: Arc<CloudWorkflowEnumModel>,
        id: SyncId,
        revision: Option<Revision>,
    },
    UpdateAIFact {
        model: Arc<CloudAIFactModel>,
        id: SyncId,
        revision: Option<Revision>,
    },
    UpdateMCPServer {
        model: Arc<CloudMCPServerModel>,
        id: SyncId,
        revision: Option<Revision>,
    },
    UpdateAIExecutionProfile {
        model: Arc<CloudAIExecutionProfileModel>,
        id: SyncId,
        revision: Option<Revision>,
    },
    UpdateTemplatableMCPServer {
        model: Arc<CloudTemplatableMCPServerModel>,
        id: SyncId,
        revision: Option<Revision>,
    },
    UpdateCloudEnvironment {
        model: Arc<CloudAmbientAgentEnvironmentModel>,
        id: SyncId,
        revision: Option<Revision>,
    },
    UpdateScheduledAmbientAgent {
        model: Arc<CloudScheduledAmbientAgentModel>,
        id: SyncId,
        revision: Option<Revision>,
    },
    UpdateCloudAgentConfig {
        model: Arc<CloudAgentConfigModel>,
        id: SyncId,
        revision: Option<Revision>,
    },
    RecordObjectAction {
        id_and_type: CloudObjectTypeAndId,
        action_type: ObjectActionType,
        action_timestamp: DateTime<Utc>,
        data: Option<String>,
    },
}

impl QueueItem {
    pub fn from_cached_objects(
        objects: impl Iterator<Item = Box<dyn CloudObject>>,
    ) -> Vec<QueueItem> {
        objects
            .map(|object| {
                if let Some(create_object_queue_item) = object.create_object_queue_item(
                    CloudObjectEventEntrypoint::default(),
                    // InitiatedBy::User was added as a default value since we do not save the initiated_by values in the Sqlite cache.
                    // InitiatedBy::User is a safer default option because it will show toasts.
                    // In the future, if System events are common, we may want to save the initiated_by field in Sqlite.
                    InitiatedBy::User,
                ) {
                    create_object_queue_item
                } else {
                    object.update_object_queue_item(None)
                }
            })
            .collect::<Vec<_>>()
    }

    // Converts a list of pending actions into SyncQueue items that can be sent to the server.
    pub fn from_unsynced_actions(
        actions: impl Iterator<Item = (CloudObjectTypeAndId, ObjectAction)>,
    ) -> Vec<QueueItem> {
        actions
            .filter_map(|(id_and_type, action)| match action.action_subtype {
                ObjectActionSubtype::SingleAction {
                    timestamp,
                    data,
                    pending: true,
                    ..
                } => Some(QueueItem::RecordObjectAction {
                    id_and_type,
                    action_type: action.action_type,
                    action_timestamp: timestamp,
                    data,
                }),
                _ => None,
            })
            .collect::<Vec<_>>()
    }
}

#[derive(Derivative, Clone, Debug)]
#[derivative(PartialEq, Eq)]
#[allow(clippy::enum_variant_names)]
pub enum CreationFailureReason {
    UniqueKeyConflict {
        id: String,
        initiated_by: InitiatedBy,
    },
    Denied {
        message: String,
        client_id: ClientId,
        initiated_by: InitiatedBy,
    },
    Other {
        id: String,
        initiated_by: InitiatedBy,
    },
}

#[derive(Derivative, Clone, Debug)]
#[derivative(PartialEq, Eq)]
#[allow(clippy::enum_variant_names)]
#[allow(clippy::large_enum_variant)]
pub enum SyncQueueEvent {
    /// Emitted when we receive a successful response on creating a shareable object.
    ObjectCreationSuccessful {
        server_creation_info: ServerCreationInfo,
        /// The client id of the object that was successfully created.
        client_id: ClientId,
        /// The revision of the object after creation.
        revision_and_editor: RevisionAndLastEditor,
        /// The timestamp of the object metadata after creation.
        metadata_ts: ServerTimestamp,
        /// Whether the creation was initiated by the user or the system.
        initiated_by: InitiatedBy,
    },
    /// Emitted when we receive a successful response on updating a shareable object.
    ObjectUpdateSuccessful {
        /// The server id of the object
        server_id: ServerId,
        /// The revision of the object after updating.
        revision_and_editor: RevisionAndLastEditor,
    },
    ObjectUpdateRejected {
        id: String,
        #[derivative(PartialEq = "ignore")]
        object: Arc<ServerCloudObject>,
    },
    #[allow(dead_code)]
    ObjectUpdateFeatureNotAvailable { id: String },
    /// Request to server for creating a queue item has failed.
    ObjectCreationFailure { reason: CreationFailureReason },
    /// Request to server for updating a queue item has failed.
    ObjectUpdateFailure { id: SyncId },
    ReportObjectActionFailed {
        uid: ObjectUid,
        action_timestamp: DateTime<Utc>,
    },
    ReportObjectActionSucceeded {
        uid: ObjectUid,
        action_timestamp: DateTime<Utc>,
        action_history: ObjectActionHistory,
    },
}

// Transport removed (ADR-0006): SyncQueue is a zero-egress stub. It holds no
// ObjectClient and never makes network calls. enqueue() is a no-op. The public
// API surface (is_dequeueing, start_dequeueing, stop_dequeueing, clear, new, mock)
// is kept so callers compile unchanged.
pub struct SyncQueue;

impl SyncQueue {
    pub fn new(
        _queue_items: Vec<QueueItem>,
        _object_client: Arc<dyn ObjectClient>,
        _ctx: &mut ModelContext<Self>,
    ) -> Self {
        Self
    }

    #[cfg(test)]
    pub fn mock(_ctx: &mut ModelContext<Self>) -> Self {
        Self
    }

    pub fn is_dequeueing(&self) -> bool {
        false
    }

    pub fn stop_dequeueing(&mut self) {}

    pub fn start_dequeueing(&mut self, _ctx: &mut ModelContext<Self>) {}

    pub fn clear(&mut self) {}

    /// No-op: transport removed (ADR-0006). Items are never sent to the server.
    pub fn enqueue(&mut self, _item: QueueItem, _ctx: &mut ModelContext<Self>) -> QueueItemId {
        QueueItemId::new()
    }

    #[cfg(test)]
    pub fn spawned_futures(&self) -> &[FutureId] {
        &[]
    }

    #[cfg(test)]
    pub fn queue(&self) -> &[(QueueItemId, QueueItem)] {
        &[]
    }
}

impl Entity for SyncQueue {
    type Event = SyncQueueEvent;
}

impl SingletonEntity for SyncQueue {}

#[cfg(test)]
mod tests;
