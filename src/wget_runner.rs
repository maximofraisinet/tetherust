use crate::validator::parse_wget_length_line;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub enum WorkerEvent {
    Log(String),
    Progress {
        downloaded_bytes: u64,
        total_bytes: Option<u64>,
        speed_bps: f64,
        eta_secs: Option<u64>,
    },
    Completed {
        final_bytes: u64,
    },
    Stopped,
    NetworkError {
        reason: String,
    },
}

pub struct WorkerHandle {
    stop_flag: Arc<AtomicBool>,
    silent_flag: Arc<AtomicBool>,
}

impl WorkerHandle {
    pub fn stop(&self) {
        self.stop_flag.store(true, Ordering::SeqCst);
    }

    /// Stops the worker without emitting `WorkerEvent::Stopped` (used when
    /// seamlessly restarting `wget -c` with an updated `--limit-rate`).
    pub fn stop_silently(&self) {
        self.silent_flag.store(true, Ordering::SeqCst);
        self.stop_flag.store(true, Ordering::SeqCst);
    }
}

pub fn spawn_wget_worker<F>(
    url: String,
    dest_path: PathBuf,
    known_total: Option<u64>,
    timeout_secs: u64,
    max_speed_kib: Option<u64>,
    on_event: F,
) -> WorkerHandle
where
    F: Fn(WorkerEvent) + Send + Sync + 'static,
{
    let stop_flag = Arc::new(AtomicBool::new(false));
    let silent_flag = Arc::new(AtomicBool::new(false));
    let stop_clone = Arc::clone(&stop_flag);
    let silent_clone = Arc::clone(&silent_flag);
    let cb = Arc::new(on_event);

    thread::spawn(move || {
        if let Some(parent) = dest_path.parent() {
            if let Err(e) = fs::create_dir_all(parent) {
                cb(WorkerEvent::NetworkError {
                    reason: format!("Cannot create destination directory: {e}"),
                });
                return;
            }
        }

        if let Some(kib) = max_speed_kib {
            cb(WorkerEvent::Log(format!(
                "[tetherust] Starting wget -c (limit: {:.1} MB/s) -> {}",
                kib as f64 / 1024.0,
                dest_path.display()
            )));
        } else {
            cb(WorkerEvent::Log(format!(
                "[tetherust] Starting wget -c -> {}",
                dest_path.display()
            )));
        }

        let mut cmd = Command::new("wget");
        cmd.env("LC_ALL", "C")
            .arg("-c")
            .arg("--tries=1")
            .arg(format!("--timeout={}", timeout_secs.clamp(5, 120)))
            .arg(format!("--connect-timeout={}", timeout_secs.clamp(5, 60)))
            .arg(format!("--read-timeout={}", timeout_secs.clamp(5, 120)))
            .arg("--progress=dot:mega");
        if let Some(kib) = max_speed_kib {
            cmd.arg(format!("--limit-rate={kib}k"));
        }
        cmd.arg("-O")
            .arg(&dest_path)
            .arg("--")
            .arg(&url)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());

        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                cb(WorkerEvent::NetworkError {
                    reason: format!("Failed to spawn wget: {e}"),
                });
                return;
            }
        };

        let discovered_total = Arc::new(std::sync::Mutex::new(known_total));
        let last_err_line = Arc::new(std::sync::Mutex::new(String::new()));

        if let Some(stderr) = child.stderr.take() {
            let cb_log = Arc::clone(&cb);
            let total_ref = Arc::clone(&discovered_total);
            let err_ref = Arc::clone(&last_err_line);

            thread::spawn(move || {
                let mut reader = BufReader::new(stderr);
                let mut line = String::new();
                loop {
                    line.clear();
                    match reader.read_line(&mut line) {
                        Ok(0) => break,
                        Ok(_) => {
                            let clean = line.trim_end_matches(['\r', '\n']).to_string();
                            if clean.trim().is_empty() {
                                continue;
                            }
                            if let Some(len) = parse_wget_length_line(clean.trim()) {
                                if let Ok(mut guard) = total_ref.lock() {
                                    if guard.is_none() {
                                        *guard = Some(len);
                                    }
                                }
                            }
                            if !clean.trim_start().starts_with(|c: char| c.is_ascii_digit()) {
                                if let Ok(mut guard) = err_ref.lock() {
                                    *guard = clean.trim().to_string();
                                }
                            }
                            cb_log(WorkerEvent::Log(clean));
                        }
                        Err(_) => break,
                    }
                }
            });
        }

        let mut last_bytes = fs::metadata(&dest_path).map(|m| m.len()).unwrap_or(0);
        let mut last_sample = Instant::now();
        let mut smoothed_speed = 0.0_f64;

        loop {
            if stop_clone.load(Ordering::SeqCst) {
                let _ = child.kill();
                let _ = child.wait();
                if !silent_clone.load(Ordering::SeqCst) {
                    cb(WorkerEvent::Log("[tetherust] Stopped by user.".to_string()));
                    cb(WorkerEvent::Stopped);
                }
                return;
            }

            let now = Instant::now();
            let elapsed = now.duration_since(last_sample).as_secs_f64();
            if elapsed >= 0.4 {
                let cur_bytes = fs::metadata(&dest_path).map(|m| m.len()).unwrap_or(last_bytes);
                let delta = cur_bytes.saturating_sub(last_bytes) as f64;
                let instant_bps = delta / elapsed;
                if smoothed_speed <= 0.1 {
                    smoothed_speed = instant_bps;
                } else {
                    smoothed_speed = smoothed_speed * 0.65 + instant_bps * 0.35;
                }
                last_bytes = cur_bytes;
                last_sample = now;

                let total_bytes = discovered_total.lock().ok().and_then(|g| *g);
                let eta_secs = match (total_bytes, smoothed_speed > 10.0) {
                    (Some(total), true) if total > cur_bytes => {
                        Some(((total - cur_bytes) as f64 / smoothed_speed) as u64)
                    }
                    _ => None,
                };

                if !silent_clone.load(Ordering::SeqCst) {
                    cb(WorkerEvent::Progress {
                        downloaded_bytes: cur_bytes,
                        total_bytes,
                        speed_bps: smoothed_speed,
                        eta_secs,
                    });
                }
            }

            match child.try_wait() {
                Ok(Some(status)) => {
                    if stop_clone.load(Ordering::SeqCst) {
                        if !silent_clone.load(Ordering::SeqCst) {
                            cb(WorkerEvent::Stopped);
                        }
                        return;
                    }
                    let final_bytes = fs::metadata(&dest_path).map(|m| m.len()).unwrap_or(last_bytes);
                    if status.success() {
                        cb(WorkerEvent::Log(format!(
                            "[tetherust] Completed ({} bytes).",
                            final_bytes
                        )));
                        cb(WorkerEvent::Completed { final_bytes });
                    } else {
                        let code = status
                            .code()
                            .map(|c| format!("exit code {c}"))
                            .unwrap_or_else(|| "terminated by signal".to_string());
                        let last_msg = last_err_line
                            .lock()
                            .ok()
                            .map(|g| g.clone())
                            .unwrap_or_default();
                        let reason = if last_msg.is_empty() {
                            format!("wget failed ({code})")
                        } else {
                            format!("{last_msg} ({code})")
                        };
                        cb(WorkerEvent::Log(format!("[tetherust] Interrupted: {reason}")));
                        cb(WorkerEvent::NetworkError { reason });
                    }
                    return;
                }
                Ok(None) => {
                    thread::sleep(Duration::from_millis(150));
                }
                Err(e) => {
                    cb(WorkerEvent::NetworkError {
                        reason: format!("Process monitor error: {e}"),
                    });
                    return;
                }
            }
        }
    });

    WorkerHandle {
        stop_flag,
        silent_flag,
    }
}
