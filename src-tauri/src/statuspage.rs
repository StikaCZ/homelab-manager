//! A public status page for players: which game servers are up, how many are
//! playing, and how to join.
//!
//! Lives in /opt/homelab/status/ as a normal stack (so it gets a card too):
//!   compose.yaml  – nginx serving ./site on port 8099
//!   config.json   – written by the app: title, servers, show names or not
//!   site/         – index.html + status.json, regenerated every 2 minutes
//! The generator (/opt/homelab/bin/homelab-status) reads Docker's state and,
//! for player counts, the player-history events.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::docker::is_valid_id;
use crate::ssh;
use crate::ssh::CRON_CHECK;

const DIR: &str = "/opt/homelab/status";
pub(crate) const GEN_PATH: &str = "/opt/homelab/bin/homelab-status";
const MARK: &str = "# homelab-manager status page";
const PORT: u16 = 8099;

const COMPOSE: &str = r#"name: status
services:
  status:
    image: nginx:alpine
    container_name: status
    ports:
      - "8099:80"
    volumes:
      - ./site:/usr/share/nginx/html:ro
MAP_MOUNT    restart: unless-stopped
    labels:
      homelab.name: "Status page"
      homelab.url: "http://LAN_IP:8099"
      homelab.backup: "/usr/share/nginx/html"
"#;

/// The page builder (statuspage.py) with the page (statuspage.html) inside it, so
/// one file on the server holds both and stays in step when the app updates it.
pub(crate) const GENERATOR: &str = concat!(include_str!("statuspage.py"), "\nwrite_page(r'''", include_str!("statuspage.html"), "''')\n");

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct StatusServer {
    id: String,
    name: String,
    address: String,
    how: String,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct StatusConfig {
    title: String,
    show_names: bool,
    servers: Vec<StatusServer>,
    /// Your homelab's icon and colour keys (from Settings), shown on the page.
    #[serde(default)]
    icon: String,
    #[serde(default)]
    color: String,
    /// dark | light | midnight | auto (follows the visitor's device)
    #[serde(default)]
    theme: String,
    /// plain | glow | gradient | stripes
    #[serde(default)]
    background: String,
    /// list | grid
    #[serde(default)]
    layout: String,
    /// A message shown at the top ("Server restart at 8pm").
    #[serde(default)]
    message: String,
    /// Minecraft: show the map (from squaremap). Off by default: the page may be public.
    #[serde(default)]
    show_map: bool,
    /// Minecraft: show recent deaths (on the map and as a list). Off by default: the page may be public.
    #[serde(default)]
    show_deaths: bool,
    /// Minecraft: show where online players are right now (off by default: the page may be public).
    #[serde(default)]
    live_players: bool,
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn status_get() -> Result<Value, String> {
    let out = ssh::run(format!(
        "crontab -l 2>/dev/null | grep -qF '{MARK}' && echo ENABLED; echo @@CFG@@; cat {DIR}/config.json 2>/dev/null; true"
    ))
    .await?;
    let enabled = out.lines().next() == Some("ENABLED");
    let cfg: Option<StatusConfig> = out.split("@@CFG@@").nth(1).and_then(|c| serde_json::from_str(c.trim()).ok());
    let lan = crate::settings::load().lan_ip;
    Ok(serde_json::json!({ "enabled": enabled, "config": cfg, "url": format!("http://{lan}:{PORT}") }))
}

fn clean(v: &str, max: usize) -> String {
    v.chars().filter(|c| !c.is_control()).take(max).collect::<String>().trim().to_string()
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn status_save(enabled: bool, config: StatusConfig) -> Result<String, String> {
    let mut cfg = config;
    cfg.title = clean(&cfg.title, 60);
    let key = |k: &str| if k.len() <= 20 && k.chars().all(|c| c.is_ascii_lowercase()) { k.to_string() } else { String::new() };
    cfg.icon = key(&cfg.icon);
    cfg.color = if crate::settings::is_hex_color(&cfg.color) { cfg.color.clone() } else { key(&cfg.color) };
    cfg.theme = key(&cfg.theme);
    cfg.background = key(&cfg.background);
    cfg.layout = key(&cfg.layout);
    cfg.message = clean(&cfg.message, 200);
    for s in &mut cfg.servers {
        if !is_valid_id(&s.id) {
            return Err(format!("'{}' isn't a server.", s.id));
        }
        s.name = clean(&s.name, 60);
        s.address = clean(&s.address, 80);
        s.how = clean(&s.how, 160);
    }
    let lan = crate::settings::load().lan_ip;
    if !enabled {
        ssh::run_script(format!(
            "{{ crontab -l 2>/dev/null | grep -vF '{MARK}'; }} | crontab - 2>/dev/null; [ -f {DIR}/compose.yaml ] && cd {DIR} && docker compose down >/dev/null 2>&1; true\n"
        ))
        .await?;
        return Ok("Status page turned off.".into());
    }
    // 1. config.json (python writes it, so JSON stays valid)
    let json = serde_json::to_string(&cfg).map_err(|e| e.to_string())?;
    ssh::run_with_input(format!("mkdir -p {DIR}/site && cat > {DIR}/config.json"), json.into_bytes()).await?;
    // 2. generator
    ssh::run_with_input(
        format!("mkdir -p /opt/homelab/bin && cat > {GEN_PATH}.tmp && chmod 755 {GEN_PATH}.tmp && mv -f {GEN_PATH}.tmp {GEN_PATH}"),
        GENERATOR.as_bytes().to_vec(),
    )
    .await?;
    // 3. web server stack
    // The map: squaremap's Overworld tiles, read-only, if the live map is set up.
    let tiles = "/opt/homelab/minecraft/data/squaremap/web/tiles/minecraft_overworld";
    let has_map = ssh::run(format!("[ -d {tiles} ] && echo yes; true")).await.unwrap_or_default().trim() == "yes";
    let mount = if has_map && cfg.show_map { format!("      - {tiles}:/usr/share/nginx/html/map:ro\n") } else { String::new() };
    ssh::run_with_input(format!("mkdir -p {DIR}/site/map && cat > {DIR}/compose.yaml"), COMPOSE.replace("LAN_IP", &lan).replace("MAP_MOUNT", &mount).into_bytes()).await?;
    // 4. cron + first build + start
    ssh::run_script(format!(
        "{CRON_CHECK}\n\
         {{ crontab -l 2>/dev/null | grep -vF '{MARK}'; echo '*/2 * * * * {GEN_PATH} {MARK}'; }} | crontab -\n\
         {GEN_PATH} || {{ echo 'Building the page failed.' >&2; exit 1; }}\n\
         cd {DIR} && docker compose up -d --force-recreate >/tmp/hm-status.log 2>&1 || {{ tail -2 /tmp/hm-status.log >&2; exit 1; }}\n"
    ))
    .await?;
    Ok(format!("Status page is live at http://{lan}:{PORT} (updates every 2 minutes)."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn templates() {
        assert!(GENERATOR.starts_with("#!/usr/bin/env python3"));
        assert!(GENERATOR.contains("write_page(r'''<!doctype html>"));
        assert!(GENERATOR.trim_end().ends_with("''')"));
        assert!(COMPOSE.contains("container_name: status\n"));
        assert_eq!(clean("Hi\nthere", 60), "Hithere");
    }
}
