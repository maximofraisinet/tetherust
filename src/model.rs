use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

pub const MAX_LOG_LINES: usize = 300;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExecutionMode {
    Serial,
    Parallel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Language {
    #[default]
    En,
    Es,
}

impl Language {
    pub fn toggled(self) -> Self {
        match self {
            Language::En => Language::Es,
            Language::Es => Language::En,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Language::En => "EN",
            Language::Es => "ES",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ThemeMode {
    #[default]
    Light,
    Dark,
}

impl ThemeMode {
    pub fn toggled(self) -> Self {
        match self {
            ThemeMode::Light => ThemeMode::Dark,
            ThemeMode::Dark => ThemeMode::Light,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DownloadStatus {
    Queued,
    Downloading,
    WaitingRetry {
        attempt: u32,
        next_retry_epoch_ms: u64,
        last_error: String,
    },
    Paused,
    Completed,
    Failed {
        reason: String,
    },
}

impl DownloadStatus {
    pub fn is_active(&self) -> bool {
        matches!(self, DownloadStatus::Downloading)
    }

    pub fn is_finished(&self) -> bool {
        matches!(self, DownloadStatus::Completed)
    }
}

#[derive(Debug, Clone)]
pub struct ValidationResult {
    pub url: String,
    pub filename: String,
    pub total_bytes: Option<u64>,
    pub supports_resume: bool,
    pub content_type: Option<String>,
    pub http_status: Option<u16>,
    pub raw_log: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadItem {
    pub id: u64,
    pub url: String,
    pub filename: String,
    pub dest_dir: PathBuf,
    pub total_bytes: Option<u64>,
    pub downloaded_bytes: u64,
    #[serde(skip)]
    pub speed_bps: f64,
    #[serde(skip)]
    pub eta_secs: Option<u64>,
    pub supports_resume: bool,
    #[serde(default)]
    pub retry_attempts: u32,
    #[serde(default)]
    pub max_speed_mbps: Option<f64>,
    pub status: DownloadStatus,
    #[serde(skip)]
    pub logs: VecDeque<String>,
    #[serde(skip)]
    pub show_logs: bool,
}

impl DownloadItem {
    pub fn dest_path(&self) -> PathBuf {
        self.dest_dir.join(&self.filename)
    }

    pub fn progress_fraction(&self) -> f32 {
        match self.total_bytes {
            Some(total) if total > 0 => {
                (self.downloaded_bytes as f64 / total as f64).clamp(0.0, 1.0) as f32
            }
            _ if matches!(self.status, DownloadStatus::Completed) => 1.0,
            _ => 0.0,
        }
    }

    pub fn push_log(&mut self, line: String) {
        if self.logs.len() >= MAX_LOG_LINES {
            self.logs.pop_front();
        }
        self.logs.push_back(line);
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub mode: ExecutionMode,
    pub max_parallel: usize,
    pub default_dir: PathBuf,
    pub retry_delay_secs: u64,
    pub timeout_secs: u64,
    pub auto_resume_on_start: bool,
    #[serde(default)]
    pub language: Language,
    #[serde(default)]
    pub theme: ThemeMode,
}

impl Default for AppSettings {
    fn default() -> Self {
        let default_dir = dirs::download_dir()
            .or_else(dirs::home_dir)
            .unwrap_or_else(|| PathBuf::from("."));
        Self {
            mode: ExecutionMode::Serial,
            max_parallel: 2,
            default_dir,
            retry_delay_secs: 15,
            timeout_secs: 30,
            auto_resume_on_start: true,
            language: Language::En,
            theme: ThemeMode::Light,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersistedState {
    pub next_id: u64,
    pub settings: AppSettings,
    pub items: Vec<DownloadItem>,
}

impl Default for PersistedState {
    fn default() -> Self {
        Self {
            next_id: 1,
            settings: AppSettings::default(),
            items: Vec::new(),
        }
    }
}

pub fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    const TB: f64 = GB * 1024.0;

    let b = bytes as f64;
    if b >= TB {
        format!("{:.2} TB", b / TB)
    } else if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.2} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{} B", bytes)
    }
}

pub fn format_speed(bps: f64) -> String {
    if bps <= 1.0 {
        return "0 B/s".to_string();
    }
    format!("{}/s", format_bytes(bps as u64))
}

/// Normalizes a user-entered MB/s limit: values below 0.05 mean unlimited (`None`),
/// otherwise clamped to `[0.1, 1000.0]` rounded to 0.1 MB/s.
pub fn normalize_speed_limit_mbps(val: f64) -> Option<f64> {
    if !val.is_finite() || val < 0.05 {
        None
    } else {
        let clamped = val.clamp(0.1, 1000.0);
        Some((clamped * 10.0).round() / 10.0)
    }
}

/// Converts an optional MB/s speed limit to integer KiB/s for `wget --limit-rate=<N>k`.
pub fn speed_limit_to_kib(mbps: Option<f64>) -> Option<u64> {
    let v = mbps.and_then(normalize_speed_limit_mbps)?;
    Some(((v * 1024.0).round() as u64).max(1))
}

pub fn format_speed_limit_mbps(mbps: f64) -> String {
    if (mbps - mbps.round()).abs() < 0.05 {
        format!("{:.0} MB/s", mbps)
    } else {
        format!("{:.1} MB/s", mbps)
    }
}

pub fn format_duration(secs: u64) -> String {
    if secs < 60 {
        format!("{}s", secs)
    } else if secs < 3600 {
        format!("{}m {:02}s", secs / 60, secs % 60)
    } else {
        let h = secs / 3600;
        let m = (secs % 3600) / 60;
        let s = secs % 60;
        format!("{}h {:02}m {:02}s", h, m, s)
    }
}
