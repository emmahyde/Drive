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

struct ContractBackend;

#[cfg_attr(not(target_family = "wasm"), async_trait)]
#[cfg_attr(target_family = "wasm", async_trait(?Send))]
impl LocalProviderBackend for ContractBackend {
    async fn stream_request(&self, _params: RequestParams) -> ProviderStream {
        use warp_multi_agent_api::response_event::{self, StreamFinished, stream_finished};
        use warp_multi_agent_api::ResponseEvent;
        let init = ResponseEvent {
            r#type: Some(response_event::Type::Init(response_event::StreamInit {
                request_id: "test-req".into(),
                ..Default::default()
            })),
        };
        let finished = ResponseEvent {
            r#type: Some(response_event::Type::Finished(StreamFinished {
                reason: Some(stream_finished::Reason::Done(stream_finished::Done {})),
                ..Default::default()
            })),
        };
        Box::pin(stream::iter(vec![Ok(init), Ok(finished)]))
    }
}

fn test_http_client() -> Arc<http_client::Client> {
    Arc::new(http_client::Client::new_for_test())
}

#[test]
fn backend_is_stored_and_retrievable() {
    let backend = Arc::new(OkBackend);
    let mab = LocalMultiAgentBackend::new(
        test_http_client(),
        backend.clone() as Arc<dyn LocalProviderBackend>,
    );
    assert!(Arc::ptr_eq(
        mab.backend(),
        &(backend as Arc<dyn LocalProviderBackend>)
    ));
}

#[test]
fn http_client_is_stored() {
    let client = test_http_client();
    let mab = LocalMultiAgentBackend::new(
        client.clone(),
        Arc::new(OkBackend) as Arc<dyn LocalProviderBackend>,
    );
    assert!(Arc::ptr_eq(&mab.http_client, &client));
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

#[cfg(not(target_family = "wasm"))]
#[tokio::test]
async fn contract_backend_emits_init_then_finished() {
    use futures::StreamExt as _;
    use warp_multi_agent_api::response_event;

    let backend = Arc::new(ContractBackend) as Arc<dyn LocalProviderBackend>;
    let mut stream = backend
        .stream_request(RequestParams {
            request: warp_multi_agent_api::Request::default(),
        })
        .await;

    let first = stream.next().await.expect("expected Init event").unwrap();
    assert!(
        matches!(first.r#type, Some(response_event::Type::Init(_))),
        "first event must be Init"
    );

    let second = stream.next().await.expect("expected Finished event").unwrap();
    assert!(
        matches!(second.r#type, Some(response_event::Type::Finished(_))),
        "second event must be Finished"
    );

    assert!(stream.next().await.is_none(), "stream must be exhausted after Finished");
}
