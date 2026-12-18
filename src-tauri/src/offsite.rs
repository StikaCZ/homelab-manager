//! A second copy of the server's backups, on this PC.
//!
//! Pulls /opt/homelab/backups/ from the server with `rsync` over the same SSH
//! connection the app already uses. Only the newest [`KEEP`] backups of each
//! service are kept here (the server keeps its own 7): older ones on the server
//! are never downloaded, and older ones on this PC are deleted after a copy
//! succeeds. Only files named like `<name>-YYYYMMDD-HHMMSS.tar.gz` are ever
//! deleted. The result of each copy is written to `<dest>/.last-copy.json`;
//! settings live in ~/.config/homelab-manager/settings.json.

use std::collections::BTreeMap;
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
    /// Old backups deleted from this PC after the copy.
    #[serde(default)]
    pruned: u64,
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

/// How many backups of each service to keep on this PC.
pub const KEEP: usize = 3;

/// Splits `minecraft-20261217-040018.tar.gz` into ("minecraft", "20261217-040018").
/// Anything not named like that is never pruned.
fn archive_key(name: &str) -> Option<(&str, &str)> {
    let stem = name.strip_suffix(".tar.gz")?;
    if stem.len() < 17 || !stem.is_char_boundary(stem.len() - 15) {
        return None;
    }
    let (prefix, stamp) = stem.split_at(stem.len() - 15);
    let prefix = prefix.strip_suffix('-')?;
    let b = stamp.as_bytes();
    let ok = b.len() == 15 && b[8] == b'-' && b.iter().enumerate().all(|(i, c)| i == 8 || c.is_ascii_digit());
    (ok && !prefix.is_empty()).then_some((prefix, stamp))
}

/// Of these relative paths ("minecraft/minecraft-…tar.gz"), the ones that are
/// older than the newest `keep` of their service (same folder + same name prefix).
fn older_than_newest(paths: &[String], keep: usize) -> Vec<String> {
    let mut groups: BTreeMap<(String, String), Vec<(&str, &String)>> = BTreeMap::new();
    for p in paths {
        let (dir, name) = p.rsplit_once('/').unwrap_or(("", p.as_str()));
        if let Some((prefix, stamp)) = archive_key(name) {
            groups.entry((dir.to_string(), prefix.to_string())).or_default().push((stamp, p));
        }
    }
    let mut old = Vec::new();
    for (_, mut items) in groups {
        items.sort_by(|a, b| b.0.cmp(a.0)); // newest first
        old.extend(items.into_iter().skip(keep).map(|(_, p)| p.clone()));
    }
    old.sort();
    old
}

/// Relative paths of all files under `dest` (one folder level deep, like the server).
fn local_archives(dest: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dest) else { return out };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let Ok(meta) = e.metadata() else { continue };
        if meta.is_dir() {
            if let Ok(inner) = std::fs::read_dir(e.path()) {
                for f in inner.flatten() {
                    if f.metadata().map(|m| m.is_file()).unwrap_or(false) {
                        out.push(format!("{name}/{}", f.file_name().to_string_lossy()));
                    }
                }
            }
        } else if meta.is_file() {
            out.push(name);
        }
    }
    out
}

/// Delete backups older than the newest `keep` per service. Returns how many.
fn prune_local(dest: &Path, keep: usize) -> u64 {
    let mut n = 0;
    for rel in older_than_newest(&local_archives(dest), keep) {
        if std::fs::remove_file(dest.join(&rel)).is_ok() {
            n += 1;
        }
    }
    n
}

/// Files listed by `rsync --list-only -r` (relative paths, files only).
/// Lines look like: `-rw-r--r--  8,400,000 2026/12/17 04:00:18 minecraft/minecraft-….tar.gz`
fn parse_list(out: &str) -> Vec<String> {
    out.lines()
        .filter(|l| l.starts_with('-'))
        .filter_map(|l| {
            // Skip perms, size, date and time; the rest is the path (may contain spaces).
            let mut rest = l;
            for _ in 0..4 {
                rest = rest.trim_start();
                rest = &rest[rest.find(char::is_whitespace)?..];
            }
            let path = rest.trim_start();
            (!path.is_empty()).then(|| path.to_string())
        })
        .collect()
}

fn ssh_command() -> String {
    format!(
        "ssh {} -o BatchMode=yes -o ConnectTimeout=10 -o ServerAliveInterval=15 -o ServerAliveCountMax=3",
        ssh::identity_args().iter().map(|a| format!("'{a}'")).collect::<Vec<_>>().join(" ")
    )
}

fn rsync() -> Command {
    let mut cmd = Command::new("rsync");
    if let Some(sock) = ssh::find_agent() {
        cmd.env("SSH_AUTH_SOCK", sock);
    }
    cmd
}

/// Write an rsync exclude list naming the server backups we don't want here
/// (older than the newest KEEP), so they're never downloaded.
fn write_skip_list(dest: &Path) -> Result<PathBuf, String> {
    let out = rsync()
        .args(["--list-only", "-r", "-e", &ssh_command()])
        .arg(format!("{}:/opt/homelab/backups/", ssh::host()))
        .output()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                "rsync isn't installed on this PC. Install it with: sudo pacman -S rsync".to_string()
            } else {
                format!("Couldn't run rsync: {e}")
            }
        })?;
    if !out.status.success() {
        return Err(explain(&String::from_utf8_lossy(&out.stderr)));
    }
    let remote = parse_list(&String::from_utf8_lossy(&out.stdout));
    let skip = older_than_newest(&remote, KEEP);
    let path = dest.join(".offsite-skip");
    let text: String = skip.iter().map(|p| format!("/{p}\n")).collect();
    std::fs::write(&path, text).map_err(|e| format!("Couldn't write {}: {e}", path.display()))?;
    Ok(path)
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn copy_blocking(dest: &Path) -> Result<LastCopy, String> {
    std::fs::create_dir_all(dest).map_err(|e| format!("Couldn't create {}: {e}", dest.display()))?;
    let skip = match write_skip_list(dest) {
        Ok(p) => p,
        Err(e) => {
            let record = LastCopy { time: now(), ok: false, files: 0, bytes: 0, error: Some(e), pruned: 0 };
            let _ = std::fs::write(dest.join(".last-copy.json"), serde_json::to_string(&record).unwrap_or_default());
            return Err(record.error.unwrap_or_default());
        }
    };
    let result = rsync()
        .arg(format!("--exclude-from={}", skip.display()))
        .args([
            "-a",
            "--partial",
            "--stats",
            "--exclude=*.tmp",
            "--exclude=nightly.log",
            "--exclude=.offsite-skip",
            // Gentle on the server's disk: game servers (and Chunky) keep most of it.
            // (Its disk scheduler ignores ionice, so the speed is capped instead.)
            "--bwlimit=5000",
            "--rsync-path=nice -n 19 rsync",
            "-e",
            &ssh_command(),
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
            pruned: 0,
        },
        Err(e) => LastCopy { time: now(), ok: false, files: 0, bytes: 0, error: Some(format!("Couldn't run rsync: {e}")), pruned: 0 },
        Ok(out) => {
            let stdout = String::from_utf8_lossy(&out.stdout);
            let stderr = String::from_utf8_lossy(&out.stderr);
            let (files, bytes) = parse_stats(&stdout);
            if out.status.success() {
                // Only after a successful copy, so a failed one never costs a backup.
                let pruned = prune_local(dest, KEEP);
                LastCopy { time: now(), ok: true, files, bytes, error: None, pruned }
            } else {
                LastCopy { time: now(), ok: false, files, bytes, error: Some(explain(&stderr)), pruned: 0 }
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
    fn archive_names() {
        assert_eq!(archive_key("minecraft-20261217-040018.tar.gz"), Some(("minecraft", "20261217-040018")));
        assert_eq!(archive_key("my-app-20261217-040018.tar.gz"), Some(("my-app", "20261217-040018")));
        assert_eq!(archive_key("nightly.log"), None);
        assert_eq!(archive_key("world.tar.gz"), None);
        assert_eq!(archive_key("-20261217-040018.tar.gz"), None);
        assert_eq!(archive_key("x-2026121a-040018.tar.gz"), None);
    }

    #[test]
    fn keeps_newest_per_service() {
        let p = |s: &str| s.to_string();
        let paths = vec![
            p("minecraft/minecraft-20261214-040020.tar.gz"),
            p("minecraft/minecraft-20261217-040018.tar.gz"),
            p("minecraft/minecraft-20261215-040017.tar.gz"),
            p("minecraft/minecraft-20261216-040015.tar.gz"),
            p("minecraft/notes.txt"),
            p("terraria/terraria-20261216-040015.tar.gz"),
            // A folder holding several services prunes each one separately.
            p("premigration/minecraft-20261203-181422.tar.gz"),
            p("premigration/jellyfin-20261202-220741.tar.gz"),
        ];
        assert_eq!(older_than_newest(&paths, 3), vec![p("minecraft/minecraft-20261214-040020.tar.gz")]);
        assert_eq!(older_than_newest(&paths, 1).len(), 3);
    }

    #[test]
    fn prunes_only_backup_archives() {
        let dir = std::env::temp_dir().join(format!("offsite-test-{}-{}", std::process::id(), now()));
        let mc = dir.join("minecraft");
        std::fs::create_dir_all(&mc).unwrap();
        for d in 10..15 {
            std::fs::write(mc.join(format!("minecraft-202612{d}-040000.tar.gz")), b"x").unwrap();
        }
        std::fs::write(mc.join("keep-me.txt"), b"x").unwrap();
        std::fs::write(dir.join(".last-copy.json"), b"{}").unwrap();
        assert_eq!(prune_local(&dir, 3), 2);
        let mut left: Vec<String> = std::fs::read_dir(&mc).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        left.sort();
        assert_eq!(left, vec!["keep-me.txt", "minecraft-20261212-040000.tar.gz", "minecraft-20261213-040000.tar.gz", "minecraft-20261214-040000.tar.gz"]);
        assert!(dir.join(".last-copy.json").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn list_only() {
        let out = "drwxr-xr-x          4,096 2026/12/17 04:00:18 .\n\
                   drwxr-xr-x          4,096 2026/12/17 04:00:18 minecraft\n\
                   -rw-r--r--  8,400,000,000 2026/12/17 04:00:18 minecraft/minecraft-20261217-040018.tar.gz\n\
                   -rw-r--r--            120 2026/12/17 04:00:18 nightly.log\n";
        let lines: String = out.lines().map(|l| l.trim_start().to_string() + "\n").collect();
        assert_eq!(parse_list(&lines), vec!["minecraft/minecraft-20261217-040018.tar.gz".to_string(), "nightly.log".to_string()]);
    }

    #[test]
    fn old_last_copy_still_loads() {
        let c: LastCopy = serde_json::from_str(r#"{"time":1,"ok":true,"files":1,"bytes":2,"error":null}"#).unwrap();
        assert_eq!(c.pruned, 0);
    }

    #[test]
    fn errors() {
        assert!(explain("bash: line 1: rsync: command not found\nrsync: connection unexpectedly closed").contains("apt install rsync"));
        assert!(explain("you@x: Permission denied (publickey,password).").contains("in a terminal once"));
    }
}
