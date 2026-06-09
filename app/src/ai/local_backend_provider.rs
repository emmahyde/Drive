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

    pub(crate) fn new_cloud() -> Self {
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
    use ai::local_backend::{LocalProviderBackend, ProviderStream, RequestParams as BackendParams};
    use async_trait::async_trait;

    struct NullBackend;

    #[cfg_attr(not(target_family = "wasm"), async_trait)]
    #[cfg_attr(target_family = "wasm", async_trait(?Send))]
    impl LocalProviderBackend for NullBackend {
        async fn stream_request(&self, _params: BackendParams) -> ProviderStream {
            Box::pin(futures::stream::empty())
        }
    }

    fn test_backend() -> Arc<LocalMultiAgentBackend> {
        LocalMultiAgentBackend::new(
            Arc::new(http_client::Client::new_for_test()),
            Arc::new(NullBackend) as Arc<dyn LocalProviderBackend>,
        )
    }

    #[test]
    fn cloud_mode_returns_none() {
        let provider = LocalBackendProvider::new_cloud();
        assert!(provider.get().is_none());
    }

    #[test]
    fn local_mode_returns_some() {
        let provider = LocalBackendProvider::new_local(test_backend());
        assert!(provider.get().is_some());
    }
}
