use crate::logger;
use crate::model::{DownloadStatus, PersistedState};
use std::fs;
use std::path::PathBuf;

pub fn state_file_path() -> PathBuf {
    let base = dirs::data_local_dir()
        .or_else(dirs::config_dir)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("tetherust").join("state.json")
}

pub fn load_state() -> PersistedState {
    let path = state_file_path();
    let Ok(raw) = fs::read_to_string(&path) else {
        return PersistedState::default();
    };
    let mut state: PersistedState = match serde_json::from_str(&raw) {
        Ok(parsed) => parsed,
        Err(e) => {
            logger::error(
                "storage",
                &format!(
                    "Failed to parse state file {}: {e}; falling back to defaults",
                    path.display()
                ),
            );
            return PersistedState::default();
        }
    };

    for item in &mut state.items {
        if let Ok(meta) = fs::metadata(item.dest_path()) {
            item.downloaded_bytes = meta.len();
        } else if !matches!(item.status, DownloadStatus::Completed) {
            item.downloaded_bytes = 0;
        }

        match item.status {
            DownloadStatus::Downloading | DownloadStatus::WaitingRetry { .. } => {
                if state.settings.auto_resume_on_start {
                    item.status = DownloadStatus::Queued;
                } else {
                    item.status = DownloadStatus::Paused;
                }
            }
            _ => {}
        }
    }

    state
}

pub fn save_state(state: &PersistedState) -> Result<(), String> {
    let path = state_file_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed to create state dir: {e}"))?;
    }

    let tmp_path = path.with_extension("json.tmp");
    let json = serde_json::to_string_pretty(state)
        .map_err(|e| format!("Failed to serialize state: {e}"))?;

    fs::write(&tmp_path, json).map_err(|e| format!("Failed to write temp state: {e}"))?;
    fs::rename(&tmp_path, &path).map_err(|e| format!("Failed to persist state: {e}"))?;
    Ok(())
}
