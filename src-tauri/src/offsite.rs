//! A second copy of the server's backups, on this PC.
//!
//! Pulls /opt/homelab/backups/ from the server with `rsync` over the same SSH
//! connection the app already uses. Only new files are transferred, and nothing
//! is ever deleted here, so this PC keeps a longer history than the server
//! (which keeps the 7 newest per service). The result of each copy is written
//! to `<dest>/.last-copy.json`; settings live in
//! ~/.config/homelab-manager/settings.json.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};

use crate::ssh;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LastCopy {
    /// Unix seconds.
    time: u64,
    ok: bool,
    files: u64,
    bytes: u64,
    error: Option<String>,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct OffsiteStatus {
    enabled: bool,
    dest: String,
    last_copy: Option<LastCopy>,
    stored_bytes: u64,
    stored_files: u64,
}

use crate::settings::{self, home, Settings};

fn load_settings() -> Settings {
    settings::load()
}
fn save_settings(s: &Settings) -> Result<(), String> {
    settings::save(s)
}
fn dest_of(s: &Settings) -> PathBuf {
    s.offsite_dest.as_ref().map(PathBuf::from).unwrap_or_else(|| home().join("HomelabBackups"))
}

/// Total size and number of backup archives under `dir`.
fn tally(dir: &Path) -> (u64, u64) {
    let mut bytes = 0;
    let mut files = 0;
    if let Ok(entries) = std::fs::read_dir(dir) {
        for e in entries.flatten() {
            let Ok(meta) = e.metadata() else { continue };
            if meta.is_dir() {
                let (b, f) = tally(&e.path());
                bytes += b;
                files += f;
            } else if e.file_name().to_string_lossy().ends_with(".tar.gz") {
                bytes += meta.len();
                files += 1;
            }
        }
    }
    (bytes, files)
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub fn offsite_status() -> OffsiteStatus {
    let s = load_settings();
    let dest = dest_of(&s);
    let last_copy = std::fs::read_to_string(dest.join(".last-copy.json")).ok().and_then(|t| serde_json::from_str(&t).ok());
    let (stored_bytes, stored_files) = tally(&dest);
    OffsiteStatus { enabled: s.offsite_enabled, dest: dest.to_string_lossy().into_owned(), last_copy, stored_bytes, stored_files }
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub fn offsite_set(enabled: bool, dest: String) -> Result<(), String> {
    let dest = dest.trim();
    let p = Path::new(dest);
    if !p.is_absolute() || dest.contains("..") {
        return Err("The folder must be a full path, like /home/you/HomelabBackups.".into());
    }
    let mut s = load_settings();
    s.offsite_enabled = enabled;
    s.offsite_dest = Some(dest.to_string());
    save_settings(&s)
}

/// Copy new backups from the server now.
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn offsite_copy() -> Result<LastCopy, String> {
    let dest = dest_of(&load_settings());
    tokio::task::spawn_blocking(move || copy_blocking(&dest)).await.map_err(|e| e.to_string())?
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn copy_blocking(dest: &Path) -> Result<LastCopy, String> {
    std::fs::create_dir_all(dest).map_err(|e| format!("Couldn't create {}: {e}", dest.display()))?;
    let mut cmd = Command::new("rsync");
    if let Some(sock) = ssh::find_agent() {
        cmd.env("SSH_AUTH_SOCK", sock);
    }
    let result = cmd
        .args([
            "-a",
            "--partial",
            "--stats",
            "--exclude=*.tmp",
            "--exclude=nightly.log",
            // Gentle on the server's disk: game servers (and Chunky) keep most of it.
            // (Its disk scheduler ignores ionice, so the speed is capped instead.)
            "--bwlimit=5000",
            "--rsync-path=nice -n 19 rsync",
            "-e",
            &format!("ssh {} -o BatchMode=yes -o ConnectTimeout=10 -o ServerAliveInterval=15 -o ServerAliveCountMax=3", ssh::identity_args().iter().map(|a| format!("'{a}'")).collect::<Vec<_>>().join(" ")),
        ])
        .arg(format!("{}:/opt/homelab/backups/", ssh::host()))
        .arg(format!("{}/", dest.display()))
        .output();

    let record = match result {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => LastCopy {
            time: now(),
            ok: false,
            files: 0,
            bytes: 0,
            error: Some("rsync isn't installed on this PC. Install it with: sudo pacman -S rsync".into()),
        },
        Err(e) => LastCopy { time: now(), ok: false, files: 0, bytes: 0, error: Some(format!("Couldn't run rsync: {e}")) },
        Ok(out) => {
            let stdout = String::from_utf8_lossy(&out.stdout);
            let stderr = String::from_utf8_lossy(&out.stderr);
            let (files, bytes) = parse_stats(&stdout);
            if out.status.success() {
                LastCopy { time: now(), ok: true, files, bytes, error: None }
            } else {
                LastCopy { time: now(), ok: false, files, bytes, error: Some(explain(&stderr)) }
            }
        }
    };
    let _ = std::fs::write(dest.join(".last-copy.json"), serde_json::to_string(&record).unwrap_or_default());
    if record.ok {
        Ok(record)
    } else {
        Err(record.error.clone().unwrap_or_default())
    }
}

/// From `rsync --stats`: files transferred and their total size.
fn parse_stats(out: &str) -> (u64, u64) {
    let num = |label: &str| {
        out.lines()
            .find_map(|l| l.trim().strip_prefix(label))
            .and_then(|rest| rest.trim().split_whitespace().next())
            .map(|n| n.replace(',', "").parse().unwrap_or(0))
            .unwrap_or(0)
    };
    (num("Number of regular files transferred:"), num("Total transferred file size:"))
}

fn explain(stderr: &str) -> String {
    let s = stderr.trim();
    if s.contains("command not found") || s.contains("rsync: not found") {
        format!("rsync isn't installed on the server. Install it once with: ssh -t {} sudo apt install rsync (Fedora: dnf, Arch: pacman -S rsync)", ssh::host())
    } else if s.contains("Permission denied (publickey") {
        format!("Your SSH key isn't unlocked yet. Run `ssh {} true` in a terminal once, then try again.", ssh::host())
    } else if s.contains("No space left") {
        "This PC's disk is full.".into()
    } else if s.contains("timed out") || s.contains("No route") || s.contains("Could not resolve") {
        "Can't reach the server.".into()
    } else {
        s.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("rsync failed.").to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stats() {
        let out = "Number of files: 12 (reg: 10, dir: 2)\nNumber of regular files transferred: 3\nTotal file size: 9,000,000 bytes\nTotal transferred file size: 1,234,567 bytes\n";
        assert_eq!(parse_stats(out), (3, 1_234_567));
        assert_eq!(parse_stats(""), (0, 0));
    }

    #[test]
    fn errors() {
        assert!(explain("bash: line 1: rsync: command not found\nrsync: connection unexpectedly closed").contains("apt install rsync"));
        assert!(explain("you@x: Permission denied (publickey,password).").contains("in a terminal once"));
    }
}
