use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

/// Maximum size per log file before rotation (2 MiB).
/// With one rotated backup (`tetherust.log.1`), total disk usage is capped at 4 MiB.
pub const MAX_LOG_FILE_BYTES: u64 = 2 * 1024 * 1024;

static LOGGER: OnceLock<Mutex<RotatingLogger>> = OnceLock::new();

pub fn log_dir_path() -> PathBuf {
    let base = dirs::state_dir()
        .or_else(dirs::data_local_dir)
        .or_else(dirs::config_dir)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("tetherust")
}

pub fn log_file_path() -> PathBuf {
    log_dir_path().join("tetherust.log")
}

pub fn ensure_log_dir() -> PathBuf {
    let dir = log_dir_path();
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn init() {
    let path = log_file_path();
    let _ = LOGGER.get_or_init(|| Mutex::new(RotatingLogger::new(path, MAX_LOG_FILE_BYTES)));
}

pub fn install_panic_hook() {
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic_info| {
        let location = panic_info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "unknown location".to_string());
        let payload = if let Some(s) = panic_info.payload().downcast_ref::<&str>() {
            (*s).to_string()
        } else if let Some(s) = panic_info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "non-string panic payload".to_string()
        };
        error("panic", &format!("Unhandled panic at {location}: {payload}"));
        prev(panic_info);
    }));
}

pub fn info(component: &str, message: &str) {
    write_record("INFO", component, message);
}

pub fn warn(component: &str, message: &str) {
    write_record("WARN", component, message);
}

pub fn error(component: &str, message: &str) {
    write_record("ERROR", component, message);
}

fn write_record(level: &str, component: &str, message: &str) {
    let mutex = LOGGER.get_or_init(|| {
        Mutex::new(RotatingLogger::new(log_file_path(), MAX_LOG_FILE_BYTES))
    });
    if let Ok(mut guard) = mutex.lock() {
        guard.write_line(level, component, message);
    }
}

/// Returns `true` for high-frequency `wget --progress=dot:mega` dot lines
/// (e.g. `1024K .......... .......... 1% 2.3M 7m10s`) so we keep them in memory
/// for live inspection without flooding the persistent disk log.
pub fn is_wget_progress_dot_line(line: &str) -> bool {
    let trimmed = line.trim_start();
    if !trimmed.contains("....") {
        return false;
    }
    let mut chars = trimmed.chars().peekable();
    let mut saw_digit = false;
    while let Some(&c) = chars.peek() {
        if c.is_ascii_digit() {
            saw_digit = true;
            chars.next();
        } else {
            break;
        }
    }
    if !saw_digit {
        return false;
    }
    matches!(chars.next(), Some('K' | 'M' | 'G' | 'k' | 'm' | 'g'))
}

struct RotatingLogger {
    path: PathBuf,
    max_bytes: u64,
    current_bytes: u64,
    file: Option<File>,
}

impl RotatingLogger {
    fn new(path: PathBuf, max_bytes: u64) -> Self {
        let current_bytes = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        Self {
            path,
            max_bytes: max_bytes.max(1024),
            current_bytes,
            file: None,
        }
    }

    fn backup_path(path: &Path) -> PathBuf {
        let mut os = path.as_os_str().to_os_string();
        os.push(".1");
        PathBuf::from(os)
    }

    fn ensure_open(&mut self) -> Option<&mut File> {
        if self.file.is_none() {
            if let Some(parent) = self.path.parent() {
                if fs::create_dir_all(parent).is_err() {
                    return None;
                }
            }
            let opened = OpenOptions::new()
                .create(true)
                .append(true)
                .open(&self.path)
                .ok()?;
            self.current_bytes = opened.metadata().map(|m| m.len()).unwrap_or(0);
            self.file = Some(opened);
        }
        self.file.as_mut()
    }

    fn rotate(&mut self) {
        if let Some(mut f) = self.file.take() {
            let _ = f.flush();
        }
        let backup = Self::backup_path(&self.path);
        let _ = fs::rename(&self.path, &backup);
        self.current_bytes = 0;
    }

    fn write_line(&mut self, level: &str, component: &str, message: &str) {
        let ts = format_utc_timestamp(SystemTime::now());
        // Sanitize embedded newlines so every log entry stays a single parseable line.
        let clean_msg = message.replace('\r', " ").replace('\n', " | ");
        let formatted = format!("[{ts}] [{level}] [{component}] {clean_msg}\n");
        let len = formatted.len() as u64;

        if self.current_bytes > 0 && self.current_bytes.saturating_add(len) > self.max_bytes {
            self.rotate();
        }

        if let Some(file) = self.ensure_open() {
            if file.write_all(formatted.as_bytes()).is_ok() {
                let _ = file.flush();
                self.current_bytes = self.current_bytes.saturating_add(len);
            }
        }
    }
}

/// Formats a `SystemTime` as ISO-8601 UTC (`YYYY-MM-DDTHH:MM:SSZ`) without external crates.
fn format_utc_timestamp(now: SystemTime) -> String {
    let secs = now
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = rem / 3600;
    let min = (rem % 3600) / 60;
    let sec = rem % 60;

    // Howard Hinnant's civil-from-days algorithm (Gregorian calendar).
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { y + 1 } else { y };

    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{min:02}:{sec:02}Z")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn utc_timestamp_formats_known_epoch() {
        assert_eq!(format_utc_timestamp(UNIX_EPOCH), "1970-01-01T00:00:00Z");
        // 2026-01-01T00:00:00Z = 1767225600
        let ts = UNIX_EPOCH + Duration::from_secs(1_767_225_600);
        assert_eq!(format_utc_timestamp(ts), "2026-01-01T00:00:00Z");
    }

    #[test]
    fn detects_wget_progress_dot_noise_only() {
        assert!(is_wget_progress_dot_line(
            "  1024K .......... .......... .......... .......... ..........  1% 2.31M 7m10s"
        ));
        assert!(is_wget_progress_dot_line("     0K .......... 0% 512K 12s"));
        assert!(!is_wget_progress_dot_line("HTTP request sent, awaiting response... 200 OK"));
        assert!(!is_wget_progress_dot_line("Resolving example.com... 93.184.216.34"));
        assert!(!is_wget_progress_dot_line("[tetherust] Starting wget -c -> /tmp/file.bin"));
    }

    #[test]
    fn rotating_logger_caps_file_size_and_rotates_backup() {
        let tmp_dir = std::env::temp_dir().join(format!(
            "tetherust_log_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&tmp_dir);
        let log_path = tmp_dir.join("tetherust.log");
        let backup_path = tmp_dir.join("tetherust.log.1");

        let cap = 1024u64;
        let mut logger = RotatingLogger::new(log_path.clone(), cap);
        for i in 0..40 {
            logger.write_line("INFO", "test", &format!("log entry number {i:03} with payload"));
        }

        assert!(log_path.exists());
        assert!(backup_path.exists());
        let active_len = fs::metadata(&log_path).unwrap().len();
        let backup_len = fs::metadata(&backup_path).unwrap().len();
        assert!(active_len <= cap);
        assert!(backup_len <= cap);

        let _ = fs::remove_dir_all(&tmp_dir);
    }
}
