use crate::error::{VeloxError, VeloxResult};
use crate::limiter::SpeedLimiter;
use crate::models::{
    AppSettings, DownloadItem, DownloadSegment, DownloadStatus, FileCategory, NewDownloadRequest,
    ProbeResult, ProgressEvent, ScheduleAction,
};
use crate::probe::{apply_custom_headers, probe_url, probe_url_with_headers, sanitize_filename};
use crate::storage::Storage;
use chrono::Utc;
use futures_util::StreamExt;
use reqwest::header::RANGE;
use reqwest::Client;
use std::collections::HashMap;
use std::fs::OpenOptions;
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{broadcast, oneshot, Mutex, RwLock};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

const MIN_SEGMENT_SIZE: u64 = 256 * 1024; // 256 KB minimum per segment
const MAX_RETRIES: u32 = 4;
const PROGRESS_INTERVAL_MS: u64 = 200;
const PAUSE_GRACE_SECS: u64 = 10;

fn build_http_client(proxy_url: Option<&str>) -> VeloxResult<Client> {
    let mut builder = Client::builder()
        .user_agent("Velox/0.1.0 (Cross-Platform Download Manager)")
        .connect_timeout(Duration::from_secs(20))
        // A stalled connection must fail and retry instead of hanging forever.
        .read_timeout(Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::limited(10));
    if let Some(proxy) = proxy_url.map(str::trim).filter(|p| !p.is_empty()) {
        let proxy = reqwest::Proxy::all(proxy).map_err(|e| {
            VeloxError::invalid_state("invalid_proxy", format!("Geçersiz proxy adresi: {}", e))
        })?;
        builder = builder.proxy(proxy);
    }
    Ok(builder.build()?)
}

/// One running download task. `done_rx` resolves once the worker has fully
/// stopped writing to disk, so pause/remove can wait for it before touching
/// the `.velox.part` file or starting a new worker for the same id.
struct ActiveTask {
    token: CancellationToken,
    done_rx: oneshot::Receiver<()>,
    generation: u64,
    /// Per-download speed limiter; shared with the running worker.
    limiter: SpeedLimiter,
}

enum SpawnOutcome {
    Started,
    AlreadyActive,
    NoSlot,
}

#[derive(Clone)]
pub struct VeloxEngine {
    client: Arc<RwLock<Client>>,
    storage: Storage,
    limiter: SpeedLimiter,
    settings: Arc<RwLock<AppSettings>>,
    active_tasks: Arc<Mutex<HashMap<String, ActiveTask>>>,
    next_generation: Arc<AtomicU64>,
    events_tx: broadcast::Sender<ProgressEvent>,
    schedule_tx: broadcast::Sender<ScheduleAction>,
}

impl VeloxEngine {
    pub fn new(db_path: &Path) -> VeloxResult<Self> {
        let storage = Storage::open(db_path)?;
        let settings = storage.load_settings().unwrap_or_default();
        let limiter = SpeedLimiter::new(settings.speed_limit_bps);
        let client = build_http_client(settings.proxy_url.as_deref())?;

        let (events_tx, _) = broadcast::channel(256);
        let (schedule_tx, _) = broadcast::channel(16);

        Ok(Self {
            client: Arc::new(RwLock::new(client)),
            storage,
            limiter,
            settings: Arc::new(RwLock::new(settings)),
            active_tasks: Arc::new(Mutex::new(HashMap::new())),
            next_generation: Arc::new(AtomicU64::new(1)),
            events_tx,
            schedule_tx,
        })
    }

    pub fn subscribe_schedule(&self) -> broadcast::Receiver<ScheduleAction> {
        self.schedule_tx.subscribe()
    }

    pub(crate) fn notify_schedule(&self, action: ScheduleAction) {
        let _ = self.schedule_tx.send(action);
    }

    /// Snapshot of the current HTTP client (cheap: reqwest shares internals).
    async fn http(&self) -> Client {
        self.client.read().await.clone()
    }

    pub fn subscribe(&self) -> broadcast::Receiver<ProgressEvent> {
        self.events_tx.subscribe()
    }

    pub async fn probe(&self, url: &str) -> VeloxResult<ProbeResult> {
        probe_url(&self.http().await, url).await
    }

    async fn debrid_credentials(&self) -> VeloxResult<(crate::debrid::DebridProvider, String)> {
        let settings = self.settings.read().await.clone();
        let provider = settings.debrid_provider;
        let key = match provider {
            crate::debrid::DebridProvider::AllDebrid => settings.alldebrid_api_key,
            crate::debrid::DebridProvider::RealDebrid => settings.realdebrid_api_key,
            crate::debrid::DebridProvider::Premiumize => settings.premiumize_api_key,
        }
        .filter(|k| !k.trim().is_empty())
        .map(|k| k.trim().to_string())
        .ok_or_else(|| {
            VeloxError::invalid_state("debrid_key_missing", format!(
                "{} API anahtarı ayarlarda tanımlı değil.",
                provider.label()
            ))
        })?;
        Ok((provider, key))
    }

    /// Unlocks a hoster link through the configured debrid service.
    pub async fn unlock_debrid_link(
        &self,
        url: &str,
    ) -> VeloxResult<crate::debrid::UnlockedLink> {
        let (provider, key) = self.debrid_credentials().await?;
        crate::debrid::unlock_link(&self.http().await, provider, &key, url).await
    }

    pub async fn debrid_upload_magnet(
        &self,
        magnet: &str,
    ) -> VeloxResult<crate::debrid::MagnetTicket> {
        let (provider, key) = self.debrid_credentials().await?;
        crate::debrid::upload_magnet(&self.http().await, provider, &key, magnet).await
    }

    pub async fn debrid_magnet_status(
        &self,
        ticket_id: &str,
    ) -> VeloxResult<crate::debrid::MagnetState> {
        let (provider, key) = self.debrid_credentials().await?;
        crate::debrid::magnet_status(&self.http().await, provider, &key, ticket_id).await
    }

    pub async fn debrid_magnet_files(
        &self,
        ticket_id: &str,
        magnet: &str,
    ) -> VeloxResult<Vec<crate::debrid::MagnetFile>> {
        let (provider, key) = self.debrid_credentials().await?;
        crate::debrid::magnet_files(&self.http().await, provider, &key, ticket_id, magnet).await
    }

    pub async fn validate_debrid_key(
        &self,
        provider: crate::debrid::DebridProvider,
        key: &str,
    ) -> VeloxResult<crate::debrid::UserInfo> {
        crate::debrid::user_info(&self.http().await, provider, key.trim()).await
    }

    pub async fn get_settings(&self) -> AppSettings {
        self.settings.read().await.clone()
    }

    /// True when the app has never saved settings (first launch).
    pub fn is_first_run(&self) -> VeloxResult<bool> {
        Ok(!self.storage.has_settings()?)
    }

    pub async fn update_settings(&self, new_settings: AppSettings) -> VeloxResult<AppSettings> {
        let sanitized = AppSettings {
            max_concurrent_downloads: new_settings.max_concurrent_downloads.clamp(1, 10),
            default_segments: new_settings.default_segments.clamp(1, 32),
            ..new_settings
        };
        if self.settings.read().await.proxy_url != sanitized.proxy_url {
            let client = build_http_client(sanitized.proxy_url.as_deref())?;
            *self.client.write().await = client;
        }
        self.limiter.set_limit(sanitized.speed_limit_bps);
        self.storage.save_settings(&sanitized)?;
        *self.settings.write().await = sanitized.clone();
        Ok(sanitized)
    }

    /// Updates a debrid key in memory only; used when the key is stored in
    /// the OS keychain instead of the settings database.
    pub async fn set_runtime_debrid_key(
        &self,
        provider: crate::debrid::DebridProvider,
        key: Option<String>,
    ) {
        let mut settings = self.settings.write().await;
        match provider {
            crate::debrid::DebridProvider::AllDebrid => settings.alldebrid_api_key = key,
            crate::debrid::DebridProvider::RealDebrid => settings.realdebrid_api_key = key,
            crate::debrid::DebridProvider::Premiumize => settings.premiumize_api_key = key,
        }
    }

    pub fn apply_speed_limit(&self, speed_limit_bps: u64) {
        self.limiter.set_limit(speed_limit_bps);
    }

    pub fn list_downloads(&self) -> VeloxResult<Vec<DownloadItem>> {
        self.storage.list_downloads()
    }

    pub async fn verify_sha256(&self, id: &str) -> VeloxResult<String> {
        let item = self
            .storage
            .get_download(id)?
            .ok_or_else(|| VeloxError::NotFound(id.to_string()))?;
        let path = PathBuf::from(&item.full_path);
        let hash = tokio::task::spawn_blocking(move || crate::checksum::compute_sha256(&path))
            .await
            .map_err(|e| VeloxError::Join(e.to_string()))??;
        self.storage.update_sha256(id, &hash)?;
        Ok(hash)
    }

    pub fn get_download(&self, id: &str) -> VeloxResult<Option<DownloadItem>> {
        self.storage.get_download(id)
    }

    /// Registers a download that is driven outside the HTTP engine (media via
    /// yt-dlp, torrents via librqbit) so it shows up in the shared list.
    #[allow(clippy::too_many_arguments)]
    pub fn register_external_download(
        &self,
        id: &str,
        url: &str,
        file_name: &str,
        save_dir: &str,
        category: FileCategory,
        mime_type: Option<&str>,
    ) -> VeloxResult<DownloadItem> {
        let full_path = Path::new(save_dir).join(file_name);
        let item = DownloadItem {
            id: id.to_string(),
            url: url.to_string(),
            file_name: file_name.to_string(),
            save_dir: save_dir.to_string(),
            full_path: full_path.to_string_lossy().to_string(),
            category,
            status: DownloadStatus::Downloading,
            total_size: None,
            downloaded_size: 0,
            speed_bps: 0,
            eta_seconds: None,
            resumable: false,
            segment_count: 1,
            segments: Vec::new(),
            mime_type: mime_type.map(|s| s.to_string()),
            error_message: None,
            created_at: Utc::now().to_rfc3339(),
            completed_at: None,
            custom_headers: HashMap::new(),
            sha256: None,
            speed_limit_bps: 0,
            etag: None,
            format_id: None,
        };
        self.storage.upsert_download(&item)?;
        Ok(item)
    }

    pub fn register_media_download(
        &self,
        id: &str,
        url: &str,
        title: &str,
        save_dir: &str,
        audio_only: bool,
    ) -> VeloxResult<DownloadItem> {
        let category = if audio_only {
            FileCategory::Audio
        } else {
            FileCategory::Video
        };
        let ext = if audio_only { "mp3" } else { "mp4" };
        let clean_title = sanitize_filename(title);
        let file_name = if clean_title.is_empty() {
            format!("media.{}", ext)
        } else {
            format!("{}.{}", clean_title, ext)
        };
        self.register_external_download(
            id,
            url,
            &file_name,
            save_dir,
            category,
            Some(if audio_only { "audio/mpeg" } else { "video/mp4" }),
        )
    }

    /// Updates progress/status of an externally driven download, persists it
    /// and forwards a progress event to the UI.
    #[allow(clippy::too_many_arguments)]
    pub fn update_external_progress(
        &self,
        id: &str,
        downloaded_size: u64,
        total_size: Option<u64>,
        speed_bps: u64,
        eta_seconds: Option<u64>,
        status: DownloadStatus,
        error_message: Option<&str>,
    ) -> VeloxResult<()> {
        let Some(mut item) = self.storage.get_download(id)? else {
            return Ok(());
        };
        item.downloaded_size = downloaded_size;
        if total_size.is_some() {
            item.total_size = total_size;
        }
        item.speed_bps = speed_bps;
        item.eta_seconds = eta_seconds;
        item.status = status;
        item.error_message = error_message.map(|s| s.to_string());
        if status == DownloadStatus::Completed {
            item.completed_at = Some(Utc::now().to_rfc3339());
            if item.category == FileCategory::Other {
                let inferred =
                    FileCategory::infer(item.mime_type.as_deref(), &item.file_name);
                if inferred != FileCategory::Other {
                    item.category = inferred;
                }
            }
        }
        self.storage.upsert_download(&item)?;
        let _ = self.events_tx.send(ProgressEvent {
            id: item.id.clone(),
            downloaded_size: item.downloaded_size,
            total_size: item.total_size,
            speed_bps,
            eta_seconds,
            status,
            segments: item.segments.clone(),
            error_message: item.error_message.clone(),
        });
        Ok(())
    }

    /// Updates the display name and path of an externally driven download
    /// (e.g. once a torrent's real name is known from its metadata).
    pub fn rename_external_download(
        &self,
        id: &str,
        file_name: &str,
    ) -> VeloxResult<Option<DownloadItem>> {
        let Some(mut item) = self.storage.get_download(id)? else {
            return Ok(None);
        };
        let file_name = file_name.trim();
        if file_name.is_empty() || item.file_name == file_name {
            return Ok(None);
        }
        item.file_name = file_name.to_string();
        item.full_path = Path::new(&item.save_dir)
            .join(file_name)
            .to_string_lossy()
            .to_string();
        self.storage.upsert_download(&item)?;
        Ok(Some(item))
    }

    /// Remembers the yt-dlp format of a media download so a resume keeps it.
    pub fn set_format_id(&self, id: &str, format_id: &str) -> VeloxResult<()> {
        self.storage.update_format_id(id, format_id)
    }

    pub fn complete_media_download(&self, id: &str, output_path: Option<&str>) -> VeloxResult<Option<DownloadItem>> {
        let Some(mut item) = self.storage.get_download(id)? else {
            return Ok(None);
        };
        if let Some(p) = output_path {
            let path = Path::new(p);
            if path.exists() {
                item.full_path = p.to_string();
                if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                    item.file_name = name.to_string();
                }
                if let Ok(meta) = std::fs::metadata(path) {
                    item.total_size = Some(meta.len());
                    item.downloaded_size = meta.len();
                }
            }
        }
        item.status = DownloadStatus::Completed;
        item.completed_at = Some(Utc::now().to_rfc3339());
        item.error_message = None;
        if item.category == FileCategory::Other {
            item.category = FileCategory::infer(item.mime_type.as_deref(), &item.file_name);
        }
        self.storage.upsert_download(&item)?;
        Ok(Some(item))
    }

    pub fn fail_media_download(&self, id: &str, error_message: &str) -> VeloxResult<()> {
        self.storage
            .update_status(id, DownloadStatus::Error, Some(error_message), None)
    }

    pub async fn add_download(&self, req: NewDownloadRequest) -> VeloxResult<DownloadItem> {
        let custom_headers = req.custom_headers.clone().unwrap_or_default();
        let probe = probe_url_with_headers(&self.http().await, &req.url, &custom_headers).await?;
        let settings = self.settings.read().await.clone();

        // Adding the same URL twice while it is still active reuses the entry
        // instead of downloading it in parallel twice.
        if let Some(existing) = self.storage.find_active_by_url(&probe.final_url)? {
            return Ok(existing);
        }

        let file_name = req
            .file_name
            .as_deref()
            .map(sanitize_filename)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| probe.file_name.clone());

        let category = req.category.unwrap_or_else(|| {
            FileCategory::infer(probe.mime_type.as_deref(), &file_name)
        });

        let base_dir = req
            .save_dir
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(&settings.default_download_dir));
        let base_dir = if settings.organize_by_category {
            base_dir.join(category.subfolder())
        } else {
            base_dir
        };

        std::fs::create_dir_all(&base_dir)?;
        let full_path = resolve_unique_path(&base_dir, &file_name);
        // Reserve the target path immediately: when two downloads with the same
        // name are added before either starts, the part file does not exist yet
        // and both would resolve to the same path.
        let reserved_part = part_file_path(&full_path.to_string_lossy());
        if !reserved_part.exists() {
            std::fs::File::create(&reserved_part)?;
        }
        let final_name = full_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(&file_name)
            .to_string();

        let requested_segments = req
            .segment_count
            .unwrap_or(settings.default_segments)
            .clamp(1, 32);

        let segments = build_segments(probe.total_size, probe.resumable, requested_segments);
        let segment_count = segments.len().max(1) as u32;

        let item = DownloadItem {
            id: Uuid::new_v4().to_string(),
            url: probe.final_url,
            file_name: final_name,
            save_dir: base_dir.to_string_lossy().to_string(),
            full_path: full_path.to_string_lossy().to_string(),
            category,
            status: DownloadStatus::Queued,
            total_size: probe.total_size,
            downloaded_size: 0,
            speed_bps: 0,
            eta_seconds: None,
            resumable: probe.resumable,
            segment_count,
            segments,
            mime_type: probe.mime_type,
            error_message: None,
            created_at: Utc::now().to_rfc3339(),
            completed_at: None,
            custom_headers,
            sha256: None,
            speed_limit_bps: req.speed_limit_bps.unwrap_or(0),
            etag: probe.etag.clone(),
            format_id: None,
        };

        self.storage.upsert_download(&item)?;
        self.storage.assign_queue_position(&item.id)?;
        tracing::info!(
            id = %item.id,
            url = %item.url,
            segments = item.segment_count,
            "download added"
        );

        if req.start_immediately.unwrap_or(true) {
            self.start_or_queue(&item.id).await?;
        }

        Ok(self
            .storage
            .get_download(&item.id)?
            .unwrap_or(item))
    }

    pub async fn start_or_queue(&self, id: &str) -> VeloxResult<()> {
        if let SpawnOutcome::NoSlot = self.spawn_download(id).await? {
            self.storage
                .update_status(id, DownloadStatus::Queued, None, None)?;
            if let Ok(Some(item)) = self.storage.get_download(id) {
                self.emit_event(&item, 0, None);
            }
        }
        Ok(())
    }

    pub async fn pause_download(&self, id: &str) -> VeloxResult<()> {
        self.pause_inner(id, true).await
    }

    /// Stops a running download and waits until its worker has fully exited
    /// before the caller may start a new one for the same id or touch files.
    /// `promote_next` controls whether a queued download may take the slot.
    async fn pause_inner(&self, id: &str, promote_next: bool) -> VeloxResult<()> {
        let entry = self.active_tasks.lock().await.remove(id);
        if let Some(task) = entry {
            task.token.cancel();
            let _ = tokio::time::timeout(
                Duration::from_secs(PAUSE_GRACE_SECS),
                task.done_rx,
            )
            .await;
        }
        if let Ok(Some(item)) = self.storage.get_download(id) {
            if matches!(
                item.status,
                DownloadStatus::Downloading | DownloadStatus::Queued
            ) {
                self.storage
                    .update_status(id, DownloadStatus::Paused, None, None)?;
                if let Ok(Some(updated)) = self.storage.get_download(id) {
                    self.emit_event(&updated, 0, None);
                }
            }
        }
        if promote_next {
            self.try_start_next_queued().await;
        }
        Ok(())
    }

    pub async fn resume_download(&self, id: &str) -> VeloxResult<()> {
        let item = self
            .storage
            .get_download(id)?
            .ok_or_else(|| VeloxError::NotFound(id.to_string()))?;

        if item.status == DownloadStatus::Completed {
            return Ok(());
        }

        self.start_or_queue(id).await
    }

    pub async fn pause_all(&self) -> VeloxResult<()> {
        // Never promote queued downloads while pausing everything.
        let ids: Vec<String> = self.active_tasks.lock().await.keys().cloned().collect();
        for id in ids {
            let _ = self.pause_inner(&id, false).await;
        }
        Ok(())
    }

    pub async fn resume_all(&self) -> VeloxResult<()> {
        let items = self.storage.list_downloads()?;
        for item in items {
            // Skip externally managed entries (media/torrent): their URL is not
            // a plain file download the HTTP engine could handle.
            if !item.url.starts_with("http://") && !item.url.starts_with("https://") {
                continue;
            }
            if item.segments.is_empty() {
                continue;
            }
            if matches!(
                item.status,
                DownloadStatus::Paused | DownloadStatus::Error | DownloadStatus::Queued
            ) {
                let _ = self.start_or_queue(&item.id).await;
            }
        }
        Ok(())
    }

    /// Starts all downloads that are waiting in the queue (used at startup).
    pub async fn resume_queued(&self) {
        self.try_start_next_queued().await;
    }

    pub async fn remove_download(&self, id: &str, delete_file: bool) -> VeloxResult<()> {
        if let Some(task) = self.active_tasks.lock().await.remove(id) {
            task.token.cancel();
            let _ = tokio::time::timeout(
                Duration::from_secs(PAUSE_GRACE_SECS),
                task.done_rx,
            )
            .await;
        }
        if let Some(item) = self.storage.get_download(id)? {
            let part_path = part_file_path(&item.full_path);
            let _ = std::fs::remove_file(&part_path);
            if delete_file {
                let _ = std::fs::remove_file(&item.full_path);
            }
        }
        self.storage.delete_download(id)?;
        self.try_start_next_queued().await;
        Ok(())
    }

    pub async fn shutdown(&self) {
        let tasks: Vec<ActiveTask> = self
            .active_tasks
            .lock()
            .await
            .drain()
            .map(|(_, t)| t)
            .collect();
        for task in tasks {
            task.token.cancel();
        }
    }

    /// Moves a queued download up (-1) or down (+1) in the start order.
    pub fn move_queued(&self, id: &str, direction: i32) -> VeloxResult<bool> {
        self.storage.shift_queue_item(id, direction)
    }

    /// Moves a queued download to another queued download's position.
    pub fn reorder_queued(&self, id: &str, target_id: &str) -> VeloxResult<bool> {
        self.storage.reorder_queue(id, target_id)
    }

    pub fn stats(&self) -> VeloxResult<crate::models::DownloadStats> {
        self.storage.stats()
    }

    /// Boxed future breaks a Send-inference cycle: the download task calls
    /// this, which spawns new download tasks again.
    fn try_start_next_queued(
        &self,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send + 'static>> {
        let engine = self.clone();
        Box::pin(async move {
            let Ok(queued) = engine.storage.list_queued_ids() else {
                return;
            };
            for id in queued {
                match engine.spawn_download(&id).await {
                    Ok(SpawnOutcome::Started) => {}
                    Ok(SpawnOutcome::NoSlot) => break,
                    _ => continue,
                }
            }
        })
    }

    async fn spawn_download(&self, id: &str) -> VeloxResult<SpawnOutcome> {
        let item = self
            .storage
            .get_download(id)?
            .ok_or_else(|| VeloxError::NotFound(id.to_string()))?;
        let max_concurrent = self.settings.read().await.max_concurrent_downloads as usize;
        let (token, done_tx, generation, dl_limiter) = {
            let mut active = self.active_tasks.lock().await;
            if active.contains_key(id) {
                return Ok(SpawnOutcome::AlreadyActive);
            }
            if active.len() >= max_concurrent {
                return Ok(SpawnOutcome::NoSlot);
            }
            let token = CancellationToken::new();
            let (done_tx, done_rx) = oneshot::channel();
            let generation = self.next_generation.fetch_add(1, Ordering::Relaxed);
            let limiter = SpeedLimiter::new(item.speed_limit_bps);
            active.insert(
                id.to_string(),
                ActiveTask {
                    token: token.clone(),
                    done_rx,
                    generation,
                    limiter: limiter.clone(),
                },
            );
            (token, done_tx, generation, limiter)
        };

        if let Err(e) = self
            .storage
            .update_status(id, DownloadStatus::Downloading, None, None)
        {
            self.active_tasks.lock().await.remove(id);
            return Err(e);
        }

        let engine = self.clone();
        let download_id = id.to_string();

        tokio::spawn(async move {
            let result = engine
                .run_download_task(item, token.clone(), dl_limiter)
                .await;
            let promote = engine.finalize_download(&download_id, result).await;
            engine.finish_task(&download_id, generation).await;
            let _ = done_tx.send(());
            if promote {
                engine.try_start_next_queued().await;
            }
        });

        Ok(SpawnOutcome::Started)
    }

    /// Changes the speed limit of a download, live if it is running.
    pub async fn set_speed_limit(&self, id: &str, limit_bps: u64) -> VeloxResult<()> {
        self.storage.update_speed_limit(id, limit_bps)?;
        let active = self.active_tasks.lock().await;
        if let Some(task) = active.get(id) {
            task.limiter.set_limit(limit_bps);
        }
        Ok(())
    }

    async fn finish_task(&self, id: &str, generation: u64) {
        let mut active = self.active_tasks.lock().await;
        if active.get(id).map(|t| t.generation) == Some(generation) {
            active.remove(id);
        }
    }

    /// Persists the terminal status of a download and emits the final event.
    /// Returns true when the freed slot should be given to a queued download.
    async fn finalize_download(&self, id: &str, result: VeloxResult<()>) -> bool {
        match result {
            Ok(()) => {
                tracing::info!(id, "download completed");
                let now = Utc::now().to_rfc3339();
                let _ = self.storage.update_status(
                    id,
                    DownloadStatus::Completed,
                    None,
                    Some(&now),
                );
                if let Ok(Some(mut item)) = self.storage.get_download(id) {
                    if item.category == FileCategory::Other {
                        let inferred =
                            FileCategory::infer(item.mime_type.as_deref(), &item.file_name);
                        if inferred != FileCategory::Other {
                            let _ = self.storage.update_category(id, inferred);
                            item.category = inferred;
                        }
                    }
                    self.emit_event(&item, 0, Some(0));
                }
                true
            }
            Err(VeloxError::Cancelled) => {
                tracing::debug!(id, "download paused");
                let _ = self.storage.update_status(
                    id,
                    DownloadStatus::Paused,
                    None,
                    None,
                );
                if let Ok(Some(item)) = self.storage.get_download(id) {
                    self.emit_event(&item, 0, None);
                }
                // A pause is user-driven: pause/pause_all decides about promotion.
                false
            }
            Err(err) => {
                tracing::warn!(id, error = %err, code = err.code(), "download failed");
                let code = match &err {
                    VeloxError::HttpStatus { status, .. } => format!("http_status:{}", status),
                    other => other.code().to_string(),
                };
                // The code prefix lets the UI localize the message later.
                let msg = format!("[{}] {}", code, err);
                let _ = self.storage.update_status(
                    id,
                    DownloadStatus::Error,
                    Some(&msg),
                    None,
                );
                if let Ok(Some(item)) = self.storage.get_download(id) {
                    self.emit_event(&item, 0, None);
                }
                true
            }
        }
    }

    async fn run_download_task(
        &self,
        mut item: DownloadItem,
        token: CancellationToken,
        dl_limiter: SpeedLimiter,
    ) -> VeloxResult<()> {
        reopen_short_segments(&mut item.segments);
        let part_path = part_file_path(&item.full_path);
        if let Some(parent) = part_path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        // Saved progress is meaningless when the part file disappeared:
        // restart instead of leaving zeros in the final file.
        if !item.segments.is_empty() && !part_path.exists() {
            item.segments = build_segments(item.total_size, item.resumable, item.segment_count.max(1));
            let _ = self.storage.update_progress(&item.id, 0, &item.segments);
        }

        if let Some(total) = item
            .total_size
            .filter(|_| item.resumable && !item.segments.is_empty())
        {
            let file = OpenOptions::new()
                .create(true)
                .truncate(false)
                .write(true)
                .read(true)
                .open(&part_path)?;
            if file.metadata()?.len() != total {
                file.set_len(total)?;
            }
            drop(file);

            self.run_segmented(item.clone(), part_path.clone(), token, dl_limiter)
                .await?;
        } else {
            self.run_single_stream(item.clone(), part_path.clone(), token, dl_limiter)
                .await?;
        }

        // Rename .velox.part -> final path atomically (cross-platform)
        if Path::new(&item.full_path).exists() {
            let _ = std::fs::remove_file(&item.full_path);
        }
        std::fs::rename(&part_path, &item.full_path)?;
        Ok(())
    }

    async fn run_segmented(
        &self,
        item: DownloadItem,
        part_path: PathBuf,
        token: CancellationToken,
        dl_limiter: SpeedLimiter,
    ) -> VeloxResult<()> {
        let segments_state = Arc::new(Mutex::new(item.segments.clone()));
        // If the remote file changed since the probe, If-Range makes the server
        // answer 200 (rejected) instead of appending mismatched bytes.
        let mut worker_headers = item.custom_headers.clone();
        if let Some(etag) = &item.etag {
            worker_headers.insert("If-Range".to_string(), etag.clone());
        }
        let shared_headers = Arc::new(worker_headers);
        let mut handles = Vec::new();

        for seg in &item.segments {
            if seg.done {
                continue;
            }
            let client = self.http().await;
            let url = item.url.clone();
            let path = part_path.clone();
            let seg_idx = seg.index;
            let start = seg.start_byte;
            let end = seg.end_byte;
            let initial_downloaded = seg.downloaded_bytes;
            let limiter = self.limiter.clone();
            let dl_limiter = dl_limiter.clone();
            let state = segments_state.clone();
            let tok = token.clone();
            let headers = shared_headers.clone();

            handles.push(tokio::spawn(async move {
                download_segment_with_retry(
                    client,
                    url,
                    path,
                    seg_idx,
                    start,
                    end,
                    initial_downloaded,
                    limiter,
                    dl_limiter,
                    state,
                    tok,
                    headers,
                )
                .await
            }));
        }

        // Progress reporter loop running while segment workers are active
        let reporter_storage = self.storage.clone();
        let reporter_tx = self.events_tx.clone();
        let reporter_state = segments_state.clone();
        let reporter_id = item.id.clone();
        let reporter_total = item.total_size;
        let reporter_stop = CancellationToken::new();
        let reporter_stop_clone = reporter_stop.clone();

        let reporter = tokio::spawn(async move {
            let mut last_bytes: u64 = reporter_state
                .lock()
                .await
                .iter()
                .map(|s| s.downloaded_bytes)
                .sum();
            let mut last_time = Instant::now();
            let mut smoothed_speed: f64 = 0.0;
            let mut ticks: u32 = 0;

            loop {
                tokio::select! {
                    _ = reporter_stop_clone.cancelled() => break,
                    _ = tokio::time::sleep(Duration::from_millis(PROGRESS_INTERVAL_MS)) => {
                        let snapshot = reporter_state.lock().await.clone();
                        let total_dl: u64 = snapshot.iter().map(|s| s.downloaded_bytes).sum();
                        let now = Instant::now();
                        let dt = now.duration_since(last_time).as_secs_f64().max(0.05);
                        let delta = total_dl.saturating_sub(last_bytes);
                        let inst_speed = delta as f64 / dt;
                        smoothed_speed = if smoothed_speed == 0.0 {
                            inst_speed
                        } else {
                            smoothed_speed * 0.7 + inst_speed * 0.3
                        };
                        last_bytes = total_dl;
                        last_time = now;

                        let speed_bps = smoothed_speed as u64;
                        let eta_seconds = reporter_total.and_then(|t| {
                            if speed_bps > 0 && t > total_dl {
                                Some((t - total_dl) / speed_bps)
                            } else {
                                None
                            }
                        });

                        ticks += 1;
                        if ticks.is_multiple_of(4) {
                            let _ = reporter_storage.update_progress(&reporter_id, total_dl, &snapshot);
                        }

                        let _ = reporter_tx.send(ProgressEvent {
                            id: reporter_id.clone(),
                            downloaded_size: total_dl,
                            total_size: reporter_total,
                            speed_bps,
                            eta_seconds,
                            status: DownloadStatus::Downloading,
                            segments: snapshot,
                            error_message: None,
                        });
                    }
                }
            }
        });

        let mut first_err: Option<VeloxError> = None;
        for handle in handles {
            match handle.await {
                Ok(Ok(())) => {}
                Ok(Err(e)) => {
                    if first_err.is_none() {
                        first_err = Some(e);
                        token.cancel();
                    }
                }
                Err(e) => {
                    if first_err.is_none() {
                        first_err = Some(VeloxError::Join(e.to_string()));
                        token.cancel();
                    }
                }
            }
        }

        reporter_stop.cancel();
        let _ = reporter.await;

        let final_segments = segments_state.lock().await.clone();
        let final_downloaded: u64 = final_segments.iter().map(|s| s.downloaded_bytes).sum();
        let _ = self
            .storage
            .update_progress(&item.id, final_downloaded, &final_segments);

        if let Some(err) = first_err {
            return Err(err);
        }
        Ok(())
    }

    async fn run_single_stream(
        &self,
        item: DownloadItem,
        part_path: PathBuf,
        token: CancellationToken,
        dl_limiter: SpeedLimiter,
    ) -> VeloxResult<()> {
        let mut attempt: u32 = 0;
        let downloaded = loop {
            if token.is_cancelled() {
                return Err(VeloxError::Cancelled);
            }
            match self
                .stream_attempt(&item, &part_path, &token, &dl_limiter)
                .await
            {
                Ok(downloaded) => break downloaded,
                Err(VeloxError::Cancelled) => return Err(VeloxError::Cancelled),
                Err(err) => {
                    attempt += 1;
                    // 4xx responses are permanent: retrying cannot help.
                    let retryable = match &err {
                        VeloxError::HttpStatus { status, .. } => *status >= 500,
                        VeloxError::Http(_) | VeloxError::Io(_) => true,
                        _ => false,
                    };
                    if !retryable || attempt > MAX_RETRIES {
                        return Err(err);
                    }
                    // Without range support the only option is a fresh attempt.
                    backoff_sleep(&token, attempt).await?;
                }
            }
        };

        let segs = vec![DownloadSegment {
            index: 0,
            start_byte: 0,
            end_byte: downloaded.saturating_sub(1),
            downloaded_bytes: downloaded,
            done: true,
        }];
        let _ = self.storage.update_progress(&item.id, downloaded, &segs);
        Ok(())
    }

    async fn stream_attempt(
        &self,
        item: &DownloadItem,
        part_path: &Path,
        token: &CancellationToken,
        dl_limiter: &SpeedLimiter,
    ) -> VeloxResult<u64> {
        let resp = apply_custom_headers(self.http().await.get(&item.url), &item.custom_headers)
            .send()
            .await?;
        let status = resp.status();
        if !status.is_success() {
            return Err(VeloxError::HttpStatus {
                status: status.as_u16(),
                url: item.url.clone(),
            });
        }

        let mut file = std::fs::File::create(part_path)?;
        let mut stream = resp.bytes_stream();
        let mut downloaded: u64 = 0;
        let mut last_bytes: u64 = 0;
        let mut last_emit = Instant::now();

        loop {
            tokio::select! {
                _ = token.cancelled() => return Err(VeloxError::Cancelled),
                chunk_opt = stream.next() => {
                    match chunk_opt {
                        Some(Ok(chunk)) => {
                            self.limiter.acquire(chunk.len()).await;
                            dl_limiter.acquire(chunk.len()).await;
                            file.write_all(&chunk)?;
                            downloaded += chunk.len() as u64;

                            let now = Instant::now();
                            if now.duration_since(last_emit) >= Duration::from_millis(PROGRESS_INTERVAL_MS) {
                                let dt = now.duration_since(last_emit).as_secs_f64().max(0.05);
                                let speed = ((downloaded.saturating_sub(last_bytes)) as f64 / dt) as u64;
                                last_bytes = downloaded;
                                last_emit = now;

                                let segs = vec![DownloadSegment {
                                    index: 0,
                                    start_byte: 0,
                                    end_byte: item.total_size.unwrap_or(downloaded).saturating_sub(1),
                                    downloaded_bytes: downloaded,
                                    done: false,
                                }];
                                let _ = self.storage.update_progress(&item.id, downloaded, &segs);
                                let _ = self.events_tx.send(ProgressEvent {
                                    id: item.id.clone(),
                                    downloaded_size: downloaded,
                                    total_size: item.total_size,
                                    speed_bps: speed,
                                    eta_seconds: item.total_size.and_then(|t| {
                                        if speed > 0 && t > downloaded { Some((t - downloaded) / speed) } else { None }
                                    }),
                                    status: DownloadStatus::Downloading,
                                    segments: segs,
                                    error_message: None,
                                });
                            }
                        }
                        Some(Err(e)) => return Err(VeloxError::Http(e)),
                        None => break,
                    }
                }
            }
        }

        Ok(downloaded)
    }

    fn emit_event(&self, item: &DownloadItem, speed_bps: u64, eta_seconds: Option<u64>) {
        let _ = self.events_tx.send(ProgressEvent {
            id: item.id.clone(),
            downloaded_size: item.downloaded_size,
            total_size: item.total_size,
            speed_bps,
            eta_seconds,
            status: item.status,
            segments: item.segments.clone(),
            error_message: item.error_message.clone(),
        });
    }
}

const MAX_DYNAMIC_SEGMENTS: usize = 64;

/// A segment marked done must hold its whole range. Older versions did not
/// persist work-stealing splits, which left such segments short in the database;
/// reopening them downloads the missing range instead of leaving zeros in the file.
fn reopen_short_segments(segs: &mut [DownloadSegment]) {
    for seg in segs {
        let len = seg.end_byte.saturating_sub(seg.start_byte) + 1;
        if seg.done && seg.downloaded_bytes < len {
            seg.done = false;
        }
    }
}

/// Attempts to split the undone segment with the largest remaining range in half.
/// Returns the newly carved upper-half segment for an idle worker to download.
fn try_steal_segment(segs: &mut Vec<DownloadSegment>) -> Option<DownloadSegment> {
    if segs.len() >= MAX_DYNAMIC_SEGMENTS {
        return None;
    }

    let mut best_pos: Option<usize> = None;
    let mut best_remaining: u64 = 0;

    for (pos, seg) in segs.iter().enumerate() {
        if seg.done {
            continue;
        }
        let total_len = seg.end_byte.saturating_sub(seg.start_byte) + 1;
        let remaining = total_len.saturating_sub(seg.downloaded_bytes);
        if remaining >= MIN_SEGMENT_SIZE * 2 && remaining > best_remaining {
            best_remaining = remaining;
            best_pos = Some(pos);
        }
    }

    let pos = best_pos?;
    let next_index = segs.iter().map(|s| s.index).max().unwrap_or(0) + 1;
    let victim = &mut segs[pos];
    let cursor = victim.start_byte + victim.downloaded_bytes;
    let old_end = victim.end_byte;
    let mid = cursor + best_remaining / 2;

    if mid <= cursor || mid > old_end {
        return None;
    }

    victim.end_byte = mid - 1;

    let stolen = DownloadSegment {
        index: next_index,
        start_byte: mid,
        end_byte: old_end,
        downloaded_bytes: 0,
        done: false,
    };
    segs.push(stolen.clone());
    Some(stolen)
}

/// Exponential backoff that aborts immediately when the download is paused.
async fn backoff_sleep(token: &CancellationToken, attempt: u32) -> VeloxResult<()> {
    let backoff = Duration::from_millis(400 * (1u64 << attempt.min(5)));
    tokio::select! {
        _ = token.cancelled() => Err(VeloxError::Cancelled),
        _ = tokio::time::sleep(backoff) => Ok(()),
    }
}

#[allow(clippy::too_many_arguments)]
async fn download_segment_with_retry(
    client: Client,
    url: String,
    path: PathBuf,
    mut seg_idx: u32,
    mut start_byte: u64,
    mut end_byte: u64,
    mut downloaded: u64,
    limiter: SpeedLimiter,
    dl_limiter: SpeedLimiter,
    state: Arc<Mutex<Vec<DownloadSegment>>>,
    token: CancellationToken,
    custom_headers: Arc<HashMap<String, String>>,
) -> VeloxResult<()> {
    'work: loop {
        let mut attempt: u32 = 0;

        loop {
            if token.is_cancelled() {
                return Err(VeloxError::Cancelled);
            }

            // Always sync live end_byte in case another worker stole the upper half.
            let live_end = {
                let segs = state.lock().await;
                segs.iter()
                    .find(|s| s.index == seg_idx)
                    .map(|s| s.end_byte)
                    .unwrap_or(end_byte)
            };
            end_byte = live_end;
            let total_len = end_byte.saturating_sub(start_byte) + 1;

            if downloaded >= total_len {
                let stolen = {
                    let mut segs = state.lock().await;
                    if let Some(s) = segs.iter_mut().find(|s| s.index == seg_idx) {
                        s.downloaded_bytes = total_len;
                        s.done = true;
                    }
                    try_steal_segment(&mut segs)
                };
                if let Some(next_seg) = stolen {
                    seg_idx = next_seg.index;
                    start_byte = next_seg.start_byte;
                    end_byte = next_seg.end_byte;
                    downloaded = 0;
                    continue 'work;
                }
                return Ok(());
            }

            let range_start = start_byte + downloaded;
            let range_header = format!("bytes={}-{}", range_start, end_byte);

            let res = apply_custom_headers(
                client.get(&url).header(RANGE, range_header),
                &custom_headers,
            )
            .send()
            .await;

            let resp = match res {
                // Only 206 is safe here: a 200 would mean the server ignored the
                // Range header and writing its body at our offset corrupts the file.
                Ok(r) if r.status().as_u16() == 206 => r,
                Ok(r) if r.status().is_success() => {
                    return Err(VeloxError::invalid_state("range_unsupported", format!(
                        "Sunucu aralık (Range) isteklerini desteklemiyor (HTTP {}).",
                        r.status().as_u16()
                    )));
                }
                Ok(r) => {
                    attempt += 1;
                    let status = r.status().as_u16();
                    // 4xx responses are permanent: fail fast instead of retrying.
                    if (400..500).contains(&status) || attempt > MAX_RETRIES {
                        return Err(VeloxError::HttpStatus { status, url });
                    }
                    backoff_sleep(&token, attempt).await?;
                    continue;
                }
                Err(e) => {
                    attempt += 1;
                    if attempt > MAX_RETRIES {
                        return Err(VeloxError::Http(e));
                    }
                    backoff_sleep(&token, attempt).await?;
                    continue;
                }
            };

            let mut file = OpenOptions::new().write(true).open(&path)?;
            file.seek(SeekFrom::Start(range_start))?;

            let mut stream = resp.bytes_stream();
            let mut segment_failed = false;
            let mut current_total_len = total_len;
            let downloaded_before = downloaded;

            loop {
                tokio::select! {
                    _ = token.cancelled() => return Err(VeloxError::Cancelled),
                    chunk_opt = stream.next() => {
                        match chunk_opt {
                            Some(Ok(chunk)) => {
                                limiter.acquire(chunk.len()).await;
                                dl_limiter.acquire(chunk.len()).await;
                                let mut segs = state.lock().await;
                                if let Some(s) = segs.iter_mut().find(|s| s.index == seg_idx) {
                                    // Respect dynamic end_byte updates from work-stealing.
                                    end_byte = s.end_byte;
                                    current_total_len = end_byte.saturating_sub(start_byte) + 1;
                                    let remaining = current_total_len.saturating_sub(downloaded) as usize;
                                    let to_write = chunk.len().min(remaining);
                                    if to_write > 0 {
                                        file.write_all(&chunk[..to_write])?;
                                        downloaded += to_write as u64;
                                        s.downloaded_bytes = downloaded;
                                    }
                                    if downloaded >= current_total_len {
                                        s.downloaded_bytes = current_total_len;
                                        s.done = true;
                                        break;
                                    }
                                } else {
                                    break;
                                }
                            }
                            Some(Err(_)) => {
                                segment_failed = true;
                                break;
                            }
                            None => break,
                        }
                    }
                }
            }

            // Progress was made: the next failure gets a fresh retry budget.
            if downloaded > downloaded_before {
                attempt = 0;
            }

            if downloaded >= current_total_len {
                file.flush()?;
                let stolen = {
                    let mut segs = state.lock().await;
                    if let Some(s) = segs.iter_mut().find(|s| s.index == seg_idx) {
                        s.downloaded_bytes = current_total_len;
                        s.done = true;
                    }
                    try_steal_segment(&mut segs)
                };
                if let Some(next_seg) = stolen {
                    seg_idx = next_seg.index;
                    start_byte = next_seg.start_byte;
                    end_byte = next_seg.end_byte;
                    downloaded = 0;
                    continue 'work;
                }
                return Ok(());
            }

            if segment_failed || downloaded < current_total_len {
                attempt += 1;
                if attempt > MAX_RETRIES {
                    return Err(VeloxError::invalid_state("segment_incomplete", format!(
                        "Segment {} ended prematurely after {} retries",
                        seg_idx, MAX_RETRIES
                    )));
                }
                backoff_sleep(&token, attempt).await?;
            }
        }
    }
}

fn build_segments(total_size: Option<u64>, resumable: bool, requested: u32) -> Vec<DownloadSegment> {
    let Some(total) = total_size else {
        return Vec::new();
    };
    if !resumable || total == 0 {
        return vec![DownloadSegment {
            index: 0,
            start_byte: 0,
            end_byte: total.saturating_sub(1),
            downloaded_bytes: 0,
            done: false,
        }];
    }

    let max_by_size = (total / MIN_SEGMENT_SIZE).max(1) as u32;
    let count = requested.min(max_by_size).clamp(1, 32);
    let chunk = total / count as u64;
    let mut segments = Vec::with_capacity(count as usize);

    for i in 0..count {
        let start = i as u64 * chunk;
        let end = if i == count - 1 {
            total - 1
        } else {
            (i as u64 + 1) * chunk - 1
        };
        segments.push(DownloadSegment {
            index: i,
            start_byte: start,
            end_byte: end,
            downloaded_bytes: 0,
            done: false,
        });
    }
    segments
}

fn part_file_path(full_path: &str) -> PathBuf {
    PathBuf::from(format!("{}.velox.part", full_path))
}

fn resolve_unique_path(dir: &Path, file_name: &str) -> PathBuf {
    let candidate = dir.join(file_name);
    if !candidate.exists() && !part_file_path(&candidate.to_string_lossy()).exists() {
        return candidate;
    }
    let path = Path::new(file_name);
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or(file_name);
    let ext = path.extension().and_then(|e| e.to_str());

    for n in 1..1000 {
        let next_name = match ext {
            Some(e) => format!("{} ({}).{}", stem, n, e),
            None => format!("{} ({})", stem, n),
        };
        let next = dir.join(&next_name);
        if !next.exists() && !part_file_path(&next.to_string_lossy()).exists() {
            return next;
        }
    }
    dir.join(format!("{}-{}", Uuid::new_v4(), file_name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segments_cover_exact_byte_range() {
        let total = 10_000_003u64;
        let segs = build_segments(Some(total), true, 8);
        assert_eq!(segs.len(), 8);
        assert_eq!(segs.first().unwrap().start_byte, 0);
        assert_eq!(segs.last().unwrap().end_byte, total - 1);
        for pair in segs.windows(2) {
            assert_eq!(pair[0].end_byte + 1, pair[1].start_byte);
        }
    }

    #[test]
    fn stolen_segments_survive_a_reload() {
        const TOTAL: u64 = 4 * 1024 * 1024;
        let storage = Storage::in_memory().unwrap();
        let mut segs = build_segments(Some(TOTAL), true, 2);
        let item = DownloadItem {
            id: "steal".into(),
            url: "http://example.com/file.bin".into(),
            file_name: "file.bin".into(),
            save_dir: ".".into(),
            full_path: "file.bin".into(),
            category: FileCategory::Other,
            status: DownloadStatus::Downloading,
            total_size: Some(TOTAL),
            downloaded_size: 0,
            speed_bps: 0,
            eta_seconds: None,
            resumable: true,
            segment_count: 2,
            segments: segs.clone(),
            mime_type: None,
            error_message: None,
            created_at: "2026-01-01T00:00:00Z".into(),
            completed_at: None,
            custom_headers: HashMap::new(),
            sha256: None,
            speed_limit_bps: 0,
            etag: None,
            format_id: None,
        };
        storage.upsert_download(&item).unwrap();

        // First worker finishes and steals half of the second one's range,
        // then the second worker finishes its shrunk range.
        segs[0].downloaded_bytes = segs[0].end_byte + 1;
        segs[0].done = true;
        let stolen = try_steal_segment(&mut segs).unwrap();
        segs[1].downloaded_bytes = segs[1].end_byte - segs[1].start_byte + 1;
        segs[1].done = true;

        let downloaded = segs.iter().map(|s| s.downloaded_bytes).sum();
        storage.update_progress("steal", downloaded, &segs).unwrap();
        let loaded = storage.get_download("steal").unwrap().unwrap().segments;

        assert_eq!(loaded.len(), 3);
        assert_eq!(loaded[1].end_byte + 1, stolen.start_byte);
        assert_eq!(loaded[2].start_byte, stolen.start_byte);
        assert_eq!(loaded[2].end_byte, TOTAL - 1);
        assert!(!loaded[2].done);
    }

    #[test]
    fn reopens_done_segments_that_are_short() {
        let mut segs = build_segments(Some(4 * 1024 * 1024), true, 2);
        segs[0].downloaded_bytes = segs[0].end_byte + 1;
        segs[0].done = true;
        segs[1].downloaded_bytes = 1024;
        segs[1].done = true;

        reopen_short_segments(&mut segs);

        assert!(segs[0].done);
        assert!(!segs[1].done);
        assert_eq!(segs[1].downloaded_bytes, 1024);
    }
}
