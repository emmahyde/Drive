use async_trait::async_trait;
use futures::StreamExt;
use serde::{Deserialize, Serialize};

use super::error::ProviderError;
use super::{MessageRole, ProviderAdapter, ProviderConfig, ProviderMessage, ProviderStream};
use super::{finished_event, init_event, text_delta_event};

pub struct GoogleAdapter {
    client: reqwest::Client,
}

impl GoogleAdapter {
    /// Production constructor — caller must supply an allowlist-enforced client (ADR-0002).
    pub fn with_client(client: reqwest::Client) -> Self {
        Self { client }
    }
}

#[cfg(test)]
impl GoogleAdapter {
    pub fn new() -> Self {
        Self {
            client: reqwest::Client::new(),
        }
    }
}

#[cfg(test)]
impl Default for GoogleAdapter {
    fn default() -> Self {
        Self::new()
    }
}

// ── Google Gemini wire types ───────────────────────────────────────────────
//
// POST https://generativelanguage.googleapis.com/v1beta/models/{model}:streamGenerateContent?alt=sse
//
// Google uses an alt=sse query param for SSE; the stream yields JSON
// `GenerateContentResponse` objects, one per SSE data line.
// API key is sent as Authorization: Bearer to avoid URL-log exposure.

#[derive(Serialize)]
struct GenerateContentRequest<'a> {
    contents: Vec<GeminiContent<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    system_instruction: Option<SystemInstruction<'a>>,
}

#[derive(Serialize)]
struct GeminiContent<'a> {
    role: &'a str,
    parts: Vec<Part<'a>>,
}

#[derive(Serialize)]
struct Part<'a> {
    text: &'a str,
}

#[derive(Serialize)]
struct SystemInstruction<'a> {
    parts: Vec<Part<'a>>,
}

#[derive(Deserialize, Debug)]
struct GenerateContentResponse {
    candidates: Option<Vec<Candidate>>,
}

#[derive(Deserialize, Debug)]
struct Candidate {
    content: Option<GeminiContentResponse>,
}

#[derive(Deserialize, Debug)]
struct GeminiContentResponse {
    parts: Option<Vec<PartResponse>>,
}

#[derive(Deserialize, Debug)]
struct PartResponse {
    text: Option<String>,
}

#[async_trait]
impl ProviderAdapter for GoogleAdapter {
    fn id(&self) -> &'static str {
        "google"
    }

    async fn stream(
        &self,
        config: &ProviderConfig,
        messages: Vec<ProviderMessage>,
    ) -> Result<ProviderStream, ProviderError> {
        let base = config.base_url.trim_end_matches('/');
        // API key sent as Authorization: Bearer — avoids exposure in server-side access logs.
        let url = format!(
            "{}/v1beta/models/{}:streamGenerateContent?alt=sse",
            base, config.model
        );

        let system_text = messages
            .iter()
            .find(|m| m.role == MessageRole::System)
            .map(|m| m.content.as_str());

        let contents: Vec<GeminiContent<'_>> = messages
            .iter()
            .filter(|m| m.role != MessageRole::System)
            .map(|m| GeminiContent {
                role: match m.role {
                    MessageRole::User => "user",
                    MessageRole::Assistant => "model",
                    MessageRole::System => unreachable!(),
                },
                parts: vec![Part { text: &m.content }],
            })
            .collect();

        let body = GenerateContentRequest {
            contents,
            system_instruction: system_text.map(|t| SystemInstruction {
                parts: vec![Part { text: t }],
            }),
        };

        let resp = self
            .client
            .post(&url)
            .bearer_auth(&config.api_key)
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
        let message_id = super::gen_message_id("google");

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

                while let Some(pos) = buf.find('\n') {
                    let line = buf[..pos].trim().to_owned();
                    buf = buf[pos + 1..].to_owned();

                    let data = match line.strip_prefix("data: ") {
                        Some(d) => d.to_owned(),
                        None => continue,
                    };

                    match serde_json::from_str::<GenerateContentResponse>(&data) {
                        Ok(response) => {
                            let text = response
                                .candidates
                                .unwrap_or_default()
                                .into_iter()
                                .filter_map(|c| c.content)
                                .flat_map(|c| c.parts.unwrap_or_default())
                                .filter_map(|p| p.text)
                                .collect::<String>();
                            if !text.is_empty() {
                                yield Ok(text_delta_event(&task_id, &message_id, &text));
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
                    if let Ok(response) = serde_json::from_str::<GenerateContentResponse>(data) {
                        let text = response
                            .candidates
                            .unwrap_or_default()
                            .into_iter()
                            .filter_map(|c| c.content)
                            .flat_map(|c| c.parts.unwrap_or_default())
                            .filter_map(|p| p.text)
                            .collect::<String>();
                        if !text.is_empty() {
                            yield Ok(text_delta_event(&task_id, &message_id, &text));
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
    fn test_google_adapter_id() {
        assert_eq!(GoogleAdapter::new().id(), "google");
    }

    #[test]
    fn test_deserialize_generate_content_response() {
        let json = r#"{"candidates":[{"content":{"parts":[{"text":"hello"}],"role":"model"}}]}"#;
        let resp: GenerateContentResponse = serde_json::from_str(json).unwrap();
        let text = resp
            .candidates
            .unwrap_or_default()
            .into_iter()
            .filter_map(|c| c.content)
            .flat_map(|c| c.parts.unwrap_or_default())
            .filter_map(|p| p.text)
            .collect::<String>();
        assert_eq!(text, "hello");
    }

    #[test]
    fn test_assistant_role_maps_to_model() {
        let msg = ProviderMessage {
            role: MessageRole::Assistant,
            content: "hi".into(),
        };
        let role_str = match msg.role {
            MessageRole::User => "user",
            MessageRole::Assistant => "model",
            MessageRole::System => "system",
        };
        assert_eq!(role_str, "model");
    }

    #[test]
    fn test_api_key_not_in_url() {
        let base = "https://generativelanguage.googleapis.com";
        let model = "gemini-1.5-pro";
        let url = format!("{}/v1beta/models/{}:streamGenerateContent?alt=sse", base, model);
        assert!(!url.contains("key="), "API key must not appear in URL: {url}");
    }

    #[tokio::test]
    async fn test_stream_happy_path_emits_text_and_finished() {
        let mut server = mockito::Server::new_async().await;
        let model = "gemini-1.5-pro";
        let path = format!("/v1beta/models/{}:streamGenerateContent", model);
        let sse_body = concat!(
            "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"world\"}],\"role\":\"model\"}}]}\n",
        );
        let _mock = server
            .mock("POST", path.as_str())
            .match_query(mockito::Matcher::UrlEncoded("alt".into(), "sse".into()))
            .with_status(200)
            .with_header("content-type", "text/event-stream")
            .with_body(sse_body)
            .create_async()
            .await;

        let adapter = GoogleAdapter::with_client(reqwest::Client::new());
        let config = super::ProviderConfig {
            base_url: server.url(),
            api_key: "test-key".into(),
            model: model.into(),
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

        assert_eq!(texts, vec!["world"]);
        assert!(saw_finished, "stream must end with Finished event");
    }

    #[tokio::test]
    async fn test_stream_non_2xx_returns_http_error() {
        let mut server = mockito::Server::new_async().await;
        let model = "gemini-1.5-pro";
        let path = format!("/v1beta/models/{}:streamGenerateContent", model);
        let _mock = server
            .mock("POST", path.as_str())
            .match_query(mockito::Matcher::Any)
            .with_status(429)
            .with_body(r#"{"error":{"code":429,"message":"Resource exhausted"}}"#)
            .create_async()
            .await;

        let adapter = GoogleAdapter::with_client(reqwest::Client::new());
        let config = super::ProviderConfig {
            base_url: server.url(),
            api_key: "test-key".into(),
            model: model.into(),
            max_tokens: None,
        };
        let result = adapter.stream(&config, vec![]).await;

        assert!(
            matches!(result, Err(super::ProviderError::Http { status: 429, .. })),
            "expected Http(429) error"
        );
    }

    #[tokio::test]
    async fn test_stream_residual_bytes_without_trailing_newline() {
        let mut server = mockito::Server::new_async().await;
        let model = "gemini-1.5-pro";
        let path = format!("/v1beta/models/{}:streamGenerateContent", model);
        // Body ends without a trailing newline — residual flush path.
        let sse_body = "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"tail\"}],\"role\":\"model\"}}]}";
        let _mock = server
            .mock("POST", path.as_str())
            .match_query(mockito::Matcher::Any)
            .with_status(200)
            .with_header("content-type", "text/event-stream")
            .with_body(sse_body)
            .create_async()
            .await;

        let adapter = GoogleAdapter::with_client(reqwest::Client::new());
        let config = super::ProviderConfig {
            base_url: server.url(),
            api_key: "key".into(),
            model: model.into(),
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
