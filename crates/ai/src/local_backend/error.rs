use thiserror::Error;

// reqwest is a compile-time prod dep: Network(reqwest::Error) names the type
// directly, so the crate must be linked even though no adapter holds a Client.
// Moving to a boxed or string error would require a breaking API change deferred
// to Wave 2.3 (ADR-0003).
#[derive(Debug, Error)]
pub enum ProviderError {
    #[error("HTTP error {status}: {body}")]
    Http { status: u16, body: String },

    #[error("network error: {0}")]
    Network(reqwest::Error),

    #[error("egress denied (ADR-0002): {0}")]
    EgressDenied(String),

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

impl From<http_client::ClientError> for ProviderError {
    fn from(e: http_client::ClientError) -> Self {
        match e {
            http_client::ClientError::Reqwest(e) => Self::Network(e),
            http_client::ClientError::EgressDenied(host) => Self::EgressDenied(host),
        }
    }
}

impl From<reqwest::Error> for ProviderError {
    fn from(e: reqwest::Error) -> Self {
        Self::Network(e)
    }
}
