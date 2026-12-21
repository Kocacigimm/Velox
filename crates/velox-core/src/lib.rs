pub mod archive;
pub mod checksum;
pub mod debrid;
pub mod engine;
pub mod error;
pub mod limiter;
pub mod media;
pub mod models;
pub mod probe;
pub mod scheduler;
pub mod storage;
pub mod torrent;

pub use engine::VeloxEngine;
pub use error::{VeloxError, VeloxResult};
pub use media::{MediaFormat, MediaInfo, MediaProgressEvent, MediaToolsStatus};
pub use models::{
    default_data_dir, default_downloads_dir, AppSettings, DownloadItem, DownloadSegment,
    DownloadStats, DownloadStatus, FileCategory, NewDownloadRequest, ProbeResult, ProgressEvent,
    ScheduleAction, ScheduleSettings,
};
