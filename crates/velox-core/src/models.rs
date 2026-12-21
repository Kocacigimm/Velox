use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DownloadStatus {
    Queued,
    Downloading,
    Paused,
    Completed,
    Error,
}

impl DownloadStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Downloading => "downloading",
            Self::Paused => "paused",
            Self::Completed => "completed",
            Self::Error => "error",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "queued" => Self::Queued,
            "downloading" => Self::Downloading,
            "paused" => Self::Paused,
            "completed" => Self::Completed,
            "error" => Self::Error,
            _ => Self::Paused,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileCategory {
    Video,
    Audio,
    Document,
    Archive,
    Program,
    Image,
    Other,
}

impl FileCategory {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Video => "video",
            Self::Audio => "audio",
            Self::Document => "document",
            Self::Archive => "archive",
            Self::Program => "program",
            Self::Image => "image",
            Self::Other => "other",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "video" => Self::Video,
            "audio" => Self::Audio,
            "document" => Self::Document,
            "archive" => Self::Archive,
            "program" => Self::Program,
            "image" => Self::Image,
            _ => Self::Other,
        }
    }

    pub fn subfolder(&self) -> &'static str {
        match self {
            Self::Video => "Videos",
            Self::Audio => "Music",
            Self::Document => "Documents",
            Self::Archive => "Compressed",
            Self::Program => "Programs",
            Self::Image => "Images",
            Self::Other => "Other",
        }
    }

    pub fn from_filename(name: &str) -> Self {
        let ext = name
            .rsplit('.')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        match ext.as_str() {
            "mp4" | "mkv" | "webm" | "avi" | "mov" | "flv" | "wmv" | "m4v" | "mpd" | "m3u8" => {
                Self::Video
            }
            "mp3" | "flac" | "wav" | "aac" | "ogg" | "m4a" | "opus" => Self::Audio,
            "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "txt" | "md" | "epub"
            | "csv" => Self::Document,
            "zip" | "rar" | "7z" | "tar" | "gz" | "xz" | "bz2" | "zst" | "iso" | "torrent" => {
                Self::Archive
            }
            "exe" | "msi" | "dmg" | "pkg" | "appimage" | "deb" | "rpm" | "apk" | "bin" => {
                Self::Program
            }
            "png" | "jpg" | "jpeg" | "webp" | "gif" | "svg" | "bmp" | "ico" | "avif" => Self::Image,
            _ => Self::Other,
        }
    }

    pub fn from_mime(mime: &str) -> Option<Self> {
        let m = mime.to_ascii_lowercase();
        let m = m.split(';').next().unwrap_or(&m).trim();
        if m.starts_with("video/") {
            Some(Self::Video)
        } else if m.starts_with("audio/") {
            Some(Self::Audio)
        } else if m.starts_with("image/") {
            Some(Self::Image)
        } else if m.starts_with("text/")
            || m.contains("pdf")
            || m.contains("word")
            || m.contains("excel")
            || m.contains("sheet")
            || m.contains("powerpoint")
            || m.contains("presentation")
            || m.contains("epub")
        {
            Some(Self::Document)
        } else if m.contains("zip")
            || m.contains("rar")
            || m.contains("7z")
            || m.contains("tar")
            || m.contains("gzip")
            || m.contains("bzip")
            || m.contains("xz")
            || m.contains("zstd")
            || m.contains("iso9660")
        {
            Some(Self::Archive)
        } else if m.contains("executable")
            || m.contains("msdownload")
            || m.contains("x-msi")
            || m.contains("android")
        {
            Some(Self::Program)
        } else {
            None
        }
    }

    /// Best-effort category: filename extension first, MIME type as fallback.
    pub fn infer(mime: Option<&str>, file_name: &str) -> Self {
        let by_name = Self::from_filename(file_name);
        if by_name != Self::Other {
            return by_name;
        }
        mime.and_then(Self::from_mime).unwrap_or(Self::Other)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadSegment {
    pub index: u32,
    pub start_byte: u64,
    pub end_byte: u64,
    pub downloaded_bytes: u64,
    pub done: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadItem {
    pub id: String,
    pub url: String,
    pub file_name: String,
    pub save_dir: String,
    pub full_path: String,
    pub category: FileCategory,
    pub status: DownloadStatus,
    pub total_size: Option<u64>,
    pub downloaded_size: u64,
    pub speed_bps: u64,
    pub eta_seconds: Option<u64>,
    pub resumable: bool,
    pub segment_count: u32,
    pub segments: Vec<DownloadSegment>,
    pub mime_type: Option<String>,
    pub error_message: Option<String>,
    pub created_at: String,
    pub completed_at: Option<String>,
    #[serde(default)]
    pub custom_headers: std::collections::HashMap<String, String>,
    #[serde(default)]
    pub sha256: Option<String>,
    /// Per-download speed limit in bytes/sec (0 = only the global limit applies).
    #[serde(default)]
    pub speed_limit_bps: u64,
    /// ETag of the remote file, used with `If-Range` to detect changes on resume.
    #[serde(default)]
    pub etag: Option<String>,
    /// yt-dlp format id chosen for a media download (kept across pauses).
    #[serde(default)]
    pub format_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProbeResult {
    pub url: String,
    pub final_url: String,
    pub file_name: String,
    pub total_size: Option<u64>,
    pub resumable: bool,
    pub mime_type: Option<String>,
    pub category: FileCategory,
    #[serde(default)]
    pub etag: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewDownloadRequest {
    pub url: String,
    pub file_name: Option<String>,
    pub save_dir: Option<String>,
    pub category: Option<FileCategory>,
    pub segment_count: Option<u32>,
    pub start_immediately: Option<bool>,
    #[serde(default)]
    pub custom_headers: Option<std::collections::HashMap<String, String>>,
    /// Optional per-download speed limit in bytes/sec.
    #[serde(default)]
    pub speed_limit_bps: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleSettings {
    pub enabled: bool,
    /// 24-hour local time "HH:MM" to automatically resume queue.
    pub start_time: String,
    /// Optional 24-hour local time "HH:MM" to automatically pause queue.
    pub stop_time: Option<String>,
    /// Optional speed limit in bytes/sec during the active schedule window (None = use global limit).
    pub scheduled_speed_limit_bps: Option<u64>,
    /// Trigger a graceful OS shutdown (with delay where supported) once all active/queued downloads finish.
    pub shutdown_on_complete: bool,
}

impl Default for ScheduleSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            start_time: "02:00".to_string(),
            stop_time: Some("08:00".to_string()),
            scheduled_speed_limit_bps: None,
            shutdown_on_complete: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub default_download_dir: String,
    pub organize_by_category: bool,
    pub max_concurrent_downloads: u32,
    pub default_segments: u32,
    /// Global speed limit in bytes per second. 0 means unlimited.
    pub speed_limit_bps: u64,
    pub clipboard_watch: bool,
    pub theme: String,
    #[serde(default)]
    pub auto_extract_archives: bool,
    #[serde(default)]
    pub schedule: ScheduleSettings,
    /// AllDebrid API key. When set, hoster links can be unlocked into
    /// direct download links before downloading.
    #[serde(default)]
    pub alldebrid_api_key: Option<String>,
    /// Real-Debrid API token.
    #[serde(default)]
    pub realdebrid_api_key: Option<String>,
    /// Premiumize API key.
    #[serde(default)]
    pub premiumize_api_key: Option<String>,
    /// Which debrid service to use for unlocking/magnets.
    #[serde(default)]
    pub debrid_provider: crate::debrid::DebridProvider,
    /// Continue queued downloads automatically when the app starts.
    #[serde(default = "default_true")]
    pub resume_queued_on_startup: bool,
    /// Keep seeding torrents after they finish downloading.
    #[serde(default)]
    pub torrent_seed_after_complete: bool,
    /// Optional HTTP/SOCKS proxy for downloads and probes, e.g. "socks5://127.0.0.1:1080".
    #[serde(default)]
    pub proxy_url: Option<String>,
    /// UI language code ("tr" or "en").
    #[serde(default = "default_language")]
    pub language: String,
    /// Show OS notifications when downloads finish or fail.
    #[serde(default = "default_true")]
    pub notifications_enabled: bool,
    /// Stop seeding a torrent once its upload/download ratio reaches this
    /// value (None = no limit).
    #[serde(default)]
    pub torrent_seed_ratio_limit: Option<f64>,
}

/// Actions emitted by the scheduler so shell layers can apply them to
/// downloads the core engine does not manage (torrents, media).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScheduleAction {
    ResumeAll,
    PauseAll,
}

/// Aggregate counters for the statistics panel.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct DownloadStats {
    pub total: u64,
    pub completed: u64,
    pub active: u64,
    pub queued: u64,
    pub paused: u64,
    pub error: u64,
    pub downloaded_bytes: u64,
}

fn default_language() -> String {
    "tr".to_string()
}

fn default_true() -> bool {
    true
}

impl Default for AppSettings {
    fn default() -> Self {
        let download_dir = default_downloads_dir();
        Self {
            default_download_dir: download_dir.to_string_lossy().to_string(),
            organize_by_category: true,
            max_concurrent_downloads: 3,
            default_segments: 8,
            speed_limit_bps: 0,
            clipboard_watch: false,
            theme: "dark".to_string(),
            auto_extract_archives: false,
            schedule: ScheduleSettings::default(),
            alldebrid_api_key: None,
            realdebrid_api_key: None,
            premiumize_api_key: None,
            debrid_provider: crate::debrid::DebridProvider::AllDebrid,
            resume_queued_on_startup: true,
            torrent_seed_after_complete: false,
            proxy_url: None,
            language: default_language(),
            notifications_enabled: true,
            torrent_seed_ratio_limit: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgressEvent {
    pub id: String,
    pub downloaded_size: u64,
    pub total_size: Option<u64>,
    pub speed_bps: u64,
    pub eta_seconds: Option<u64>,
    pub status: DownloadStatus,
    pub segments: Vec<DownloadSegment>,
    pub error_message: Option<String>,
}

pub fn default_downloads_dir() -> PathBuf {
    dirs::download_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Velox")
}

pub fn default_data_dir() -> PathBuf {
    dirs::data_local_dir()
        .or_else(dirs::config_dir)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Velox")
}

/// Moves data written before the Velo -> Velox rename so settings and the
/// download list survive the upgrade.
pub fn migrate_legacy_data_dir() {
    let Some(local) = dirs::data_local_dir().or_else(dirs::config_dir) else {
        return;
    };
    let legacy = local.join("Velo");
    let current = local.join("Velox");
    if !legacy.exists() {
        return;
    }
    let _ = std::fs::create_dir_all(&current);
    // The database moves under its new name (plus WAL/SHM companions).
    for suffix in ["", "-wal", "-shm"] {
        let from = legacy.join(format!("velo.db{}", suffix));
        let to = current.join(format!("velox.db{}", suffix));
        if from.exists() && !to.exists() {
            let _ = std::fs::rename(from, to);
        }
    }
    // Move anything else that still lives in the old folder.
    if let Ok(entries) = std::fs::read_dir(&legacy) {
        for entry in entries.flatten() {
            let to = current.join(entry.file_name());
            if !to.exists() {
                let _ = std::fs::rename(entry.path(), to);
            }
        }
    }
}
