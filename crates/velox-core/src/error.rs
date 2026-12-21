use thiserror::Error;

#[derive(Debug, Error)]
pub enum VeloxError {
    #[error("Invalid URL: {0}")]
    InvalidUrl(String),

    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("Unexpected HTTP status {status} for {url}")]
    HttpStatus { status: u16, url: String },

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Database error: {0}")]
    Database(#[from] rusqlite::Error),

    #[error("Download not found: {0}")]
    NotFound(String),

    #[error("Download cancelled")]
    Cancelled,

    #[error("Invalid state: {0}")]
    InvalidState(String),

    #[error("Task join error: {0}")]
    Join(String),
}

pub type VeloxResult<T> = Result<T, VeloxError>;
