use async_trait::async_trait;
use futures::StreamExt;
use serde::{Deserialize, Serialize};

use super::error::ProviderError;
use super::{MessageRole, ProviderAdapter, ProviderConfig, ProviderMessage, ProviderStream};
use super::{finished_event, init_event, text_delta_event};

pub struct OpenAiAdapter {
    client: reqwest::Client,
}

impl OpenAiAdapter {
    /// Production constructor — caller must supply an allowlist-enforced client (ADR-0002).
    pub fn with_client(client: reqwest::Client) -> Self {
        Self { client }
    }
}

#[cfg(test)]
impl OpenAiAdapter {
    pub fn new() -> Self {
        Self {
            client: reqwest::Client::new(),
        }
    }
}

#[cfg(test)]
impl Default for OpenAiAdapter {
    fn default() -> Self {
        Self::new()
    }
}

// ── OpenAI wire types ──────────────────────────────────────────────────────

#[derive(Serialize)]
struct ChatRequest<'a> {
    model: &'a str,
    messages: Vec<ChatMessage<'a>>,
    stream: bool,
}

#[derive(Serialize)]
struct ChatMessage<'a> {
    role: &'a str,
    content: &'a str,
}

#[derive(Deserialize, Debug)]
struct StreamChunk {
    choices: Vec<Choice>,
}

#[derive(Deserialize, Debug)]
struct Choice {
    delta: Delta,
}

#[derive(Deserialize, Debug, Default)]
struct Delta {
    content: Option<String>,
}

fn role_str(role: &MessageRole) -> &'static str {
    match role {
        MessageRole::System => "system",
        MessageRole::User => "user",
        MessageRole::Assistant => "assistant",
    }
}

#[async_trait]
impl ProviderAdapter for OpenAiAdapter {
    fn id(&self) -> &'static str {
        "openai"
    }

    async fn stream(
        &self,
        config: &ProviderConfig,
        messages: Vec<ProviderMessage>,
    ) -> Result<ProviderStream, ProviderError> {
        let url = format!("{}/v1/chat/completions", config.base_url.trim_end_matches('/'));

        let chat_messages: Vec<ChatMessage<'_>> = messages
            .iter()
            .map(|m| ChatMessage {
                role: role_str(&m.role),
                content: &m.content,
            })
            .collect();

        let body = ChatRequest {
            model: &config.model,
            messages: chat_messages,
            stream: true,
        };

        let resp = self
            .client
            .post(&url)
            .bearer_auth(&config.api_key)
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
        let message_id = super::gen_message_id("openai");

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

                // SSE lines are delimited by "\n"; multi-line events end with
                // a blank line, but OpenAI sends one JSON object per line.
                while let Some(pos) = buf.find('\n') {
                    let line = buf[..pos].trim().to_owned();
                    buf = buf[pos + 1..].to_owned();

                    if line.is_empty() { continue; }

                    let data = if let Some(s) = line.strip_prefix("data: ") { s } else { continue };
                    if data == "[DONE]" { break; }

                    match serde_json::from_str::<StreamChunk>(data) {
                        Ok(chunk) => {
                            for choice in chunk.choices {
                                if let Some(text) = choice.delta.content {
                                    if !text.is_empty() {
                                        yield Ok(text_delta_event(&task_id, &message_id, &text));
                                    }
                                }
                            }
                        }
                        Err(e) => {
                            yield Err(ProviderError::Json(e));
                            return;
                        }
                    }
                }
            }

            // Flush any residual bytes in buf that arrived without a trailing newline.
            let line = buf.trim();
            if !line.is_empty() {
                if let Some(data) = line.strip_prefix("data: ") {
                    if data != "[DONE]" {
                        if let Ok(chunk) = serde_json::from_str::<StreamChunk>(data) {
                            for choice in chunk.choices {
                                if let Some(text) = choice.delta.content {
                                    if !text.is_empty() {
                                        yield Ok(text_delta_event(&task_id, &message_id, &text));
                                    }
                                }
                            }
                        }
                    }
                }
            }

            yield Ok(finished_event());
        };

        Ok(Box::pin(output))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_role_str_mapping() {
        assert_eq!(role_str(&MessageRole::System), "system");
        assert_eq!(role_str(&MessageRole::User), "user");
        assert_eq!(role_str(&MessageRole::Assistant), "assistant");
    }

    #[test]
    fn test_openai_adapter_id() {
        assert_eq!(OpenAiAdapter::new().id(), "openai");
    }

    #[test]
    fn test_stream_chunk_deserialize_content() {
        let json = r#"{"choices":[{"delta":{"content":"hello"},"index":0,"finish_reason":null}]}"#;
        let chunk: StreamChunk = serde_json::from_str(json).unwrap();
        assert_eq!(chunk.choices[0].delta.content.as_deref(), Some("hello"));
    }

    #[test]
    fn test_stream_chunk_deserialize_done_sentinel_is_not_json() {
        // "[DONE]" is the OpenAI terminator; it must NOT be parsed as JSON.
        let result = serde_json::from_str::<StreamChunk>("[DONE]");
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn test_stream_happy_path_emits_text_and_finished() {
        let mut server = mockito::Server::new_async().await;
        let sse_body = "data: {\"choices\":[{\"delta\":{\"content\":\"hi\"}}]}\ndata: [DONE]\n";
        let _mock = server
            .mock("POST", "/v1/chat/completions")
            .with_status(200)
            .with_header("content-type", "text/event-stream")
            .with_body(sse_body)
            .create_async()
            .await;

        let adapter = OpenAiAdapter::with_client(reqwest::Client::new());
        let config = super::ProviderConfig {
            base_url: server.url(),
            api_key: "test-key".into(),
            model: "gpt-4o".into(),
            max_tokens: None,
        };
        let mut stream = adapter
            .stream(&config, vec![super::ProviderMessage {
                role: super::MessageRole::User,
                content: "hello".into(),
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
                            if let Some(warp_multi_agent_api::client_action::Action::AddMessagesToTask(add)) =
                                action.action
                            {
                                for msg in add.messages {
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

        assert_eq!(texts, vec!["hi"], "expected text delta");
        assert!(saw_finished, "stream must end with Finished event");
    }

    #[tokio::test]
    async fn test_stream_non_2xx_returns_http_error() {
        let mut server = mockito::Server::new_async().await;
        let _mock = server
            .mock("POST", "/v1/chat/completions")
            .with_status(401)
            .with_body(r#"{"error":"unauthorized"}"#)
            .create_async()
            .await;

        let adapter = OpenAiAdapter::with_client(reqwest::Client::new());
        let config = super::ProviderConfig {
            base_url: server.url(),
            api_key: "bad-key".into(),
            model: "gpt-4o".into(),
            max_tokens: None,
        };
        let result = adapter
            .stream(&config, vec![])
            .await;

        assert!(
            matches!(result, Err(super::ProviderError::Http { status: 401, .. })),
            "expected Http(401) error"
        );
    }

    #[tokio::test]
    async fn test_stream_residual_bytes_without_trailing_newline() {
        let mut server = mockito::Server::new_async().await;
        // Body ends without a trailing newline — residual flush path.
        let sse_body = "data: {\"choices\":[{\"delta\":{\"content\":\"tail\"}}]}";
        let _mock = server
            .mock("POST", "/v1/chat/completions")
            .with_status(200)
            .with_header("content-type", "text/event-stream")
            .with_body(sse_body)
            .create_async()
            .await;

        let adapter = OpenAiAdapter::with_client(reqwest::Client::new());
        let config = super::ProviderConfig {
            base_url: server.url(),
            api_key: "key".into(),
            model: "gpt-4o".into(),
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
        while let Some(ev) = stream.next().await {
            if let Ok(e) = ev {
                if let Some(warp_multi_agent_api::response_event::Type::ClientActions(ca)) = e.r#type {
                    for action in ca.actions {
                        if let Some(warp_multi_agent_api::client_action::Action::AddMessagesToTask(add)) = action.action {
                            for msg in add.messages {
                                if let Some(warp_multi_agent_api::message::Message::AgentOutput(ao)) = msg.message {
                                    texts.push(ao.text);
                                }
                            }
                        }
                    }
                }
            }
        }

        assert_eq!(texts, vec!["tail"], "residual bytes must not be silently dropped");
    }
}
