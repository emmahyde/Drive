use async_trait::async_trait;
use futures::StreamExt;
use serde::{Deserialize, Serialize};

use crate::error::ProviderError;
use crate::{MessageRole, ProviderAdapter, ProviderConfig, ProviderMessage, ProviderStream};
use crate::{finished_event, init_event, text_delta_event};

pub struct GoogleAdapter {
    client: reqwest::Client,
}

impl GoogleAdapter {
    pub fn new() -> Self {
        Self {
            client: reqwest::Client::new(),
        }
    }

    pub fn with_client(client: reqwest::Client) -> Self {
        Self { client }
    }
}

impl Default for GoogleAdapter {
    fn default() -> Self {
        Self::new()
    }
}

// ── Google Gemini wire types ───────────────────────────────────────────────
//
// POST https://generativelanguage.googleapis.com/v1beta/models/{model}:streamGenerateContent?key=…
//
// Google uses an alt=sse query param for SSE; the stream yields JSON
// `GenerateContentResponse` objects, one per SSE data line.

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
        let url = format!(
            "{}/v1beta/models/{}:streamGenerateContent?key={}&alt=sse",
            base, config.model, config.api_key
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
    format!("msg-google-{nanos:010}")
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
}
