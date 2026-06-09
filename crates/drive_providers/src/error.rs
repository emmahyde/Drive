use thiserror::Error;

#[derive(Debug, Error)]
pub enum ProviderError {
    #[error("HTTP error {status}: {body}")]
    Http { status: u16, body: String },

    #[error("network error: {0}")]
    Network(#[from] reqwest::Error),

    #[error("JSON decode error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("invalid request: {0}")]
    InvalidRequest(String),

    #[error("unsupported input type for BYOK path")]
    UnsupportedInputType,

    #[error("provider returned an empty response")]
    EmptyResponse,

    #[error("stream ended unexpectedly: {0}")]
    StreamAborted(String),
}
