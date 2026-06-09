pub mod anthropic;
pub mod error;
pub mod google;
pub mod openai;
pub mod openai_compat;
#[cfg(feature = "test-util")]
pub mod mock;

pub mod tool_loop;

pub use error::ProviderError;

use std::pin::Pin;
use std::sync::Arc;

use async_trait::async_trait;
use futures::Stream;
use warp_multi_agent_api as api;

/// Non-WASM variant requires `Send`; WASM is single-threaded so the bound is dropped.
#[cfg(not(target_family = "wasm"))]
pub type ProviderStream =
    Pin<Box<dyn Stream<Item = Result<api::ResponseEvent, ProviderError>> + Send + 'static>>;

#[cfg(target_family = "wasm")]
pub type ProviderStream = Pin<Box<dyn Stream<Item = Result<api::ResponseEvent, ProviderError>>>>;

/// Configuration for a single provider call, derived from
/// `warp_multi_agent_api::Request` plus a resolved API key.
#[derive(Debug, Clone)]
pub struct ProviderConfig {
    /// Base URL of the provider endpoint (e.g. `https://api.openai.com`).
    pub base_url: String,
    /// API key for bearer-token authentication.
    pub api_key: String,
    /// Model identifier as understood by the provider (e.g. `gpt-4o`).
    pub model: String,
    /// Maximum tokens the provider may generate.
    ///
    /// `None` means "use the provider adapter's built-in default".
    pub max_tokens: Option<u32>,
}

/// Minimal representation of a conversation turn fed to the provider.
#[derive(Debug, Clone)]
pub struct ProviderMessage {
    pub role: MessageRole,
    pub content: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MessageRole {
    System,
    User,
    Assistant,
}

/// Placeholder task-id used until Wave 2.1 wires real task context.
pub(crate) const DEFAULT_TASK_ID: &str = "0";

/// A single provider adapter.
///
/// Implementors translate a list of conversation messages plus provider
/// config into a `ProviderStream`. The stream MUST emit at least one
/// `ResponseEvent` and MUST end with a `Finished(StreamFinished { … })`.
#[async_trait]
pub trait ProviderAdapter: Send + Sync + 'static {
    /// Unique kebab-case identifier (e.g. `"openai"`, `"anthropic"`).
    fn id(&self) -> &'static str;

    /// Send `messages` to the provider and return a streaming response.
    async fn stream(
        &self,
        config: &ProviderConfig,
        messages: Vec<ProviderMessage>,
    ) -> Result<ProviderStream, ProviderError>;
}

/// Protobuf request forwarded from `generate_multi_agent_output`.
#[derive(Clone)]
pub struct RequestParams {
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

/// Build a `ProviderConfig` from an explicit base URL, API key, and model.
pub fn config_from_request(
    base_url: impl Into<String>,
    api_key: impl Into<String>,
    model: impl Into<String>,
) -> ProviderConfig {
    ProviderConfig {
        base_url: base_url.into(),
        api_key: api_key.into(),
        model: model.into(),
        max_tokens: None,
    }
}

/// Extract a flat list of `ProviderMessage`s from a `warp_multi_agent_api::Request`.
///
/// Only handles the `UserInputs` path (the common agent path). Other input
/// types are not supported by the BYOK path in Wave 2.2.
pub fn messages_from_request(
    request: &api::Request,
) -> Result<Vec<ProviderMessage>, ProviderError> {
    use api::request::input::Type;

    let input = request
        .input
        .as_ref()
        .ok_or_else(|| ProviderError::InvalidRequest("request has no input".into()))?;

    match &input.r#type {
        Some(Type::UserInputs(user_inputs)) => {
            let mut messages = Vec::new();
            for ui in &user_inputs.inputs {
                use api::request::input::user_inputs::user_input::Input;
                match ui.input.as_ref() {
                    Some(Input::UserQuery(uq)) => {
                        messages.push(ProviderMessage {
                            role: MessageRole::User,
                            content: uq.query.clone(),
                        });
                    }
                    // Wave 2.3 handles the tool-call loop; skip results for now.
                    Some(Input::ToolCallResult(_)) => {}
                    _ => {}
                }
            }
            Ok(messages)
        }
        // ResumeConversation carries no new user text; providers reject empty message lists.
        Some(Type::ResumeConversation(_)) => Err(ProviderError::UnsupportedInputType),
        None | Some(_) => Err(ProviderError::UnsupportedInputType),
    }
}

/// Collect assistant messages from the `task_context` of a request so
/// that they can be prepended as prior-turn context.
pub fn assistant_messages_from_task_context(request: &api::Request) -> Vec<ProviderMessage> {
    let mut messages = Vec::new();
    let tasks = match request.task_context.as_ref() {
        Some(tc) => &tc.tasks,
        None => return messages,
    };

    use api::message::Message;
    for task in tasks {
        for msg in &task.messages {
            match msg.message.as_ref() {
                Some(Message::AgentOutput(ao)) => {
                    if !ao.text.is_empty() {
                        messages.push(ProviderMessage {
                            role: MessageRole::Assistant,
                            content: ao.text.clone(),
                        });
                    }
                }
                Some(Message::UserQuery(uq)) => {
                    if !uq.query.is_empty() {
                        messages.push(ProviderMessage {
                            role: MessageRole::User,
                            content: uq.query.clone(),
                        });
                    }
                }
                _ => {}
            }
        }
    }
    messages
}

/// Build a terminal `StreamFinished` `ResponseEvent`.
pub fn finished_event() -> api::ResponseEvent {
    use api::response_event::stream_finished as sf;
    api::ResponseEvent {
        r#type: Some(api::response_event::Type::Finished(
            api::response_event::StreamFinished {
                reason: Some(sf::Reason::Done(sf::Done {})),
                conversation_usage_metadata: None,
                token_usage: vec![],
                should_refresh_model_config: false,
                request_cost: None,
            },
        )),
    }
}

/// Build a streaming text-delta `ResponseEvent` (SPEC §5.2 / ADR-0003).
pub fn text_delta_event(task_id: &str, message_id: &str, text: &str) -> api::ResponseEvent {
    use api::client_action as ca;

    let msg = api::Message {
        id: message_id.to_owned(),
        task_id: task_id.to_owned(),
        request_id: String::new(),
        timestamp: None,
        citations: vec![],
        server_message_data: String::new(),
        message: Some(api::message::Message::AgentOutput(api::message::AgentOutput {
            text: text.to_owned(),
            ..Default::default()
        })),
    };

    // mask path "message.agent_output.text" tells the task store to *append*
    // the delta text rather than replace the whole message.
    let mask = prost_types::FieldMask {
        paths: vec!["message.agent_output.text".to_owned()],
    };

    api::ResponseEvent {
        r#type: Some(api::response_event::Type::ClientActions(
            api::response_event::ClientActions {
                actions: vec![api::ClientAction {
                    action: Some(ca::Action::AppendToMessageContent(
                        ca::AppendToMessageContent {
                            task_id: task_id.to_owned(),
                            message: Some(msg),
                            mask: Some(mask),
                        },
                    )),
                }],
            },
        )),
    }
}

/// Build a `StreamInit` `ResponseEvent`.
pub fn init_event(conversation_id: impl Into<String>) -> api::ResponseEvent {
    api::ResponseEvent {
        r#type: Some(api::response_event::Type::Init(
            api::response_event::StreamInit {
                conversation_id: conversation_id.into(),
                request_id: uuid::Uuid::new_v4().to_string(),
                run_id: uuid::Uuid::new_v4().to_string(),
            },
        )),
    }
}

/// Lightweight message-id generator used until Wave 2.1 wires in the `uuid` crate.
pub(crate) fn gen_message_id(prefix: &str) -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    // as_nanos() gives total nanos since UNIX_EPOCH — monotonically increasing.
    // subsec_nanos() resets every second, producing collisions across seconds.
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("msg-{prefix}-{nanos:020}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_finished_event_has_done_reason() {
        let ev = finished_event();
        match ev.r#type {
            Some(api::response_event::Type::Finished(sf)) => {
                assert!(
                    matches!(
                        sf.reason,
                        Some(api::response_event::stream_finished::Reason::Done(_))
                    ),
                    "expected Done reason"
                );
            }
            other => panic!("expected Finished, got {other:?}"),
        }
    }

    #[test]
    fn test_init_event_carries_conversation_id() {
        let ev = init_event("conv-123");
        match ev.r#type {
            Some(api::response_event::Type::Init(init)) => {
                assert_eq!(init.conversation_id, "conv-123");
            }
            other => panic!("expected Init, got {other:?}"),
        }
    }

    #[test]
    fn test_init_event_generates_non_empty_request_and_run_ids() {
        let ev = init_event("conv-abc");
        match ev.r#type {
            Some(api::response_event::Type::Init(init)) => {
                assert!(!init.request_id.is_empty(), "request_id must be a generated UUID");
                assert!(!init.run_id.is_empty(), "run_id must be a generated UUID");
                assert_ne!(init.request_id, init.run_id, "request_id and run_id should be distinct");
            }
            other => panic!("expected Init, got {other:?}"),
        }
    }

    #[test]
    fn test_text_delta_event_embeds_text() {
        let ev = text_delta_event("task-1", "msg-1", "hello");
        match ev.r#type {
            Some(api::response_event::Type::ClientActions(ca)) => {
                let action = ca.actions.first().expect("expected an action");
                match action.action.as_ref().expect("action present") {
                    api::client_action::Action::AppendToMessageContent(append) => {
                        let msg = append.message.as_ref().expect("message present");
                        match msg.message.as_ref().expect("message variant present") {
                            api::message::Message::AgentOutput(ao) => {
                                assert_eq!(ao.text, "hello");
                            }
                            other => panic!("expected AgentOutput, got {other:?}"),
                        }
                        let mask = append.mask.as_ref().expect("mask present");
                        assert_eq!(mask.paths, vec!["message.agent_output.text"]);
                        assert_eq!(append.task_id, "task-1");
                    }
                    other => panic!("expected AppendToMessageContent, got {other:?}"),
                }
            }
            other => panic!("expected ClientActions, got {other:?}"),
        }
    }

    #[test]
    fn test_messages_from_request_empty_input_returns_error() {
        let request = api::Request::default();
        let result = messages_from_request(&request);
        assert!(result.is_err(), "expected error for missing input");
    }

    #[test]
    fn test_messages_from_request_user_inputs_path() {
        use api::request::input::{user_inputs::{user_input::Input, UserInput}, Type, UserInputs};

        let request = api::Request {
            input: Some(api::request::Input {
                r#type: Some(Type::UserInputs(UserInputs {
                    inputs: vec![UserInput {
                        input: Some(Input::UserQuery(api::request::input::UserQuery {
                            query: "hello from user".into(),
                            ..Default::default()
                        })),
                    }],
                })),
                ..Default::default()
            }),
            ..Default::default()
        };

        let msgs = messages_from_request(&request).expect("should succeed");
        assert_eq!(msgs.len(), 1);
        assert_eq!(msgs[0].role, MessageRole::User);
        assert_eq!(msgs[0].content, "hello from user");
    }

    #[test]
    fn test_messages_from_request_resume_conversation_returns_error() {
        use api::request::input::{Type, ResumeConversation};

        let request = api::Request {
            input: Some(api::request::Input {
                r#type: Some(Type::ResumeConversation(ResumeConversation::default())),
                ..Default::default()
            }),
            ..Default::default()
        };

        let result = messages_from_request(&request);
        assert!(
            matches!(result, Err(ProviderError::UnsupportedInputType)),
            "ResumeConversation must return UnsupportedInputType, got: {result:?}"
        );
    }

    #[test]
    fn test_config_from_request_builds_config() {
        let cfg = config_from_request(
            "https://api.openai.com",
            "sk-test",
            "gpt-4o",
        );
        assert_eq!(cfg.base_url, "https://api.openai.com");
        assert_eq!(cfg.api_key, "sk-test");
        assert_eq!(cfg.model, "gpt-4o");
    }

    #[test]
    fn test_gen_message_id_uses_total_nanos_not_subsec() {
        // subsec_nanos() resets every second and fits in 10 decimal digits (< 10^9).
        // as_nanos() since UNIX_EPOCH in 2024+ exceeds 1.7×10^18, requiring > 17 digits.
        // Verify the suffix has enough magnitude to be a total-epoch count.
        let id = gen_message_id("x");
        assert!(id.starts_with("msg-x-"), "id={id}");
        let suffix = id.strip_prefix("msg-x-").unwrap();
        let nanos: u128 = suffix.trim_start_matches('0').parse().expect("numeric suffix");
        // 1.5×10^18 ns ≈ year 2017; anything from a live clock must exceed this.
        assert!(nanos > 1_500_000_000_000_000_000, "suffix looks like subsec_nanos, got {nanos}");
    }

    #[test]
    fn test_gen_message_id_contains_prefix() {
        let id = gen_message_id("anthropic");
        assert!(id.starts_with("msg-anthropic-"), "id={id}");
    }

    #[test]
    fn test_config_from_request_max_tokens_defaults_none() {
        let cfg = config_from_request("https://example.com", "key", "model");
        assert!(cfg.max_tokens.is_none(), "max_tokens should default to None");
    }

    #[test]
    fn test_assistant_messages_from_task_context_empty_request() {
        let request = api::Request::default();
        let msgs = assistant_messages_from_task_context(&request);
        assert!(msgs.is_empty(), "no task_context should yield empty vec");
    }

    #[test]
    fn test_assistant_messages_from_task_context_agent_output_and_user_query() {
        use api::message::{AgentOutput, Message, UserQuery};

        let task = api::Task {
            messages: vec![
                api::Message {
                    id: "m1".into(),
                    task_id: "t1".into(),
                    message: Some(Message::AgentOutput(AgentOutput {
                        text: "assistant reply".into(),
                        ..Default::default()
                    })),
                    ..Default::default()
                },
                api::Message {
                    id: "m2".into(),
                    task_id: "t1".into(),
                    message: Some(Message::UserQuery(UserQuery {
                        query: "user follow-up".into(),
                        ..Default::default()
                    })),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };

        let request = api::Request {
            task_context: Some(api::request::TaskContext {
                tasks: vec![task],
                ..Default::default()
            }),
            ..Default::default()
        };

        let msgs = assistant_messages_from_task_context(&request);
        assert_eq!(msgs.len(), 2);
        assert_eq!(msgs[0].role, MessageRole::Assistant);
        assert_eq!(msgs[0].content, "assistant reply");
        assert_eq!(msgs[1].role, MessageRole::User);
        assert_eq!(msgs[1].content, "user follow-up");
    }

    #[test]
    fn test_assistant_messages_from_task_context_skips_empty_text() {
        use api::message::{AgentOutput, Message};

        let task = api::Task {
            messages: vec![
                api::Message {
                    id: "m1".into(),
                    task_id: "t1".into(),
                    message: Some(Message::AgentOutput(AgentOutput {
                        text: String::new(),
                        ..Default::default()
                    })),
                    ..Default::default()
                },
                api::Message {
                    id: "m2".into(),
                    task_id: "t1".into(),
                    message: Some(Message::AgentOutput(AgentOutput {
                        text: "non-empty".into(),
                        ..Default::default()
                    })),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };

        let request = api::Request {
            task_context: Some(api::request::TaskContext {
                tasks: vec![task],
                ..Default::default()
            }),
            ..Default::default()
        };

        let msgs = assistant_messages_from_task_context(&request);
        assert_eq!(msgs.len(), 1);
        assert_eq!(msgs[0].content, "non-empty");
    }

    // Wave 2.3: replace with an integration test against the real task store that
    // verifies AppendToMessageContent with mask path "message.agent_output.text"
    // actually appends text rather than replacing the whole message.
    // The path is derived from proto field naming conventions (see
    // app/src/ai/agent/conversation.rs:2852) but is not validated here.
    #[test]
    #[ignore = "Wave 2.3: proto FieldMask path validation against real task store (ADR-0003)"]
    fn field_mask_path_message_agent_output_text_is_validated_by_task_store() {
        panic!("replace with integration test in Wave 2.3");
    }
}
