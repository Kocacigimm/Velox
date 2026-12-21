//! File logging: one size-rotated log file in the app data directory.
//! `RUST_LOG` overrides the default filter when set.

use std::fs::OpenOptions;
use std::sync::Mutex;

const MAX_LOG_BYTES: u64 = 5 * 1024 * 1024;

pub fn log_dir() -> std::path::PathBuf {
    velox_core::default_data_dir().join("logs")
}

pub fn init() {
    let dir = log_dir();
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("velox.log");

    // Rotate once when the file grows too large.
    if let Ok(meta) = std::fs::metadata(&path) {
        if meta.len() > MAX_LOG_BYTES {
            let _ = std::fs::rename(&path, dir.join("velox.log.1"));
        }
    }

    let Ok(file) = OpenOptions::new().create(true).append(true).open(&path) else {
        return;
    };

    let filter = tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| {
        "info,librqbit=warn,reqwest=warn,tracing=warn,tauri=warn".into()
    });

    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_ansi(false)
        .with_writer(Mutex::new(file))
        .try_init();
}
