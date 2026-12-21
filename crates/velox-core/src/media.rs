use crate::error::{VeloxError, VeloxResult};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

pub fn new_cancel_token() -> CancellationToken {
    CancellationToken::new()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaToolsStatus {
    pub ytdlp_available: bool,
    pub ffmpeg_available: bool,
    pub ytdlp_version: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaFormat {
    pub format_id: String,
    pub label: String,
    pub ext: String,
    pub audio_only: bool,
    pub filesize: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaInfo {
    pub url: String,
    pub title: String,
    pub duration_seconds: Option<f64>,
    pub extractor: Option<String>,
    pub formats: Vec<MediaFormat>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistEntry {
    pub id: String,
    pub title: String,
    pub url: String,
    pub duration_seconds: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistInfo {
    pub title: String,
    pub entries: Vec<PlaylistEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaProgressEvent {
    pub id: String,
    pub title: String,
    pub percent: f64,
    pub speed_text: Option<String>,
    pub eta_text: Option<String>,
    pub status: String,
    pub output_path: Option<String>,
    pub error_message: Option<String>,
    #[serde(default)]
    pub downloaded_bytes: u64,
    #[serde(default)]
    pub total_bytes: Option<u64>,
    #[serde(default)]
    pub speed_bps: Option<u64>,
}

fn proxy_args(proxy: Option<&str>) -> Vec<String> {
    proxy
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(|p| vec!["--proxy".to_string(), p.to_string()])
        .unwrap_or_default()
}

pub async fn check_media_tools() -> MediaToolsStatus {
    let ytdlp_version = Command::new("yt-dlp")
        .arg("--version")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .await
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let ffmpeg_available = Command::new("ffmpeg")
        .arg("-version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .await
        .map(|s| s.success())
        .unwrap_or(false);

    MediaToolsStatus {
        ytdlp_available: ytdlp_version.is_some(),
        ffmpeg_available,
        ytdlp_version,
    }
}

pub async fn probe_media(url: &str, proxy: Option<&str>) -> VeloxResult<MediaInfo> {
    let output = Command::new("yt-dlp")
        .env("PYTHONUTF8", "1")
        .env("PYTHONIOENCODING", "utf-8")
        .args(["--dump-single-json", "--no-playlist", "--no-warnings"])
        .arg("--")
        .arg(url.trim())
        .args(proxy_args(proxy))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .await
        .map_err(|e| {
            VeloxError::invalid_state("media_tool_missing", format!(
                "yt-dlp bulunamadı veya çalıştırılamadı: {}",
                e
            ))
        })?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(VeloxError::invalid_state("media_probe_failed", format!(
            "Medya bilgisi alınamadı: {}",
            stderr.trim()
        )));
    }

    let json: serde_json::Value = serde_json::from_slice(&output.stdout).map_err(|e| {
        VeloxError::invalid_state("media_json_failed", format!("yt-dlp JSON çıktısı çözülemedi: {}", e))
    })?;

    let title = json
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("video")
        .to_string();
    let duration_seconds = json.get("duration").and_then(|v| v.as_f64());
    let extractor = json
        .get("extractor_key")
        .or_else(|| json.get("extractor"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    let mut formats = vec![
        MediaFormat {
            format_id: "bestvideo+bestaudio/best".to_string(),
            label: "En İyi Kalite (Video + Ses)".to_string(),
            ext: "mp4".to_string(),
            audio_only: false,
            filesize: None,
        },
        MediaFormat {
            format_id: "bestvideo[height<=1080]+bestaudio/best[height<=1080]".to_string(),
            label: "1080p Full HD".to_string(),
            ext: "mp4".to_string(),
            audio_only: false,
            filesize: None,
        },
        MediaFormat {
            format_id: "bestvideo[height<=720]+bestaudio/best[height<=720]".to_string(),
            label: "720p HD".to_string(),
            ext: "mp4".to_string(),
            audio_only: false,
            filesize: None,
        },
        MediaFormat {
            format_id: "bestaudio/best".to_string(),
            label: "Sadece Ses (MP3/M4A)".to_string(),
            ext: "mp3".to_string(),
            audio_only: true,
            filesize: None,
        },
    ];

    // Append up to 8 direct notable resolutions from yt-dlp output
    if let Some(list) = json.get("formats").and_then(|v| v.as_array()) {
        let mut seen = std::collections::HashSet::new();
        for f in list.iter().rev() {
            let Some(fid) = f.get("format_id").and_then(|v| v.as_str()) else {
                continue;
            };
            let ext = f.get("ext").and_then(|v| v.as_str()).unwrap_or("mp4");
            let vcodec = f.get("vcodec").and_then(|v| v.as_str()).unwrap_or("none");
            let acodec = f.get("acodec").and_then(|v| v.as_str()).unwrap_or("none");
            let height = f.get("height").and_then(|v| v.as_u64());
            let filesize = f
                .get("filesize")
                .or_else(|| f.get("filesize_approx"))
                .and_then(|v| v.as_u64());

            if vcodec != "none" && acodec != "none" {
                if let Some(h) = height {
                    let key = format!("{}p-{}", h, ext);
                    if seen.insert(key) {
                        formats.push(MediaFormat {
                            format_id: fid.to_string(),
                            label: format!("{}p ({}, tek dosya)", h, ext),
                            ext: ext.to_string(),
                            audio_only: false,
                            filesize,
                        });
                    }
                }
            }
            if formats.len() >= 10 {
                break;
            }
        }
    }

    Ok(MediaInfo {
        url: url.trim().to_string(),
        title,
        duration_seconds,
        extractor,
        formats,
    })
}

pub async fn probe_playlist(url: &str, proxy: Option<&str>) -> VeloxResult<PlaylistInfo> {
    let output = Command::new("yt-dlp")
        .env("PYTHONUTF8", "1")
        .env("PYTHONIOENCODING", "utf-8")
        .args([
            "--flat-playlist",
            "--dump-single-json",
            "--no-warnings",
        ])
        .arg("--")
        .arg(url.trim())
        .args(proxy_args(proxy))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .await
        .map_err(|e| {
            VeloxError::invalid_state("media_tool_missing", format!(
                "yt-dlp bulunamadı veya çalıştırılamadı: {}",
                e
            ))
        })?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(VeloxError::invalid_state("media_playlist_failed", format!(
            "Oynatma listesi alınamadı: {}",
            stderr.trim()
        )));
    }

    let json: serde_json::Value = serde_json::from_slice(&output.stdout).map_err(|e| {
        VeloxError::invalid_state("media_json_failed", format!("yt-dlp JSON çıktısı çözülemedi: {}", e))
    })?;

    let title = json
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("Oynatma Listesi")
        .to_string();

    let mut entries = Vec::new();
    if let Some(arr) = json.get("entries").and_then(|v| v.as_array()) {
        for (idx, item) in arr.iter().enumerate() {
            let entry_id = item
                .get("id")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("item_{}", idx + 1));
            let entry_title = item
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or(&entry_id)
                .to_string();
            let raw_url = item
                .get("url")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            let entry_url = if raw_url.starts_with("http://") || raw_url.starts_with("https://") {
                raw_url.to_string()
            } else if !entry_id.is_empty() && item.get("ie_key").and_then(|v| v.as_str()) == Some("Youtube") {
                format!("https://www.youtube.com/watch?v={}", entry_id)
            } else {
                raw_url.to_string()
            };
            if entry_url.is_empty() {
                continue;
            }
            let duration_seconds = item.get("duration").and_then(|v| v.as_f64());
            entries.push(PlaylistEntry {
                id: entry_id,
                title: entry_title,
                url: entry_url,
                duration_seconds,
            });
        }
    }

    Ok(PlaylistInfo { title, entries })
}

/// Parses human-readable sizes as printed by yt-dlp, e.g. "85.20MiB".
pub fn parse_size_text(text: &str) -> Option<u64> {
    let t = text.trim();
    if t.is_empty() || t.eq_ignore_ascii_case("unknown") {
        return None;
    }
    let split_at = t
        .find(|c: char| c.is_alphabetic())
        .unwrap_or(t.len());
    let (num, unit) = t.split_at(split_at);
    let value: f64 = num.trim().parse().ok()?;
    let mult = match unit.trim().to_ascii_uppercase().as_str() {
        "B" | "" => 1.0,
        "KIB" | "KB" => 1024.0,
        "MIB" | "MB" => 1024.0 * 1024.0,
        "GIB" | "GB" => 1024.0 * 1024.0 * 1024.0,
        "TIB" | "TB" => 1024.0 * 1024.0 * 1024.0 * 1024.0,
        _ => return None,
    };
    Some((value * mult) as u64)
}

#[derive(Debug, Clone, PartialEq)]
pub struct YtdlpProgress {
    pub percent: f64,
    pub speed_text: Option<String>,
    pub eta_text: Option<String>,
    pub total_bytes: Option<u64>,
    pub downloaded_bytes: u64,
    pub speed_bps: Option<u64>,
}

pub fn parse_ytdlp_progress_line(line: &str) -> Option<YtdlpProgress> {
    let trimmed = line.trim();
    if !trimmed.starts_with("[download]") {
        return None;
    }
    let after = trimmed.strip_prefix("[download]")?.trim();
    let pct_token = after.split_whitespace().next()?;
    let pct_str = pct_token.strip_suffix('%')?;
    let percent = pct_str.parse::<f64>().ok()?.clamp(0.0, 100.0);

    let mut speed_text = None;
    let mut eta_text = None;
    let mut total_bytes = None;

    // "... of 85.20MiB at 6.41MiB/s ETA 00:08"
    let tokens: Vec<&str> = after.split_whitespace().collect();
    if let Some(pos) = tokens.iter().position(|t| *t == "of") {
        let size_tok = tokens
            .get(pos + 1)
            .and_then(|t| if *t == "~" { tokens.get(pos + 2) } else { Some(t) });
        total_bytes = size_tok.and_then(|t| parse_size_text(t));
    }

    if let Some((_, rest)) = after.split_once(" at ") {
        let speed = rest.split_whitespace().next().unwrap_or("").trim();
        if !speed.is_empty() && speed != "Unknown" {
            speed_text = Some(speed.to_string());
        }
    }
    if let Some((_, rest)) = after.split_once(" ETA ") {
        let eta = rest.split_whitespace().next().unwrap_or("").trim();
        if !eta.is_empty() && eta != "Unknown" {
            eta_text = Some(eta.to_string());
        }
    }

    let speed_bps = speed_text
        .as_deref()
        .map(|s| s.trim_end_matches("/s"))
        .and_then(parse_size_text);
    let downloaded_bytes = total_bytes
        .map(|t| ((percent / 100.0) * t as f64) as u64)
        .unwrap_or(0);

    Some(YtdlpProgress {
        percent,
        speed_text,
        eta_text,
        total_bytes,
        downloaded_bytes,
        speed_bps,
    })
}

#[allow(clippy::too_many_arguments)]
pub async fn download_media(
    id: String,
    url: String,
    title: String,
    save_dir: String,
    format_id: String,
    audio_only: bool,
    proxy: Option<String>,
    limit_rate_bps: u64,
    tx: mpsc::UnboundedSender<MediaProgressEvent>,
    token: CancellationToken,
) -> VeloxResult<()> {
    let target_dir = if save_dir.trim().is_empty() {
        crate::models::default_downloads_dir()
    } else {
        Path::new(&save_dir).to_path_buf()
    };
    std::fs::create_dir_all(&target_dir)?;
    let target_dir_str = target_dir.to_string_lossy().to_string();

    let mut args = vec![
        "--newline".to_string(),
        "--progress".to_string(),
        "--no-playlist".to_string(),
        "--windows-filenames".to_string(),
        "--encoding".to_string(),
        "utf-8".to_string(),
        "--trim-filenames".to_string(),
        "180".to_string(),
        "-P".to_string(),
        target_dir_str,
        "-f".to_string(),
        format_id,
        "-o".to_string(),
        "%(title)s.%(ext)s".to_string(),
    ];

    if audio_only {
        args.extend([
            "-x".to_string(),
            "--audio-format".to_string(),
            "mp3".to_string(),
        ]);
    } else {
        args.extend([
            "--merge-output-format".to_string(),
            "mp4".to_string(),
        ]);
    }

    args.push("--".to_string());
    args.push(url.clone());
    args.extend(proxy_args(proxy.as_deref()));
    if limit_rate_bps > 0 {
        args.push("--limit-rate".to_string());
        args.push(limit_rate_bps.to_string());
    }

    let mut child = Command::new("yt-dlp")
        .args(&args)
        .env("PYTHONUTF8", "1")
        .env("PYTHONIOENCODING", "utf-8")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| VeloxError::invalid_state("media_tool_missing", format!("yt-dlp başlatılamadı: {}", e)))?;

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let stderr_task = stderr.map(|err_pipe| {
        tokio::spawn(async move {
            let mut lines_buf = Vec::new();
            let mut reader = BufReader::new(err_pipe).lines();
            while let Ok(Some(line)) = reader.next_line().await {
                let t = line.trim().to_string();
                if !t.is_empty() {
                    lines_buf.push(t);
                }
            }
            lines_buf
        })
    });

    let mut last_path: Option<String> = None;

    if let Some(out) = stdout {
        let mut reader = BufReader::new(out).lines();
        loop {
            tokio::select! {
                _ = token.cancelled() => {
                    let _ = child.kill().await;
                    let _ = tx.send(MediaProgressEvent {
                        id,
                        title,
                        percent: 0.0,
                        speed_text: None,
                        eta_text: None,
                        status: "cancelled".to_string(),
                        output_path: None,
                        error_message: Some("İptal edildi".to_string()),
                        downloaded_bytes: 0,
                        total_bytes: None,
                        speed_bps: None,
                    });
                    return Err(VeloxError::Cancelled);
                }
                line_res = reader.next_line() => {
                    match line_res {
                        Ok(Some(line)) => {
                            if let Some(p) = parse_ytdlp_progress_line(&line) {
                                let _ = tx.send(MediaProgressEvent {
                                    id: id.clone(),
                                    title: title.clone(),
                                    percent: p.percent,
                                    speed_text: p.speed_text,
                                    eta_text: p.eta_text,
                                    status: "downloading".to_string(),
                                    output_path: last_path.clone(),
                                    error_message: None,
                                    downloaded_bytes: p.downloaded_bytes,
                                    total_bytes: p.total_bytes,
                                    speed_bps: p.speed_bps,
                                });
                            } else if let Some(rest) = line.strip_prefix("[Merger] Merging formats into ") {
                                last_path = Some(rest.trim().trim_matches('"').to_string());
                            } else if let Some(rest) = line.strip_prefix("[download] Destination: ") {
                                last_path = Some(rest.trim().to_string());
                            }
                        }
                        Ok(None) => break,
                        Err(_) => break,
                    }
                }
            }
        }
    }

    let status = child.wait().await?;
    let stderr_lines = if let Some(task) = stderr_task {
        task.await.unwrap_or_default()
    } else {
        Vec::new()
    };

    if status.success() {
        let _ = tx.send(MediaProgressEvent {
            id,
            title,
            percent: 100.0,
            speed_text: None,
            eta_text: Some("00:00".to_string()),
            status: "completed".to_string(),
            output_path: last_path,
            error_message: None,
            downloaded_bytes: 0,
            total_bytes: None,
            speed_bps: None,
        });
        Ok(())
    } else {
        let msg = stderr_lines
            .iter()
            .rev()
            .find(|l| l.starts_with("ERROR:"))
            .or_else(|| stderr_lines.last())
            .cloned()
            .unwrap_or_else(|| {
                "yt-dlp indirmeyi tamamlayamadı (bilinmeyen çıkış hatası).".to_string()
            });
        let _ = tx.send(MediaProgressEvent {
            id,
            title,
            percent: 0.0,
            speed_text: None,
            eta_text: None,
            status: "error".to_string(),
            output_path: None,
            error_message: Some(msg.clone()),
            downloaded_bytes: 0,
            total_bytes: None,
            speed_bps: None,
        });
        Err(VeloxError::invalid_state("media_download_failed", msg))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ytdlp_progress_line() {
        let line = "[download]  42.7% of   85.20MiB at    6.41MiB/s ETA 00:08";
        let p = parse_ytdlp_progress_line(line).unwrap();
        assert!((p.percent - 42.7).abs() < 0.01);
        assert_eq!(p.speed_text.as_deref(), Some("6.41MiB/s"));
        assert_eq!(p.eta_text.as_deref(), Some("00:08"));
        assert_eq!(p.total_bytes, Some((85.20f64 * 1024.0 * 1024.0) as u64));
        assert!(p.downloaded_bytes > 0);
        assert_eq!(p.speed_bps, parse_size_text("6.41MiB"));
    }

    #[test]
    fn parses_size_suffixes() {
        assert_eq!(parse_size_text("512B"), Some(512));
        assert_eq!(parse_size_text("2KiB"), Some(2048));
        assert_eq!(parse_size_text("Unknown"), None);
        assert_eq!(parse_size_text(""), None);
    }
}
