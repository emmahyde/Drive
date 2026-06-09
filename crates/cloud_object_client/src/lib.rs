// Graphql transport removed; NoopObjectClient is the sole implementation (ADR-0006).

use std::collections::HashMap;

use anyhow::{Result, anyhow};
use async_channel::Sender;
use async_trait::async_trait;
use chrono::{DateTime, Utc};
pub use cloud_object_models::*;
pub use cloud_objects::cloud_object::*;
use cloud_objects::drive::sharing::SharingAccessLevel;
use cloud_objects::ids::{FolderId, GenericStringObjectId, HashedSqliteId, ObjectUid, ServerId, SyncId};
#[cfg(any(test, feature = "test-util"))]
use mockall::automock;
use warp_graphql::mcp_gallery_template::MCPGalleryTemplate;
use warp_graphql::object_permissions::AccessLevel;

/// Identifies a guest to remove from an object.
#[derive(Clone, Debug)]
pub enum GuestIdentifier {
    Email(String),
    TeamUid(ServerId),
}

/// The type of action that occurred on an object, such as an execution, selection, so on
/// and so forth.
#[derive(Clone, Debug, PartialEq)]
pub enum ObjectActionType {
    Execute,
}

// Temporarily suppress clippy warnings about the `ToString` impl until we
// move `ObjectType` away from using `std::fmt::Display` for serialization.
#[allow(clippy::to_string_trait_impl)]
impl ToString for ObjectActionType {
    fn to_string(&self) -> String {
        match self {
            ObjectActionType::Execute => String::from("EXECUTE"),
        }
    }
}

impl ObjectActionType {
    pub fn singular(&self) -> String {
        match self {
            ObjectActionType::Execute => "run".to_string(),
        }
    }

    pub fn plural(&self) -> String {
        match self {
            ObjectActionType::Execute => "runs".to_string(),
        }
    }
}

/// We track object actions, both those that have been sent to the server and not, through this
/// type. A single ObjectAction represents an object_id, action pair and a subtype that contains data
/// about the action(s). Each ObjectAction either represents one action or a summary of identical actions
/// that occurred at different times. We summarize old actions in order to save memory footprint on the client.
#[derive(Clone, Debug, PartialEq)]
pub struct ObjectAction {
    pub action_type: ObjectActionType,
    pub uid: ObjectUid,
    pub hashed_sqlite_id: HashedSqliteId,
    // This action either represents one action or a consolidation of multiple actions.
    pub action_subtype: ObjectActionSubtype,
}

impl ObjectAction {
    pub fn is_pending(&self) -> bool {
        match self.action_subtype {
            ObjectActionSubtype::SingleAction { pending, .. } => pending,
            ObjectActionSubtype::BundledActions { .. } => false,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ObjectActionHistory {
    pub uid: ObjectUid,
    pub hashed_sqlite_id: HashedSqliteId,
    pub latest_processed_at_timestamp: DateTime<Utc>,
    pub actions: Vec<ObjectAction>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ObjectActionSubtype {
    SingleAction {
        timestamp: DateTime<Utc>,
        processed_at_timestamp: Option<DateTime<Utc>>,
        data: Option<String>,
        pending: bool,
    },
    BundledActions {
        count: i32,
        oldest_timestamp: DateTime<Utc>,
        latest_timestamp: DateTime<Utc>,
        latest_processed_at_timestamp: DateTime<Utc>,
    },
}

#[derive(Default)]
pub struct InitialLoadResponse {
    pub updated_notebooks: Vec<ServerNotebook>,
    pub deleted_notebooks: Vec<cloud_object_models::NotebookId>,
    pub updated_workflows: Vec<ServerWorkflow>,
    pub deleted_workflows: Vec<WorkflowId>,
    pub updated_folders: Vec<ServerFolder>,
    pub deleted_folders: Vec<FolderId>,
    pub updated_generic_string_objects:
        HashMap<GenericStringObjectFormat, Vec<Box<dyn ServerObject>>>,
    pub deleted_generic_string_objects: Vec<GenericStringObjectId>,
    pub user_profiles: Vec<UserProfileWithUID>,
    pub action_histories: Vec<ObjectActionHistory>,
    pub mcp_gallery: Vec<MCPGalleryTemplate>,
}

pub struct GetCloudObjectResponse {
    pub object: ServerCloudObject,
    pub descendants: Vec<ServerCloudObject>,
    pub action_histories: Vec<ObjectActionHistory>,
}

#[derive(Debug, Clone)]
#[allow(clippy::enum_variant_names)]
pub enum ObjectUpdateMessage {
    ObjectMetadataChanged {
        metadata: ServerMetadata,
    },
    ObjectPermissionsChanged,
    ObjectPermissionsChangedV2 {
        object_uid: ServerId,
        permissions: ServerPermissions,
        user_profiles: Vec<UserProfileWithUID>,
    },
    ObjectContentChanged {
        server_object: Box<ServerCloudObject>,
        last_editor: Option<UserProfileWithUID>,
    },
    ObjectDeleted {
        object_uid: ServerId,
    },
    ObjectActionOccurred {
        history: ObjectActionHistory,
    },
    TeamMembershipsChanged,
    AmbientTaskUpdated {
        task_id: String,
        timestamp: DateTime<Utc>,
    },
}

impl ObjectUpdateMessage {
    pub fn as_str(&self) -> &'static str {
        use ObjectUpdateMessage::*;
        match self {
            ObjectMetadataChanged { .. } => "ObjectMetadataChanged",
            ObjectPermissionsChanged => "ObjectPermissionsChanged",
            ObjectPermissionsChangedV2 { .. } => "ObjectPermissionsChanged (V2)",
            ObjectContentChanged { .. } => "ObjectContentChanged",
            ObjectDeleted { .. } => "ObjectDeleted",
            ObjectActionOccurred { .. } => "ObjectActionOccurred",
            TeamMembershipsChanged => "TeamMembershipsChanged",
            AmbientTaskUpdated { .. } => "AmbientTaskUpdated",
        }
    }
}

#[derive(Clone, Debug)]
pub enum ObjectPermissionUpdateResult {
    Success,
    Failure,
}

#[derive(Clone, Debug)]
pub struct ObjectPermissionsUpdateData {
    pub permissions: ServerPermissions,
    pub profiles: Vec<UserProfileWithUID>,
}

#[derive(Clone, Debug)]
pub enum ObjectMetadataUpdateResult {
    Success { metadata: Box<ServerMetadata> },
    Failure,
}

pub enum ObjectDeleteResult {
    Success { deleted_ids: Vec<SyncId> },
    Failure,
}

#[cfg_attr(any(test, feature = "test-util"), automock)]
#[cfg_attr(not(target_family = "wasm"), async_trait)]
#[cfg_attr(target_family = "wasm", async_trait(?Send))]
pub trait ObjectClient: 'static + Send + Sync {
    async fn create_workflow(
        &self,
        request: CreateObjectRequest,
    ) -> Result<CreateCloudObjectResult>;

    async fn update_workflow(
        &self,
        workflow_id: WorkflowId,
        data: SerializedModel,
        revision: Option<Revision>,
    ) -> Result<UpdateCloudObjectResult<ServerWorkflow>>;

    async fn bulk_create_generic_string_objects(
        &self,
        owner: Owner,
        objects: &[BulkCreateGenericStringObjectsRequest],
    ) -> Result<BulkCreateCloudObjectResult>;

    async fn create_generic_string_object(
        &self,
        format: GenericStringObjectFormat,
        uniqueness_key: Option<GenericStringObjectUniqueKey>,
        request: CreateObjectRequest,
    ) -> Result<CreateCloudObjectResult>;

    async fn create_notebook(
        &self,
        request: CreateObjectRequest,
    ) -> Result<CreateCloudObjectResult>;

    async fn update_notebook(
        &self,
        notebook_id: cloud_object_models::NotebookId,
        title: Option<String>,
        data: Option<SerializedModel>,
        revision: Option<Revision>,
    ) -> Result<UpdateCloudObjectResult<ServerNotebook>>;

    async fn create_folder(&self, request: CreateObjectRequest) -> Result<CreateCloudObjectResult>;

    async fn update_folder(
        &self,
        folder_id: FolderId,
        name: SerializedModel,
    ) -> Result<UpdateCloudObjectResult<ServerFolder>>;

    async fn update_generic_string_object(
        &self,
        object_id: GenericStringObjectId,
        model: SerializedModel,
        revision: Option<Revision>,
    ) -> Result<UpdateCloudObjectResult<Box<dyn ServerObject>>>;

    async fn grab_notebook_edit_access(
        &self,
        notebook_id: cloud_object_models::NotebookId,
    ) -> Result<ServerMetadata>;

    async fn give_up_notebook_edit_access(
        &self,
        notebook_id: cloud_object_models::NotebookId,
    ) -> Result<ServerMetadata>;

    async fn get_warp_drive_updates(
        &self,
        message_sender: Sender<ObjectUpdateMessage>,
        stream_ready_sender: Sender<()>,
    ) -> Result<()>;

    async fn fetch_changed_objects(
        &self,
        objects_to_update: ObjectsToUpdate,
        force_refresh: bool,
    ) -> Result<InitialLoadResponse>;

    async fn fetch_single_cloud_object(&self, id: ServerId) -> Result<GetCloudObjectResponse>;

    async fn transfer_notebook_owner(
        &self,
        notebook_id: cloud_object_models::NotebookId,
        owner: Owner,
    ) -> Result<bool>;

    async fn transfer_workflow_owner(&self, workflow_id: WorkflowId, owner: Owner) -> Result<bool>;

    async fn transfer_generic_string_object_owner(
        &self,
        workflow_id: GenericStringObjectId,
        owner: Owner,
    ) -> Result<bool>;

    async fn trash_object(&self, id: ServerId) -> Result<bool>;

    async fn untrash_object(&self, id: ServerId) -> Result<ObjectMetadataUpdateResult>;

    async fn delete_object(&self, id: ServerId) -> Result<ObjectDeleteResult>;

    async fn empty_trash(&self, owner: Owner) -> Result<ObjectDeleteResult>;

    async fn move_object(
        &self,
        id: ServerId,
        folder_id: Option<FolderId>,
        owner: Owner,
        object_type: ObjectType,
    ) -> Result<bool>;

    async fn record_object_action(
        &self,
        id: ServerId,
        action_type: ObjectActionType,
        timestamp: DateTime<Utc>,
        data: Option<String>,
    ) -> Result<ObjectActionHistory>;

    async fn leave_object(&self, id: ServerId) -> Result<ObjectDeleteResult>;

    async fn set_object_link_permissions(
        &self,
        object_id: ServerId,
        access_level: SharingAccessLevel,
    ) -> Result<ObjectPermissionUpdateResult>;

    async fn remove_object_link_permissions(
        &self,
        object_id: ServerId,
    ) -> Result<ObjectPermissionUpdateResult>;

    async fn add_object_guests(
        &self,
        object_id: ServerId,
        guest_emails: Vec<String>,
        access_level: AccessLevel,
    ) -> Result<ObjectPermissionsUpdateData>;

    async fn update_object_guests(
        &self,
        object_id: ServerId,
        guest_emails: Vec<String>,
        access_level: AccessLevel,
    ) -> Result<ServerPermissions>;

    async fn remove_object_guest(
        &self,
        object_id: ServerId,
        guest: GuestIdentifier,
    ) -> Result<ServerPermissions>;

    async fn fetch_environment_last_task_run_timestamps(
        &self,
    ) -> Result<HashMap<String, DateTime<Utc>>>;
}

// Satisfies type requirements after transport removal; all methods error (ADR-0006).
pub struct NoopObjectClient;

#[cfg_attr(not(target_family = "wasm"), async_trait)]
#[cfg_attr(target_family = "wasm", async_trait(?Send))]
impl ObjectClient for NoopObjectClient {
    async fn create_workflow(&self, _: CreateObjectRequest) -> Result<CreateCloudObjectResult> {
        Err(anyhow!("sync transport removed (ADR-0006)"))
    }
    async fn update_workflow(&self, _: WorkflowId, _: SerializedModel, _: Option<Revision>) -> Result<UpdateCloudObjectResult<ServerWorkflow>> {
        Err(anyhow!("sync transport removed (ADR-0006)"))
    }
    async fn bulk_create_generic_string_objects(&self, _: Owner, _: &[BulkCreateGenericStringObjectsRequest]) -> Result<BulkCreateCloudObjectResult> {
        Err(anyhow!("sync transport removed (ADR-0006)"))
    }
    async fn create_generic_string_object(&self, _: GenericStringObjectFormat, _: Option<GenericStringObjectUniqueKey>, _: CreateObjectRequest) -> Result<CreateCloudObjectResult> {
        Err(anyhow!("sync transport removed (ADR-0006)"))
    }
    async fn create_notebook(&self, _: CreateObjectRequest) -> Result<CreateCloudObjectResult> {
        Err(anyhow!("sync transport removed (ADR-0006)"))
    }
    async fn update_notebook(&self, _: cloud_object_models::NotebookId, _: Option<String>, _: Option<SerializedModel>, _: Option<Revision>) -> Result<UpdateCloudObjectResult<ServerNotebook>> {
        Err(anyhow!("sync transport removed (ADR-0006)"))
    }
    async fn create_folder(&self, _: CreateObjectRequest) -> Result<CreateCloudObjectResult> {
        Err(anyhow!("sync transport removed (ADR-0006)"))
    }
    async fn update_folder(&self, _: FolderId, _: SerializedModel) -> Result<UpdateCloudObjectResult<ServerFolder>> {
        Err(anyhow!("sync transport removed (ADR-0006)"))
    }
    async fn update_generic_string_object(&self, _: GenericStringObjectId, _: SerializedModel, _: Option<Revision>) -> Result<UpdateCloudObjectResult<Box<dyn ServerObject>>> {
        Err(anyhow!("sync transport removed (ADR-0006)"))
    }
    async fn grab_notebook_edit_access(&self, _: cloud_object_models::NotebookId) -> Result<ServerMetadata> {
        Err(anyhow!("sync transport removed (ADR-0006)"))
    }
    async fn give_up_notebook_edit_access(&self, _: cloud_object_models::NotebookId) -> Result<ServerMetadata> {
        Err(anyhow!("sync transport removed (ADR-0006)"))
    }
    async fn get_warp_drive_updates(&self, _: Sender<ObjectUpdateMessage>, _: Sender<()>) -> Result<()> {
        Err(anyhow!("sync transport removed (ADR-0006)"))
    }
    async fn fetch_changed_objects(&self, _: ObjectsToUpdate, _: bool) -> Result<InitialLoadResponse> {
        Err(anyhow!("sync transport removed (ADR-0006)"))
    }
    async fn fetch_single_cloud_object(&self, _: ServerId) -> Result<GetCloudObjectResponse> {
        Err(anyhow!("sync transport removed (ADR-0006)"))
    }
    async fn transfer_notebook_owner(&self, _: cloud_object_models::NotebookId, _: Owner) -> Result<bool> {
        Err(anyhow!("sync transport removed (ADR-0006)"))
    }
    async fn transfer_workflow_owner(&self, _: WorkflowId, _: Owner) -> Result<bool> {
        Err(anyhow!("sync transport removed (ADR-0006)"))
    }
    async fn transfer_generic_string_object_owner(&self, _: GenericStringObjectId, _: Owner) -> Result<bool> {
        Err(anyhow!("sync transport removed (ADR-0006)"))
    }
    async fn trash_object(&self, _: ServerId) -> Result<bool> {
        Err(anyhow!("sync transport removed (ADR-0006)"))
    }
    async fn untrash_object(&self, _: ServerId) -> Result<ObjectMetadataUpdateResult> {
        Err(anyhow!("sync transport removed (ADR-0006)"))
    }
    async fn delete_object(&self, _: ServerId) -> Result<ObjectDeleteResult> {
        Err(anyhow!("sync transport removed (ADR-0006)"))
    }
    async fn empty_trash(&self, _: Owner) -> Result<ObjectDeleteResult> {
        Err(anyhow!("sync transport removed (ADR-0006)"))
    }
    async fn move_object(&self, _: ServerId, _: Option<FolderId>, _: Owner, _: ObjectType) -> Result<bool> {
        Err(anyhow!("sync transport removed (ADR-0006)"))
    }
    async fn record_object_action(&self, _: ServerId, _: ObjectActionType, _: DateTime<Utc>, _: Option<String>) -> Result<ObjectActionHistory> {
        Err(anyhow!("sync transport removed (ADR-0006)"))
    }
    async fn leave_object(&self, _: ServerId) -> Result<ObjectDeleteResult> {
        Err(anyhow!("sync transport removed (ADR-0006)"))
    }
    async fn set_object_link_permissions(&self, _: ServerId, _: SharingAccessLevel) -> Result<ObjectPermissionUpdateResult> {
        Err(anyhow!("sync transport removed (ADR-0006)"))
    }
    async fn remove_object_link_permissions(&self, _: ServerId) -> Result<ObjectPermissionUpdateResult> {
        Err(anyhow!("sync transport removed (ADR-0006)"))
    }
    async fn add_object_guests(&self, _: ServerId, _: Vec<String>, _: AccessLevel) -> Result<ObjectPermissionsUpdateData> {
        Err(anyhow!("sync transport removed (ADR-0006)"))
    }
    async fn update_object_guests(&self, _: ServerId, _: Vec<String>, _: AccessLevel) -> Result<ServerPermissions> {
        Err(anyhow!("sync transport removed (ADR-0006)"))
    }
    async fn remove_object_guest(&self, _: ServerId, _: GuestIdentifier) -> Result<ServerPermissions> {
        Err(anyhow!("sync transport removed (ADR-0006)"))
    }
    async fn fetch_environment_last_task_run_timestamps(&self) -> Result<HashMap<String, DateTime<Utc>>> {
        Err(anyhow!("sync transport removed (ADR-0006)"))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use super::*;

    #[test]
    fn noop_object_client_satisfies_object_client_trait() {
        // Verify NoopObjectClient can be boxed as Arc<dyn ObjectClient> — the
        // exact usage in UpdateManager and lib.rs after the transport strip.
        let _client: Arc<dyn ObjectClient> = Arc::new(NoopObjectClient);
    }
}
