//! Game update notifications: every 3 hours, /opt/homelab/bin/homelab-gamewatch
//! (Python, gamewatch.py) checks for new versions of tModLoader, NeoForge, Rust
//! (Steam build) and the servers' Docker images, plus Rust's forced-wipe day,
//! and tells your phone / Discord once per update (through the alert settings).

use serde::{Deserialize, Serialize};

use crate::ssh;
use crate::ssh::CRON_CHECK;

const SCRIPT: &str = include_str!("gamewatch.py");
const SCRIPT_PATH: &str = "/opt/homelab/bin/homelab-gamewatch";
const CONF: &str = "/opt/homelab/gamewatch.json";
const MARK: &str = "# homelab-manager gamewatch";

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GameWatch {
    enabled: bool,
    /// Rust forced-wipe day reminder.
    wipe: bool,
    phone: bool,
    discord: bool,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct GameWatchStatus {
    config: GameWatch,
    has_phone: bool,
    has_discord: bool,
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn gamewatch_get() -> Result<GameWatchStatus, String> {
    let out = ssh::run(format!(
        "cat {CONF} 2>/dev/null; echo; echo @@CRON@@; crontab -l 2>/dev/null | grep -cF '{MARK}'; echo @@CONF@@; grep -E '^(TOPIC|DISCORD_WEBHOOK)=' /opt/homelab/alerts.conf 2>/dev/null; true"
    ))
    .await?;
    let (json_part, rest) = out.split_once("@@CRON@@").unwrap_or((&out, ""));
    let (cron, conf) = rest.split_once("@@CONF@@").unwrap_or((rest, ""));
    let v: serde_json::Value = serde_json::from_str(json_part.trim()).unwrap_or_default();
    let has = |k: &str| conf.lines().any(|l| l.strip_prefix(k).is_some_and(|x| x.len() > 1));
    Ok(GameWatchStatus {
        config: GameWatch {
            enabled: cron.trim().parse::<u32>().unwrap_or(0) > 0,
            wipe: v["wipe"].as_bool().unwrap_or(true),
            phone: v["phone"].as_bool().unwrap_or(true),
            discord: v["discord"].as_bool().unwrap_or(false),
        },
        has_phone: has("TOPIC="),
        has_discord: has("DISCORD_WEBHOOK=https"),
    })
}

async fn install(cfg: &GameWatch) -> Result<(), String> {
    ssh::run_with_input(
        format!("mkdir -p /opt/homelab/bin && cat > {SCRIPT_PATH}.tmp && chmod 755 {SCRIPT_PATH}.tmp && mv -f {SCRIPT_PATH}.tmp {SCRIPT_PATH}"),
        SCRIPT.as_bytes().to_vec(),
    )
    .await?;
    let json = serde_json::json!({ "wipe": cfg.wipe, "phone": cfg.phone, "discord": cfg.discord }).to_string();
    ssh::run_with_input(format!("cat > {CONF}.tmp && mv -f {CONF}.tmp {CONF}"), json.into_bytes()).await?;
    Ok(())
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn gamewatch_set(config: GameWatch) -> Result<(), String> {
    install(&config).await?;
    // Every 3 hours, at a few minutes past (so it doesn't clash with other jobs).
    let line = if config.enabled { format!("echo '17 */3 * * * {SCRIPT_PATH} {MARK}'") } else { "true".into() };
    ssh::run_script(format!("{CRON_CHECK}\n{{ crontab -l 2>/dev/null | grep -vF '{MARK}'; {line}; }} | crontab -\n")).await.map(|_| ())
}

/// Check right now and say what it found (sends nothing).
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn gamewatch_check(config: GameWatch) -> Result<String, String> {
    // Only refresh the script: unsaved settings mustn't take effect just because you checked.
    let _ = config;
    ssh::run_with_input(
        format!("mkdir -p /opt/homelab/bin && cat > {SCRIPT_PATH}.tmp && chmod 755 {SCRIPT_PATH}.tmp && mv -f {SCRIPT_PATH}.tmp {SCRIPT_PATH}"),
        SCRIPT.as_bytes().to_vec(),
    )
    .await?;
    ssh::run(format!("timeout 120 {SCRIPT_PATH} --print")).await.map(|o| o.trim().to_string())
}

#[cfg(test)]
mod tests {
    #[test]
    fn script_is_python() {
        assert!(super::SCRIPT.starts_with("#!/usr/bin/env python3"));
    }
}
