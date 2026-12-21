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

    #[error("{message}")]
    InvalidState {
        code: &'static str,
        message: String,
    },

    #[error("Task join error: {0}")]
    Join(String),
}

pub type VeloxResult<T> = Result<T, VeloxError>;

impl VeloxError {
    /// Creates an invalid-state error with a stable, localizable code.
    pub fn invalid_state(code: &'static str, message: impl Into<String>) -> Self {
        Self::InvalidState {
            code,
            message: message.into(),
        }
    }

    /// Stable machine-readable code, used by the UI to localize messages.
    pub fn code(&self) -> &'static str {
        match self {
            Self::InvalidUrl(_) => "invalid_url",
            Self::Http(_) => "http",
            Self::HttpStatus { .. } => "http_status",
            Self::Io(_) => "io",
            Self::Database(_) => "database",
            Self::NotFound(_) => "not_found",
            Self::Cancelled => "cancelled",
            Self::InvalidState { code, .. } => code,
            Self::Join(_) => "join",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_variant_has_a_stable_code() {
        let cases = [
            (VeloxError::InvalidUrl("x".into()), "invalid_url"),
            (
                VeloxError::HttpStatus {
                    status: 404,
                    url: "x".into(),
                },
                "http_status",
            ),
            (VeloxError::NotFound("x".into()), "not_found"),
            (VeloxError::Cancelled, "cancelled"),
            (VeloxError::invalid_state("custom_code", "x"), "custom_code"),
        ];
        for (err, expected) in cases {
            assert_eq!(err.code(), expected);
        }
    }
}
