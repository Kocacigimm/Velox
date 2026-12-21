mod bridge;
mod ipc_error;
mod logging;
mod native_host;
mod secrets;

use std::collections::HashMap;
use std::sync::Arc;

use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, State,
};
use tauri_plugin_opener::OpenerExt;
use tokio::sync::Mutex as AsyncMutex;
use tokio_util::sync::CancellationToken;
use ipc_error::CommandError;
use velox_core::debrid::DebridProvider;
use velox_core::torrent::{TorrentManager, TorrentProgressEvent};
use velox_core::{
    default_data_dir, default_downloads_dir, AppSettings, DownloadItem, DownloadStatus,
    FileCategory, NewDownloadRequest, ProbeResult, ProgressEvent, VeloxEngine,
};

const TORRENT_ID_PREFIX: &str = "torrent-";
const MEDIA_ID_PREFIX: &str = "media-";
const DEBRID_ID_PREFIX: &str = "debrid-";

fn is_torrent_id(id: &str) -> bool {
    id.starts_with(TORRENT_ID_PREFIX)
}

fn is_media_id(id: &str) -> bool {
    id.starts_with(MEDIA_ID_PREFIX)
}

fn is_debrid_id(id: &str) -> bool {
    id.starts_with(DEBRID_ID_PREFIX)
}

/// Secrets are stored in the OS keychain under these account names.
const DEBRID_ACCOUNTS: [(&str, DebridProvider); 3] = [
    ("alldebrid_api_key", DebridProvider::AllDebrid),
    ("realdebrid_api_key", DebridProvider::RealDebrid),
    ("premiumize_api_key", DebridProvider::Premiumize),
];

fn debrid_field<'a>(
    settings: &'a mut AppSettings,
    account: &str,
) -> Option<&'a mut Option<String>> {
    match account {
        "alldebrid_api_key" => Some(&mut settings.alldebrid_api_key),
        "realdebrid_api_key" => Some(&mut settings.realdebrid_api_key),
        "premiumize_api_key" => Some(&mut settings.premiumize_api_key),
        _ => None,
    }
}

struct AppState {
    engine: VeloxEngine,
    torrent: TorrentManager,
    /// Running yt-dlp downloads: id -> (run nonce, cancellation token).
    media_tokens: Arc<AsyncMutex<HashMap<String, (String, CancellationToken)>>>,
}

#[tauri::command]
async fn probe_url(state: State<'_, AppState>, url: String) -> Result<ProbeResult, CommandError> {
    state.engine.probe(&url).await.map_err(CommandError::from)
}

#[tauri::command]
async fn add_download(
    state: State<'_, AppState>,
    request: NewDownloadRequest,
) -> Result<DownloadItem, CommandError> {
    state
        .engine
        .add_download(request)
        .await
        .map_err(CommandError::from)
}

#[tauri::command]
fn list_downloads(state: State<'_, AppState>) -> Result<Vec<DownloadItem>, CommandError> {
    state.engine.list_downloads().map_err(CommandError::from)
}

/// Pauses/cancels any kind of download: HTTP, torrent or media.
async fn pause_item(state: &AppState, id: &str) -> Result<(), CommandError> {
    if is_torrent_id(id) {
        state
            .torrent
            .pause_torrent(id)
            .await
            .map_err(CommandError::from)?;
        let item = state.engine.get_download(id).ok().flatten();
        let (downloaded, total) = item
            .map(|i| (i.downloaded_size, i.total_size))
            .unwrap_or((0, None));
        state
            .engine
            .update_external_progress(id, downloaded, total, 0, None, DownloadStatus::Paused, None)
            .map_err(CommandError::from)?;
        return Ok(());
    }
    if is_media_id(id) {
        if let Some((_, token)) = state.media_tokens.lock().await.remove(id) {
            token.cancel();
        }
    }
    state
        .engine
        .pause_download(id)
        .await
        .map_err(CommandError::from)
}

/// Resumes any kind of download: HTTP, torrent or media.
async fn resume_item(app: &AppHandle, state: &AppState, id: &str) -> Result<(), CommandError> {
    if is_debrid_id(id) {
        // The AllDebrid server-side magnet keeps running; the poll loop was
        // only stopped locally. Re-adding is required to track it again.
        return Err(CommandError::new(
            "debrid_resume_unsupported",
            "AllDebrid magneti yeniden başlatılamaz; magneti yeniden ekleyin.",
        ));
    }
    if is_torrent_id(id) {
        if state.torrent.has_torrent(id).await {
            state
                .torrent
                .resume_torrent(id)
                .await
                .map_err(CommandError::from)?;
            let item = state.engine.get_download(id).ok().flatten();
            let (downloaded, total) = item
                .map(|i| (i.downloaded_size, i.total_size))
                .unwrap_or((0, None));
            state
                .engine
                .update_external_progress(id, downloaded, total, 0, None, DownloadStatus::Downloading, None)
                .map_err(CommandError::from)?;
            return Ok(());
        }
        let item = state
            .engine
            .get_download(id)
            .map_err(CommandError::from)?
            .ok_or_else(|| CommandError::new("not_found", "İndirme bulunamadı"))?;
        let base_dir = std::path::Path::new(&item.save_dir)
            .parent()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|| item.save_dir.clone());
        start_torrent(
            app.clone(),
            state.engine.clone(),
            state.torrent.clone(),
            id.to_string(),
            item.url,
            base_dir,
        )
        .await?;
        return Ok(());
    }
    if is_media_id(id) {
        let item = state
            .engine
            .get_download(id)
            .map_err(CommandError::from)?
            .ok_or_else(|| CommandError::new("not_found", "İndirme bulunamadı"))?;
        let audio_only = item.category == FileCategory::Audio;
        let title = item
            .file_name
            .rsplit_once('.')
            .map(|(stem, _)| stem.to_string())
            .unwrap_or_else(|| item.file_name.clone());
        // Keep the quality the user picked before pausing.
        let format_id = item.format_id.clone().unwrap_or_else(|| {
            if audio_only {
                "bestaudio/best".to_string()
            } else {
                "bestvideo+bestaudio/best".to_string()
            }
        });
        start_media_download(
            app.clone(),
            state.engine.clone(),
            state.media_tokens.clone(),
            id.to_string(),
            item.url.clone(),
            title,
            item.save_dir.clone(),
            format_id.to_string(),
            audio_only,
        )
        .await?;
        state
            .engine
            .update_external_progress(id, item.downloaded_size, item.total_size, 0, None, DownloadStatus::Downloading, None)
            .map_err(CommandError::from)?;
        return Ok(());
    }
    state
        .engine
        .resume_download(id)
        .await
        .map_err(CommandError::from)
}

#[tauri::command]
async fn pause_download(state: State<'_, AppState>, id: String) -> Result<(), CommandError> {
    pause_item(&state, &id).await
}

#[tauri::command]
async fn resume_download(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<(), CommandError> {
    resume_item(&app, &state, &id).await
}

/// Pauses every kind of download (HTTP, torrent, media).
async fn pause_everything(app: &AppHandle) -> Result<(), CommandError> {
    let state = app.state::<AppState>();
    state.engine.pause_all().await.map_err(CommandError::from)?;
    let torrent_ids: Vec<String> = state
        .engine
        .list_downloads()
        .map_err(CommandError::from)?
        .into_iter()
        .filter(|i| i.status == DownloadStatus::Downloading && is_torrent_id(&i.id))
        .map(|i| i.id)
        .collect();
    for id in torrent_ids {
        let _ = pause_item(&state, &id).await;
    }
    let media_ids: Vec<String> = state.media_tokens.lock().await.keys().cloned().collect();
    for id in media_ids {
        let _ = pause_item(&state, &id).await;
    }
    Ok(())
}

/// Resumes every paused/queued/failed download.
async fn resume_everything(app: &AppHandle) -> Result<(), CommandError> {
    let state = app.state::<AppState>();
    let items = state.engine.list_downloads().map_err(CommandError::from)?;
    for item in items {
        if matches!(
            item.status,
            DownloadStatus::Paused | DownloadStatus::Error | DownloadStatus::Queued
        ) {
            let _ = resume_item(app, &state, &item.id).await;
        }
    }
    Ok(())
}

#[tauri::command]
async fn pause_all(app: AppHandle) -> Result<(), CommandError> {
    pause_everything(&app).await
}

#[tauri::command]
async fn resume_all(app: AppHandle) -> Result<(), CommandError> {
    resume_everything(&app).await
}

#[tauri::command]
async fn remove_download(
    state: State<'_, AppState>,
    id: String,
    delete_file: bool,
) -> Result<(), CommandError> {
    if is_torrent_id(&id) {
        state
            .torrent
            .delete_torrent(&id, delete_file)
            .await
            .map_err(CommandError::from)?;
        return state
            .engine
            .remove_download(&id, false)
            .await
            .map_err(CommandError::from);
    }
    if is_media_id(&id) {
        if let Some((_, token)) = state.media_tokens.lock().await.remove(&id) {
            token.cancel();
        }
    }
    state
        .engine
        .remove_download(&id, delete_file)
        .await
        .map_err(CommandError::from)
}

#[tauri::command]
fn is_first_run(state: State<'_, AppState>) -> Result<bool, CommandError> {
    state.engine.is_first_run().map_err(CommandError::from)
}

#[tauri::command]
async fn get_settings(state: State<'_, AppState>) -> Result<AppSettings, CommandError> {
    let mut settings = state.engine.get_settings().await;
    for (account, _) in DEBRID_ACCOUNTS {
        if let Some(field) = debrid_field(&mut settings, account) {
            if field
                .as_deref()
                .map(|k| k.trim().is_empty())
                .unwrap_or(true)
            {
                *field = secrets::load_key(account);
            }
        }
    }
    Ok(settings)
}

#[tauri::command]
async fn update_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    mut settings: AppSettings,
) -> Result<AppSettings, CommandError> {
    let previous_language = state.engine.get_settings().await.language;
    // Prefer the OS keychain; fall back to the settings database when the
    // platform has no usable keychain backend.
    let mut stored_in_keychain: Vec<(&str, DebridProvider, String)> = Vec::new();
    for (account, provider) in DEBRID_ACCOUNTS {
        let Some(field) = debrid_field(&mut settings, account) else {
            continue;
        };
        match field.clone().filter(|k| !k.trim().is_empty()) {
            Some(key) => {
                if secrets::save_key(account, key.trim()) {
                    *field = None;
                    stored_in_keychain.push((account, provider, key));
                }
            }
            None => secrets::delete_key(account),
        }
    }

    let mut saved = state
        .engine
        .update_settings(settings)
        .await
        .map_err(CommandError::from)?;
    for (account, provider, key) in stored_in_keychain {
        state
            .engine
            .set_runtime_debrid_key(provider, Some(key.clone()))
            .await;
        if let Some(field) = debrid_field(&mut saved, account) {
            *field = Some(key);
        }
    }
    if saved.language != previous_language {
        let _ = app.remove_tray_by_id(TRAY_ID);
        let _ = setup_tray(&app, &saved.language);
    }
    // Applies to the torrent session the next time it starts.
    state.torrent.set_proxy_url(saved.proxy_url.clone());
    Ok(saved)
}

#[tauri::command]
async fn move_queue_item(
    state: State<'_, AppState>,
    id: String,
    direction: i32,
) -> Result<bool, CommandError> {
    state
        .engine
        .move_queued(&id, direction)
        .map_err(CommandError::from)
}

#[tauri::command]
async fn reorder_queue_item(
    state: State<'_, AppState>,
    id: String,
    target_id: String,
) -> Result<bool, CommandError> {
    state
        .engine
        .reorder_queued(&id, &target_id)
        .map_err(CommandError::from)
}

#[tauri::command]
fn get_download_stats(
    state: State<'_, AppState>,
) -> Result<velox_core::DownloadStats, CommandError> {
    state.engine.stats().map_err(CommandError::from)
}

#[tauri::command]
async fn set_download_speed_limit(
    state: State<'_, AppState>,
    id: String,
    limit_bps: u64,
) -> Result<(), CommandError> {
    if is_torrent_id(&id) || is_debrid_id(&id) {
        return Err(CommandError::new(
            "speed_limit_unsupported",
            "Hız limiti bu indirme türü için desteklenmiyor.",
        ));
    }
    state
        .engine
        .set_speed_limit(&id, limit_bps)
        .await
        .map_err(CommandError::from)
}

#[tauri::command]
fn get_default_download_dir() -> String {
    default_downloads_dir().to_string_lossy().to_string()
}

#[tauri::command]
fn open_file(app: AppHandle, path: String) -> Result<(), CommandError> {
    app.opener()
        .open_path(path, None::<&str>)
        .map_err(CommandError::from)
}

#[tauri::command]
fn reveal_in_folder(app: AppHandle, path: String) -> Result<(), CommandError> {
    app.opener()
        .reveal_item_in_dir(path)
        .map_err(CommandError::from)
}

#[tauri::command]
async fn verify_sha256(state: State<'_, AppState>, id: String) -> Result<String, CommandError> {
    state
        .engine
        .verify_sha256(&id)
        .await
        .map_err(CommandError::from)
}

#[tauri::command]
fn set_mini_mode(app: AppHandle, mini: bool) -> Result<(), CommandError> {
    if let Some(win) = app.get_webview_window("main") {
        if mini {
            let _ = win.set_min_size(Some(tauri::LogicalSize::new(260.0, 96.0)));
            let _ = win.set_size(tauri::LogicalSize::new(320.0, 118.0));
            let _ = win.set_always_on_top(true);
        } else {
            let _ = win.set_always_on_top(false);
            let _ = win.set_min_size(Some(tauri::LogicalSize::new(860.0, 540.0)));
            let _ = win.set_size(tauri::LogicalSize::new(1120.0, 720.0));
            let _ = win.center();
        }
    }
    Ok(())
}

#[tauri::command]
async fn check_media_tools() -> velox_core::MediaToolsStatus {
    velox_core::media::check_media_tools().await
}

#[tauri::command]
async fn probe_media(
    state: State<'_, AppState>,
    url: String,
) -> Result<velox_core::MediaInfo, CommandError> {
    let proxy = state.engine.get_settings().await.proxy_url;
    velox_core::media::probe_media(&url, proxy.as_deref())
        .await
        .map_err(CommandError::from)
}

#[tauri::command]
async fn probe_playlist(
    state: State<'_, AppState>,
    url: String,
) -> Result<velox_core::media::PlaylistInfo, CommandError> {
    let proxy = state.engine.get_settings().await.proxy_url;
    velox_core::media::probe_playlist(&url, proxy.as_deref())
        .await
        .map_err(CommandError::from)
}

/// Runs a yt-dlp download, forwards progress to the UI and keeps the shared
/// download list in sync. The cancellation token is stored so the download
/// can be paused/cancelled from anywhere.
#[allow(clippy::too_many_arguments)]
async fn start_media_download(
    app: AppHandle,
    engine: VeloxEngine,
    media_tokens: Arc<AsyncMutex<HashMap<String, (String, CancellationToken)>>>,
    id: String,
    url: String,
    title: String,
    save_dir: String,
    format_id: String,
    audio_only: bool,
) -> Result<(), CommandError> {
    let _ = engine.set_format_id(&id, &format_id);
    let (tx, mut rx) =
        tokio::sync::mpsc::unbounded_channel::<velox_core::media::MediaProgressEvent>();
    let token = velox_core::media::new_cancel_token();
    let run_nonce = uuid::Uuid::new_v4().to_string();
    let proxy = engine.get_settings().await.proxy_url;
    let limit_rate_bps = engine
        .get_download(&id)
        .ok()
        .flatten()
        .map(|i| i.speed_limit_bps)
        .unwrap_or(0);
    media_tokens
        .lock()
        .await
        .insert(id.clone(), (run_nonce.clone(), token.clone()));

    let handle = app.clone();
    let engine_evt = engine.clone();
    let tokens_evt = media_tokens.clone();
    let event_id = id.clone();

    tauri::async_runtime::spawn(async move {
        while let Some(evt) = rx.recv().await {
            let _ = handle.emit("velox://media-progress", &evt);
            match evt.status.as_str() {
                "downloading" => {
                    let _ = engine_evt.update_external_progress(
                        &evt.id,
                        evt.downloaded_bytes,
                        evt.total_bytes,
                        evt.speed_bps.unwrap_or(0),
                        None,
                        DownloadStatus::Downloading,
                        None,
                    );
                }
                "cancelled" => {
                    let _ = engine_evt.update_external_progress(
                        &evt.id,
                        0,
                        None,
                        0,
                        None,
                        DownloadStatus::Paused,
                        Some("İptal edildi"),
                    );
                }
                "completed" => {
                    if let Ok(Some(done)) =
                        engine_evt.complete_media_download(&evt.id, evt.output_path.as_deref())
                    {
                        let _ = handle.emit("velox://bridge-added", &done);
                        let _ = handle.emit(
                            "velox://progress",
                            &ProgressEvent {
                                id: done.id,
                                downloaded_size: done.downloaded_size,
                                total_size: done.total_size,
                                speed_bps: 0,
                                eta_seconds: Some(0),
                                status: DownloadStatus::Completed,
                                segments: Vec::new(),
                                error_message: None,
                            },
                        );
                    }
                }
                "error" => {
                    let err_msg = evt
                        .error_message
                        .clone()
                        .unwrap_or_else(|| "Bilinmeyen hata".to_string());
                    let _ = engine_evt.fail_media_download(&evt.id, &err_msg);
                    let _ = handle.emit(
                        "velox://progress",
                        &ProgressEvent {
                            id: evt.id,
                            downloaded_size: 0,
                            total_size: None,
                            speed_bps: 0,
                            eta_seconds: None,
                            status: DownloadStatus::Error,
                            segments: Vec::new(),
                            error_message: Some(err_msg),
                        },
                    );
                }
                _ => {}
            }
        }
        let mut map = tokens_evt.lock().await;
        if map
            .get(&event_id)
            .map(|(nonce, _)| nonce == &run_nonce)
            .unwrap_or(false)
        {
            map.remove(&event_id);
        }
    });

    tauri::async_runtime::spawn(async move {
        if let Err(err) = velox_core::media::download_media(
            id,
            url,
            title,
            save_dir,
            format_id,
            audio_only,
            proxy,
            limit_rate_bps,
            tx,
            token,
        )
        .await
        {
            tracing::debug!(error = %err, "media download ended");
        }
    });

    Ok(())
}

#[tauri::command]
async fn download_media(
    app: AppHandle,
    state: State<'_, AppState>,
    url: String,
    title: String,
    save_dir: String,
    format_id: String,
    audio_only: bool,
) -> Result<String, CommandError> {
    let settings = state.engine.get_settings().await;
    let base_dir = if save_dir.trim().is_empty() {
        std::path::PathBuf::from(&settings.default_download_dir)
    } else {
        std::path::PathBuf::from(save_dir.trim())
    };
    let target_dir = if settings.organize_by_category {
        let cat = if audio_only {
            FileCategory::Audio
        } else {
            FileCategory::Video
        };
        base_dir.join(cat.subfolder())
    } else {
        base_dir
    };
    let target_dir_str = target_dir.to_string_lossy().to_string();

    let id = format!(
        "{}{}",
        MEDIA_ID_PREFIX,
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    );

    if let Ok(item) = state.engine.register_media_download(
        &id,
        &url,
        &title,
        &target_dir_str,
        audio_only,
    ) {
        let _ = app.emit("velox://bridge-added", &item);
    }

    start_media_download(
        app,
        state.engine.clone(),
        state.media_tokens.clone(),
        id.clone(),
        url,
        title,
        target_dir_str,
        format_id,
        audio_only,
    )
    .await?;

    Ok(id)
}

/// Forwards torrent/debrid progress events to the UI and the shared list.
fn spawn_torrent_event_forwarder(
    app: AppHandle,
    engine: VeloxEngine,
    torrent: Option<TorrentManager>,
    mut rx: tokio::sync::mpsc::UnboundedReceiver<TorrentProgressEvent>,
) {
    tauri::async_runtime::spawn(async move {
        use tauri_plugin_notification::NotificationExt;
        while let Some(evt) = rx.recv().await {
            let _ = app.emit("velox://torrent-progress", &evt);
            let status = match evt.status.as_str() {
                "paused" => DownloadStatus::Paused,
                "completed" => DownloadStatus::Completed,
                "error" => DownloadStatus::Error,
                _ => DownloadStatus::Downloading,
            };
            let _ = engine.update_external_progress(
                &evt.id,
                evt.downloaded_bytes,
                if evt.total_bytes > 0 {
                    Some(evt.total_bytes)
                } else {
                    None
                },
                evt.download_speed_bps,
                None,
                status,
                evt.error_message.as_deref(),
            );
            // Keep the list entry in sync once the real torrent name is known.
            if let Ok(Some(renamed)) = engine.rename_external_download(&evt.id, &evt.name) {
                let _ = app.emit("velox://bridge-added", &renamed);
            }
            if evt.status == "completed" {
                let settings = engine.get_settings().await;
                if settings.notifications_enabled {
                    let _ = app
                        .notification()
                        .builder()
                        .title(ui_text(&settings.language, "notify.torrentCompleted"))
                        .body(evt.name)
                        .show();
                }
                if let Some(manager) = &torrent {
                    if !settings.torrent_seed_after_complete {
                        let _ = manager.pause_torrent(&evt.id).await;
                    } else if let Some(limit) = settings.torrent_seed_ratio_limit {
                        // Keep seeding until the ratio limit is reached, then stop.
                        let manager = manager.clone();
                        let seed_id = evt.id.clone();
                        tauri::async_runtime::spawn(async move {
                            loop {
                                tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                                let Some(ratio) = manager.seed_ratio(&seed_id).await else {
                                    break;
                                };
                                if ratio >= limit {
                                    let _ = manager.pause_torrent(&seed_id).await;
                                    break;
                                }
                            }
                        });
                    }
                }
            } else if evt.status == "error" {
                let settings = engine.get_settings().await;
                if settings.notifications_enabled {
                    let _ = app
                        .notification()
                        .builder()
                        .title(ui_text(&settings.language, "notify.torrentFailed"))
                        .body(evt.error_message.unwrap_or_else(|| "Bilinmeyen hata".into()))
                        .show();
                }
            }
        }
    });
}

/// Starts a torrent, forwarding its progress into the shared download list.
async fn start_torrent(
    app: AppHandle,
    engine: VeloxEngine,
    torrent: TorrentManager,
    id: String,
    source: String,
    save_dir: String,
) -> Result<(), CommandError> {
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel::<TorrentProgressEvent>();
    spawn_torrent_event_forwarder(app, engine, Some(torrent.clone()), rx);

    torrent
        .add_torrent(id, source, save_dir, tx)
        .await
        .map(|_| ())
        .map_err(CommandError::from)
}

/// Downloads a magnet server-side through a debrid service and enqueues the
/// resulting files as regular (multi-segment) HTTP downloads.
#[allow(clippy::too_many_arguments)]
async fn start_debrid_magnet(
    app: AppHandle,
    engine: VeloxEngine,
    id: String,
    magnet: String,
    ticket_id: String,
    save_dir: String,
) -> Result<(), CommandError> {
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel::<TorrentProgressEvent>();
    spawn_torrent_event_forwarder(app, engine.clone(), None, rx);

    tauri::async_runtime::spawn(async move {
        let name = engine
            .get_download(&id)
            .ok()
            .flatten()
            .map(|item| item.file_name)
            .unwrap_or_else(|| "Magnet".to_string());
        let mut consecutive_errors = 0u32;
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(5)).await;

            // Stop polling if the user paused or removed the entry.
            match engine.get_download(&id) {
                Ok(Some(item)) if item.status != DownloadStatus::Paused => {}
                _ => break,
            }

            let status = match engine.debrid_magnet_status(&ticket_id).await {
                Ok(status) => status,
                Err(err) => {
                    consecutive_errors += 1;
                    if consecutive_errors >= 3 {
                        let _ = tx.send(TorrentProgressEvent {
                            id: id.clone(),
                            name: name.clone(),
                            total_bytes: 0,
                            downloaded_bytes: 0,
                            download_speed_bps: 0,
                            upload_speed_bps: 0,
                            status: "error".into(),
                            save_dir: save_dir.clone(),
                            error_message: Some(err.to_string()),
                        });
                        break;
                    }
                    continue;
                }
            };

            consecutive_errors = 0;
            let _ = tx.send(TorrentProgressEvent {
                id: id.clone(),
                name: name.clone(),
                total_bytes: status.total,
                downloaded_bytes: status.downloaded,
                download_speed_bps: status.speed_bps,
                upload_speed_bps: 0,
                status: if status.ready {
                    "completed".into()
                } else if status.error.is_some() {
                    "error".into()
                } else {
                    "downloading".into()
                },
                save_dir: save_dir.clone(),
                error_message: status.error.clone(),
            });

            if status.ready {
                match engine.debrid_magnet_files(&ticket_id, &magnet).await {
                    Ok(files) => {
                        for file in files {
                            let req = NewDownloadRequest {
                                url: file.link,
                                file_name: Some(file.name),
                                save_dir: Some(save_dir.clone()),
                                category: None,
                                segment_count: None,
                                start_immediately: Some(true),
                                custom_headers: None,
                                speed_limit_bps: None,
                            };
                            let _ = engine.add_download(req).await;
                        }
                    }
                    Err(err) => {
                        let _ = tx.send(TorrentProgressEvent {
                            id: id.clone(),
                            name: name.clone(),
                            total_bytes: status.total,
                            downloaded_bytes: status.downloaded,
                            download_speed_bps: 0,
                            upload_speed_bps: 0,
                            status: "error".into(),
                            save_dir: save_dir.clone(),
                            error_message: Some(err.to_string()),
                        });
                    }
                }
                break;
            }
            if status.error.is_some() {
                break;
            }
        }
    });

    Ok(())
}

#[tauri::command]
async fn get_torrent_files(
    state: State<'_, AppState>,
    id: String,
) -> Result<Vec<velox_core::torrent::TorrentFile>, CommandError> {
    state
        .torrent
        .torrent_files(&id)
        .await
        .map_err(CommandError::from)
}

#[tauri::command]
async fn set_torrent_files(
    state: State<'_, AppState>,
    id: String,
    files: Vec<usize>,
) -> Result<(), CommandError> {
    state
        .torrent
        .set_torrent_files(&id, files)
        .await
        .map_err(CommandError::from)
}

#[tauri::command]
async fn add_torrent(
    app: AppHandle,
    state: State<'_, AppState>,
    source: String,
    save_dir: String,
) -> Result<String, CommandError> {
    let id = format!("{}{}", TORRENT_ID_PREFIX, uuid::Uuid::new_v4());
    let base_dir = if save_dir.trim().is_empty() {
        default_downloads_dir()
    } else {
        std::path::PathBuf::from(save_dir.trim())
    };
    let torrent_dir = base_dir.join("Torrents");
    let display_name = if source.trim().to_ascii_lowercase().starts_with("magnet:") {
        "Magnet İndirmesi".to_string()
    } else {
        std::path::Path::new(source.trim())
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Torrent")
            .to_string()
    };
    if let Ok(item) = state.engine.register_external_download(
        &id,
        &source,
        &display_name,
        &torrent_dir.to_string_lossy(),
        FileCategory::Other,
        Some("application/x-bittorrent"),
    ) {
        let _ = app.emit("velox://bridge-added", &item);
    }

    start_torrent(
        app,
        state.engine.clone(),
        state.torrent.clone(),
        id.clone(),
        source,
        base_dir.to_string_lossy().to_string(),
    )
    .await?;

    Ok(id)
}

#[tauri::command]
async fn add_magnet_debrid(
    app: AppHandle,
    state: State<'_, AppState>,
    magnet: String,
    save_dir: String,
) -> Result<String, CommandError> {
    let trimmed = magnet.trim().to_string();
    if !trimmed.to_ascii_lowercase().starts_with("magnet:") {
        return Err(CommandError::new(
            "magnet_required",
            "Debrid akışı yalnızca magnet bağlantılarını destekler.",
        ));
    }

    let ticket = state
        .engine
        .debrid_upload_magnet(&trimmed)
        .await
        .map_err(CommandError::from)?;

    let id = format!("{}{}", DEBRID_ID_PREFIX, uuid::Uuid::new_v4());
    let base_dir = if save_dir.trim().is_empty() {
        default_downloads_dir()
    } else {
        std::path::PathBuf::from(save_dir.trim())
    };
    let torrent_dir = base_dir.join("Torrents");
    let torrent_dir_str = torrent_dir.to_string_lossy().to_string();

    if let Ok(item) = state.engine.register_external_download(
        &id,
        &trimmed,
        &ticket.name,
        &torrent_dir_str,
        FileCategory::Other,
        Some("application/x-bittorrent"),
    ) {
        let _ = app.emit("velox://bridge-added", &item);
    }

    start_debrid_magnet(
        app,
        state.engine.clone(),
        id.clone(),
        trimmed,
        ticket.provider_id,
        torrent_dir_str,
    )
    .await?;

    Ok(id)
}

#[tauri::command]
async fn unlock_debrid_link(
    state: State<'_, AppState>,
    url: String,
) -> Result<velox_core::debrid::UnlockedLink, CommandError> {
    state
        .engine
        .unlock_debrid_link(&url)
        .await
        .map_err(CommandError::from)
}

#[tauri::command]
async fn validate_debrid_key(
    state: State<'_, AppState>,
    provider: DebridProvider,
    key: String,
) -> Result<velox_core::debrid::UserInfo, CommandError> {
    state
        .engine
        .validate_debrid_key(provider, &key)
        .await
        .map_err(CommandError::from)
}

#[tauri::command]
fn open_extension_folder(app: AppHandle) -> Result<String, CommandError> {
    // Bundled with the installer as a resource; in development fall back to
    // the repository folder.
    let resource_dir = app
        .path()
        .resource_dir()
        .map_err(CommandError::from)?
        .join("extension");
    let dir = if resource_dir.exists() {
        resource_dir
    } else {
        std::env::current_dir()
            .map_err(CommandError::from)?
            .join("extension")
    };
    app.opener()
        .open_path(dir.to_string_lossy().to_string(), None::<&str>)
        .map_err(CommandError::from)?;
    Ok(dir.to_string_lossy().to_string())
}

#[tauri::command]
fn open_log_folder(app: AppHandle) -> Result<String, CommandError> {
    let dir = logging::log_dir();
    std::fs::create_dir_all(&dir)?;
    app.opener()
        .open_path(dir.to_string_lossy().to_string(), None::<&str>)
        .map_err(CommandError::from)?;
    Ok(dir.to_string_lossy().to_string())
}

#[tauri::command]
async fn check_for_updates(app: AppHandle) -> Result<Option<String>, CommandError> {
    use tauri_plugin_updater::UpdaterExt;
    let updater = app.updater().map_err(CommandError::from)?;
    let update = updater.check().await.map_err(CommandError::from)?;
    Ok(update.map(|u| u.version.clone()))
}

#[tauri::command]
async fn install_update(app: AppHandle) -> Result<(), CommandError> {
    use tauri_plugin_updater::UpdaterExt;
    let updater = app.updater().map_err(CommandError::from)?;
    if let Some(update) = updater.check().await.map_err(CommandError::from)? {
        update
            .download_and_install(|_, _| {}, || {})
            .await
            .map_err(CommandError::from)?;
    }
    Ok(())
}

#[tauri::command]
fn get_autostart_enabled(app: AppHandle) -> Result<bool, CommandError> {
    use tauri_plugin_autostart::ManagerExt;
    app.autolaunch().is_enabled().map_err(CommandError::from)
}

#[tauri::command]
fn set_autostart_enabled(app: AppHandle, enabled: bool) -> Result<(), CommandError> {
    use tauri_plugin_autostart::ManagerExt;
    let mgr = app.autolaunch();
    if enabled {
        mgr.enable().map_err(CommandError::from)
    } else {
        mgr.disable().map_err(CommandError::from)
    }
}

/// Small Rust-side dictionary for strings shown outside the webview (tray
/// menu, OS notifications); unknown languages fall back to English.
fn ui_text(lang: &str, key: &str) -> &'static str {
    match (lang, key) {
        ("tr", "show") => "Velox'u Göster",
        ("tr", "pause") => "Tümünü Duraklat",
        ("tr", "resume") => "Tümünü Başlat",
        ("tr", "quit") => "Çıkış",
        ("de", "show") => "Velox anzeigen",
        ("de", "pause") => "Alle pausieren",
        ("de", "resume") => "Alle starten",
        ("de", "quit") => "Beenden",
        ("ru", "show") => "Показать Velox",
        ("ru", "pause") => "Приостановить все",
        ("ru", "resume") => "Запустить все",
        ("ru", "quit") => "Выход",
        ("es", "show") => "Mostrar Velox",
        ("es", "pause") => "Pausar todo",
        ("es", "resume") => "Reanudar todo",
        ("es", "quit") => "Salir",
        ("zh", "show") => "显示 Velox",
        ("zh", "pause") => "全部暂停",
        ("zh", "resume") => "全部继续",
        ("zh", "quit") => "退出",
        ("ja", "show") => "Velox を表示",
        ("ja", "pause") => "すべて一時停止",
        ("ja", "resume") => "すべて再開",
        ("ja", "quit") => "終了",
        ("ko", "show") => "Velox 표시",
        ("ko", "pause") => "모두 일시 중지",
        ("ko", "resume") => "모두 시작",
        ("ko", "quit") => "종료",
        ("tr", "notify.downloadCompleted") => "İndirme Tamamlandı",
        ("tr", "notify.downloadFailed") => "İndirme Hatası",
        ("tr", "notify.torrentCompleted") => "Torrent Tamamlandı",
        ("tr", "notify.torrentFailed") => "Torrent Hatası",
        ("de", "notify.downloadCompleted") => "Download abgeschlossen",
        ("de", "notify.downloadFailed") => "Download fehlgeschlagen",
        ("de", "notify.torrentCompleted") => "Torrent abgeschlossen",
        ("de", "notify.torrentFailed") => "Torrent fehlgeschlagen",
        ("ru", "notify.downloadCompleted") => "Загрузка завершена",
        ("ru", "notify.downloadFailed") => "Ошибка загрузки",
        ("ru", "notify.torrentCompleted") => "Торрент завершён",
        ("ru", "notify.torrentFailed") => "Ошибка торрента",
        ("es", "notify.downloadCompleted") => "Descarga completada",
        ("es", "notify.downloadFailed") => "Error de descarga",
        ("es", "notify.torrentCompleted") => "Torrent completado",
        ("es", "notify.torrentFailed") => "Error del torrent",
        ("zh", "notify.downloadCompleted") => "下载完成",
        ("zh", "notify.downloadFailed") => "下载失败",
        ("zh", "notify.torrentCompleted") => "种子下载完成",
        ("zh", "notify.torrentFailed") => "种子下载失败",
        ("ja", "notify.downloadCompleted") => "ダウンロード完了",
        ("ja", "notify.downloadFailed") => "ダウンロード失敗",
        ("ja", "notify.torrentCompleted") => "トレント完了",
        ("ja", "notify.torrentFailed") => "トレント失敗",
        ("ko", "notify.downloadCompleted") => "다운로드 완료",
        ("ko", "notify.downloadFailed") => "다운로드 실패",
        ("ko", "notify.torrentCompleted") => "토렌트 완료",
        ("ko", "notify.torrentFailed") => "토렌트 실패",
        (_, "notify.downloadCompleted") => "Download Completed",
        (_, "notify.downloadFailed") => "Download Failed",
        (_, "notify.torrentCompleted") => "Torrent Completed",
        (_, "notify.torrentFailed") => "Torrent Failed",
        (_, "show") => "Show Velox",
        (_, "pause") => "Pause All",
        (_, "resume") => "Resume All",
        _ => "Quit",
    }
}

const TRAY_ID: &str = "main-tray";

fn setup_tray(app: &AppHandle, lang: &str) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, "show", ui_text(lang, "show"), true, None::<&str>)?;
    let pause = MenuItem::with_id(app, "pause_all", ui_text(lang, "pause"), true, None::<&str>)?;
    let resume =
        MenuItem::with_id(app, "resume_all", ui_text(lang, "resume"), true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", ui_text(lang, "quit"), true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &pause, &resume, &quit])?;

    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .menu(&menu)
        .tooltip("Velox Download Manager")
        .on_menu_event(|app, event| match event.id().as_ref() {
            "show" => {
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.show();
                    let _ = win.set_focus();
                }
            }
            "pause_all" => {
                let handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    let _ = pause_everything(&handle).await;
                });
            }
            "resume_all" => {
                let handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    let _ = resume_everything(&handle).await;
                });
            }
            "quit" => {
                let handle = app.clone();
                let state = app.state::<AppState>();
                let engine = state.engine.clone();
                let media_tokens = state.media_tokens.clone();
                tauri::async_runtime::spawn(async move {
                    // Kill running yt-dlp children instead of leaving them behind.
                    for (_, (_, token)) in media_tokens.lock().await.drain() {
                        token.cancel();
                    }
                    engine.shutdown().await;
                    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
                    handle.exit(0);
                });
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle();
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.show();
                    let _ = win.set_focus();
                }
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }

    let _tray = builder.build(app)?;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    logging::init();
    tracing::info!(version = env!("CARGO_PKG_VERSION"), "Velox starting");

    // Used by the installer/uninstaller to register the browser native host.
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|arg| arg == "--register-native-host") {
        if let Err(err) = native_host::register() {
            eprintln!("native host kaydı başarısız: {err}");
            std::process::exit(1);
        }
        return;
    }
    if args.iter().any(|arg| arg == "--unregister-native-host") {
        native_host::unregister();
        return;
    }

    velox_core::models::migrate_legacy_data_dir();
    let db_path = default_data_dir().join("velox.db");
    let engine = VeloxEngine::new(&db_path).expect("failed to initialize VeloxEngine");
    let event_engine = engine.clone();

    tauri::Builder::default()
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec![]),
        ))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .manage(AppState {
            engine,
            torrent: TorrentManager::new(),
            media_tokens: Arc::new(AsyncMutex::new(HashMap::new())),
        })
        .setup(move |app| {
            let handle = app.handle().clone();
            let notify_engine = event_engine.clone();
            let mut rx = event_engine.subscribe();
            tauri::async_runtime::spawn(async move {
                use tauri_plugin_notification::NotificationExt;
                use tokio::sync::broadcast::error::RecvError;

                let mut last_statuses: HashMap<String, DownloadStatus> = HashMap::new();
                loop {
                    let evt = match rx.recv().await {
                        Ok(evt) => evt,
                        // Slow consumer: some events were dropped, but the
                        // stream is still alive - keep listening.
                        Err(RecvError::Lagged(_)) => continue,
                        Err(RecvError::Closed) => break,
                    };
                    let prev = last_statuses.insert(evt.id.clone(), evt.status);
                    let _ = handle.emit("velox://progress", &evt);

                    if prev != Some(evt.status) {
                        let settings = notify_engine.get_settings().await;
                        let notifications_enabled = settings.notifications_enabled;
                        if evt.status == DownloadStatus::Completed {
                            let done_item = notify_engine
                                .list_downloads()
                                .ok()
                                .and_then(|list| list.into_iter().find(|d| d.id == evt.id));
                            let name = done_item
                                .as_ref()
                                .map(|d| d.file_name.clone())
                                .unwrap_or_else(|| "Dosya".to_string());

                            // Auto-extract archive if enabled in settings
                            if let Some(ref item) = done_item {
                                if settings.auto_extract_archives {
                                    let p = std::path::PathBuf::from(&item.full_path);
                                    if velox_core::archive::is_supported_archive(&p) {
                                        tokio::task::spawn_blocking(move || {
                                            let _ = velox_core::archive::extract_archive(&p);
                                        });
                                    }
                                }
                            }

                            if notifications_enabled {
                                let _ = handle
                                    .notification()
                                    .builder()
                                    .title(ui_text(&settings.language, "notify.downloadCompleted"))
                                    .body(name)
                                    .show();
                            }
                        } else if evt.status == DownloadStatus::Error && notifications_enabled {
                            let msg = evt
                                .error_message
                                .clone()
                                .unwrap_or_else(|| "Bilinmeyen hata".to_string());
                            let _ = handle
                                .notification()
                                .builder()
                                .title(ui_text(&settings.language, "notify.downloadFailed"))
                                .body(msg)
                                .show();
                        }
                    }
                }
            });
            let tray_app = app.handle().clone();
            let tray_engine = event_engine.clone();
            tauri::async_runtime::spawn(async move {
                let lang = tray_engine.get_settings().await.language;
                let _ = setup_tray(&tray_app, &lang);
            });
            tauri::async_runtime::spawn(velox_core::scheduler::run_scheduler(
                event_engine.clone(),
            ));

            // The scheduler also drives torrent/media downloads through these
            // actions (the core engine cannot reach those subsystems itself).
            let schedule_app = app.handle().clone();
            let mut schedule_rx = event_engine.subscribe_schedule();
            tauri::async_runtime::spawn(async move {
                loop {
                    match schedule_rx.recv().await {
                        Ok(velox_core::ScheduleAction::ResumeAll) => {
                            let _ = resume_everything(&schedule_app).await;
                        }
                        Ok(velox_core::ScheduleAction::PauseAll) => {
                            let _ = pause_everything(&schedule_app).await;
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                        Err(_) => break,
                    }
                }
            });
            let startup_engine = event_engine.clone();
            let startup_torrent = app.state::<AppState>().torrent.clone();
            let startup_app = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                for (account, provider) in DEBRID_ACCOUNTS {
                    if let Some(key) = secrets::load_key(account) {
                        startup_engine.set_runtime_debrid_key(provider, Some(key)).await;
                    }
                }
                let settings = startup_engine.get_settings().await;
                startup_torrent.set_proxy_url(settings.proxy_url.clone());
                if settings.resume_queued_on_startup {
                    startup_engine.resume_queued().await;
                }

                // Re-attach torrents persisted by the librqbit session.
                let Ok(items) = startup_engine.list_downloads() else {
                    return;
                };
                let restorable: Vec<velox_core::torrent::RestorableTorrent> = items
                    .iter()
                    .filter(|i| is_torrent_id(&i.id) && i.url.trim().to_ascii_lowercase().starts_with("magnet:"))
                    .map(|i| velox_core::torrent::RestorableTorrent {
                        db_id: i.id.clone(),
                        magnet: i.url.clone(),
                        // After a restart only actively downloading torrents
                        // should keep running; paused/finished ones stay put.
                        pause: i.status != DownloadStatus::Downloading,
                    })
                    .collect();
                if restorable.is_empty() {
                    return;
                }
                let base_dir = items
                    .iter()
                    .find(|i| is_torrent_id(&i.id))
                    .map(|i| std::path::PathBuf::from(&i.save_dir))
                    .and_then(|p| p.parent().map(|p| p.to_path_buf()))
                    .unwrap_or_else(default_downloads_dir);

                let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
                spawn_torrent_event_forwarder(
                    startup_app.clone(),
                    startup_engine.clone(),
                    Some(startup_torrent.clone()),
                    rx,
                );
                let restored = startup_torrent
                    .restore(&base_dir, &restorable, tx)
                    .await
                    .unwrap_or_default();

                // Entries marked downloading whose session record is missing:
                // re-add them from their magnet link.
                for item in restorable {
                    if item.pause || restored.contains(&item.db_id) {
                        continue;
                    }
                    let state = startup_app.state::<AppState>();
                    let _ = resume_item(&startup_app, &state, &item.db_id).await;
                }
            });
            bridge::spawn_bridge(event_engine.clone(), app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            probe_url,
            add_download,
            list_downloads,
            pause_download,
            resume_download,
            pause_all,
            resume_all,
            remove_download,
            is_first_run,
            get_settings,
            update_settings,
            set_download_speed_limit,
            move_queue_item,
            reorder_queue_item,
            get_download_stats,
            get_default_download_dir,
            open_file,
            reveal_in_folder,
            verify_sha256,
            set_mini_mode,
            check_media_tools,
            probe_media,
            probe_playlist,
            download_media,
            get_autostart_enabled,
            set_autostart_enabled,
            check_for_updates,
            install_update,
            open_extension_folder,
            open_log_folder,
            add_torrent,
            get_torrent_files,
            set_torrent_files,
            add_magnet_debrid,
            unlock_debrid_link,
            validate_debrid_key,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Velox");
}
