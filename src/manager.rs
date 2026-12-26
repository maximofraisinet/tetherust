use crate::logger;
use crate::model::{
    AppSettings, DownloadItem, DownloadStatus, ExecutionMode, PersistedState, ValidationResult,
    format_speed_limit_mbps, normalize_speed_limit_mbps, now_epoch_ms, speed_limit_to_kib,
};
use crate::storage::{load_state, save_state};
use crate::validator::{check_wget_available, sanitize_filename, validate_url};
use crate::wget_runner::{WorkerEvent, WorkerHandle, spawn_wget_worker};
use std::collections::{HashMap, VecDeque};
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;

#[derive(Debug, Clone)]
pub enum ValidationState {
    Idle,
    Checking(String),
    Ready(ValidationResult),
    Error { url: String, message: String },
}

pub struct InnerState {
    pub next_id: u64,
    pub settings: AppSettings,
    pub items: Vec<DownloadItem>,
    pub validation: ValidationState,
    pub wget_version: Result<String, String>,
    pub dirty: bool,
    pub last_notice: Option<String>,
}

pub struct DownloadManager {
    pub state: Arc<Mutex<InnerState>>,
    workers: Arc<Mutex<HashMap<u64, WorkerHandle>>>,
}

impl DownloadManager {
    pub fn new() -> Self {
        let persisted = load_state();
        let wget_version = check_wget_available();
        match &wget_version {
            Ok(ver) => logger::info(
                "manager",
                &format!("Loaded {} queued item(s); detected {ver}", persisted.items.len()),
            ),
            Err(err) => logger::error("manager", &format!("wget check failed: {err}")),
        }

        let inner = InnerState {
            next_id: persisted.next_id.max(1),
            settings: persisted.settings,
            items: persisted.items,
            validation: ValidationState::Idle,
            wget_version,
            dirty: false,
            last_notice: None,
        };

        Self {
            state: Arc::new(Mutex::new(inner)),
            workers: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn start_validation(&self, url: String) {
        let timeout_secs = {
            let mut st = self.state.lock().unwrap();
            st.validation = ValidationState::Checking(url.clone());
            st.settings.timeout_secs
        };

        let state_arc = Arc::clone(&self.state);
        logger::info("validator", &format!("Validating URL: {url}"));
        thread::spawn(move || {
            let res = validate_url(&url, timeout_secs);
            let mut st = state_arc.lock().unwrap();
            st.validation = match res {
                Ok(info) => {
                    logger::info(
                        "validator",
                        &format!(
                            "Validated '{}' (bytes={:?}, resume={}, http={:?})",
                            info.filename, info.total_bytes, info.supports_resume, info.http_status
                        ),
                    );
                    ValidationState::Ready(info)
                }
                Err(message) => {
                    logger::error("validator", &format!("Validation failed for {url}: {message}"));
                    ValidationState::Error { url, message }
                }
            };
        });
    }

    pub fn clear_validation(&self) {
        let mut st = self.state.lock().unwrap();
        st.validation = ValidationState::Idle;
    }

    #[allow(clippy::too_many_arguments)]
    pub fn add_confirmed_download(
        &self,
        url: String,
        filename: String,
        dest_dir: PathBuf,
        total_bytes: Option<u64>,
        supports_resume: bool,
        insert_at_top: bool,
        max_speed_mbps: Option<f64>,
    ) {
        let clean_name = sanitize_filename(&filename);
        let existing_bytes = fs::metadata(dest_dir.join(&clean_name))
            .map(|m| m.len())
            .unwrap_or(0);

        let mut st = self.state.lock().unwrap();
        let id = st.next_id;
        st.next_id += 1;

        let item = DownloadItem {
            id,
            url,
            filename: clean_name,
            dest_dir,
            total_bytes,
            downloaded_bytes: existing_bytes,
            speed_bps: 0.0,
            eta_secs: None,
            supports_resume,
            retry_attempts: 0,
            max_speed_mbps: max_speed_mbps.and_then(normalize_speed_limit_mbps),
            status: DownloadStatus::Queued,
            logs: VecDeque::new(),
            show_logs: false,
        };

        logger::info(
            "manager",
            &format!(
                "Added download #{id} '{}' -> {} (bytes={:?}, limit={:?} MB/s, top={})",
                item.filename,
                item.dest_dir.display(),
                item.total_bytes,
                item.max_speed_mbps,
                insert_at_top
            ),
        );

        if insert_at_top {
            st.items.insert(0, item);
        } else {
            st.items.push(item);
        }
        st.validation = ValidationState::Idle;
        st.dirty = true;
    }

    pub fn tick(&self) {
        let now = now_epoch_ms();
        let mut to_launch: Vec<(u64, String, PathBuf, Option<u64>, u64, Option<u64>)> = Vec::new();
        let mut should_save = false;

        {
            let mut st_guard = self.state.lock().unwrap();
            let st = &mut *st_guard;
            if st.wget_version.is_err() {
                return;
            }

            // Promote expired retry timers back to Queued.
            for item in &mut st.items {
                if let DownloadStatus::WaitingRetry {
                    next_retry_epoch_ms,
                    ..
                } = item.status
                {
                    if now >= next_retry_epoch_ms {
                        item.status = DownloadStatus::Queued;
                        st.dirty = true;
                    }
                }
            }

            let max_slots = match st.settings.mode {
                ExecutionMode::Serial => 1,
                ExecutionMode::Parallel => st.settings.max_parallel.clamp(1, 8),
            };

            let active_count = st.items.iter().filter(|i| i.status.is_active()).count();
            if active_count < max_slots {
                let mut available = max_slots - active_count;
                let timeout = st.settings.timeout_secs;
                for item in &mut st.items {
                    if available == 0 {
                        break;
                    }
                    if matches!(item.status, DownloadStatus::Queued) {
                        item.status = DownloadStatus::Downloading;
                        item.speed_bps = 0.0;
                        item.eta_secs = None;
                        to_launch.push((
                            item.id,
                            item.url.clone(),
                            item.dest_path(),
                            item.total_bytes,
                            timeout,
                            speed_limit_to_kib(item.max_speed_mbps),
                        ));
                        available -= 1;
                        st.dirty = true;
                    }
                }
            }

            if st.dirty {
                st.dirty = false;
                should_save = true;
            }
        }

        for (id, url, dest_path, known_total, timeout, max_speed_kib) in to_launch {
            self.launch_worker(id, url, dest_path, known_total, timeout, max_speed_kib);
        }

        if should_save {
            self.persist_now();
        }
    }

    fn launch_worker(
        &self,
        id: u64,
        url: String,
        dest_path: PathBuf,
        known_total: Option<u64>,
        timeout: u64,
        max_speed_kib: Option<u64>,
    ) {
        let state_arc = Arc::clone(&self.state);
        let workers_arc = Arc::clone(&self.workers);

        let handle = spawn_wget_worker(
            url,
            dest_path,
            known_total,
            timeout,
            max_speed_kib,
            move |event| {
            let mut st_guard = state_arc.lock().unwrap();
            let st = &mut *st_guard;
            let retry_delay_ms = st.settings.retry_delay_secs.max(3) * 1000;

            let mut remove_worker = false;
            if let Some(item) = st.items.iter_mut().find(|i| i.id == id) {
                match event {
                    WorkerEvent::Log(line) => {
                        if !logger::is_wget_progress_dot_line(&line) {
                            logger::info(&format!("download#{id}"), &line);
                        }
                        item.push_log(line);
                    }
                    WorkerEvent::Progress {
                        downloaded_bytes,
                        total_bytes,
                        speed_bps,
                        eta_secs,
                    } => {
                        item.downloaded_bytes = downloaded_bytes;
                        if item.total_bytes.is_none() && total_bytes.is_some() {
                            item.total_bytes = total_bytes;
                            st.dirty = true;
                        }
                        item.speed_bps = speed_bps;
                        item.eta_secs = eta_secs;
                    }
                    WorkerEvent::Completed { final_bytes } => {
                        logger::info(
                            &format!("download#{id}"),
                            &format!("Completed '{}' ({final_bytes} bytes)", item.filename),
                        );
                        item.downloaded_bytes = final_bytes;
                        if item.total_bytes.is_none() {
                            item.total_bytes = Some(final_bytes);
                        }
                        item.speed_bps = 0.0;
                        item.eta_secs = None;
                        item.retry_attempts = 0;
                        item.status = DownloadStatus::Completed;
                        st.dirty = true;
                        remove_worker = true;
                    }
                    WorkerEvent::Stopped => {
                        item.speed_bps = 0.0;
                        item.eta_secs = None;
                        if matches!(item.status, DownloadStatus::Downloading) {
                            item.status = DownloadStatus::Paused;
                            st.dirty = true;
                        }
                        remove_worker = true;
                    }
                    WorkerEvent::NetworkError { reason } => {
                        item.speed_bps = 0.0;
                        item.eta_secs = None;
                        item.retry_attempts = item.retry_attempts.saturating_add(1);
                        logger::warn(
                            &format!("download#{id}"),
                            &format!(
                                "Interrupted '{}' (attempt #{}, retry in {}s): {reason}",
                                item.filename,
                                item.retry_attempts,
                                retry_delay_ms / 1000
                            ),
                        );
                        let retry_at = now_epoch_ms().saturating_add(retry_delay_ms);
                        item.status = DownloadStatus::WaitingRetry {
                            attempt: item.retry_attempts,
                            next_retry_epoch_ms: retry_at,
                            last_error: reason,
                        };
                        st.dirty = true;
                        remove_worker = true;
                    }
                }
            } else {
                remove_worker = true;
            }
            drop(st_guard);
            if remove_worker {
                workers_arc.lock().unwrap().remove(&id);
            }
        });

        self.workers.lock().unwrap().insert(id, handle);
    }

    pub fn pause_item(&self, id: u64) {
        if let Some(worker) = self.workers.lock().unwrap().remove(&id) {
            worker.stop();
        }
        let mut st = self.state.lock().unwrap();
        if let Some(item) = st.items.iter_mut().find(|i| i.id == id) {
            if !item.status.is_finished() {
                item.status = DownloadStatus::Paused;
                item.speed_bps = 0.0;
                item.eta_secs = None;
                st.dirty = true;
            }
        }
    }

    pub fn resume_item(&self, id: u64) {
        let mut st = self.state.lock().unwrap();
        if let Some(item) = st.items.iter_mut().find(|i| i.id == id) {
            if !item.status.is_active() && !item.status.is_finished() {
                item.retry_attempts = 0;
                item.status = DownloadStatus::Queued;
                st.dirty = true;
            }
        }
    }

    pub fn pause_all(&self) {
        let handles: Vec<WorkerHandle> = {
            let mut map = self.workers.lock().unwrap();
            map.drain().map(|(_, h)| h).collect()
        };
        for h in handles {
            h.stop();
        }
        let mut st = self.state.lock().unwrap();
        for item in &mut st.items {
            if !item.status.is_finished() {
                item.status = DownloadStatus::Paused;
                item.speed_bps = 0.0;
                item.eta_secs = None;
            }
        }
        st.dirty = true;
    }

    pub fn resume_all(&self) {
        let mut st = self.state.lock().unwrap();
        for item in &mut st.items {
            if matches!(
                item.status,
                DownloadStatus::Paused
                    | DownloadStatus::Failed { .. }
                    | DownloadStatus::WaitingRetry { .. }
            ) {
                item.status = DownloadStatus::Queued;
            }
        }
        st.dirty = true;
    }

    pub fn remove_item(&self, id: u64, delete_file: bool) {
        if let Some(worker) = self.workers.lock().unwrap().remove(&id) {
            worker.stop();
        }
        let removed_path = {
            let mut st = self.state.lock().unwrap();
            let pos = st.items.iter().position(|i| i.id == id);
            if let Some(idx) = pos {
                let item = st.items.remove(idx);
                st.dirty = true;
                Some(item.dest_path())
            } else {
                None
            }
        };

        if delete_file {
            if let Some(path) = removed_path {
                let _ = fs::remove_file(path);
            }
        }
    }

    pub fn clear_completed(&self) {
        let mut st = self.state.lock().unwrap();
        let before = st.items.len();
        st.items.retain(|i| !i.status.is_finished());
        if st.items.len() != before {
            st.dirty = true;
        }
    }

    pub fn move_item(&self, id: u64, direction: MoveDir) {
        let mut st = self.state.lock().unwrap();
        let Some(idx) = st.items.iter().position(|i| i.id == id) else {
            return;
        };
        match direction {
            MoveDir::Up if idx > 0 => {
                st.items.swap(idx, idx - 1);
                st.dirty = true;
            }
            MoveDir::Down if idx + 1 < st.items.len() => {
                st.items.swap(idx, idx + 1);
                st.dirty = true;
            }
            MoveDir::Top if idx > 0 => {
                let item = st.items.remove(idx);
                st.items.insert(0, item);
                st.dirty = true;
            }
            _ => {}
        }
    }

    pub fn toggle_logs(&self, id: u64) {
        let mut st = self.state.lock().unwrap();
        if let Some(item) = st.items.iter_mut().find(|i| i.id == id) {
            item.show_logs = !item.show_logs;
        }
    }

    /// Updates a download's per-item speed cap (in MB/s, `None` = unlimited).
    /// If the download is currently active, seamlessly restarts `wget -c` with the new rate.
    pub fn set_item_speed_limit(&self, id: u64, limit_mbps: Option<f64>) {
        let normalized = limit_mbps.and_then(normalize_speed_limit_mbps);
        let new_kib = speed_limit_to_kib(normalized);

        let restart_info: Option<(String, PathBuf, Option<u64>, u64)> = {
            let mut st = self.state.lock().unwrap();
            let timeout = st.settings.timeout_secs;
            let Some(item) = st.items.iter_mut().find(|i| i.id == id) else {
                return;
            };
            if speed_limit_to_kib(item.max_speed_mbps) == new_kib {
                return;
            }
            item.max_speed_mbps = normalized;
            let was_active = item.status.is_active();
            let info = if was_active {
                let desc = normalized
                    .map(format_speed_limit_mbps)
                    .unwrap_or_else(|| "unlimited".to_string());
                item.push_log(format!(
                    "[tetherust] Speed limit updated to {desc} — resuming wget -c with new rate."
                ));
                item.speed_bps = 0.0;
                item.eta_secs = None;
                Some((
                    item.url.clone(),
                    item.dest_path(),
                    item.total_bytes,
                    timeout,
                ))
            } else {
                None
            };
            st.dirty = true;
            info
        };

        if let Some((url, dest_path, known_total, timeout)) = restart_info {
            if let Some(old_worker) = self.workers.lock().unwrap().remove(&id) {
                old_worker.stop_silently();
            }
            self.launch_worker(id, url, dest_path, known_total, timeout, new_kib);
        }
    }

    pub fn update_settings<F: FnOnce(&mut AppSettings)>(&self, f: F) {
        let mut st = self.state.lock().unwrap();
        f(&mut st.settings);
        st.dirty = true;
    }

    pub fn persist_now(&self) {
        let snapshot = {
            let st = self.state.lock().unwrap();
            PersistedState {
                next_id: st.next_id,
                settings: st.settings.clone(),
                items: st.items.clone(),
            }
        };
        if let Err(e) = save_state(&snapshot) {
            logger::error("storage", &e);
            if let Ok(mut st) = self.state.lock() {
                st.last_notice = Some(e);
            }
        }
    }

    pub fn shutdown(&self) {
        logger::info("app", "Shutting down tetherust");
        // Persist BEFORE stopping workers so active items are recorded as Downloading
        // and automatically resumed on next startup if auto_resume_on_start is enabled.
        self.persist_now();
        let handles: Vec<WorkerHandle> = {
            let mut map = self.workers.lock().unwrap();
            map.drain().map(|(_, h)| h).collect()
        };
        for h in handles {
            h.stop();
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum MoveDir {
    Up,
    Down,
    Top,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dummy_item(id: u64, status: DownloadStatus) -> DownloadItem {
        DownloadItem {
            id,
            url: format!("https://example.com/{id}.bin"),
            filename: format!("{id}.bin"),
            dest_dir: PathBuf::from("/tmp"),
            total_bytes: Some(1000),
            downloaded_bytes: 0,
            speed_bps: 0.0,
            eta_secs: None,
            supports_resume: true,
            retry_attempts: 0,
            max_speed_mbps: None,
            status,
            logs: VecDeque::new(),
            show_logs: false,
        }
    }

    #[test]
    fn queue_reordering_works_accurately() {
        let mgr = DownloadManager {
            state: Arc::new(Mutex::new(InnerState {
                next_id: 4,
                settings: AppSettings::default(),
                items: vec![
                    dummy_item(1, DownloadStatus::Queued),
                    dummy_item(2, DownloadStatus::Queued),
                    dummy_item(3, DownloadStatus::Queued),
                ],
                validation: ValidationState::Idle,
                wget_version: Ok("GNU Wget".into()),
                dirty: false,
                last_notice: None,
            })),
            workers: Arc::new(Mutex::new(HashMap::new())),
        };

        mgr.move_item(3, MoveDir::Top);
        let ids: Vec<u64> = mgr.state.lock().unwrap().items.iter().map(|i| i.id).collect();
        assert_eq!(ids, vec![3, 1, 2]);

        mgr.move_item(3, MoveDir::Down);
        let ids: Vec<u64> = mgr.state.lock().unwrap().items.iter().map(|i| i.id).collect();
        assert_eq!(ids, vec![1, 3, 2]);

        mgr.move_item(2, MoveDir::Up);
        let ids: Vec<u64> = mgr.state.lock().unwrap().items.iter().map(|i| i.id).collect();
        assert_eq!(ids, vec![1, 2, 3]);
    }

    #[test]
    fn per_item_speed_limit_normalizes_and_updates() {
        assert_eq!(normalize_speed_limit_mbps(0.0), None);
        assert_eq!(normalize_speed_limit_mbps(-3.0), None);
        assert_eq!(normalize_speed_limit_mbps(2.54), Some(2.5));
        assert_eq!(speed_limit_to_kib(Some(2.5)), Some(2560));
        assert_eq!(speed_limit_to_kib(None), None);

        let mgr = DownloadManager {
            state: Arc::new(Mutex::new(InnerState {
                next_id: 2,
                settings: AppSettings::default(),
                items: vec![dummy_item(1, DownloadStatus::Paused)],
                validation: ValidationState::Idle,
                wget_version: Ok("GNU Wget".into()),
                dirty: false,
                last_notice: None,
            })),
            workers: Arc::new(Mutex::new(HashMap::new())),
        };

        mgr.set_item_speed_limit(1, Some(3.5));
        assert_eq!(mgr.state.lock().unwrap().items[0].max_speed_mbps, Some(3.5));

        mgr.set_item_speed_limit(1, Some(0.0));
        assert_eq!(mgr.state.lock().unwrap().items[0].max_speed_mbps, None);
    }
}
