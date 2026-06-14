// Stub — server-backed cloud object listener removed (SPEC §1.3 sync transport cut).

use warpui::{Entity, SingletonEntity};

/// Stub listener that never receives updates.
pub struct Listener;

impl Listener {
    pub fn new() -> Self {
        Self
    }

    /// Stub constructor that accepts an ObjectClient (discarded) for call-site compatibility.
    pub fn new_with_client(
        _client: std::sync::Arc<dyn cloud_object_client::ObjectClient>,
    ) -> Self {
        Self
    }

    /// Stub — no server subscription exists.
    pub fn has_current_subscription_abort_handle(&self) -> bool {
        false
    }

    /// Stub mock constructor for test compatibility.
    pub fn mock(_ctx: &mut warpui::ModelContext<'_, Self>) -> Self {
        Self
    }
}

impl Entity for Listener {
    type Event = ();
}

impl SingletonEntity for Listener {}

/// Re-export ObjectUpdateMessage from cloud_object_client so existing imports resolve.
pub use cloud_object_client::ObjectUpdateMessage;
