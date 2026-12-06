//! First-run setup wizard: connect to any Linux server running Docker.
//!
//! 1. setup_key   – optionally make an SSH key just for this app (no
//!                  passphrase, so no unlocking after each login).
//! 2. setup_check – try to connect and check Docker, docker-group access and
//!                  the /opt/homelab folder; also detect home folder and
//!                  addresses. Every missing piece comes with a fix command.
//! 3. setup_save  – store it all in settings.

use std::process::{Command, Stdio};

use serde::Serialize;

use crate::settings::{self, app_key_path};
use crate::ssh;

#[derive(Serialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct SetupCheck {
    connected: bool,
    error: Option<String>,
    hostname: String,
    user: String,
    home: String,
    docker: bool,
    docker_access: bool,
    homelab_dir: bool,
    lan_ips: Vec<String>,
    tailscale: Option<String>,
    python: bool,
    /// From /etc/os-release: "ID ID_LIKE", e.g. "ubuntu debian", "fedora", "arch".
    os: String,
    /// uname -m: x86_64, aarch64, armv7l…
    arch: String,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AppKey {
    path: String,
    public_key: String,
    created: bool,
}

/// Make (or reuse) ~/.ssh/homelab_manager_ed25519 and return its public key.
#[cfg_attr(feature = "desktop", tauri::command)]
pub fn setup_key() -> Result<AppKey, String> {
    let path = app_key_path();
    let mut created = false;
    if !path.exists() {
        std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
        let host = std::fs::read_to_string("/etc/hostname").unwrap_or_else(|_| "pc".into());
        let out = Command::new("ssh-keygen")
            .args(["-t", "ed25519", "-N", "", "-q", "-C"])
            .arg(format!("homelab-manager@{}", host.trim()))
            .arg("-f")
            .arg(&path)
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("Couldn't run ssh-keygen: {e}"))?;
        if !out.status.success() {
            return Err(format!("ssh-keygen failed: {}", String::from_utf8_lossy(&out.stderr).trim()));
        }
        created = true;
    }
    let public_key = std::fs::read_to_string(path.with_extension("pub")).map_err(|e| format!("Couldn't read the public key: {e}"))?;
    Ok(AppKey { path: path.to_string_lossy().into_owned(), public_key: public_key.trim().to_string(), created })
}

fn valid_host(v: &str) -> bool {
    !v.is_empty() && v.len() <= 64 && !v.starts_with('-') && v.chars().all(|c| c.is_ascii_alphanumeric() || "._-@".contains(c))
}

/// Try `host` (alias or user@address), with the app key or the normal SSH setup.
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn setup_check(host: String, use_app_key: bool) -> Result<SetupCheck, String> {
    let host = host.trim().to_string();
    if !valid_host(&host) {
        return Err("Enter the server as user@address (like you@192.168.1.50) or an alias from ~/.ssh/config.".into());
    }
    tokio::task::spawn_blocking(move || check_blocking(&host, use_app_key)).await.map_err(|e| e.to_string())
}

fn check_blocking(host: &str, use_app_key: bool) -> SetupCheck {
    let mut cmd = Command::new("ssh");
    if let Some(sock) = ssh::find_agent() {
        cmd.env("SSH_AUTH_SOCK", sock);
    }
    if use_app_key {
        cmd.arg("-i").arg(app_key_path()).args(["-o", "IdentitiesOnly=yes"]);
    }
    let script = "echo HOST=$(hostname); echo HOME=$HOME; echo USER=$(id -un); \
                  command -v docker >/dev/null && echo DOCKER=1; docker ps >/dev/null 2>&1 && echo ACCESS=1; \
                  [ -d /opt/homelab ] && [ -w /opt/homelab ] && echo HOMELAB=1; \
                  command -v python3 >/dev/null && echo PY=1; \
                  echo OS=$(. /etc/os-release 2>/dev/null; echo \"$ID $ID_LIKE\"); echo ARCH=$(uname -m); \
                  echo IPS=$(hostname -I 2>/dev/null || ip -4 -o addr show 2>/dev/null | awk '{print $4}' | cut -d/ -f1 | tr '\\n' ' '); \
                  echo TS=$(tailscale ip -4 2>/dev/null | head -1)";
    let out = cmd
        .args(["-o", "BatchMode=yes", "-o", "ConnectTimeout=6", "-o", "StrictHostKeyChecking=accept-new", host, script])
        .stdin(Stdio::null())
        .output();
    let mut c = SetupCheck::default();
    match out {
        Err(e) => c.error = Some(format!("Couldn't run ssh: {e}")),
        Ok(o) if !o.status.success() => {
            let err = String::from_utf8_lossy(&o.stderr);
            c.error = Some(if err.contains("Permission denied") {
                if use_app_key {
                    format!("The server doesn't accept the app's key yet. Run the command in step 2 on the server, logged in as {} (check with: whoami), then check again.", host.split('@').next().filter(|_| host.contains('@')).unwrap_or("the user you typed here"))
                } else {
                    "The server refused your SSH key (or it's locked). Run `ssh-add` in a terminal, or use the app's own key instead.".into()
                }
            } else if err.contains("Connection refused") {
                "The server is there, but SSH isn't running on it. On the server, run: sudo systemctl enable --now ssh (Raspberry Pi OS has it switched off at first).".into()
            } else if err.contains("Could not resolve") {
                "That name isn't known here. Use the server's IP address instead (find it on the server with: hostname -I). Names ending in .local often don't work.".into()
            } else if err.contains("timed out") || err.contains("No route") {
                "Can't reach that address. Check the IP is right, the server is on, and it's on the same network.".into()
            } else {
                err.lines().last().unwrap_or("Connection failed.").to_string()
            });
        }
        Ok(o) => {
            c.connected = true;
            for line in String::from_utf8_lossy(&o.stdout).lines() {
                let (k, v) = line.split_once('=').unwrap_or((line, ""));
                match k {
                    "HOST" => c.hostname = v.trim().into(),
                    "HOME" => c.home = v.trim().into(),
                    "USER" => c.user = v.trim().into(),
                    "DOCKER" => c.docker = true,
                    "ACCESS" => c.docker_access = true,
                    "HOMELAB" => c.homelab_dir = true,
                    "PY" => c.python = true,
                    "OS" => c.os = v.trim().chars().filter(|ch| ch.is_ascii_alphanumeric() || " -_.".contains(*ch)).take(80).collect(),
                    "ARCH" => c.arch = v.trim().chars().filter(|ch| ch.is_ascii_alphanumeric() || ch == &'_').take(20).collect(),
                    "IPS" => c.lan_ips = v.split_whitespace().filter(|ip| settings::is_home_ip(ip)).map(String::from).collect(),
                    "TS" => c.tailscale = Some(v.trim().to_string()).filter(|t| !t.is_empty()),
                    _ => {}
                }
            }
        }
    }
    c
}

/// Save what the wizard found. Validates like the Settings page does.
#[cfg_attr(feature = "desktop", tauri::command)]
pub fn setup_save(host: String, use_app_key: bool, lan_ip: String, tailscale_ip: String, server_home: String) -> Result<(), String> {
    settings::settings_set(host, lan_ip, tailscale_ip)?;
    let home = server_home.trim();
    if !home.starts_with('/') || home.contains("..") || !home.chars().all(|c| c.is_ascii_alphanumeric() || "/_.-".contains(c)) {
        return Err("Unexpected home folder.".into());
    }
    let mut s = settings::load();
    s.use_app_key = use_app_key;
    s.server_home = home.trim_end_matches('/').to_string();
    s.setup_done = true;
    settings::save(&s)
}

/// The connection already works (existing install): no wizard needed.
#[cfg_attr(feature = "desktop", tauri::command)]
pub fn setup_mark_done() -> Result<(), String> {
    let mut s = settings::load();
    if !s.setup_done {
        s.setup_done = true;
        settings::save(&s)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts() {
        assert!(valid_host("debian"));
        assert!(valid_host("you@192.168.1.50"));
        assert!(!valid_host("-oProxyCommand=evil"));
        assert!(!valid_host("a b"));
    }
}
