use serde::Deserialize;
use std::collections::HashMap;
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use velox_core::{NewDownloadRequest, VeloxEngine};

pub const BRIDGE_ADDR: &str = "127.0.0.1:41920";
const MAX_REQUEST_BYTES: usize = 1024 * 1024;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BridgeAddPayload {
    url: String,
    file_name: Option<String>,
    /// Extra HTTP headers from the browser extension (Cookie, Referer, ...).
    #[serde(default)]
    custom_headers: Option<HashMap<String, String>>,
}

struct HttpRequest {
    method: String,
    path: String,
    headers: HashMap<String, String>,
    body: String,
}

fn header_end(buf: &[u8]) -> Option<usize> {
    if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
        return Some(pos + 4);
    }
    buf.windows(2).position(|w| w == b"\n\n").map(|p| p + 2)
}

/// Reads a full HTTP request: headers plus the body as announced by
/// Content-Length. The old implementation read a single packet, which broke
/// large or fragmented bodies.
async fn read_request(stream: &mut TcpStream) -> std::io::Result<Option<HttpRequest>> {
    let mut buf: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 8192];

    let head_len = loop {
        if let Some(pos) = header_end(&buf) {
            break pos;
        }
        let n = stream.read(&mut chunk).await?;
        if n == 0 {
            return Ok(None);
        }
        buf.extend_from_slice(&chunk[..n]);
        if buf.len() > MAX_REQUEST_BYTES {
            return Ok(None);
        }
    };

    let head = String::from_utf8_lossy(&buf[..head_len]).to_string();
    let mut lines = head.lines();
    let request_line = lines.next().unwrap_or("");
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let path = parts.next().unwrap_or("").to_string();

    let mut headers = HashMap::new();
    for line in lines {
        if let Some((key, value)) = line.split_once(':') {
            headers.insert(key.trim().to_ascii_lowercase(), value.trim().to_string());
        }
    }

    let content_length: usize = headers
        .get("content-length")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(0)
        .min(MAX_REQUEST_BYTES);

    while buf.len() < head_len + content_length {
        let n = stream.read(&mut chunk).await?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
        if buf.len() > MAX_REQUEST_BYTES {
            break;
        }
    }

    let body_end = buf.len().min(head_len + content_length);
    let body = String::from_utf8_lossy(&buf[head_len..body_end]).to_string();

    Ok(Some(HttpRequest {
        method,
        path,
        headers,
        body,
    }))
}

/// Browsers attach an Origin header to every cross-origin request, including
/// ones fired at 127.0.0.1 from a random website. Only browser extensions are
/// trusted; clients without an Origin (curl, local scripts, the app itself)
/// are allowed too.
fn origin_allowed(headers: &HashMap<String, String>) -> bool {
    match headers.get("origin") {
        None => true,
        Some(origin) => {
            let o = origin.trim().to_ascii_lowercase();
            o.starts_with("chrome-extension://")
                || o.starts_with("moz-extension://")
                || o.starts_with("safari-web-extension://")
                || o.starts_with("ms-browser-extension://")
        }
    }
}

pub fn spawn_bridge(engine: VeloxEngine, app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let listener = match TcpListener::bind(BRIDGE_ADDR).await {
            Ok(listener) => listener,
            Err(err) => {
                tracing::warn!(%err, addr = BRIDGE_ADDR, "local bridge could not bind");
                return;
            }
        };
        tracing::info!(addr = BRIDGE_ADDR, "local bridge listening");

        loop {
            let Ok((stream, _)) = listener.accept().await else {
                continue;
            };
            let eng = engine.clone();
            let handle = app.clone();
            tokio::spawn(async move {
                let _ = handle_connection(stream, eng, handle).await;
            });
        }
    });
}

async fn handle_connection(
    mut stream: TcpStream,
    engine: VeloxEngine,
    app: AppHandle,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let Some(req) = read_request(&mut stream).await? else {
        return Ok(());
    };

    if req.method == "OPTIONS" {
        write_response(&mut stream, "204 No Content", "").await?;
        return Ok(());
    }

    if req.method == "GET" && req.path == "/api/health" {
        write_response(
            &mut stream,
            "200 OK",
            r#"{"app":"Velox","status":"ok","version":"0.1.0"}"#,
        )
        .await?;
        return Ok(());
    }

    if req.method == "POST" && req.path == "/api/add" {
        if !origin_allowed(&req.headers) {
            write_response(&mut stream, "403 Forbidden", r#"{"error":"forbidden_origin"}"#)
                .await?;
            return Ok(());
        }

        let content_type = req
            .headers
            .get("content-type")
            .map(|v| v.to_ascii_lowercase())
            .unwrap_or_default();
        if !content_type.is_empty() && !content_type.starts_with("application/json") {
            write_response(
                &mut stream,
                "415 Unsupported Media Type",
                r#"{"error":"expected_application_json"}"#,
            )
            .await?;
            return Ok(());
        }

        let payload: BridgeAddPayload = match serde_json::from_str(&req.body) {
            Ok(p) => p,
            Err(_) => {
                write_response(&mut stream, "400 Bad Request", r#"{"error":"invalid_json"}"#)
                    .await?;
                return Ok(());
            }
        };

        let url = payload.url.trim();
        if !url.starts_with("http://") && !url.starts_with("https://") {
            write_response(&mut stream, "400 Bad Request", r#"{"error":"invalid_url"}"#).await?;
            return Ok(());
        }

        let req = NewDownloadRequest {
            url: url.to_string(),
            file_name: payload.file_name,
            save_dir: None,
            category: None,
            segment_count: None,
            start_immediately: Some(true),
            custom_headers: payload.custom_headers,
            speed_limit_bps: None,
        };

        match engine.add_download(req).await {
            Ok(item) => {
                let _ = app.emit("velox://bridge-added", &item);
                let resp = serde_json::json!({ "ok": true, "id": item.id }).to_string();
                write_response(&mut stream, "200 OK", &resp).await?;
            }
            Err(err) => {
                let resp = serde_json::json!({ "ok": false, "error": err.to_string() }).to_string();
                write_response(&mut stream, "500 Internal Server Error", &resp).await?;
            }
        }
        return Ok(());
    }

    write_response(&mut stream, "404 Not Found", r#"{"error":"not_found"}"#).await?;
    Ok(())
}

async fn write_response(
    stream: &mut TcpStream,
    status: &str,
    body: &str,
) -> Result<(), std::io::Error> {
    let response = format!(
        "HTTP/1.1 {status}\r\n\
         Content-Type: application/json; charset=utf-8\r\n\
         Access-Control-Allow-Origin: *\r\n\
         Access-Control-Allow-Methods: GET, POST, OPTIONS\r\n\
         Access-Control-Allow-Headers: Content-Type\r\n\
         Content-Length: {}\r\n\
         Connection: close\r\n\r\n{}",
        body.len(),
        body
    );
    stream.write_all(response.as_bytes()).await?;
    stream.flush().await
}
