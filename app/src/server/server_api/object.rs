// Re-export ObjectClient and types; sole runtime impl is NoopObjectClient (ADR-0006).
pub use cloud_object_client::{
    GuestIdentifier, NoopObjectClient, ObjectClient, ObjectUpdateMessage,
};
