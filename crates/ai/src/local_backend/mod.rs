#[cfg(test)]
mod tests;

pub mod tool_loop;

use std::pin::Pin;
use std::sync::Arc;

use async_trait::async_trait;
use futures::Stream;
use warp_multi_agent_api::ResponseEvent;

pub type ProviderEvent = Result<ResponseEvent, anyhow::Error>;

/// Non-WASM variant requires `Send`; WASM is single-threaded so the bound is dropped.
#[cfg(not(target_family = "wasm"))]
pub type ProviderStream = Pin<Box<dyn Stream<Item = ProviderEvent> + Send + 'static>>;

#[cfg(target_family = "wasm")]
pub type ProviderStream = Pin<Box<dyn Stream<Item = ProviderEvent>>>;

#[derive(Clone)]
pub struct RequestParams {
    /// Protobuf request forwarded from `generate_multi_agent_output`.
    pub request: warp_multi_agent_api::Request,
}

/// Stream contract: Init → ClientActions* → Finished (SPEC §5.2).
#[cfg_attr(not(target_family = "wasm"), async_trait)]
#[cfg_attr(target_family = "wasm", async_trait(?Send))]
pub trait LocalProviderBackend: Send + Sync + 'static {
    async fn stream_request(&self, params: RequestParams) -> ProviderStream;
}

pub struct LocalMultiAgentBackend {
    /// ADR-0002: adapters must use this client, not construct their own reqwest::Client.
    pub http_client: Arc<http_client::Client>,
    backend: Arc<dyn LocalProviderBackend>,
}

impl LocalMultiAgentBackend {
    pub fn new(
        http_client: Arc<http_client::Client>,
        backend: Arc<dyn LocalProviderBackend>,
    ) -> Arc<Self> {
        Arc::new(Self {
            http_client,
            backend,
        })
    }

    pub fn backend(&self) -> &Arc<dyn LocalProviderBackend> {
        &self.backend
    }
}
