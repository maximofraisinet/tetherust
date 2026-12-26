use std::path::{Path, PathBuf};
use std::process::Command;

/// Opens a native Linux folder chooser using kdialog (KDE) or zenity (GNOME/GTK).
pub fn pick_folder_blocking(initial_dir: &Path) -> Option<PathBuf> {
    let start = initial_dir.to_string_lossy().to_string();

    if let Ok(out) = Command::new("kdialog")
        .arg("--getexistingdirectory")
        .arg(&start)
        .arg("--title")
        .arg("Select download folder")
        .output()
    {
        if out.status.success() {
            let chosen = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !chosen.is_empty() {
                return Some(PathBuf::from(chosen));
            }
        } else {
            return None;
        }
    }

    if let Ok(out) = Command::new("zenity")
        .arg("--file-selection")
        .arg("--directory")
        .arg("--title=Select download folder")
        .arg(format!("--filename={}/", start.trim_end_matches('/')))
        .output()
    {
        if out.status.success() {
            let chosen = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !chosen.is_empty() {
                return Some(PathBuf::from(chosen));
            }
        }
    }

    None
}

pub fn open_folder_in_file_manager(dir: &Path) {
    let _ = Command::new("xdg-open").arg(dir).spawn();
}
