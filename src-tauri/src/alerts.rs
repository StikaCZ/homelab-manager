//! 24/7 alerts pushed to your phone/desktop via ntfy (https://ntfy.sh).
//!
//! Installs /opt/homelab/bin/homelab-alerts on the server, run every 5 minutes
//! from the server user's crontab (no sudo). Settings live in /opt/homelab/alerts.conf
//! (including the secret random topic), and /opt/homelab/alerts.state remembers
//! what was already reported, so each problem is sent once — plus a
//! "running again" message when a crashed server recovers.

use serde::{Deserialize, Serialize};

use crate::ssh;
use crate::ssh::CRON_CHECK;

pub(crate) const SCRIPT_PATH: &str = "/opt/homelab/bin/homelab-alerts";
const CONF: &str = "/opt/homelab/alerts.conf";
const MARK: &str = "# homelab-manager alerts";

/// The checker. Plain bash; no Rust formatting inside (braces are literal).
pub(crate) const CHECKER: &str = r#"#!/usr/bin/env bash
# Installed by Homelab Manager. Checks the homelab and pushes alerts via ntfy.
CONF=/opt/homelab/alerts.conf; STATE=/opt/homelab/alerts.state
[ -f "$CONF" ] || exit 0
. "$CONF"
touch "$STATE"
get() { grep -m1 "^$1=" "$STATE" | cut -d= -f2-; }
put() { { grep -v "^$1=" "$STATE"; echo "$1=$2"; } > "$STATE.tmp"; mv "$STATE.tmp" "$STATE"; }
discord() { # message (Discord markdown). Only if a webhook is set.
  [ -n "${DISCORD_WEBHOOK:-}" ] || return 0
  payload=$(python3 -c 'import json, sys; print(json.dumps({"content": sys.argv[1][:1900]}))' "$1")
  if command -v curl >/dev/null; then
    curl -fsS -m 15 -H "Content-Type: application/json" -d "$payload" "$DISCORD_WEBHOOK" >/dev/null 2>&1
  else
    wget -q -T 15 -O /dev/null --header="Content-Type: application/json" --post-data="$payload" "$DISCORD_WEBHOOK"
  fi
}
send() { # title priority tags message  (phone via ntfy + Discord)
  discord "$(printf '**%s**\n%s' "$1" "$4")"
  if command -v curl >/dev/null; then
    curl -fsS -m 15 -H "Title: $1" -H "Priority: $2" -H "Tags: $3" -d "$4" "$NTFY_URL/$TOPIC" >/dev/null
  else
    wget -q -T 15 -O /dev/null --header="Title: $1" --header="Priority: $2" --header="Tags: $3" --post-data="$4" "$NTFY_URL/$TOPIC"
  fi
}
if [ "${1:-}" = "--test" ]; then
  send "Homelab test alert" default "white_check_mark" "Alerts from your homelab work."; exit $?
fi
exec 9>/tmp/homelab-alerts.lock; flock -n 9 || exit 0
__HM_SH__

# 1. Crashes, out-of-memory kills, restart loops (and recovery)
if [ "${CHECK_CRASH:-1}" = 1 ]; then
  for id in $(hm_stacks); do
    for c in $(docker ps -a -q --filter "label=com.docker.compose.project=$id" 2>/dev/null); do
      read -r name status code oom restarts <<<"$(docker inspect -f '{{.Name}} {{.State.Status}} {{.State.ExitCode}} {{.State.OOMKilled}} {{.RestartCount}}' "$c" | sed 's#^/##')"
      key="c_$(echo "$name" | tr -c 'A-Za-z0-9_\n' '_')"
      prev_r=$(get "${key}_restarts"); prev_bad=$(get "${key}_bad")
      bad=""
      if [ "$oom" = "true" ]; then bad="ran out of memory and stopped"
      elif [ "$status" = "restarting" ]; then bad="keeps crashing and restarting"
      elif [ "$status" = "exited" ] && ! echo " 0 130 137 143 " | grep -q " $code "; then bad="crashed (exit code $code)"
      elif [ -n "$prev_r" ] && [ "$restarts" -gt "$prev_r" ]; then bad="crashed and was restarted automatically"
      fi
      if [ -n "$bad" ] && [ "$prev_bad" != "$bad" ]; then
        send "$name $bad" high "rotating_light" "Check its logs in Homelab Manager."; put "${key}_bad" "$bad"
        # Optional: the AI helper explains it in a follow-up message (skipped if the AI's PC is off).
        [ -x /opt/homelab/bin/homelab-ai ] && { /opt/homelab/bin/homelab-ai explain "$name" "$bad" >/dev/null 2>&1 & }
      elif [ -z "$bad" ] && [ -n "$prev_bad" ] && [ "$status" = "running" ]; then
        send "$name is running again" default "white_check_mark" "It recovered."; put "${key}_bad" ""
      fi
      put "${key}_restarts" "$restarts"
    done
  done
fi

# 2. Disk nearly full
if [ "${CHECK_DISK:-1}" = 1 ]; then
  pct=$(df --output=pcent / | tail -1 | tr -dc 0-9)
  if [ "$pct" -ge "${DISK_PCT:-85}" ]; then
    [ "$(get disk)" = 1 ] || { send "Server disk ${pct}% full" high "floppy_disk" "Free up space soon. Backups are in /opt/homelab/backups."; put disk 1; }
  elif [ "$pct" -lt $(( ${DISK_PCT:-85} - 5 )) ]; then put disk 0; fi
fi

# 3. Memory nearly full
if [ "${CHECK_MEM:-1}" = 1 ]; then
  tot=$(awk '/^MemTotal/{print $2}' /proc/meminfo); av=$(awk '/^MemAvailable/{print $2}' /proc/meminfo)
  used=$(( (tot - av) * 100 / tot ))
  if [ "$used" -ge "${MEM_PCT:-95}" ]; then
    [ "$(get mem)" = 1 ] || { send "Server memory ${used}% used" high "warning" "Nearly out of memory: stop a game server you aren't using."; put mem 1; }
  elif [ "$used" -lt $(( ${MEM_PCT:-95} - 5 )) ]; then put mem 0; fi
fi

# 4. Nightly backup failures (only once a run has finished)
L=/opt/homelab/backups/nightly.log
if [ "${CHECK_BACKUP:-1}" = 1 ] && [ -f "$L" ] && flock -n /tmp/homelab-backup.lock true 2>/dev/null; then
  last=$(grep '^=== ' "$L" | tail -1)
  if [ -n "$last" ] && [ "$last" != "$(get backup_seen)" ]; then
    fails=$(awk '/^=== /{b=""} /^FAIL/{b=b $2 " "} END{print b}' "$L")
    [ -n "$fails" ] && send "Nightly backup failed" high "x" "Failed: ${fails}. See Homelab Manager > Nightly backups."
    put backup_seen "$last"
  fi
fi

# 5. Anti-cheat warnings in the game server logs since the last check
if [ "${CHECK_CHEAT:-1}" = 1 ]; then
  since=$(get cheat_since); now=$(date -u +%Y-%m-%dT%H:%M:%SZ)
  if [ -n "$since" ]; then
    for c in minecraft rust terraria; do
      docker inspect "$c" >/dev/null 2>&1 || continue
      hits=$(docker logs --since "$since" "$c" 2>&1 | grep -iE 'moved too quickly|moved wrongly|flying is not enabled|floating too long|violation|antihack|flyhack|speedhack|noclip|cheating attempt' | head -3)
      [ -n "$hits" ] && send "Cheat warning on $c" high "detective" "$hits"
    done
  fi
  put cheat_since "$now"
fi

# 6. Game servers going online/offline, posted to Discord for players
if [ "${ANNOUNCE:-0}" = 1 ] && [ -n "${DISCORD_WEBHOOK:-}" ]; then
  for id in $(hm_stacks); do
    for c in $(docker ps -a -q --filter "label=com.docker.compose.project=$id" 2>/dev/null); do
      read -r name status <<<"$(docker inspect -f '{{.Name}} {{.State.Status}}' "$c" | sed 's#^/##')"
      case "$name" in minecraft|terraria|rust|valheim|palworld|factorio|paper|bedrock|satisfactory|zomboid|enshrouded|vrising|corekeeper|sevendays|cs2|modpack) ;; *) continue ;; esac
      label=$(docker inspect -f '{{index .Config.Labels "homelab.name"}}' "$c")
      { [ -z "$label" ] || [ "$label" = "<no value>" ]; } && label="$name"
      key="a_$(echo "$name" | tr -c 'A-Za-z0-9_\n' '_')"; prev=$(get "$key")
      if [ "$status" = running ] && [ "$prev" != running ]; then
        [ -n "$prev" ] && discord "🟢 **$label** is online"; put "$key" running
      elif [ "$status" != running ] && [ "$prev" = running ]; then
        discord "🔴 **$label** is offline"; put "$key" "$status"
      elif [ -z "$prev" ]; then put "$key" "$status"; fi
    done
  done
fi
"#;

#[derive(Serialize, Deserialize, Debug, PartialEq, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Checks {
    crash: bool,
    disk: bool,
    mem: bool,
    backup: bool,
    cheat: bool,
}

#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AlertsStatus {
    available: bool,
    enabled: bool,
    /// Full subscribe URL, e.g. https://ntfy.sh/homelab-3f9a...
    url: Option<String>,
    checks: Checks,
    disk_pct: u8,
    mem_pct: u8,
    discord_webhook: String,
    announce: bool,
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn alerts_status() -> Result<AlertsStatus, String> {
    let out = ssh::run(format!(
        "command -v crontab >/dev/null && echo HAVECRON; crontab -l 2>/dev/null | grep -qF '{MARK}' && [ -x {SCRIPT_PATH} ] && echo ENABLED; cat {CONF} 2>/dev/null; true"
    ))
    .await?;
    Ok(parse_status(&out))
}

fn parse_status(out: &str) -> AlertsStatus {
    let conf = |k: &str| out.lines().find_map(|l| l.strip_prefix(&format!("{k}=")).map(str::to_string));
    let flag = |k: &str| conf(k).map(|v| v == "1").unwrap_or(true);
    let url = match (conf("NTFY_URL"), conf("TOPIC")) {
        (Some(u), Some(t)) if !t.is_empty() => Some(format!("{u}/{t}")),
        _ => None,
    };
    AlertsStatus {
        available: out.lines().any(|l| l == "HAVECRON"),
        enabled: out.lines().any(|l| l == "ENABLED"),
        url,
        checks: Checks { crash: flag("CHECK_CRASH"), disk: flag("CHECK_DISK"), mem: flag("CHECK_MEM"), backup: flag("CHECK_BACKUP"), cheat: flag("CHECK_CHEAT") },
        disk_pct: conf("DISK_PCT").and_then(|v| v.parse().ok()).unwrap_or(85),
        mem_pct: conf("MEM_PCT").and_then(|v| v.parse().ok()).unwrap_or(95),
        discord_webhook: conf("DISCORD_WEBHOOK").unwrap_or_default(),
        announce: conf("ANNOUNCE").map(|v| v == "1").unwrap_or(false),
    }
}

/// Save settings and turn alerts on or off. Keeps the existing topic; makes a
/// new random one the first time.
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn alerts_set(enabled: bool, checks: Checks, disk_pct: u8, mem_pct: u8, discord_webhook: String, announce: bool) -> Result<(), String> {
    if !(50..=99).contains(&disk_pct) || !(50..=99).contains(&mem_pct) {
        return Err("Thresholds must be between 50 and 99 %.".into());
    }
    let webhook = discord_webhook.trim().to_string();
    if !valid_webhook(&webhook) {
        return Err("That doesn't look like a Discord webhook URL (https://discord.com/api/webhooks/…).".into());
    }
    if enabled {
        ssh::run_with_input(
            format!("mkdir -p /opt/homelab/bin && cat > {SCRIPT_PATH}.tmp && chmod 755 {SCRIPT_PATH}.tmp && mv -f {SCRIPT_PATH}.tmp {SCRIPT_PATH}"),
            CHECKER.replace("__HM_SH__", crate::docker::HM_SH).into_bytes(),
        )
        .await?;
    }
    let b = |v: bool| if v { 1 } else { 0 };
    let cron_line = if enabled { format!("echo '*/5 * * * * {SCRIPT_PATH} {MARK}'") } else { "true".into() };
    ssh::run_script(format!(
        r#"
set -u
{CRON_CHECK}
T=$(grep -m1 '^TOPIC=' {CONF} 2>/dev/null | cut -d= -f2)
[ -n "$T" ] || T="homelab-$(od -An -N12 -tx1 /dev/urandom | tr -d ' \n')"
[ ${{#T}} -ge 30 ] || {{ echo "Couldn't make a private alert topic." >&2; exit 1; }}
umask 077
cat > {CONF} <<EOF
NTFY_URL=https://ntfy.sh
TOPIC=$T
CHECK_CRASH={}
CHECK_DISK={}
CHECK_MEM={}
CHECK_BACKUP={}
CHECK_CHEAT={}
DISK_PCT={disk_pct}
MEM_PCT={mem_pct}
DISCORD_WEBHOOK={webhook}
ANNOUNCE={}
EOF
{{ crontab -l 2>/dev/null | grep -vF '{MARK}'; {cron_line}; }} | crontab -
"#,
        b(checks.crash),
        b(checks.disk),
        b(checks.mem),
        b(checks.backup),
        b(checks.cheat),
        b(announce)
    ))
    .await
    .map(|_| ())
}

/// Empty, or a Discord webhook URL with only URL-safe characters.
fn valid_webhook(w: &str) -> bool {
    w.is_empty()
        || ((w.starts_with("https://discord.com/api/webhooks/") || w.starts_with("https://discordapp.com/api/webhooks/"))
            && w.len() < 200
            && w.chars().all(|c| c.is_ascii_alphanumeric() || "/:._-".contains(c)))
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn alerts_test() -> Result<(), String> {
    ssh::run(format!(
        "[ -x {SCRIPT_PATH} ] || {{ echo 'Turn alerts on first.' >&2; exit 1; }}; {SCRIPT_PATH} --test || {{ echo 'Sending to ntfy failed. Does the server have internet access?' >&2; exit 1; }}"
    ))
    .await
    .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status() {
        let s = parse_status("HAVECRON\nENABLED\nNTFY_URL=https://ntfy.sh\nTOPIC=homelab-abc\nCHECK_CHEAT=0\nDISK_PCT=90\n");
        assert!(s.available && s.enabled);
        assert_eq!(s.url.as_deref(), Some("https://ntfy.sh/homelab-abc"));
        assert!(s.checks.crash && !s.checks.cheat);
        assert_eq!((s.disk_pct, s.mem_pct), (90, 95));
        let off = parse_status("HAVECRON\n");
        assert!(!off.enabled && off.url.is_none());
    }

    #[test]
    fn webhooks() {
        assert!(valid_webhook(""));
        assert!(valid_webhook("https://discord.com/api/webhooks/123/abc-DEF_9"));
        assert!(!valid_webhook("https://evil.example/hook"));
        assert!(!valid_webhook("https://discord.com/api/webhooks/1/x; rm -rf /"));
    }

    #[test]
    fn checker_has_no_rust_leftovers() {
        assert!(CHECKER.starts_with("#!/usr/bin/env bash"));
        assert!(CHECKER.contains("{{.Name}}"));
    }
}
