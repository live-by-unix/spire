use thiserror::Error;

#[derive(Debug, Error)]
pub enum SpireError {
    #[error("storage error: {0}")]
    Storage(String),

    #[error("dns error: {0}")]
    Dns(String),

    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    #[error("serialization error: {0}")]
    Serde(#[from] serde_json::Error),

    #[error("invalid input: {0}")]
    InvalidInput(String),

    #[error("not found: {0}")]
    NotFound(String),

    #[error("unauthorized")]
    Unauthorized,

    #[error("list format error: {0}")]
    ListFormat(String),

    #[error("platform error: {0}")]
    Platform(String),

    #[error("network error: {0}")]
    Network(String),
}

pub type SpireResult<T> = Result<T, SpireError>;
