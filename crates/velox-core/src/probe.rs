use crate::error::{VeloxError, VeloxResult};
use crate::models::{FileCategory, ProbeResult};
use reqwest::header::{
    HeaderName, HeaderValue, ACCEPT_RANGES, CONTENT_DISPOSITION, CONTENT_LENGTH, CONTENT_RANGE,
    CONTENT_TYPE, RANGE,
};
use reqwest::{Client, RequestBuilder};
use std::collections::HashMap;
use url::Url;

pub fn apply_custom_headers(
    mut req: RequestBuilder,
    headers: &HashMap<String, String>,
) -> RequestBuilder {
    for (k, v) in headers {
        let name = k.trim();
        let val = v.trim();
        if name.is_empty() || val.is_empty() {
            continue;
        }
        if let (Ok(hn), Ok(hv)) = (
            HeaderName::from_bytes(name.as_bytes()),
            HeaderValue::from_str(val),
        ) {
            req = req.header(hn, hv);
        }
    }
    req
}

pub async fn probe_url(client: &Client, raw_url: &str) -> VeloxResult<ProbeResult> {
    let empty = HashMap::new();
    probe_url_with_headers(client, raw_url, &empty).await
}

pub async fn probe_url_with_headers(
    client: &Client,
    raw_url: &str,
    custom_headers: &HashMap<String, String>,
) -> VeloxResult<ProbeResult> {
    let trimmed = raw_url.trim();
    let parsed = Url::parse(trimmed).map_err(|e| VeloxError::InvalidUrl(e.to_string()))?;
    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        return Err(VeloxError::InvalidUrl(format!(
            "Unsupported scheme: {}",
            parsed.scheme()
        )));
    }

    // First try HEAD. Some servers reject HEAD (403/405), so fall back to ranged GET.
    let head_res = apply_custom_headers(client.head(parsed.clone()), custom_headers)
        .send()
        .await;
    let mut final_url = parsed.to_string();
    let mut total_size: Option<u64> = None;
    let mut resumable = false;
    let mut mime_type: Option<String> = None;
    let mut disposition: Option<String> = None;
    let mut etag: Option<String> = None;

    let mut need_get_fallback = true;

    if let Ok(resp) = head_res {
        if resp.status().is_success() {
            final_url = resp.url().to_string();
            let headers = resp.headers();

            total_size = headers
                .get(CONTENT_LENGTH)
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.parse::<u64>().ok())
                .filter(|&n| n > 0);

            resumable = headers
                .get(ACCEPT_RANGES)
                .and_then(|v| v.to_str().ok())
                .map(|v| v.to_ascii_lowercase().contains("bytes"))
                .unwrap_or(false);

            mime_type = headers
                .get(CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .map(|s| s.split(';').next().unwrap_or(s).trim().to_string());

            disposition = headers
                .get(CONTENT_DISPOSITION)
                .and_then(|v| v.to_str().ok())
                .map(|s| s.to_string());

            etag = headers
                .get(reqwest::header::ETAG)
                .and_then(|v| v.to_str().ok())
                .map(|s| s.to_string());

            if total_size.is_some() {
                need_get_fallback = false;
            }
        }
    }

    if need_get_fallback {
        let resp = apply_custom_headers(
            client.get(parsed.clone()).header(RANGE, "bytes=0-0"),
            custom_headers,
        )
        .send()
        .await?;

        let status = resp.status();
        if !status.is_success() && status.as_u16() != 206 {
            return Err(VeloxError::HttpStatus {
                status: status.as_u16(),
                url: resp.url().to_string(),
            });
        }

        final_url = resp.url().to_string();
        let headers = resp.headers();

        if status.as_u16() == 206 {
            resumable = true;
            if let Some(cr) = headers.get(CONTENT_RANGE).and_then(|v| v.to_str().ok()) {
                if let Some(total_part) = cr.rsplit('/').next() {
                    if let Ok(len) = total_part.parse::<u64>() {
                        total_size = Some(len);
                    }
                }
            }
        } else {
            resumable = headers
                .get(ACCEPT_RANGES)
                .and_then(|v| v.to_str().ok())
                .map(|v| v.to_ascii_lowercase().contains("bytes"))
                .unwrap_or(false);
            if total_size.is_none() {
                total_size = headers
                    .get(CONTENT_LENGTH)
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| v.parse::<u64>().ok())
                    .filter(|&n| n > 0);
            }
        }

        if mime_type.is_none() {
            mime_type = headers
                .get(CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .map(|s| s.split(';').next().unwrap_or(s).trim().to_string());
        }
        if disposition.is_none() {
            disposition = headers
                .get(CONTENT_DISPOSITION)
                .and_then(|v| v.to_str().ok())
                .map(|s| s.to_string());
        }
        if etag.is_none() {
            etag = headers
                .get(reqwest::header::ETAG)
                .and_then(|v| v.to_str().ok())
                .map(|s| s.to_string());
        }
    }

    let file_name = extract_filename(disposition.as_deref(), &final_url);
    let category = FileCategory::from_filename(&file_name);

    Ok(ProbeResult {
        url: trimmed.to_string(),
        final_url,
        file_name,
        total_size,
        resumable: resumable && total_size.is_some(),
        mime_type,
        category,
        etag,
    })
}

pub fn extract_filename(content_disposition: Option<&str>, url_str: &str) -> String {
    if let Some(cd) = content_disposition {
        if let Some(name) = parse_content_disposition_filename(cd) {
            let clean = sanitize_filename(&name);
            if !clean.is_empty() {
                return clean;
            }
        }
    }

    if let Ok(url) = Url::parse(url_str) {
        if let Some(segments) = url.path_segments() {
            if let Some(last) = segments.rev().find(|s| !s.is_empty()) {
                let decoded = percent_decode(last);
                let clean = sanitize_filename(&decoded);
                if !clean.is_empty() {
                    return clean;
                }
            }
        }
    }

    "download.bin".to_string()
}

fn parse_content_disposition_filename(header: &str) -> Option<String> {
    // Prefer RFC 5987 filename*=UTF-8''...
    for part in header.split(';') {
        let trimmed = part.trim();
        let lower = trimmed.to_ascii_lowercase();
        if let Some(rest) = lower.strip_prefix("filename*=") {
            let value = &trimmed[trimmed.len() - rest.len()..];
            if let Some((_, encoded)) = value.split_once("''") {
                return Some(percent_decode(encoded.trim_matches('"')));
            }
        }
    }
    for part in header.split(';') {
        let trimmed = part.trim();
        let lower = trimmed.to_ascii_lowercase();
        if let Some(rest) = lower.strip_prefix("filename=") {
            let value = &trimmed[trimmed.len() - rest.len()..];
            return Some(value.trim_matches('"').trim_matches('\'').to_string());
        }
    }
    None
}

fn percent_decode(input: &str) -> String {
    let mut bytes = Vec::with_capacity(input.len());
    let mut iter = input.bytes();
    while let Some(b) = iter.next() {
        if b == b'%' {
            let h1 = iter.next();
            let h2 = iter.next();
            if let (Some(a), Some(c)) = (h1, h2) {
                if let (Some(hi), Some(lo)) = ((a as char).to_digit(16), (c as char).to_digit(16)) {
                    bytes.push((hi * 16 + lo) as u8);
                    continue;
                }
            }
            bytes.push(b);
        } else {
            bytes.push(b);
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

pub fn sanitize_filename(name: &str) -> String {
    let invalid = ['<', '>', ':', '"', '/', '\\', '|', '?', '*'];
    let cleaned: String = name
        .chars()
        .map(|c| {
            if invalid.contains(&c) || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    let cleaned = cleaned.trim().trim_matches('.').to_string();
    if cleaned.is_empty() {
        return cleaned;
    }

    // Windows device names are reserved even with an extension (CON.txt).
    let stem = cleaned
        .split('.')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_uppercase();
    let is_reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.as_bytes()[3].is_ascii_digit());

    if is_reserved {
        format!("_{}", cleaned)
    } else {
        cleaned
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_content_disposition_utf8() {
        let h = "attachment; filename=\"fallback.zip\"; filename*=UTF-8''rapor%202026.pdf";
        assert_eq!(
            parse_content_disposition_filename(h).as_deref(),
            Some("rapor 2026.pdf")
        );
    }

    #[test]
    fn sanitizes_cross_platform_filename() {
        assert_eq!(sanitize_filename("my:file*name?.mp4"), "my_file_name_.mp4");
    }

    #[test]
    fn escapes_windows_reserved_names() {
        assert_eq!(sanitize_filename("CON"), "_CON");
        assert_eq!(sanitize_filename("nul.txt"), "_nul.txt");
        assert_eq!(sanitize_filename("COM1.log"), "_COM1.log");
        assert_eq!(sanitize_filename("console.txt"), "console.txt");
        assert_eq!(sanitize_filename("COM10.txt"), "COM10.txt");
    }

    #[test]
    fn extracts_filename_from_content_disposition() {
        let cd = "attachment; filename=\"archive.tar.gz\"";
        assert_eq!(extract_filename(Some(cd), ""), "archive.tar.gz");
    }
}
