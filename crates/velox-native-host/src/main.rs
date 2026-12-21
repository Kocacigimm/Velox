//! Native messaging host for the Velox browser extension.
//!
//! Browsers launch this executable and talk to it over stdin/stdout using the
//! native messaging protocol: a 32-bit little-endian length prefix followed by
//! UTF-8 JSON. It forwards requests to the running Velox app through its local
//! HTTP bridge (127.0.0.1:41920), so the extension does not depend on CORS.

use serde::Deserialize;
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::TcpStream;

const BRIDGE_ADDR: &str = "127.0.0.1:41920";
const MAX_MESSAGE_BYTES: usize = 1024 * 1024;

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum HostRequest {
    Ping,
    Add {
        url: String,
        #[serde(default, rename = "fileName")]
        file_name: Option<String>,
        /// Extra HTTP headers (Cookie, Referer, ...) from the browser.
        #[serde(default)]
        headers: Option<serde_json::Map<String, Value>>,
    },
}

/// Reads one length-prefixed message. Returns None on a clean EOF.
fn read_message(input: &mut impl Read) -> std::io::Result<Option<String>> {
    let mut len_buf = [0u8; 4];
    match input.read_exact(&mut len_buf) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e),
    }
    let len = u32::from_le_bytes(len_buf) as usize;
    if len == 0 || len > MAX_MESSAGE_BYTES {
        return Ok(None);
    }
    let mut buf = vec![0u8; len];
    input.read_exact(&mut buf)?;
    Ok(Some(String::from_utf8_lossy(&buf).into_owned()))
}

fn write_message(output: &mut impl Write, value: &Value) -> std::io::Result<()> {
    let payload = serde_json::to_vec(value).unwrap_or_default();
    output.write_all(&(payload.len() as u32).to_le_bytes())?;
    output.write_all(&payload)?;
    output.flush()
}

/// Minimal HTTP/1.1 call against the Velox bridge. Returns (status, body).
fn http_request(method: &str, path: &str, body: Option<&str>) -> Result<(u16, String), String> {
    let mut stream = TcpStream::connect(BRIDGE_ADDR)
        .map_err(|e| format!("Velox'a bağlanılamadı: {}", e))?;
    let body = body.unwrap_or("");
    let request = format!(
        "{method} {path} HTTP/1.1\r\nHost: {BRIDGE_ADDR}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream
        .write_all(request.as_bytes())
        .map_err(|e| e.to_string())?;

    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&raw).into_owned();
    let (head, body) = match text.split_once("\r\n\r\n") {
        Some((head, body)) => (head, body.to_string()),
        None => (text.as_str(), String::new()),
    };
    let status = head
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    Ok((status, body))
}

fn handle_request(raw: &str) -> Value {
    match serde_json::from_str::<HostRequest>(raw) {
        Ok(HostRequest::Ping) => {
            let online = http_request("GET", "/api/health", None)
                .map(|(status, _)| status == 200)
                .unwrap_or(false);
            json!({ "ok": true, "online": online })
        }
        Ok(HostRequest::Add {
            url,
            file_name,
            headers,
        }) => {
            let payload = json!({
                "url": url,
                "fileName": file_name,
                "customHeaders": headers,
            });
            match http_request("POST", "/api/add", Some(&payload.to_string())) {
                Ok((status, body)) => {
                    let parsed: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
                    if status == 200 {
                        json!({ "ok": true, "id": parsed.get("id").cloned().unwrap_or(Value::Null) })
                    } else {
                        json!({
                            "ok": false,
                            "error": parsed.get("error").cloned().unwrap_or_else(|| json!(format!("HTTP {}", status))),
                        })
                    }
                }
                Err(e) => json!({ "ok": false, "error": e }),
            }
        }
        Err(e) => json!({ "ok": false, "error": format!("Geçersiz istek: {}", e) }),
    }
}

fn main() {
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut input = stdin.lock();
    let mut output = stdout.lock();

    while let Ok(Some(raw)) = read_message(&mut input) {
        let response = handle_request(&raw);
        if write_message(&mut output, &response).is_err() {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn message_framing_roundtrip() {
        let value = json!({ "ok": true, "id": "abc" });
        let mut buf = Vec::new();
        write_message(&mut buf, &value).unwrap();
        // length prefix is the payload size, little endian
        let len = u32::from_le_bytes(buf[..4].try_into().unwrap()) as usize;
        assert_eq!(len, buf.len() - 4);
        let mut cursor = std::io::Cursor::new(buf);
        let decoded = read_message(&mut cursor).unwrap().unwrap();
        assert_eq!(serde_json::from_str::<Value>(&decoded).unwrap(), value);
    }

    #[test]
    fn parses_supported_requests() {
        let ping: HostRequest = serde_json::from_str(r#"{"type":"ping"}"#).unwrap();
        assert!(matches!(ping, HostRequest::Ping));
        let add: HostRequest =
            serde_json::from_str(r#"{"type":"add","url":"https://x.test/a.zip","fileName":"a.zip"}"#)
                .unwrap();
        match add {
            HostRequest::Add {
                url,
                file_name,
                headers,
            } => {
                assert_eq!(url, "https://x.test/a.zip");
                assert_eq!(file_name.as_deref(), Some("a.zip"));
                assert!(headers.is_none());
            }
            _ => panic!("expected add"),
        }
    }

    #[test]
    fn rejects_unknown_requests_without_panicking() {
        let response = handle_request(r#"{"type":"nope"}"#);
        assert_eq!(response["ok"], json!(false));
        assert!(response["error"].as_str().unwrap().contains("Geçersiz"));
    }

    #[test]
    fn eof_produces_none() {
        let mut empty: &[u8] = &[];
        assert!(read_message(&mut empty).unwrap().is_none());
    }
}
