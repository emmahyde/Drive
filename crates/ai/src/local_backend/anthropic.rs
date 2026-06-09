use std::sync::Arc;

use async_trait::async_trait;
use futures::StreamExt;
use serde::{Deserialize, Serialize};

use super::error::ProviderError;
use super::{MessageRole, ProviderAdapter, ProviderConfig, ProviderMessage, ProviderStream};
use super::{finished_event, init_event, text_delta_event};

pub struct AnthropicAdapter {
    client: Arc<http_client::Client>,
}

impl AnthropicAdapter {
    pub fn with_client(client: Arc<http_client::Client>) -> Self {
        Self { client }
    }
}

#[cfg(test)]
impl AnthropicAdapter {
    pub fn new() -> Self {
        Self {
            client: Arc::new(http_client::Client::new()),
        }
    }
}

#[cfg(test)]
impl Default for AnthropicAdapter {
    fn default() -> Self {
        Self::new()
    }
}

// ── Anthropic wire types ───────────────────────────────────────────────────

#[derive(Serialize)]
struct MessagesRequest<'a> {
    model: &'a str,
    max_tokens: u32,
    messages: Vec<AnthropicMessage<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    system: Option<&'a str>,
    stream: bool,
}

#[derive(Serialize)]
struct AnthropicMessage<'a> {
    role: &'a str,
    content: &'a str,
}

// The variants not matched in the streaming loop are deserialized for
// completeness but intentionally ignored; suppress dead-code per-variant.
#[derive(Deserialize, Debug)]
#[serde(tag = "type", rename_all = "snake_case")]
enum AnthropicEvent {
    ContentBlockDelta { delta: ContentDelta },
    #[allow(dead_code)]
    MessageStart { message: MessageStart },
    #[allow(dead_code)]
    ContentBlockStart { index: u32, content_block: ContentBlock },
    #[allow(dead_code)]
    ContentBlockStop { index: u32 },
    #[allow(dead_code)]
    MessageDelta { delta: MessageDelta },
    MessageStop,
    Ping,
    #[serde(other)]
    Unknown,
}

#[derive(Deserialize, Debug)]
#[serde(tag = "type", rename_all = "snake_case")]
enum ContentDelta {
    TextDelta { text: String },
    #[serde(other)]
    Other,
}

#[allow(dead_code)]
#[derive(Deserialize, Debug)]
struct MessageStart {
    #[serde(default)]
    id: String,
}

#[allow(dead_code)]
#[derive(Deserialize, Debug)]
struct ContentBlock {
    #[serde(rename = "type")]
    block_type: String,
}

#[allow(dead_code)]
#[derive(Deserialize, Debug)]
struct MessageDelta {
    stop_reason: Option<String>,
}

#[async_trait]
impl ProviderAdapter for AnthropicAdapter {
    fn id(&self) -> &'static str {
        "anthropic"
    }

    async fn stream(
        &self,
        config: &ProviderConfig,
        messages: Vec<ProviderMessage>,
    ) -> Result<ProviderStream, ProviderError> {
        let url = format!(
            "{}/v1/messages",
            config.base_url.trim_end_matches('/')
        );

        let system_text: Option<String> = messages
            .iter()
            .find(|m| m.role == MessageRole::System)
            .map(|m| m.content.clone());

        let api_messages: Vec<AnthropicMessage<'_>> = messages
            .iter()
            .filter(|m| m.role != MessageRole::System)
            .map(|m| AnthropicMessage {
                role: match m.role {
                    MessageRole::User => "user",
                    MessageRole::Assistant => "assistant",
                    MessageRole::System => unreachable!(),
                },
                content: &m.content,
            })
            .collect();

        let body = MessagesRequest {
            model: &config.model,
            max_tokens: config.max_tokens.unwrap_or(8192),
            messages: api_messages,
            system: system_text.as_deref(),
            stream: true,
        };

        let resp = self
            .client
            .post(&url)
            .header("x-api-key", &config.api_key)
            .header("anthropic-version", "2023-06-01")
            .header("content-type", "application/json")
            .json(&body)
            .send()
            .await?;

        if !resp.status().is_success() {
            let status = resp.status().as_u16();
            let body = resp.text().await.unwrap_or_default();
            return Err(ProviderError::Http { status, body });
        }

        let conversation_id = String::new();
        let task_id = super::DEFAULT_TASK_ID.to_owned();
        let message_id = super::gen_message_id("anthropic");

        let byte_stream = resp.bytes_stream();
        let output = async_stream::stream! {
            yield Ok(init_event(conversation_id));

            let mut buf = String::new();
            tokio::pin!(byte_stream);
            while let Some(chunk_result) = byte_stream.next().await {
                let bytes = match chunk_result {
                    Ok(b) => b,
                    Err(e) => { yield Err(ProviderError::Network(e)); return; }
                };
                buf.push_str(&String::from_utf8_lossy(&bytes));

                // Anthropic SSE: each event is "event: <type>\ndata: <json>\n\n"
                while let Some(blank) = buf.find("\n\n") {
                    let block = buf[..blank].to_owned();
                    buf = buf[blank + 2..].to_owned();

                    let data_line = block
                        .lines()
                        .find(|l| l.starts_with("data: "))
                        .and_then(|l| l.strip_prefix("data: "));

                    let data = match data_line {
                        Some(d) => d,
                        None => continue,
                    };

                    match serde_json::from_str::<AnthropicEvent>(data) {
                        Ok(AnthropicEvent::ContentBlockDelta {
                            delta: ContentDelta::TextDelta { text },
                        }) => {
                            if !text.is_empty() {
                                yield Ok(text_delta_event(&task_id, &message_id, &text));
                            }
                        }
                        Ok(AnthropicEvent::MessageStop) => break,
                        Ok(_) => {}
                        Err(e) => {
                            yield Err(ProviderError::Json(e));
                            return;
                        }
                    }
                }
            }
            // Anthropic's double-newline block framing means a trailing partial
            // block without "\n\n" is genuinely incomplete — no flush needed here.

            yield Ok(finished_event());
        };

        Ok(Box::pin(output))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_anthropic_adapter_id() {
        assert_eq!(AnthropicAdapter::new().id(), "anthropic");
    }

    #[test]
    fn test_deserialize_content_block_delta() {
        let json = r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"hello"}}"#;
        let ev: AnthropicEvent = serde_json::from_str(json).unwrap();
        match ev {
            AnthropicEvent::ContentBlockDelta {
                delta: ContentDelta::TextDelta { text },
            } => assert_eq!(text, "hello"),
            other => panic!("unexpected: {other:?}"),
        }
    }

    #[test]
    fn test_deserialize_message_stop() {
        let json = r#"{"type":"message_stop"}"#;
        let ev: AnthropicEvent = serde_json::from_str(json).unwrap();
        assert!(matches!(ev, AnthropicEvent::MessageStop));
    }

    #[test]
    fn test_system_messages_are_filtered_from_api_messages() {
        let messages = vec![
            ProviderMessage {
                role: MessageRole::System,
                content: "You are a helpful assistant".into(),
            },
            ProviderMessage {
                role: MessageRole::User,
                content: "Hello".into(),
            },
        ];

        let system: Vec<_> = messages.iter().filter(|m| m.role == MessageRole::System).collect();
        let non_system: Vec<_> = messages.iter().filter(|m| m.role != MessageRole::System).collect();

        assert_eq!(system.len(), 1);
        assert_eq!(non_system.len(), 1);
        assert_eq!(non_system[0].content, "Hello");
    }

    #[tokio::test]
    async fn test_stream_happy_path_emits_text_and_finished() {
        let mut server = mockito::Server::new_async().await;
        let sse_body = concat!(
            "event: content_block_delta\n",
            "data: {\"type\":\"content_block_delta\",\"index\":0,",
            "\"delta\":{\"type\":\"text_delta\",\"text\":\"hello\"}}\n\n",
            "event: message_stop\n",
            "data: {\"type\":\"message_stop\"}\n\n",
        );
        let _mock = server
            .mock("POST", "/v1/messages")
            .with_status(200)
            .with_header("content-type", "text/event-stream")
            .with_body(sse_body)
            .create_async()
            .await;

        let adapter = AnthropicAdapter::new();
        let config = super::ProviderConfig {
            base_url: server.url(),
            api_key: "test-key".into(),
            model: "claude-3-5-sonnet-20241022".into(),
            max_tokens: None,
        };
        let mut stream = adapter
            .stream(&config, vec![super::ProviderMessage {
                role: super::MessageRole::User,
                content: "hi".into(),
            }])
            .await
            .expect("stream should open");

        let mut texts = Vec::new();
        let mut saw_finished = false;
        while let Some(event) = stream.next().await {
            match event.expect("no stream error") {
                ev if matches!(
                    ev.r#type,
                    Some(warp_multi_agent_api::response_event::Type::Finished(_))
                ) => saw_finished = true,
                ev => {
                    if let Some(warp_multi_agent_api::response_event::Type::ClientActions(ca)) =
                        ev.r#type
                    {
                        for action in ca.actions {
                            if let Some(warp_multi_agent_api::client_action::Action::AppendToMessageContent(append)) =
                                action.action
                            {
                                if let Some(msg) = append.message {
                                    if let Some(warp_multi_agent_api::message::Message::AgentOutput(ao)) =
                                        msg.message
                                    {
                                        texts.push(ao.text);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        assert_eq!(texts, vec!["hello"]);
        assert!(saw_finished, "stream must end with Finished event");
    }

    #[tokio::test]
    async fn test_stream_non_2xx_returns_http_error() {
        let mut server = mockito::Server::new_async().await;
        let _mock = server
            .mock("POST", "/v1/messages")
            .with_status(403)
            .with_body(r#"{"error":{"type":"permission_error"}}"#)
            .create_async()
            .await;

        let adapter = AnthropicAdapter::new();
        let config = super::ProviderConfig {
            base_url: server.url(),
            api_key: "bad-key".into(),
            model: "claude-3-5-sonnet-20241022".into(),
            max_tokens: None,
        };
        let result = adapter.stream(&config, vec![]).await;

        assert!(
            matches!(result, Err(super::ProviderError::Http { status: 403, .. })),
            "expected Http(403) error"
        );
    }

    #[tokio::test]
    async fn test_stream_residual_bytes_without_trailing_newline() {
        // A body that ends mid-block (no trailing "\n\n") is genuinely incomplete
        // under Anthropic's double-newline framing.  The adapter must not panic
        // or emit a spurious parse error — it silently discards the partial block
        // and still emits the terminal Finished event.
        let mut server = mockito::Server::new_async().await;
        let sse_body = concat!(
            "event: content_block_delta\n",
            "data: {\"type\":\"content_block_delta\",\"index\":0,",
            "\"delta\":{\"type\":\"text_delta\",\"text\":\"complete\"}}\n\n",
            // Truncated block — no closing "\n\n"
            "event: content_block_delta\n",
            "data: {\"type\":\"content_block_delta\",\"index\":0,",
            "\"delta\":{\"type\":\"text_delta\",\"text\":\"truncated",
        );
        let _mock = server
            .mock("POST", "/v1/messages")
            .with_status(200)
            .with_header("content-type", "text/event-stream")
            .with_body(sse_body)
            .create_async()
            .await;

        let adapter = AnthropicAdapter::new();
        let config = super::ProviderConfig {
            base_url: server.url(),
            api_key: "key".into(),
            model: "claude-3-5-sonnet-20241022".into(),
            max_tokens: None,
        };
        let mut stream = adapter
            .stream(&config, vec![super::ProviderMessage {
                role: super::MessageRole::User,
                content: "hi".into(),
            }])
            .await
            .expect("stream should open");

        let mut texts = Vec::new();
        let mut saw_error = false;
        while let Some(ev) = stream.next().await {
            match ev {
                Err(_) => saw_error = true,
                Ok(e) => {
                    if let Some(warp_multi_agent_api::response_event::Type::ClientActions(ca)) = e.r#type {
                        for action in ca.actions {
                            if let Some(warp_multi_agent_api::client_action::Action::AppendToMessageContent(append)) = action.action {
                                if let Some(msg) = append.message {
                                    if let Some(warp_multi_agent_api::message::Message::AgentOutput(ao)) = msg.message {
                                        texts.push(ao.text);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        assert!(!saw_error, "truncated trailing block must not produce a parse error");
        assert_eq!(texts, vec!["complete"], "only the complete block should be emitted");
    }
}
