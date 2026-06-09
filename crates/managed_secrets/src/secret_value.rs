use std::fmt;

use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

use crate::types::SecretType;

/// A discriminant tag is required so that serde can distinguish variants that share
/// field names (e.g. AnthropicApiKey and OpenaiApiKey both have `api_key`). Without
/// the tag, untagged deserialization would silently match the first structurally-
/// compatible variant, corrupting stored OpenAI keys into Anthropic keys.
#[derive(Serialize, Deserialize, Clone, Zeroize, ZeroizeOnDrop)]
#[serde(tag = "kind")]
pub enum ManagedSecretValue {
    RawValue {
        value: Zeroizing<String>,
    },
    AnthropicApiKey {
        api_key: Zeroizing<String>,
    },
    AnthropicBedrockAccessKey {
        aws_access_key_id: Zeroizing<String>,
        aws_secret_access_key: Zeroizing<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        aws_session_token: Option<Zeroizing<String>>,
        aws_region: Zeroizing<String>,
    },
    AnthropicBedrockApiKey {
        aws_bearer_token_bedrock: Zeroizing<String>,
        aws_region: Zeroizing<String>,
    },
    OpenaiApiKey {
        api_key: Zeroizing<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        base_url: Option<Zeroizing<String>>,
    },
}

impl ManagedSecretValue {
    pub fn raw_value(s: impl Into<String>) -> Self {
        Self::RawValue {
            value: Zeroizing::new(s.into()),
        }
    }

    pub fn anthropic_api_key(s: impl Into<String>) -> Self {
        Self::AnthropicApiKey {
            api_key: Zeroizing::new(s.into()),
        }
    }

    pub fn anthropic_bedrock_access_key(
        access_key_id: impl Into<String>,
        secret_access_key: impl Into<String>,
        session_token: Option<String>,
        region: impl Into<String>,
    ) -> Self {
        Self::AnthropicBedrockAccessKey {
            aws_access_key_id: Zeroizing::new(access_key_id.into()),
            aws_secret_access_key: Zeroizing::new(secret_access_key.into()),
            aws_session_token: session_token.map(Zeroizing::new),
            aws_region: Zeroizing::new(region.into()),
        }
    }

    pub fn anthropic_bedrock_api_key(token: impl Into<String>, region: impl Into<String>) -> Self {
        Self::AnthropicBedrockApiKey {
            aws_bearer_token_bedrock: Zeroizing::new(token.into()),
            aws_region: Zeroizing::new(region.into()),
        }
    }

    pub fn openai_api_key(api_key: impl Into<String>, base_url: Option<String>) -> Self {
        Self::OpenaiApiKey {
            api_key: Zeroizing::new(api_key.into()),
            base_url: base_url.map(Zeroizing::new),
        }
    }

    pub fn secret_type(&self) -> SecretType {
        match self {
            ManagedSecretValue::RawValue { .. } => SecretType::RawValue,
            ManagedSecretValue::AnthropicApiKey { .. } => SecretType::AnthropicApiKey,
            ManagedSecretValue::AnthropicBedrockAccessKey { .. } => {
                SecretType::AnthropicBedrockAccessKey
            }
            ManagedSecretValue::AnthropicBedrockApiKey { .. } => SecretType::AnthropicBedrockApiKey,
            ManagedSecretValue::OpenaiApiKey { .. } => SecretType::OpenaiApiKey,
        }
    }
}

impl fmt::Debug for ManagedSecretValue {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            ManagedSecretValue::RawValue { .. } => f
                .debug_struct("ManagedSecret::RawValue")
                .finish_non_exhaustive(),
            ManagedSecretValue::AnthropicApiKey { .. } => f
                .debug_struct("ManagedSecret::AnthropicApiKey")
                .finish_non_exhaustive(),
            ManagedSecretValue::AnthropicBedrockAccessKey { .. } => f
                .debug_struct("ManagedSecret::AnthropicBedrockAccessKey")
                .finish_non_exhaustive(),
            ManagedSecretValue::AnthropicBedrockApiKey { .. } => f
                .debug_struct("ManagedSecret::AnthropicBedrockApiKey")
                .finish_non_exhaustive(),
            ManagedSecretValue::OpenaiApiKey { .. } => f
                .debug_struct("ManagedSecret::OpenaiApiKey")
                .finish_non_exhaustive(),
        }
    }
}

#[cfg(test)]
#[path = "secret_value_tests.rs"]
mod tests;
