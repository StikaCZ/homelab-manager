//! App settings, stored in ~/.config/homelab-manager/settings.json.
//!
//! The server's addresses live here (not hard-coded), so if the server ever
//! gets a new address only this needs changing: the join boxes, links and new
//! catalog servers all use it.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::ssh;

pub const DEFAULT_LAN_IP: &str = "192.168.1.50";
pub const DEFAULT_TAILSCALE_IP: &str = "100.100.10.20";
/// The home folder the built-in templates were written with; swapped for the real one.
pub const DEFAULT_SERVER_HOME: &str = "/home/you";
/// Where the app's own SSH key lives (if the user chooses one in setup).
pub const APP_KEY_NAME: &str = "homelab_manager_ed25519";

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// SSH alias from ~/.ssh/config (or user@host).
    pub ssh_host: String,
    pub lan_ip: String,
    pub tailscale_ip: String,
    pub offsite_enabled: bool,
    pub offsite_dest: Option<String>,
    /// Jellyfin API key (Customise tab). Only ever kept on this PC.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub jellyfin_key: Option<String>,
    /// Use the app's own key (~/.ssh/homelab_manager_ed25519) instead of ssh-agent.
    pub use_app_key: bool,
    /// The server user's home folder (detected in setup), e.g. /home/you.
    pub server_home: String,
    /// The setup wizard has been completed (or the connection already worked).
    pub setup_done: bool,
    /// What you call your homelab (shown in the sidebar, window title, status page).
    pub name: String,
    /// Icon key from the app's fixed set (e.g. "server", "castle").
    pub icon: String,
    /// Accent colour key from the app's fixed set (e.g. "blue").
    pub color: String,
    /// The welcome tour has been shown.
    pub welcomed: bool,
    /// Design key (e.g. "midnight", "light").
    pub theme: String,
    /// Look, server cards and dashboard layout, as the pages save them
    /// (background, text size, card order/names/groups, sections). Kept as-is.
    pub ui: serde_json::Value,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            // Empty until the setup wizard fills them in (the DEFAULT_* constants
            // are only placeholders inside templates, swapped by `personalise`).
            ssh_host: String::new(),
            lan_ip: String::new(),
            tailscale_ip: String::new(),
            offsite_enabled: true,
            offsite_dest: None,
            jellyfin_key: None,
            use_app_key: false,
            server_home: String::new(),
            setup_done: false,
            name: String::new(),
            icon: "server".into(),
            color: "blue".into(),
            welcomed: false,
            theme: "midnight".into(),
            ui: serde_json::Value::Null,
        }
    }
}

pub fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/tmp"))
}

/// Path of the app's own SSH key.
pub fn app_key_path() -> PathBuf {
    home().join(".ssh").join(APP_KEY_NAME)
}

/// ~/.config/homelab-manager (in the Docker image: /data/.config/homelab-manager).
pub fn config_dir() -> PathBuf {
    home().join(".config/homelab-manager")
}

fn path() -> PathBuf {
    config_dir().join("settings.json")
}

pub fn load() -> Settings {
    let p = path();
    let Ok(text) = std::fs::read_to_string(&p) else { return Settings::default() };
    match serde_json::from_str(&text) {
        Ok(s) => s,
        Err(_) => {
            // Keep the damaged file instead of overwriting it with defaults on the next save.
            let _ = std::fs::rename(&p, p.with_extension("json.damaged"));
            Settings::default()
        }
    }
}

pub fn save(s: &Settings) -> Result<(), String> {
    let p = path();
    std::fs::create_dir_all(p.parent().unwrap()).map_err(|e| e.to_string())?;
    // Write a temporary file and swap it in, so a crash mid-save can't leave half a settings file.
    let tmp = p.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(s).unwrap()).map_err(|e| format!("Couldn't save settings: {e}"))?;
    // Only you can read it: it can hold your Jellyfin API key.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::rename(&tmp, &p).map_err(|e| format!("Couldn't save settings: {e}"))
}

fn valid_ip(v: &str) -> bool {
    let parts: Vec<&str> = v.split('.').collect();
    parts.len() == 4 && parts.iter().all(|p| !p.is_empty() && p.len() <= 3 && p.parse::<u8>().is_ok())
}

fn valid_host(v: &str) -> bool {
    !v.is_empty() && v.len() <= 64 && !v.starts_with('-') && v.chars().all(|c| c.is_ascii_alphanumeric() || "._-@".contains(c))
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub fn settings_get() -> SettingsView {
    let mut s = load();
    s.jellyfin_key = None; // the UI never needs the key itself
    SettingsView { settings: s, local_user: crate::ssh::local_user() }
}

/// Settings as the pages see them, plus whether the app manages this machine
/// directly (web version in local mode: no SSH involved).
#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct SettingsView {
    #[serde(flatten)]
    settings: Settings,
    local_user: Option<String>,
}

/// Name, icon and colour from the welcome tour or Settings. Also marks the tour as seen.
#[cfg_attr(feature = "desktop", tauri::command)]
pub fn brand_set(name: String, icon: String, color: String, theme: String) -> Result<(), String> {
    let name: String = name.chars().filter(|c| !c.is_control()).collect::<String>().trim().to_string();
    if name.chars().count() > 32 {
        return Err("Keep the name to 32 characters or fewer.".into());
    }
    let key_ok = |k: &str| !k.is_empty() && k.len() <= 20 && k.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if !key_ok(&icon) || !(key_ok(&color) || is_hex_color(&color)) || !key_ok(&theme) {
        return Err("Unknown icon, colour or design.".into());
    }
    let mut s = load();
    s.name = name;
    s.icon = icon;
    s.color = color;
    s.theme = theme;
    s.welcomed = true;
    save(&s)
}

/// "#4c8dff": a colour from the colour picker.
pub fn is_hex_color(c: &str) -> bool {
    c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|x| x.is_ascii_hexdigit())
}

/// Save the look, server-card and dashboard choices.
#[cfg_attr(feature = "desktop", tauri::command)]
pub fn ui_set(ui: serde_json::Value) -> Result<(), String> {
    if !ui.is_object() {
        return Err("Bad layout settings.".into());
    }
    if ui.to_string().len() > 32_000 {
        return Err("That's too many settings to save.".into());
    }
    let mut s = load();
    s.ui = ui;
    save(&s)
}

/// Show the welcome tour again on the next start (from Settings).
#[cfg_attr(feature = "desktop", tauri::command)]
pub fn welcome_reset() -> Result<(), String> {
    let mut s = load();
    s.welcomed = false;
    save(&s)
}

/// Save the connection/address settings (backup-copy settings are kept).
#[cfg_attr(feature = "desktop", tauri::command)]
pub fn settings_set(ssh_host: String, lan_ip: String, tailscale_ip: String) -> Result<(), String> {
    let (h, lan, ts) = (ssh_host.trim(), lan_ip.trim(), tailscale_ip.trim());
    if !valid_host(h) {
        return Err("The SSH host should be an alias from ~/.ssh/config (like debian) or user@host.".into());
    }
    if !valid_ip(lan) {
        return Err("The home-network address should look like 192.168.1.50.".into());
    }
    if !ts.is_empty() && !valid_ip(ts) {
        return Err("The Tailscale address should look like 100.100.10.20 (or leave it empty).".into());
    }
    let mut s = load();
    s.ssh_host = h.into();
    s.lan_ip = lan.into();
    s.tailscale_ip = ts.into();
    save(&s)
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Probe {
    /// IPv4 addresses the server reports for itself.
    addresses: Vec<String>,
    tailscale: Option<String>,
    hostname: String,
}

/// A home-network address: not Docker's internal networks (172.16–31.x) and
/// not Tailscale (100.64–127.x, shown on its own).
pub(crate) fn is_home_ip(a: &str) -> bool {
    if !valid_ip(a) {
        return false;
    }
    let o: Vec<u8> = a.split('.').filter_map(|x| x.parse().ok()).collect();
    !(o[0] == 172 && (16..=31).contains(&o[1])) && !(o[0] == 100 && (64..=127).contains(&o[1])) && o[0] != 127
}

/// Ask the server for its real addresses (to spot a changed address).
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn settings_probe() -> Result<Probe, String> {
    let out = ssh::run("hostname; { hostname -I 2>/dev/null || ip -4 -o addr show 2>/dev/null | awk '{print $4}' | cut -d/ -f1; } | tr '\\n' ' '; echo; tailscale ip -4 2>/dev/null | head -1; true".into()).await?;
    let mut lines = out.lines();
    let hostname = lines.next().unwrap_or("").trim().to_string();
    let addresses = lines.next().unwrap_or("").split_whitespace().filter(|a| is_home_ip(a)).map(String::from).collect();
    let tailscale = lines.next().map(|l| l.trim().to_string()).filter(|t| valid_ip(t));
    Ok(Probe { addresses, tailscale, hostname })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validation() {
        assert!(valid_ip("192.168.1.50"));
        assert!(!valid_ip("192.168.0.300"));
        assert!(!valid_ip("192.168.0"));
        assert!(is_home_ip("192.168.1.50"));
        assert!(!is_home_ip("172.17.0.1"));
        assert!(!is_home_ip("100.100.10.20"));
        assert!(is_hex_color("#4c8dff"));
        assert!(!is_hex_color("#4c8dfz"));
        assert!(!is_hex_color("blue"));
        assert!(valid_host("debian"));
        assert!(valid_host("you@192.168.1.50"));
        assert!(!valid_host("-oProxyCommand=x"));
        assert!(!valid_host("a b"));
    }

    #[test]
    fn old_settings_files_still_load() {
        let s: Settings = serde_json::from_str(r#"{"offsiteEnabled": false}"#).unwrap();
        assert!(!s.offsite_enabled);
        assert_eq!(s.ssh_host, "", "new users start empty and go through setup");
        assert_eq!(s.lan_ip, "");
    }
}
