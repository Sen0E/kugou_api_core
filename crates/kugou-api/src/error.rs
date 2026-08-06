use thiserror::Error;

/// Stable error categories exposed by the Rust core.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum Error {
    #[error("invalid argument `{field}`: {message}")]
    InvalidArgument { field: String, message: String },
    #[error("transport failed (retryable: {retryable})")]
    Transport { retryable: bool },
    #[error("request timed out")]
    Timeout,
    #[error("request was cancelled")]
    Cancelled,
    #[error("response decoding failed")]
    Decode,
    #[error("cryptographic compatibility operation failed: {operation}")]
    Crypto { operation: String },
    #[error("upstream rejected the request: {message}")]
    Upstream {
        code: Option<i64>,
        message: String,
        body: Option<serde_json::Value>,
    },
    #[error("verification is required")]
    VerificationRequired {
        ssa_code: String,
        challenge: Option<serde_json::Value>,
    },
    #[error("unsupported endpoint: {endpoint}")]
    UnsupportedEndpoint { endpoint: String },
    #[error("internal error")]
    Internal,
}
