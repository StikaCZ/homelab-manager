//! "Update the app": rebuild from the project folder with install.sh, which
//! replaces the launcher's copy, then restart into the new version.
//!
//! Runs only the project's own install.sh (path fixed at build time), on this PC.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::SystemTime;

use serde::Serialize;

static RUNNING: AtomicBool = AtomicBool::new(false);

fn project_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap_or(Path::new(".")).to_path_buf()
}

fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default()
}

fn launcher_bin() -> PathBuf {
    home().join(".local/bin/homelab-manager")
}

fn log_path() -> PathBuf {
    home().join(".cache/homelab-manager/update.log")
}

fn mtime(p: &Path) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

/// Newest change to the app's source files.
fn newest_source(dir: &Path) -> Option<SystemTime> {
    let mut newest = None;
    let mut stack = vec![dir.join("src"), dir.join("src-tauri/src")];
    for f in ["package.json", "index.html", "src-tauri/Cargo.toml", "src-tauri/tauri.conf.json"] {
        newest = newest.max(mtime(&dir.join(f)));
    }
    while let Some(d) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&d) else { continue };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                newest = newest.max(mtime(&p));
            }
        }
    }
    newest
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppUpdateInfo {
    /// The project folder (with install.sh) is still there.
    can_update: bool,
    /// This window is the launcher's copy (so a restart opens the new one).
    from_launcher: bool,
    /// Source files changed since the launcher's copy was built.
    newer_code: bool,
    /// Unix seconds when the launcher's copy was built, if installed.
    installed_at: Option<u64>,
    project: String,
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub fn app_update_info() -> AppUpdateInfo {
    let dir = project_dir();
    let bin = launcher_bin();
    let installed = mtime(&bin);
    let exe = std::env::current_exe().ok().and_then(|p| p.canonicalize().ok());
    AppUpdateInfo {
        can_update: dir.join("install.sh").is_file(),
        from_launcher: exe.is_some() && exe == bin.canonicalize().ok(),
        newer_code: match (installed, newest_source(&dir)) {
            (Some(i), Some(s)) => s > i,
            (None, _) => true,
            _ => false,
        },
        installed_at: installed.and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok()).map(|d| d.as_secs()),
        project: dir.to_string_lossy().into_owned(),
    }
}

/// Build and install. Takes a few minutes; returns the log tail on failure.
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn app_update() -> Result<String, String> {
    if RUNNING.swap(true, Ordering::SeqCst) {
        return Err("An update is already running.".into());
    }
    let result = tokio::task::spawn_blocking(|| {
        let dir = project_dir();
        let script = dir.join("install.sh");
        if !script.is_file() {
            return Err(format!("Couldn't find {}. Was the project folder moved?", script.display()));
        }
        let log = log_path();
        if let Some(p) = log.parent() {
            let _ = std::fs::create_dir_all(p);
        }
        let out = std::fs::File::create(&log).map_err(|e| format!("Couldn't write {}: {e}", log.display()))?;
        let err = out.try_clone().map_err(|e| e.to_string())?;
        // A login shell, so the PATH from ~/.profile (npm, cargo) is there.
        let status = Command::new("bash")
            .arg("-l")
            .arg(&script)
            .current_dir(&dir)
            .stdin(std::process::Stdio::null())
            .stdout(out)
            .stderr(err)
            .status()
            .map_err(|e| format!("Couldn't run install.sh: {e}"))?;
        if status.success() {
            Ok("Updated. Restart the app to use the new version.".to_string())
        } else {
            let text = std::fs::read_to_string(&log).unwrap_or_default();
            let tail: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
            let tail = tail[tail.len().saturating_sub(12)..].join("\n");
            Err(format!("The build failed. Last lines (full log in {}):\n{tail}", log.display()))
        }
    })
    .await
    .map_err(|e| format!("Internal error: {e}"))?;
    RUNNING.store(false, Ordering::SeqCst);
    result
}

/// Open the newly installed version in place of this one.
#[cfg(feature = "desktop")]
#[tauri::command]
pub fn app_restart(app: tauri::AppHandle) {
    let bin = launcher_bin();
    if bin.is_file() && Command::new(&bin).spawn().is_ok() {
        app.exit(0);
    } else {
        app.restart();
    }
}
