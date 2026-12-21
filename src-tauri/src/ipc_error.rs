//! Structured errors for the IPC boundary: the UI receives
//! `{ code, message }` and localizes `code` itself.

use serde::Serialize;
use velox_core::VeloxError;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandError {
    pub code: String,
    pub message: String,
}

impl CommandError {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }
}

impl From<VeloxError> for CommandError {
    fn from(err: VeloxError) -> Self {
        let code = match &err {
            VeloxError::HttpStatus { status, .. } => format!("http_status:{}", status),
            other => other.code().to_string(),
        };
        Self {
            code,
            message: err.to_string(),
        }
    }
}

impl From<String> for CommandError {
    fn from(message: String) -> Self {
        Self::new("app", message)
    }
}

impl From<&str> for CommandError {
    fn from(message: &str) -> Self {
        Self::new("app", message)
    }
}

impl From<std::io::Error> for CommandError {
    fn from(err: std::io::Error) -> Self {
        Self::new("io", err.to_string())
    }
}

impl From<tauri_plugin_updater::Error> for CommandError {
    fn from(err: tauri_plugin_updater::Error) -> Self {
        Self::new("updater", err.to_string())
    }
}

impl From<tauri_plugin_opener::Error> for CommandError {
    fn from(err: tauri_plugin_opener::Error) -> Self {
        Self::new("app", err.to_string())
    }
}

impl From<tauri::Error> for CommandError {
    fn from(err: tauri::Error) -> Self {
        Self::new("app", err.to_string())
    }
}

impl From<tauri_plugin_autostart::Error> for CommandError {
    fn from(err: tauri_plugin_autostart::Error) -> Self {
        Self::new("app", err.to_string())
    }
}
