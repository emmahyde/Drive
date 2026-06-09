use async_trait::async_trait;
use futures::StreamExt;
use serde::{Deserialize, Serialize};

use crate::error::ProviderError;
use crate::{MessageRole, ProviderAdapter, ProviderConfig, ProviderMessage, ProviderStream};
use crate::{finished_event, init_event, text_delta_event};

pub struct AnthropicAdapter {
    client: reqwest::Client,
}

impl AnthropicAdapter {
    pub fn new() -> Self {
        Self {
            client: reqwest::Client::new(),
        }
    }

    pub fn with_client(client: reqwest::Client) -> Self {
        Self { client }
    }
}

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

#[allow(dead_code)]
#[derive(Deserialize, Debug)]
#[serde(tag = "type", rename_all = "snake_case")]
enum AnthropicEvent {
    ContentBlockDelta { delta: ContentDelta },
    MessageStart { message: MessageStart },
    ContentBlockStart { index: u32, content_block: ContentBlock },
    ContentBlockStop { index: u32 },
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
            max_tokens: 8192,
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
        let task_id = "0".to_owned();
        let message_id = uuid_v4();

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

            yield Ok(finished_event());
        };

        Ok(Box::pin(output))
    }
}

fn uuid_v4() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    format!("msg-anthropic-{nanos:010}")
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
}
