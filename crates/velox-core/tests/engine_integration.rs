//! End-to-end tests for the download engine against a local HTTP server.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use velox_core::{DownloadItem, DownloadStatus, NewDownloadRequest, VeloxEngine};

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

fn unique_dir(tag: &str) -> PathBuf {
    let n = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "velox_it_{}_{}_{}",
        tag,
        std::process::id(),
        n
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

async fn make_engine(tag: &str) -> (VeloxEngine, PathBuf) {
    let dir = unique_dir(tag);
    let engine = VeloxEngine::new(&dir.join("velox.db")).unwrap();
    (engine, dir)
}

fn payload(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i % 251) as u8).collect()
}

#[derive(Clone)]
struct ServerConfig {
    payload: Arc<Vec<u8>>,
    accept_ranges: bool,
    ignore_range: bool,
    chunk_delay: Option<Duration>,
    /// When set, GET requests answer with this HTTP status and no body.
    get_status: Option<u16>,
    /// Every request's headers, for assertions.
    record: Arc<std::sync::Mutex<Vec<HashMap<String, String>>>>,
}

impl ServerConfig {
    fn new(payload: Vec<u8>) -> Self {
        Self {
            payload: Arc::new(payload),
            accept_ranges: true,
            ignore_range: false,
            chunk_delay: None,
            get_status: None,
            record: Arc::new(std::sync::Mutex::new(Vec::new())),
        }
    }
}

async fn spawn_server(cfg: ServerConfig) -> String {
    spawn_server_full(cfg).await.0
}

async fn spawn_server_full(
    cfg: ServerConfig,
) -> (String, Arc<std::sync::Mutex<Vec<HashMap<String, String>>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let record = cfg.record.clone();
    tokio::spawn(async move {
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                break;
            };
            let cfg = cfg.clone();
            tokio::spawn(async move {
                let _ = handle_conn(stream, cfg).await;
            });
        }
    });
    (format!("http://{}/payload.bin", addr), record)
}

async fn handle_conn(mut stream: TcpStream, cfg: ServerConfig) -> std::io::Result<()> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        let n = stream.read(&mut chunk).await?;
        if n == 0 {
            return Ok(());
        }
        buf.extend_from_slice(&chunk[..n]);
        if buf.windows(4).any(|w| w == b"\r\n\r\n") {
            break;
        }
    }

    let head = String::from_utf8_lossy(&buf).to_string();
    let mut lines = head.lines();
    let request_line = lines.next().unwrap_or("");
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let _path = parts.next().unwrap_or("");

    let mut headers = HashMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }

    let total = cfg.payload.len();
    cfg.record.lock().unwrap().push(headers.clone());

    if method == "HEAD" {
        let mut resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: application/octet-stream\r\n",
            total
        );
        if cfg.accept_ranges {
            resp.push_str("Accept-Ranges: bytes\r\n");
        }
        resp.push_str("\r\n");
        return stream.write_all(resp.as_bytes()).await;
    }

    if let Some(code) = cfg.get_status {
        let resp = format!(
            "HTTP/1.1 {} Error\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            code
        );
        return stream.write_all(resp.as_bytes()).await;
    }

    let mut start = 0usize;
    let mut end = total.saturating_sub(1);
    let mut status = "200 OK";
    let mut partial = false;

    if !cfg.ignore_range {
        if let Some(range) = headers.get("range").and_then(|r| r.strip_prefix("bytes=")) {
            let mut it = range.split('-');
            start = it.next().and_then(|s| s.parse().ok()).unwrap_or(0);
            end = it
                .next()
                .and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(total.saturating_sub(1))
                .min(total.saturating_sub(1));
            status = "206 Partial Content";
            partial = true;
        }
    }

    if start >= total {
        return stream
            .write_all(b"HTTP/1.1 416 Range Not Satisfiable\r\nContent-Length: 0\r\n\r\n")
            .await;
    }

    let body = &cfg.payload[start..=end];
    let mut resp = format!(
        "HTTP/1.1 {}\r\nContent-Length: {}\r\nContent-Type: application/octet-stream\r\n",
        status,
        body.len()
    );
    if partial {
        resp.push_str(&format!(
            "Content-Range: bytes {}-{}/{}\r\n",
            start, end, total
        ));
    }
    if cfg.accept_ranges {
        resp.push_str("Accept-Ranges: bytes\r\n");
    }
    resp.push_str("Connection: close\r\n\r\n");
    stream.write_all(resp.as_bytes()).await?;

    for piece in body.chunks(8 * 1024) {
        if let Some(delay) = cfg.chunk_delay {
            tokio::time::sleep(delay).await;
        }
        stream.write_all(piece).await?;
    }
    Ok(())
}

async fn add(engine: &VeloxEngine, url: &str, dir: &std::path::Path, name: &str, segments: u32) -> String {
    add_with_limit(engine, url, dir, name, segments, None).await
}

async fn add_with_limit(
    engine: &VeloxEngine,
    url: &str,
    dir: &std::path::Path,
    name: &str,
    segments: u32,
    speed_limit_bps: Option<u64>,
) -> String {
    let item = engine
        .add_download(NewDownloadRequest {
            url: url.to_string(),
            file_name: Some(name.to_string()),
            save_dir: Some(dir.to_string_lossy().to_string()),
            category: None,
            segment_count: Some(segments),
            start_immediately: Some(true),
            custom_headers: None,
            speed_limit_bps,
        })
        .await
        .expect("add_download failed");
    item.id
}

async fn wait_for_status(
    engine: &VeloxEngine,
    id: &str,
    wanted: &[DownloadStatus],
    timeout: Duration,
) -> DownloadItem {
    let started = Instant::now();
    loop {
        if let Ok(Some(item)) = engine.get_download(id) {
            if wanted.contains(&item.status) {
                return item;
            }
            if item.status == DownloadStatus::Error && !wanted.contains(&DownloadStatus::Error) {
                panic!("download failed unexpectedly: {:?}", item.error_message);
            }
        }
        if started.elapsed() > timeout {
            let last = engine.get_download(id).ok().flatten();
            panic!(
                "timed out waiting for {:?}; last status: {:?}",
                wanted,
                last.map(|i| i.status)
            );
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

async fn wait_for_bytes(engine: &VeloxEngine, id: &str, min: u64, timeout: Duration) {
    let started = Instant::now();
    loop {
        if let Ok(Some(item)) = engine.get_download(id) {
            if item.downloaded_size >= min {
                return;
            }
        }
        if started.elapsed() > timeout {
            panic!("timed out waiting for {} bytes", min);
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn segmented_download_writes_exact_bytes() {
    let data = payload(1024 * 1024);
    let url = spawn_server(ServerConfig::new(data.clone())).await;
    let (engine, dir) = make_engine("segmented").await;

    let id = add(&engine, &url, &dir, "payload.bin", 4).await;
    let done = wait_for_status(
        &engine,
        &id,
        &[DownloadStatus::Completed],
        Duration::from_secs(30),
    )
    .await;

    let written = std::fs::read(&done.full_path).unwrap();
    assert_eq!(written, data, "downloaded file differs from source");
    assert_eq!(done.segment_count, 4);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn single_stream_when_server_has_no_ranges() {
    let data = payload(300 * 1024);
    let mut cfg = ServerConfig::new(data.clone());
    cfg.accept_ranges = false;
    let url = spawn_server(cfg).await;
    let (engine, dir) = make_engine("single").await;

    let id = add(&engine, &url, &dir, "single.bin", 8).await;
    let done = wait_for_status(
        &engine,
        &id,
        &[DownloadStatus::Completed],
        Duration::from_secs(30),
    )
    .await;

    assert_eq!(std::fs::read(&done.full_path).unwrap(), data);
    assert_eq!(done.segment_count, 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pause_and_resume_keep_progress_and_content() {
    // Big enough and slow enough that pausing lands mid-download even though
    // progress is persisted to SQLite only every ~800ms.
    let data = payload(2 * 1024 * 1024);
    let mut cfg = ServerConfig::new(data.clone());
    cfg.chunk_delay = Some(Duration::from_millis(30));
    let url = spawn_server(cfg).await;
    let (engine, dir) = make_engine("pause").await;

    let id = add(&engine, &url, &dir, "resume.bin", 4).await;
    wait_for_bytes(&engine, &id, 64 * 1024, Duration::from_secs(20)).await;
    engine.pause_download(&id).await.unwrap();
    let paused = wait_for_status(
        &engine,
        &id,
        &[DownloadStatus::Paused],
        Duration::from_secs(10),
    )
    .await;
    let progress_at_pause = paused.downloaded_size;
    assert!(progress_at_pause > 0);
    assert!(progress_at_pause < data.len() as u64);

    engine.resume_download(&id).await.unwrap();
    let done = wait_for_status(
        &engine,
        &id,
        &[DownloadStatus::Completed],
        Duration::from_secs(60),
    )
    .await;

    assert_eq!(done.downloaded_size, data.len() as u64);
    assert_eq!(std::fs::read(&done.full_path).unwrap(), data);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn range_ignoring_server_reports_error_instead_of_corruption() {
    let data = payload(512 * 1024);
    let mut cfg = ServerConfig::new(data);
    cfg.accept_ranges = true;
    cfg.ignore_range = true; // lies on HEAD, returns 200 for ranged GETs
    let url = spawn_server(cfg).await;
    let (engine, dir) = make_engine("norange").await;

    let id = add(&engine, &url, &dir, "norange.bin", 2).await;
    let failed = wait_for_status(
        &engine,
        &id,
        &[DownloadStatus::Error],
        Duration::from_secs(30),
    )
    .await;

    assert!(
        failed
            .error_message
            .as_deref()
            .unwrap_or("")
            .contains("aralık"),
        "unexpected error: {:?}",
        failed.error_message
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn per_download_speed_limit_is_enforced() {
    let data = payload(128 * 1024);
    let mut cfg = ServerConfig::new(data.clone());
    cfg.chunk_delay = Some(Duration::from_millis(2));
    let url = spawn_server(cfg).await;
    let (engine, dir) = make_engine("limit").await;

    let id = add_with_limit(&engine, &url, &dir, "limited.bin", 2, Some(64 * 1024)).await;
    let started = Instant::now();
    let done = wait_for_status(
        &engine,
        &id,
        &[DownloadStatus::Completed],
        Duration::from_secs(60),
    )
    .await;
    let elapsed = started.elapsed();

    assert_eq!(std::fs::read(&done.full_path).unwrap(), data);
    assert_eq!(done.speed_limit_bps, 64 * 1024);
    // 128 KB at 64 KB/s with a 64 KB initial burst: at least ~1s.
    assert!(
        elapsed >= Duration::from_millis(900),
        "speed limit not enforced, finished in {:?}",
        elapsed
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn queued_download_starts_after_slot_frees_up() {
    let data = payload(400 * 1024);
    let mut cfg = ServerConfig::new(data.clone());
    cfg.chunk_delay = Some(Duration::from_millis(10));
    let url = spawn_server(cfg).await;
    let (engine, dir) = make_engine("queue").await;

    let mut settings = engine.get_settings().await;
    settings.max_concurrent_downloads = 1;
    engine.update_settings(settings).await.unwrap();

    let first = add(&engine, &format!("{}?n=1", url), &dir, "first.bin", 2).await;
    let second = add(&engine, &format!("{}?n=2", url), &dir, "second.bin", 2).await;

    // With one slot the second download must wait in the queue.
    let queued = engine.get_download(&second).unwrap().unwrap();
    assert_eq!(queued.status, DownloadStatus::Queued);

    wait_for_status(
        &engine,
        &first,
        &[DownloadStatus::Completed],
        Duration::from_secs(30),
    )
    .await;
    let done = wait_for_status(
        &engine,
        &second,
        &[DownloadStatus::Completed],
        Duration::from_secs(30),
    )
    .await;
    assert_eq!(std::fs::read(&done.full_path).unwrap(), data);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn http_error_status_marks_download_failed() {
    let mut cfg = ServerConfig::new(payload(64 * 1024));
    cfg.accept_ranges = false; // single stream: fails fast without retries
    cfg.get_status = Some(404);
    let url = spawn_server(cfg).await;
    let (engine, dir) = make_engine("http404").await;

    let id = add(&engine, &url, &dir, "missing.bin", 1).await;
    let failed = wait_for_status(
        &engine,
        &id,
        &[DownloadStatus::Error],
        Duration::from_secs(30),
    )
    .await;
    let msg = failed.error_message.unwrap_or_default();
    assert!(msg.contains("404"), "unexpected error: {msg}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn custom_headers_are_forwarded_to_the_server() {
    let data = payload(128 * 1024);
    let (url, seen) = spawn_server_full(ServerConfig::new(data.clone())).await;
    let (engine, dir) = make_engine("headers").await;

    let mut headers = HashMap::new();
    headers.insert("X-Test".to_string(), "velox-header".to_string());
    let item = engine
        .add_download(NewDownloadRequest {
            url,
            file_name: Some("h.bin".into()),
            save_dir: Some(dir.to_string_lossy().to_string()),
            category: None,
            segment_count: Some(2),
            start_immediately: Some(true),
            custom_headers: Some(headers),
            speed_limit_bps: None,
        })
        .await
        .unwrap();

    wait_for_status(
        &engine,
        &item.id,
        &[DownloadStatus::Completed],
        Duration::from_secs(30),
    )
    .await;

    let seen = seen.lock().unwrap();
    assert!(
        seen.iter().any(|h| {
            h.get("x-test").map(|v| v == "velox-header").unwrap_or(false)
        }),
        "custom header never reached the server"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn organizes_files_by_category() {
    let data = payload(64 * 1024);
    let url = spawn_server(ServerConfig::new(data.clone())).await;
    let (engine, dir) = make_engine("category").await;
    // organize_by_category defaults to true.

    let id = add(&engine, &url, &dir, "movie.mp4", 2).await;
    let done = wait_for_status(
        &engine,
        &id,
        &[DownloadStatus::Completed],
        Duration::from_secs(30),
    )
    .await;

    let expected = dir.join("Videos");
    assert!(
        std::path::Path::new(&done.full_path).starts_with(&expected),
        "expected file under {:?}, got {}",
        expected,
        done.full_path
    );
    assert_eq!(std::fs::read(&done.full_path).unwrap(), data);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn unique_file_name_when_target_exists() {
    let data = payload(64 * 1024);
    let url = spawn_server(ServerConfig::new(data.clone())).await;
    let (engine, dir) = make_engine("unique").await;

    let mut settings = engine.get_settings().await;
    settings.organize_by_category = false;
    engine.update_settings(settings).await.unwrap();

    std::fs::write(dir.join("same.bin"), b"existing").unwrap();
    let id = add(&engine, &url, &dir, "same.bin", 2).await;
    let done = wait_for_status(
        &engine,
        &id,
        &[DownloadStatus::Completed],
        Duration::from_secs(30),
    )
    .await;

    assert_eq!(done.file_name, "same (1).bin");
    assert_eq!(std::fs::read(&done.full_path).unwrap(), data);
    assert_eq!(std::fs::read(dir.join("same.bin")).unwrap(), b"existing");
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn same_name_downloads_get_distinct_paths() {
    // Two downloads with the same name added before either starts must not
    // resolve to the same target path.
    let url = spawn_server(ServerConfig::new(payload(64 * 1024))).await;
    let (engine, dir) = make_engine("collision").await;

    let mut settings = engine.get_settings().await;
    settings.organize_by_category = false;
    engine.update_settings(settings).await.unwrap();

    let request = |url: &str| NewDownloadRequest {
        url: url.to_string(),
        file_name: Some("setup.exe".to_string()),
        save_dir: Some(dir.to_string_lossy().to_string()),
        category: None,
        segment_count: Some(2),
        start_immediately: Some(false),
        custom_headers: None,
        speed_limit_bps: None,
    };

    let first = engine.add_download(request(&format!("{}?n=1", url))).await.unwrap();
    let second = engine.add_download(request(&format!("{}?n=2", url))).await.unwrap();

    assert_ne!(first.full_path, second.full_path);
    assert_eq!(second.file_name, "setup (1).exe");
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn duplicate_url_reuses_existing_entry() {
    let url = spawn_server(ServerConfig::new(payload(64 * 1024))).await;
    let (engine, dir) = make_engine("dup").await;

    let request = |name: &str| NewDownloadRequest {
        url: url.clone(),
        file_name: Some(name.to_string()),
        save_dir: Some(dir.to_string_lossy().to_string()),
        category: None,
        segment_count: Some(2),
        start_immediately: Some(false),
        custom_headers: None,
        speed_limit_bps: None,
    };

    let first = engine.add_download(request("a.bin")).await.unwrap();
    let second = engine.add_download(request("b.bin")).await.unwrap();

    assert_eq!(first.id, second.id, "duplicate URL created a second entry");
    assert_eq!(second.file_name, "a.bin");
    let _ = std::fs::remove_dir_all(&dir);
}
