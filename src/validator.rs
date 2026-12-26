use crate::model::ValidationResult;
use std::process::Command;
use url::Url;

pub fn check_wget_available() -> Result<String, String> {
    let output = Command::new("wget")
        .arg("--version")
        .output()
        .map_err(|e| format!("wget is not available in PATH: {e}"))?;
    if !output.status.success() {
        return Err("wget returned a non-zero exit code".to_string());
    }
    let first_line = String::from_utf8_lossy(&output.stdout)
        .lines()
        .next()
        .unwrap_or("wget")
        .trim()
        .to_string();
    Ok(first_line)
}

pub fn validate_url(raw_url: &str, timeout_secs: u64) -> Result<ValidationResult, String> {
    let trimmed = raw_url.trim();
    if trimmed.is_empty() {
        return Err("URL cannot be empty.".to_string());
    }

    let parsed = Url::parse(trimmed).map_err(|e| format!("Invalid URL: {e}"))?;
    match parsed.scheme() {
        "http" | "https" => {}
        other => return Err(format!("Unsupported URL scheme '{other}'. Use http or https.")),
    }

    let output = Command::new("wget")
        .env("LC_ALL", "C")
        .arg("--spider")
        .arg("-S")
        .arg("--max-redirect=10")
        .arg("--tries=2")
        .arg(format!("--timeout={}", timeout_secs.clamp(5, 60)))
        .arg(format!("--connect-timeout={}", timeout_secs.clamp(5, 30)))
        .arg("--")
        .arg(trimmed)
        .output()
        .map_err(|e| format!("Failed to run wget: {e}"))?;

    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    let result = parse_spider_output(trimmed, &stderr);

    if !output.status.success() {
        let reason = result
            .http_status
            .map(|code| format!("Server returned HTTP {code}"))
            .unwrap_or_else(|| {
                stderr
                    .lines()
                    .rev()
                    .find(|l| !l.trim().is_empty())
                    .unwrap_or("Validation failed")
                    .trim()
                    .to_string()
            });
        return Err(format!("{reason}\n\n{}", stderr.trim()));
    }

    Ok(result)
}

pub fn parse_spider_output(original_url: &str, stderr: &str) -> ValidationResult {
    let mut http_status: Option<u16> = None;
    let mut content_length: Option<u64> = None;
    let mut fallback_length: Option<u64> = None;
    let mut supports_resume = false;
    let mut content_type: Option<String> = None;
    let mut disposition_filename: Option<String> = None;
    let mut raw_log = Vec::new();

    for line in stderr.lines() {
        let trimmed = line.trim();
        if !trimmed.is_empty() {
            raw_log.push(trimmed.to_string());
        }

        if let Some(status) = parse_http_status_line(trimmed) {
            // New HTTP response block (after redirect): reset per-response headers.
            http_status = Some(status);
            content_length = None;
            supports_resume = false;
            content_type = None;
            continue;
        }

        if let Some((key, value)) = trimmed.split_once(':') {
            let key_lower = key.trim().to_ascii_lowercase();
            let val = value.trim();
            match key_lower.as_str() {
                "content-length" => {
                    if let Ok(len) = val.parse::<u64>() {
                        content_length = Some(len);
                    }
                }
                "accept-ranges" => {
                    if val.to_ascii_lowercase().contains("bytes") {
                        supports_resume = true;
                    }
                }
                "content-type" => {
                    content_type = Some(val.to_string());
                }
                "content-disposition" => {
                    if let Some(name) = parse_content_disposition_filename(val) {
                        disposition_filename = Some(name);
                    }
                }
                _ => {}
            }
        }

        if let Some(len) = parse_wget_length_line(trimmed) {
            fallback_length = Some(len);
        }
    }

    let filename = disposition_filename
        .filter(|s| !s.is_empty())
        .or_else(|| filename_from_url(original_url))
        .unwrap_or_else(|| "download.bin".to_string());

    ValidationResult {
        url: original_url.to_string(),
        filename: sanitize_filename(&filename),
        total_bytes: content_length.or(fallback_length),
        supports_resume,
        content_type,
        http_status,
        raw_log,
    }
}

fn parse_http_status_line(line: &str) -> Option<u16> {
    if !line.starts_with("HTTP/") {
        return None;
    }
    line.split_whitespace().nth(1)?.parse::<u16>().ok()
}

pub fn parse_wget_length_line(line: &str) -> Option<u64> {
    let rest = line.strip_prefix("Length:")?.trim();
    let num_token = rest.split_whitespace().next()?;
    let clean: String = num_token.chars().filter(|c| c.is_ascii_digit()).collect();
    if clean.is_empty() {
        None
    } else {
        clean.parse::<u64>().ok()
    }
}

fn parse_content_disposition_filename(header_val: &str) -> Option<String> {
    // Prefer RFC 5987 filename*=UTF-8''... if present.
    for part in header_val.split(';') {
        let p = part.trim();
        let lower = p.to_ascii_lowercase();
        if lower.starts_with("filename*=") {
            let raw = &p["filename*=".len()..];
            let unquoted = raw.trim().trim_matches('"');
            let encoded = unquoted
                .split_once("''")
                .map(|(_, rest)| rest)
                .unwrap_or(unquoted);
            let decoded = percent_decode(encoded);
            if !decoded.is_empty() {
                return Some(decoded);
            }
        }
    }

    for part in header_val.split(';') {
        let p = part.trim();
        let lower = p.to_ascii_lowercase();
        if lower.starts_with("filename=") {
            let raw = &p["filename=".len()..];
            let unquoted = raw.trim().trim_matches('"').trim_matches('\'');
            let decoded = percent_decode(unquoted);
            if !decoded.is_empty() {
                return Some(decoded);
            }
        }
    }

    None
}

pub fn filename_from_url(raw_url: &str) -> Option<String> {
    let parsed = Url::parse(raw_url).ok()?;
    let seg = parsed
        .path_segments()?
        .filter(|s| !s.is_empty())
        .next_back()?;
    let decoded = percent_decode(seg);
    if decoded.is_empty() {
        None
    } else {
        Some(decoded)
    }
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

pub fn sanitize_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| match c {
            '/' | '\\' | '\0' => '_',
            _ => c,
        })
        .collect();
    let trimmed = cleaned.trim().trim_start_matches('.');
    if trimmed.is_empty() {
        "download.bin".to_string()
    } else {
        trimmed.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_huggingface_redirect_and_headers() {
        let url = "https://huggingface.co/AtomicChat/Qwen4-35B-A3B-Uncensored-GGUF/resolve/main/Qwen4-35B-A3B-Uncensored-AD-Q4_K_M-00001-of-00002.gguf?download=true";
        let stderr = r#"
Spider mode enabled. Check if remote file exists.
--2026-12-26 00:10:00--  https://huggingface.co/AtomicChat/Qwen4-35B-A3B-Uncensored-GGUF/resolve/main/Qwen4-35B-A3B-Uncensored-AD-Q4_K_M-00001-of-00002.gguf?download=true
Resolving huggingface.co... 18.238.49.10
Connecting to huggingface.co... connected.
HTTP request sent, awaiting response...
  HTTP/1.1 302 Found
  Content-Length: 132
  Location: https://cas-bridge.xethub.hf.co/xet-bridge-us/abcdef123456
Location: https://cas-bridge.xethub.hf.co/xet-bridge-us/abcdef123456 [following]
HTTP request sent, awaiting response...
  HTTP/1.1 200 OK
  Content-Type: application/octet-stream
  Content-Length: 24501234567
  Accept-Ranges: bytes
  Content-Disposition: attachment; filename="Qwen4-35B-A3B-Uncensored-AD-Q4_K_M-00001-of-00002.gguf";
Length: 24501234567 (23G) [application/octet-stream]
Remote file exists.
"#;

        let res = parse_spider_output(url, stderr);
        assert_eq!(res.http_status, Some(200));
        assert_eq!(res.total_bytes, Some(24501234567));
        assert!(res.supports_resume);
        assert_eq!(
            res.filename,
            "Qwen4-35B-A3B-Uncensored-AD-Q4_K_M-00001-of-00002.gguf"
        );
    }

    #[test]
    fn falls_back_to_clean_url_filename_without_query() {
        let url = "https://example.com/files/my%20model.gguf?download=true&token=123";
        let stderr = "  HTTP/1.1 200 OK\nLength: 1048576 (1.0M)\n";
        let res = parse_spider_output(url, stderr);
        assert_eq!(res.filename, "my model.gguf");
        assert_eq!(res.total_bytes, Some(1048576));
        assert!(!res.supports_resume);
    }
}
