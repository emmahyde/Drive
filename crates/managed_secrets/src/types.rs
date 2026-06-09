use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SecretType {
    AnthropicApiKey,
    AnthropicBedrockAccessKey,
    AnthropicBedrockApiKey,
    Dotenvx,
    OpenaiApiKey,
    RawValue,
}

impl SecretType {
    pub fn envelope_name(self) -> &'static str {
        match self {
            SecretType::AnthropicApiKey => "anthropic_api_key",
            SecretType::AnthropicBedrockAccessKey => "anthropic_bedrock_access_key",
            SecretType::AnthropicBedrockApiKey => "anthropic_bedrock_api_key",
            SecretType::Dotenvx => "dotenvx",
            SecretType::OpenaiApiKey => "openai_api_key",
            SecretType::RawValue => "raw_value",
        }
    }
}
