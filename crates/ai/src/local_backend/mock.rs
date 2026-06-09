use std::sync::{Arc, Mutex};

use async_trait::async_trait;

use super::{
    finished_event, ProviderAdapter, ProviderConfig, ProviderError, ProviderMessage,
    ProviderStream,
};
use warp_multi_agent_api as api;

/// A recorded call to [`MockProviderAdapter::stream`]: config + messages sent.
#[derive(Debug, Clone)]
pub struct CapturedCall {
    pub config: ProviderConfig,
    pub messages: Vec<ProviderMessage>,
}

/// Test double for [`ProviderAdapter`]: replays programmed events and records invocations.
///
/// `MockProviderAdapter` itself has no dependency on `mockito`; downstream crates that enable
/// `ai/test-util` do NOT need to add `mockito` to their own `[dev-dependencies]`.  The
/// `mockito`-bound tests live only in the individual adapter modules (`openai`, `anthropic`,
/// `google`) and are compiled only within this crate.
#[derive(Clone)]
pub struct MockProviderAdapter {
    /// Events to emit on the next `stream()` call, in FIFO order.
    events: Arc<Mutex<Vec<api::ResponseEvent>>>,
    calls: Arc<Mutex<Vec<CapturedCall>>>,
}

impl MockProviderAdapter {
    pub fn new() -> Self {
        Self {
            events: Arc::new(Mutex::new(Vec::new())),
            calls: Arc::new(Mutex::new(Vec::new())),
        }
    }

    /// Queues events for the next `stream()` call; appends `Finished` automatically if absent.
    ///
    /// NOTE: all queued events are consumed by the first `stream()` call. Multiple
    /// `push_events` calls before a single `stream()` call merge into one batch — per-call
    /// isolation requires a fresh `push_events` before each `stream()` invocation.
    pub fn push_events(&self, mut events: Vec<api::ResponseEvent>) {
        let already_finished = events.iter().any(|e| {
            matches!(
                e.r#type,
                Some(api::response_event::Type::Finished(_))
            )
        });
        if !already_finished {
            events.push(finished_event());
        }
        self.events.lock().unwrap().extend(events);
    }

    /// Returns a snapshot of all recorded invocations in call order.
    pub fn calls(&self) -> Vec<CapturedCall> {
        self.calls.lock().unwrap().clone()
    }
}

impl Default for MockProviderAdapter {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl ProviderAdapter for MockProviderAdapter {
    fn id(&self) -> &'static str {
        "mock"
    }

    async fn stream(
        &self,
        config: &ProviderConfig,
        messages: Vec<ProviderMessage>,
    ) -> Result<ProviderStream, ProviderError> {
        self.calls.lock().unwrap().push(CapturedCall {
            config: config.clone(),
            messages: messages.clone(),
        });

        // Drain the queued events; if none were programmed, emit just Finished.
        let queued: Vec<api::ResponseEvent> =
            std::mem::take(&mut *self.events.lock().unwrap());
        let events = if queued.is_empty() {
            vec![finished_event()]
        } else {
            queued
        };

        let stream = async_stream::stream! {
            for event in events {
                yield Ok(event);
            }
        };

        Ok(Box::pin(stream))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::StreamExt;
    use super::super::{init_event, text_delta_event, MessageRole, ProviderMessage, DEFAULT_TASK_ID};

    fn make_config() -> ProviderConfig {
        ProviderConfig {
            base_url: "https://mock.test".into(),
            api_key: "key".into(),
            model: "mock-model".into(),
            max_tokens: None,
        }
    }

    #[tokio::test]
    async fn mock_emits_programmed_events_then_finished() {
        let adapter = MockProviderAdapter::new();
        adapter.push_events(vec![
            init_event("conv-1"),
            text_delta_event(DEFAULT_TASK_ID, "msg-1", "hello"),
        ]);

        let mut stream = adapter
            .stream(&make_config(), vec![])
            .await
            .expect("stream should open");

        let mut collected = Vec::new();
        while let Some(ev) = stream.next().await {
            collected.push(ev.expect("no error"));
        }

        // init + text_delta + auto-appended Finished = 3
        assert_eq!(collected.len(), 3);
        assert!(matches!(
            collected.last().unwrap().r#type,
            Some(api::response_event::Type::Finished(_))
        ));
    }

    #[tokio::test]
    async fn mock_records_calls() {
        let adapter = MockProviderAdapter::new();
        let config = make_config();
        let msgs = vec![ProviderMessage {
            role: MessageRole::User,
            content: "ping".into(),
        }];

        let mut stream = adapter.stream(&config, msgs.clone()).await.unwrap();
        while stream.next().await.is_some() {}

        let calls = adapter.calls();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].config.model, "mock-model");
        assert_eq!(calls[0].messages[0].content, "ping");
    }

    #[tokio::test]
    async fn mock_with_no_events_still_emits_finished() {
        let adapter = MockProviderAdapter::new();
        let mut stream = adapter.stream(&make_config(), vec![]).await.unwrap();
        let events: Vec<_> = stream.by_ref().collect().await;
        assert_eq!(events.len(), 1);
        assert!(matches!(
            events[0].as_ref().unwrap().r#type,
            Some(api::response_event::Type::Finished(_))
        ));
    }

    #[tokio::test]
    async fn mock_two_push_events_merge_into_one_stream_call() {
        // Two push_events calls before one stream() call merge into one batch.
        // Neither batch contains a Finished, so push_events appends one to each,
        // yielding: init + Finished(auto) + text_delta + Finished(auto) = 4 events.
        let adapter = MockProviderAdapter::new();
        adapter.push_events(vec![init_event("conv-a")]);
        adapter.push_events(vec![text_delta_event(DEFAULT_TASK_ID, "msg-1", "hi")]);

        let mut stream = adapter.stream(&make_config(), vec![]).await.unwrap();
        let events: Vec<_> = stream.by_ref().collect().await;

        assert_eq!(events.len(), 4, "expected init+Finished+delta+Finished = 4 events, got {}", events.len());
        assert!(matches!(
            events.last().unwrap().as_ref().unwrap().r#type,
            Some(api::response_event::Type::Finished(_))
        ), "last event must be Finished");
    }
}
