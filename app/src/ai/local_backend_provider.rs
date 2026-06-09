use std::sync::Arc;

use ai::local_backend::LocalMultiAgentBackend;
use warpui::{Entity, SingletonEntity};

/// `None` → cloud SSE path; `Some` → local path (SPEC §5.2).
pub struct LocalBackendProvider {
    backend: Option<Arc<LocalMultiAgentBackend>>,
}

impl LocalBackendProvider {
    pub fn new_local(backend: Arc<LocalMultiAgentBackend>) -> Self {
        Self {
            backend: Some(backend),
        }
    }

    pub fn new_cloud() -> Self {
        Self { backend: None }
    }

    pub fn get(&self) -> Option<Arc<LocalMultiAgentBackend>> {
        self.backend.clone()
    }
}

impl Entity for LocalBackendProvider {
    type Event = ();
}

impl SingletonEntity for LocalBackendProvider {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cloud_mode_returns_none() {
        let provider = LocalBackendProvider::new_cloud();
        assert!(provider.get().is_none());
    }
}
