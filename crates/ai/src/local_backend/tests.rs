use std::sync::Arc;

use async_trait::async_trait;
use futures::stream;

use super::{LocalMultiAgentBackend, LocalProviderBackend, ProviderStream, RequestParams};

struct OkBackend;

#[cfg_attr(not(target_family = "wasm"), async_trait)]
#[cfg_attr(target_family = "wasm", async_trait(?Send))]
impl LocalProviderBackend for OkBackend {
    async fn stream_request(&self, _params: RequestParams) -> ProviderStream {
        let ev = warp_multi_agent_api::ResponseEvent::default();
        Box::pin(stream::once(async move { Ok(ev) }))
    }
}

#[test]
fn backend_is_stored_and_retrievable() {
    let backend = Arc::new(OkBackend);
    let mab = LocalMultiAgentBackend::new(backend.clone() as Arc<dyn LocalProviderBackend>);
    assert!(Arc::ptr_eq(
        mab.backend(),
        &(backend as Arc<dyn LocalProviderBackend>)
    ));
}

#[cfg(not(target_family = "wasm"))]
#[tokio::test]
async fn ok_backend_yields_one_event() {
    use futures::StreamExt as _;

    let backend = Arc::new(OkBackend) as Arc<dyn LocalProviderBackend>;
    let mut stream = backend
        .stream_request(RequestParams {
            request: warp_multi_agent_api::Request::default(),
        })
        .await;

    let ev = stream.next().await;
    assert!(ev.is_some(), "stream should yield at least one event");
    assert!(ev.unwrap().is_ok());

    let done = stream.next().await;
    assert!(done.is_none(), "stream should be exhausted after one event");
}
