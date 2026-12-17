//! Playtime pay (Economy tab, main Minecraft server): every few minutes, each
//! online player who has looked around since last time gets some money through the
//! shop mod (`/eco addmoney`), plus an hourly chat tip about earning money.
//! The work is done by /opt/homelab/bin/homelab-playtime (playtime.py) from cron;
//! settings live in /opt/homelab/playtime-pay.json.

use serde::{Deserialize, Serialize};

use crate::players::section;
use crate::ssh;
use crate::ssh::CRON_CHECK;

const SCRIPT: &str = include_str!("playtime.py");
const SCRIPT_PATH: &str = "/opt/homelab/bin/homelab-playtime";
const CONF: &str = "/opt/homelab/playtime-pay.json";
const LOG: &str = "/opt/homelab/logs/playtime.log";
const MARK: &str = "# homelab-manager playtime";

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlaytimePay {
    enabled: bool,
    /// Money per period for active players.
    amount: u32,
    /// Money per period for players who haven't moved (AFK); 0 = nothing.
    #[serde(default)]
    afk_amount: u32,
    /// How often, in minutes (5, 10, 12, 15, 20, 30 or 60).
    minutes: u32,
    /// Hourly chat tips about /eco pay, orders and the auction house.
    tips: bool,
}

impl Default for PlaytimePay {
    fn default() -> Self {
        Self { enabled: false, amount: 50, afk_amount: 0, minutes: 15, tips: true }
    }
}

#[derive(Serialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct PlaytimeStatus {
    config: PlaytimePay,
    /// The newest log lines ("Paid $25 to …").
    recent: Vec<String>,
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn playtime_get() -> Result<PlaytimeStatus, String> {
    let out = ssh::run(format!("echo @@CONF@@; cat {CONF} 2>/dev/null; echo; echo @@LOG@@; tail -n 8 {LOG} 2>/dev/null; echo @@END@@")).await?;
    let config = serde_json::from_str(section(&out, "CONF").trim()).unwrap_or_default();
    let recent = section(&out, "LOG").lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).rev().collect();
    Ok(PlaytimeStatus { config, recent })
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn playtime_set(config: PlaytimePay) -> Result<String, String> {
    if !(1..=10_000).contains(&config.amount) {
        return Err("Pick an amount between 1 and 10,000.".into());
    }
    if config.afk_amount > config.amount {
        return Err("The AFK amount can't be more than the amount for active players.".into());
    }
    if ![5, 10, 12, 15, 20, 30, 60].contains(&config.minutes) {
        return Err("Pick 5, 10, 12, 15, 20, 30 or 60 minutes.".into());
    }
    let json = serde_json::to_string(&config).map_err(|e| e.to_string())?;
    ssh::run_with_input(format!("mkdir -p /opt/homelab/bin && cat > {CONF}.tmp && mv -f {CONF}.tmp {CONF}"), json.into_bytes()).await?;
    ssh::run_with_input(
        format!("cat > {SCRIPT_PATH}.tmp && chmod 755 {SCRIPT_PATH}.tmp && mv -f {SCRIPT_PATH}.tmp {SCRIPT_PATH}"),
        SCRIPT.as_bytes().to_vec(),
    )
    .await?;
    let schedule = if config.minutes == 60 { "0 * * * *".to_string() } else { format!("*/{} * * * *", config.minutes) };
    let line = if config.enabled { format!("echo '{schedule} {SCRIPT_PATH} >/dev/null 2>&1 {MARK}'") } else { "true".into() };
    ssh::run_script(format!("{CRON_CHECK}\n{{ crontab -l 2>/dev/null | grep -vF '{MARK}'; {line}; }} | crontab -\n")).await?;
    let msg = if config.enabled {
        format!("Playtime pay is on: ${} every {} minutes (${} while AFK).", config.amount, config.minutes, config.afk_amount)
    } else {
        "Playtime pay is off.".to_string()
    };
    crate::activity::log("minecraft", &msg).await;
    Ok(msg)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn script_is_python() {
        assert!(SCRIPT.starts_with("#!/usr/bin/env python3"));
        let d = PlaytimePay::default();
        assert_eq!((d.amount, d.afk_amount, d.minutes, d.enabled), (50, 0, 15, false));
    }
}
