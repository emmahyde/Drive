/// Generic OpenAI-compatible adapter — covers Ollama and any endpoint that
/// speaks the OpenAI `/v1/chat/completions` SSE protocol.
///
/// Identical wire format to `openai::OpenAiAdapter`; factored out so callers
/// can select it by name (`"openai-compat"`) and supply an arbitrary base URL
/// and model name without touching the official OpenAI adapter.
use async_trait::async_trait;

use crate::error::ProviderError;
use crate::openai::OpenAiAdapter;
use crate::{ProviderAdapter, ProviderConfig, ProviderMessage, ProviderStream};

pub struct OpenAiCompatAdapter {
    inner: OpenAiAdapter,
}

impl OpenAiCompatAdapter {
    pub fn new() -> Self {
        Self {
            inner: OpenAiAdapter::new(),
        }
    }

    pub fn with_client(client: reqwest::Client) -> Self {
        Self {
            inner: OpenAiAdapter::with_client(client),
        }
    }
}

impl Default for OpenAiCompatAdapter {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl ProviderAdapter for OpenAiCompatAdapter {
    fn id(&self) -> &'static str {
        "openai-compat"
    }

    async fn stream(
        &self,
        config: &ProviderConfig,
        messages: Vec<ProviderMessage>,
    ) -> Result<ProviderStream, ProviderError> {
        self.inner.stream(config, messages).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_openai_compat_adapter_id() {
        assert_eq!(OpenAiCompatAdapter::new().id(), "openai-compat");
    }

    #[test]
    fn test_ollama_base_url_is_arbitrary() {
        let config = ProviderConfig {
            base_url: "http://localhost:11434".into(),
            api_key: String::new(),
            model: "llama3".into(),
        };
        assert_eq!(config.base_url, "http://localhost:11434");
        assert_eq!(config.model, "llama3");
    }
}
