//! Automatic updates: once a night, pull newer Docker images for the servers you
//! picked, and only if something changed: make a backup, then restart on the
//! new version. Servers with players online are left for the next night.
//!
//! /opt/homelab/bin/homelab-autoupdate runs from the server user's crontab. The list of
//! servers is /opt/homelab/autoupdate.conf; results go to
//! /opt/homelab/backups/autoupdate.log (read by the weekly summary) and to your
//! phone/Discord when something was updated or failed.

use serde::{Deserialize, Serialize};

use crate::docker::is_valid_id;
use crate::ssh;
use crate::ssh::CRON_CHECK;

pub(crate) const SCRIPT_PATH: &str = "/opt/homelab/bin/homelab-autoupdate";
const CONF: &str = "/opt/homelab/autoupdate.conf";
const LOG: &str = "/opt/homelab/backups/autoupdate.log";
const MARK: &str = "# homelab-manager autoupdate";

/// Plain bash; `__BACKUP__` becomes the shared backup function.
const SCRIPT: &str = r###"#!/usr/bin/env bash
# Installed by Homelab Manager: nightly image updates, with a backup first.
LOG=/opt/homelab/backups/autoupdate.log
CONF=/opt/homelab/autoupdate.conf
[ -f "$CONF" ] || exit 0
. "$CONF"
mkdir -p /opt/homelab/backups
exec 8>/tmp/homelab-autoupdate.lock; flock -n 8 || exit 0
# Never at the same time as the nightly backup.
exec 9>/tmp/homelab-backup.lock; flock -w 3600 9 || exit 0

__BACKUP__
__HM_SH__

now() { date '+%F %T'; }
log() { printf '%s\t%s\t%s\t%s\n' "$(now)" "$1" "$2" "${3:-}" >> "$LOG"; }
online() { # names of players the recorder sees on server $1
  python3 -c 'import json,sys
try: print(" ".join(json.load(open("/opt/homelab/players/state.json")).get("_online",{}).get(sys.argv[1],[])))
except Exception: pass' "$1" 2>/dev/null
}

updated=""; failed=""
for id in $SERVERS; do
  dir=$(hm_dir "$id")
  [ -d "$dir" ] || continue
  who=$(online "$id")
  if [ -n "$who" ]; then log SKIPPED "$id" "players online: $who"; continue; fi
  cd "$dir" || continue
  if ! docker compose -p "$id" pull -q >/tmp/hm-au.log 2>&1; then
    log FAILED "$id" "$(tail -1 /tmp/hm-au.log)"; failed="$failed $id"; continue
  fi
  changed=""
  for c in $(docker compose -p "$id" ps -a -q 2>/dev/null); do
    img=$(docker inspect -f '{{.Config.Image}}' "$c")
    [ "$(docker inspect -f '{{.Image}}' "$c")" != "$(docker image inspect -f '{{.Id}}' "$img" 2>/dev/null)" ] && changed=1
  done
  if [ -z "$changed" ]; then log UP-TO-DATE "$id"; continue; fi
  running=$(docker compose -p "$id" ps -q --status running 2>/dev/null)
  names=$(docker compose -p "$id" ps -a --format '{{.Name}}' | tr '\n' ' ')
  if ! out=$(backup_one "$id" "$names" 2>&1); then
    log FAILED "$id" "backup failed, not updated: $(echo "$out" | tail -1)"; failed="$failed $id"; continue
  fi
  if [ -n "$running" ]; then
    docker compose -p "$id" up -d >/tmp/hm-au.log 2>&1 || { log FAILED "$id" "$(tail -1 /tmp/hm-au.log)"; failed="$failed $id"; continue; }
  else
    docker compose -p "$id" up --no-start >/dev/null 2>&1   # was stopped: stays stopped, new version next start
  fi
  log UPDATED "$id"; updated="$updated $id"
done
docker image prune -f >/dev/null 2>&1
tail -n 2000 "$LOG" > "$LOG.tmp" 2>/dev/null && mv "$LOG.tmp" "$LOG"

# Tell the phone / Discord (only when something happened).
[ -n "$updated$failed" ] || exit 0
[ -f /opt/homelab/alerts.conf ] && . /opt/homelab/alerts.conf
msg=""; [ -n "$updated" ] && msg="Updated:$updated."; [ -n "$failed" ] && msg="$msg Couldn't update:$failed (see Schedules in the app)."
if [ -n "${TOPIC:-}" ]; then
  curl -fsS -m 15 -H "Title: Automatic updates" -H "Tags: arrow_up" -d "$msg" "${NTFY_URL:-https://ntfy.sh}/$TOPIC" >/dev/null 2>&1
fi
if [ -n "${DISCORD_WEBHOOK:-}" ] && [ "${AU_DISCORD:-0}" = 1 ]; then
  payload=$(python3 -c 'import json,sys; print(json.dumps({"content": "**Automatic updates** " + sys.argv[1]}))' "$msg")
  curl -fsS -m 15 -H "Content-Type: application/json" -d "$payload" "$DISCORD_WEBHOOK" >/dev/null 2>&1
fi
true
"###;

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AutoUpdateConfig {
    enabled: bool,
    hour: u8,
    servers: Vec<String>,
}

#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct UpdateEntry {
    time: String,
    /// UPDATED | UP-TO-DATE | SKIPPED | FAILED
    result: String,
    id: String,
    detail: String,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AutoUpdateStatus {
    config: AutoUpdateConfig,
    running: bool,
    /// Newest first, up to 30.
    recent: Vec<UpdateEntry>,
}

pub(crate) fn script() -> String {
    SCRIPT.replace("__BACKUP__", &crate::nightly::backup_function()).replace("__HM_SH__", crate::docker::HM_SH)
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn autoupdate_get() -> Result<AutoUpdateStatus, String> {
    let out = ssh::run(format!(
        "grep -m1 '^SERVERS=' {CONF} 2>/dev/null; echo @@CRON@@; crontab -l 2>/dev/null | grep -F '{MARK}' | head -1; echo @@RUN@@; pgrep -f '[/]opt/homelab/bin/homelab-autoupdate' >/dev/null && echo RUNNING; echo @@LOG@@; tail -n 60 {LOG} 2>/dev/null; true"
    ))
    .await?;
    Ok(parse(&out))
}

fn parse(out: &str) -> AutoUpdateStatus {
    let part = |a: &str, b: &str| -> String {
        let s = out.split_once(a).map(|x| x.1).unwrap_or("");
        s.split_once(b).map(|x| x.0).unwrap_or(s).to_string()
    };
    let servers: Vec<String> = out
        .lines()
        .find_map(|l| l.strip_prefix("SERVERS="))
        .map(|v| v.trim_matches('"').split_whitespace().filter(|s| is_valid_id(s)).map(String::from).collect())
        .unwrap_or_default();
    let cron = part("@@CRON@@", "@@RUN@@");
    let f: Vec<&str> = cron.split_whitespace().collect();
    let mut recent: Vec<UpdateEntry> = part("@@LOG@@", "\u{0}")
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.splitn(4, '\t').collect();
            (f.len() >= 3).then(|| UpdateEntry { time: f[0].into(), result: f[1].into(), id: f[2].into(), detail: f.get(3).unwrap_or(&"").to_string() })
        })
        .collect();
    recent.reverse();
    recent.truncate(30);
    AutoUpdateStatus {
        config: AutoUpdateConfig { enabled: f.len() >= 5, hour: f.get(1).and_then(|h| h.parse().ok()).unwrap_or(5), servers },
        running: part("@@RUN@@", "@@LOG@@").contains("RUNNING"),
        recent,
    }
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn autoupdate_set(config: AutoUpdateConfig) -> Result<(), String> {
    if config.hour > 23 {
        return Err("The hour must be between 0 and 23.".into());
    }
    if let Some(bad) = config.servers.iter().find(|s| !is_valid_id(s)) {
        return Err(format!("Bad server name: {bad}"));
    }
    ssh::run_with_input(
        format!("mkdir -p /opt/homelab/bin && cat > {SCRIPT_PATH}.tmp && chmod 755 {SCRIPT_PATH}.tmp && mv -f {SCRIPT_PATH}.tmp {SCRIPT_PATH}"),
        script().into_bytes(),
    )
    .await?;
    let line = if config.enabled { format!("echo '30 {} * * * {SCRIPT_PATH} {MARK}'", config.hour) } else { "true".into() };
    ssh::run_script(format!(
        "{CRON_CHECK}\n\
         printf 'SERVERS=\"%s\"\\n' '{}' > {CONF}\n\
         {{ crontab -l 2>/dev/null | grep -vF '{MARK}'; {line}; }} | crontab -\n",
        config.servers.join(" ")
    ))
    .await
    .map(|_| ())
}

/// Run it now in the background (results show up in the list as it goes).
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn autoupdate_run_now() -> Result<(), String> {
    ssh::run(format!("[ -x {SCRIPT_PATH} ] || {{ echo 'Save the settings first.' >&2; exit 1; }}; nohup {SCRIPT_PATH} >/dev/null 2>&1 </dev/null & echo started")).await.map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_status() {
        let out = "SERVERS=\"jellyfin n8n bad;id\"\n@@CRON@@\n30 5 * * * /opt/homelab/bin/homelab-autoupdate # homelab-manager autoupdate\n@@RUN@@\n@@LOG@@\n2026-12-01 05:30:01\tUP-TO-DATE\tn8n\t\n2026-12-01 05:31:10\tUPDATED\tjellyfin\t\n";
        let s = parse(out);
        assert!(s.config.enabled);
        assert_eq!(s.config.hour, 5);
        assert_eq!(s.config.servers, vec!["jellyfin", "n8n"]);
        assert_eq!(s.recent[0].result, "UPDATED");
        assert!(!s.running);
    }

    #[test]
    fn script_has_backup() {
        let s = script();
        assert!(s.contains("backup_one() (") && !s.contains("__BACKUP__"));
    }
}
