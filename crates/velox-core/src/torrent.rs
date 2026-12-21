use crate::error::{VeloxError, VeloxResult};
use crate::models::default_downloads_dir;
use librqbit::{
    AddTorrent, AddTorrentOptions, ConnectionOptions, Magnet, ManagedTorrent, Session,
    SessionOptions, SessionPersistenceConfig,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{mpsc, Mutex, OnceCell};
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TorrentProgressEvent {
    pub id: String,
    pub name: String,
    pub total_bytes: u64,
    pub downloaded_bytes: u64,
    pub download_speed_bps: u64,
    pub upload_speed_bps: u64,
    pub status: String, // "initializing" | "downloading" | "paused" | "completed" | "error"
    pub save_dir: String,
    pub error_message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TorrentFile {
    pub index: usize,
    pub name: String,
    pub length: u64,
    pub included: bool,
}

pub fn is_torrent_source(raw: &str) -> bool {
    let s = raw.trim().to_ascii_lowercase();
    s.starts_with("magnet:") || s.ends_with(".torrent")
}

struct TorrentEntry {
    handle: Arc<ManagedTorrent>,
    stop: CancellationToken,
}

#[derive(Clone, Default)]
pub struct TorrentManager {
    session: Arc<OnceCell<Arc<Session>>>,
    entries: Arc<Mutex<HashMap<String, TorrentEntry>>>,
    /// SOCKS proxy for outgoing connections, applied when the session initializes.
    proxy_url: Arc<std::sync::Mutex<Option<String>>>,
}

impl TorrentManager {
    pub fn new() -> Self {
        Self {
            session: Arc::new(OnceCell::new()),
            entries: Arc::new(Mutex::new(HashMap::new())),
            proxy_url: Arc::new(std::sync::Mutex::new(None)),
        }
    }

    /// Sets the SOCKS proxy used by the torrent session. Only SOCKS URLs are
    /// supported by librqbit; HTTP proxies are ignored. Applies the next time
    /// the session starts (i.e. after an app restart).
    pub fn set_proxy_url(&self, proxy_url: Option<String>) {
        let proxy = proxy_url
            .map(|url| url.trim().to_string())
            .filter(|url| !url.is_empty() && url.to_ascii_lowercase().starts_with("socks"));
        *self.proxy_url.lock().unwrap() = proxy;
    }

    async fn get_session(&self, save_dir: &std::path::Path) -> VeloxResult<Arc<Session>> {
        let dir = save_dir.to_path_buf();
        let proxy = self.proxy_url.lock().unwrap().clone();
        self.session
            .get_or_try_init(|| async move {
                std::fs::create_dir_all(&dir)?;
                // JSON persistence remembers torrents across restarts so they
                // resume (and keep seeding) where they left off.
                let opts = SessionOptions {
                    persistence: Some(SessionPersistenceConfig::Json {
                        folder: Some(dir.join(".velox-session")),
                    }),
                    fastresume: true,
                    connect: proxy.map(|url| ConnectionOptions {
                        proxy_url: Some(url),
                        ..Default::default()
                    }),
                    ..Default::default()
                };
                let session =
                    Session::new_with_opts(dir, opts).await.map_err(|e| {
                        VeloxError::invalid_state("torrent_session_error", format!(
                            "Torrent oturumu başlatılamadı: {}",
                            e
                        ))
                    })?;
                Ok(session)
            })
            .await
            .cloned()
    }

    fn ready_session(&self) -> VeloxResult<Arc<Session>> {
        self.session.get().cloned().ok_or_else(|| {
            VeloxError::invalid_state("torrent_session_missing", "Torrent oturumu henüz başlatılmadı.".to_string())
        })
    }

    pub async fn has_torrent(&self, id: &str) -> bool {
        self.entries.lock().await.contains_key(id)
    }

    pub async fn pause_torrent(&self, id: &str) -> VeloxResult<()> {
        let session = self.ready_session()?;
        let handle = {
            let entries = self.entries.lock().await;
            entries.get(id).map(|e| e.handle.clone())
        }
        .ok_or_else(|| VeloxError::NotFound(id.to_string()))?;
        session
            .pause(&handle)
            .await
            .map_err(|e| VeloxError::invalid_state("torrent_pause_failed", format!("Torrent duraklatılamadı: {}", e)))
    }

    pub async fn resume_torrent(&self, id: &str) -> VeloxResult<()> {
        let session = self.ready_session()?;
        let handle = {
            let entries = self.entries.lock().await;
            entries.get(id).map(|e| e.handle.clone())
        }
        .ok_or_else(|| VeloxError::NotFound(id.to_string()))?;
        session
            .unpause(&handle)
            .await
            .map_err(|e| VeloxError::invalid_state("torrent_resume_failed", format!("Torrent devam ettirilemedi: {}", e)))
    }

    pub async fn delete_torrent(&self, id: &str, delete_files: bool) -> VeloxResult<()> {        let entry = self.entries.lock().await.remove(id);
        let Some(entry) = entry else {
            return Ok(());
        };
        entry.stop.cancel();
        let session = self.ready_session()?;
        session
            .delete(librqbit::api::TorrentIdOrHash::Id(entry.handle.id()), delete_files)
            .await
            .map_err(|e| VeloxError::invalid_state("torrent_delete_failed", format!("Torrent silinemedi: {}", e)))
    }

    async fn handle_of(&self, id: &str) -> VeloxResult<Arc<ManagedTorrent>> {
        self.entries
            .lock()
            .await
            .get(id)
            .map(|entry| entry.handle.clone())
            .ok_or_else(|| VeloxError::NotFound(id.to_string()))
    }

    /// Lists the files of a torrent once its metadata is available.
    pub async fn torrent_files(&self, id: &str) -> VeloxResult<Vec<TorrentFile>> {
        let handle = self.handle_of(id).await?;
        let only_files = handle.only_files();
        let files = handle.with_metadata(|meta| {
            meta.info
                .iter_file_details()
                .enumerate()
                .map(|(index, details)| TorrentFile {
                    index,
                    name: details.filename.to_string(),
                    length: details.len,
                    included: only_files
                        .as_ref()
                        .map(|only| only.contains(&index))
                        .unwrap_or(true),
                })
                .collect::<Vec<_>>()
        });
        Ok(files.unwrap_or_default())
    }

    /// Changes which files of a torrent are downloaded.
    pub async fn set_torrent_files(&self, id: &str, files: Vec<usize>) -> VeloxResult<()> {
        if files.is_empty() {
            return Err(VeloxError::invalid_state("no_files_selected", 
                "En az bir dosya seçilmelidir.".to_string(),
            ));
        }
        let session = self.ready_session()?;
        let handle = self.handle_of(id).await?;
        let selection: std::collections::HashSet<usize> = files.into_iter().collect();
        session
            .update_only_files(&handle, &selection)
            .await
            .map_err(|e| {
                VeloxError::invalid_state("torrent_files_failed", format!("Dosya seçimi güncellenemedi: {}", e))
            })
    }

    /// Upload/download ratio of a torrent (None until it has transferred data).
    pub async fn seed_ratio(&self, id: &str) -> Option<f64> {
        let handle = self.entries.lock().await.get(id)?.handle.clone();
        let stats = handle.stats();
        if stats.progress_bytes == 0 {
            return None;
        }
        Some(stats.uploaded_bytes as f64 / stats.progress_bytes as f64)
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn add_torrent(
        &self,
        id: String,
        source: String,
        save_dir: String,
        tx: mpsc::UnboundedSender<TorrentProgressEvent>,
    ) -> VeloxResult<String> {
        let trimmed = source.trim().to_string();
        if trimmed.is_empty() {
            return Err(VeloxError::InvalidUrl("Boş torrent/magnet bağlantısı".into()));
        }

        let target_dir = if save_dir.trim().is_empty() {
            default_downloads_dir().join("Torrents")
        } else {
            PathBuf::from(&save_dir).join("Torrents")
        };
        std::fs::create_dir_all(&target_dir)?;
        let target_dir_str = target_dir.to_string_lossy().to_string();

        let display_name = if trimmed.to_ascii_lowercase().starts_with("magnet:") {
            "Magnet İndirmesi".to_string()
        } else {
            PathBuf::from(&trimmed)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("torrent")
                .to_string()
        };

        let _ = tx.send(TorrentProgressEvent {
            id: id.clone(),
            name: display_name.clone(),
            total_bytes: 0,
            downloaded_bytes: 0,
            download_speed_bps: 0,
            upload_speed_bps: 0,
            status: "initializing".into(),
            save_dir: target_dir_str.clone(),
            error_message: None,
        });

        let session = self.get_session(&target_dir).await?;
        let add_req = if trimmed.to_ascii_lowercase().starts_with("magnet:")
            || trimmed.to_ascii_lowercase().starts_with("http://")
            || trimmed.to_ascii_lowercase().starts_with("https://")
        {
            AddTorrent::from_url(trimmed.clone())
        } else {
            AddTorrent::from_local_filename(&trimmed).map_err(|e| {
                VeloxError::invalid_state("torrent_file_invalid", format!(".torrent dosyası okunamadı: {}", e))
            })?
        };

        let opts = AddTorrentOptions {
            overwrite: true,
            output_folder: Some(target_dir_str.clone()),
            ..Default::default()
        };

        let response = session
            .add_torrent(add_req, Some(opts))
            .await
            .map_err(|e| VeloxError::invalid_state("torrent_add_failed", format!("Torrent eklenemedi: {}", e)))?;

        let handle = response
            .into_handle()
            .ok_or_else(|| VeloxError::invalid_state("torrent_handle_missing", "Torrent handle alınamadı"))?;

        let stop = CancellationToken::new();
        self.entries.lock().await.insert(
            id.clone(),
            TorrentEntry {
                handle: handle.clone(),
                stop: stop.clone(),
            },
        );
        spawn_progress_loop(id.clone(), handle, tx, stop, target_dir_str, display_name);

        Ok(id)
    }

    /// Re-attaches to torrents that librqbit restored from its persisted
    /// session after a restart. Matches persisted handles to database entries
    /// by info hash, re-arms progress reporting and pauses what should not run.
    /// Returns the database ids that were successfully re-attached.
    pub async fn restore(
        &self,
        base_dir: &std::path::Path,
        items: &[RestorableTorrent],
        tx: mpsc::UnboundedSender<TorrentProgressEvent>,
    ) -> VeloxResult<Vec<String>> {
        if items.is_empty() {
            return Ok(Vec::new());
        }
        let torrent_dir = base_dir.join("Torrents");
        let session = self.get_session(&torrent_dir).await?;
        let torrent_dir_str = torrent_dir.to_string_lossy().to_string();

        let handles: Vec<Arc<ManagedTorrent>> =
            session.with_torrents(|iter| iter.map(|(_, handle)| handle.clone()).collect());

        let mut restored = Vec::new();
        for handle in handles {
            let hash = handle.info_hash();
            let matched = items.iter().find(|item| {
                Magnet::parse(&item.magnet).ok().and_then(|m| m.as_id20()) == Some(hash)
            });
            let Some(item) = matched else {
                // Orphaned session entry (no database row): stop wasting bandwidth.
                let _ = session.pause(&handle).await;
                continue;
            };
            if item.pause {
                let _ = session.pause(&handle).await;
            }
            let stop = CancellationToken::new();
            self.entries.lock().await.insert(
                item.db_id.clone(),
                TorrentEntry {
                    handle: handle.clone(),
                    stop: stop.clone(),
                },
            );
            let name = handle.name().unwrap_or_else(|| "Torrent".to_string());
            spawn_progress_loop(
                item.db_id.clone(),
                handle,
                tx.clone(),
                stop,
                torrent_dir_str.clone(),
                name,
            );
            restored.push(item.db_id.clone());
        }
        Ok(restored)
    }
}

/// A database entry that may be re-attached to a restored torrent session.
#[derive(Debug, Clone)]
pub struct RestorableTorrent {
    pub db_id: String,
    pub magnet: String,
    /// Pause the handle after restoring (user-paused or already finished).
    pub pause: bool,
}

fn spawn_progress_loop(
    id: String,
    handle: Arc<ManagedTorrent>,
    tx: mpsc::UnboundedSender<TorrentProgressEvent>,
    stop: CancellationToken,
    save_dir: String,
    name_fallback: String,
) {
    tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = stop.cancelled() => break,
                _ = tokio::time::sleep(Duration::from_millis(500)) => {}
            }
            let stats = handle.stats();
            let name = handle.name().unwrap_or_else(|| name_fallback.clone());
            let total = stats.total_bytes;
            let done = stats.progress_bytes;
            let dl_speed = stats
                .live
                .as_ref()
                .map(|l| (l.download_speed.mbps * 1_048_576.0) as u64)
                .unwrap_or(0);
            let ul_speed = stats
                .live
                .as_ref()
                .map(|l| (l.upload_speed.mbps * 1_048_576.0) as u64)
                .unwrap_or(0);

            if stats.finished {
                let _ = tx.send(TorrentProgressEvent {
                    id,
                    name,
                    total_bytes: total,
                    downloaded_bytes: done,
                    download_speed_bps: 0,
                    upload_speed_bps: 0,
                    status: "completed".into(),
                    save_dir,
                    error_message: None,
                });
                break;
            }

            if let Some(err) = stats.error {
                let _ = tx.send(TorrentProgressEvent {
                    id,
                    name,
                    total_bytes: total,
                    downloaded_bytes: done,
                    download_speed_bps: 0,
                    upload_speed_bps: 0,
                    status: "error".into(),
                    save_dir,
                    error_message: Some(err),
                });
                break;
            }

            let _ = tx.send(TorrentProgressEvent {
                id: id.clone(),
                name,
                total_bytes: total,
                downloaded_bytes: done,
                download_speed_bps: dl_speed,
                upload_speed_bps: ul_speed,
                status: if handle.is_paused() { "paused" } else { "downloading" }.into(),
                save_dir: save_dir.clone(),
                error_message: None,
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_magnet_and_torrent_sources() {
        assert!(is_torrent_source("magnet:?xt=urn:btih:0123456789abcdef"));
        assert!(is_torrent_source("C:\\Downloads\\ubuntu.torrent"));
        assert!(!is_torrent_source("archive.zip"));
    }
}
