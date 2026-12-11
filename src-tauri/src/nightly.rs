//! Nightly automatic backups.
//!
//! Installs /opt/homelab/bin/homelab-backup on the server (built from the very
//! same backup steps as the "Backup now" button) and a line in your own
//! crontab that runs it once a night. No sudo needed. Each run appends a short
//! report to /opt/homelab/backups/nightly.log.

use serde::Serialize;

use crate::docker::HM_SH;
use crate::maintenance::{BACKUP_SCRIPT, COMMON, KEEP};
use crate::ssh;
use crate::ssh::CRON_CHECK;

const SCRIPT_PATH: &str = "/opt/homelab/bin/homelab-backup";
const LOG: &str = "/opt/homelab/backups/nightly.log";
const MARK: &str = "# homelab-manager nightly backup";
/// Written into the script, so an older copy on the server is noticed and replaced.
const STAMP: &str = concat!("# homelab-manager backup script ", env!("CARGO_PKG_VERSION"));

#[derive(Serialize, Debug, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct NightlyStatus {
    /// cron is installed on the server
    available: bool,
    enabled: bool,
    hour: Option<u8>,
    /// a backup run is going on right now
    running: bool,
    /// "2026-12-04 04:00:01", from the last run's header
    last_run: Option<String>,
    results: Vec<RunResult>,
}

#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RunResult {
    id: String,
    ok: bool,
    /// backup file name, or the error
    detail: String,
}

/// The backup steps as a bash function `backup_one ID "NAMES"` (also used by auto-updates).
pub fn backup_function() -> String {
    let body = [COMMON, BACKUP_SCRIPT]
        .concat()
        .replace("__HM_SH__", crate::docker::HM_SH)
        .replace("ID=__ID__", "ID=\"$1\"")
        .replace("NAMES=\"__NAMES__\"", "NAMES=\"$2\"")
        .replace("__KEEP_PLUS_ONE__", &(KEEP + 1).to_string());
    format!("backup_one() (\n{body}\n)\n")
}

/// The script that goes on the server.
fn server_script() -> String {
    let backup = backup_function();
    format!(
        r#"#!/usr/bin/env bash
{STAMP}
# Installed by Homelab Manager. Backs up every server (Docker Compose project), wherever its folder is.
# Each service is stopped for a moment while its archive is written.

{backup}
LOG={LOG}
mkdir -p /opt/homelab/backups
exec 9>/tmp/homelab-backup.lock
flock -n 9 || {{ echo "=== $(date '+%F %T') skipped: a backup is already running" >> "$LOG"; exit 0; }}
{{
  echo "=== $(date '+%F %T')"
  {HM_SH}
  for id in $(hm_stacks); do
    names=$(docker ps -a --filter "label=com.docker.compose.project=$id" --format '{{{{.Names}}}}' 2>/dev/null | tr '\n' ' ')
    [ -n "${{names// /}}" ] || continue
    if out=$(backup_one "$id" "$names" 2>&1); then
      echo "OK	$id	$(echo "$out" | tail -1)"
    else
      echo "FAIL	$id	$(echo "$out" | grep -v '^$' | tail -2 | tr '\n' ' ')"
    fi
  done
}} >> "$LOG"
tail -n 400 "$LOG" > "$LOG.tmp" && mv "$LOG.tmp" "$LOG"
"#
    )
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn nightly_status() -> Result<NightlyStatus, String> {
    let out = ssh::run_script(format!(
        r#"
command -v crontab >/dev/null && echo HAVECRON
line=$(crontab -l 2>/dev/null | grep -F '{MARK}' | head -1)
[ -n "$line" ] && [ -x {SCRIPT_PATH} ] && echo "CRON	$line"
pgrep -f {SCRIPT_PATH} >/dev/null && echo RUNNING
grep -qxF '{STAMP}' {SCRIPT_PATH} 2>/dev/null || echo OLDSCRIPT
echo LOG
[ -f {LOG} ] && awk '/^=== /{{buf=""}} {{buf=buf $0 "\n"}} END{{printf "%s", buf}}' {LOG}
true
"#
    ))
    .await?;
    let status = parse_status(&out);
    // Made by an older version of the app: put this version's script in place.
    if status.enabled && out.lines().any(|l| l == "OLDSCRIPT") {
        let _ = install_script().await;
    }
    Ok(status)
}

async fn install_script() -> Result<String, String> {
    ssh::run_with_input(
        format!("mkdir -p /opt/homelab/bin && cat > {SCRIPT_PATH}.tmp && chmod 755 {SCRIPT_PATH}.tmp && mv -f {SCRIPT_PATH}.tmp {SCRIPT_PATH}"),
        server_script().into_bytes(),
    )
    .await
}

/// Turn nightly backups on (at `hour`, 0–23) or off. Turning on also
/// (re)installs the script, so it always matches this version of the app.
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn nightly_set(enabled: bool, hour: u8) -> Result<(), String> {
    if hour > 23 {
        return Err("The hour must be between 0 and 23.".into());
    }
    if enabled {
        install_script().await?;
    }
    let new_line = if enabled { format!("echo '0 {hour} * * * {SCRIPT_PATH} {MARK}'") } else { "true".into() };
    ssh::run_script(format!(
        r#"
{CRON_CHECK}
{{ crontab -l 2>/dev/null | grep -vF '{MARK}'; {new_line}; }} | crontab -
"#
    ))
    .await
    .map(|_| ())
}

/// Start a backup run now, in the background on the server.
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn nightly_run_now() -> Result<(), String> {
    ssh::run(format!(
        "[ -x {SCRIPT_PATH} ] || {{ echo 'Turn nightly backups on first.' >&2; exit 1; }}; setsid nohup {SCRIPT_PATH} >/dev/null 2>&1 < /dev/null & echo started"
    ))
    .await
    .map(|_| ())
}

fn parse_status(out: &str) -> NightlyStatus {
    let mut s = NightlyStatus::default();
    let mut in_log = false;
    for line in out.lines() {
        if in_log {
            if let Some(ts) = line.strip_prefix("=== ") {
                s.last_run = Some(ts.trim().to_string());
            } else {
                let f: Vec<&str> = line.splitn(3, '\t').collect();
                if f.len() == 3 && (f[0] == "OK" || f[0] == "FAIL") {
                    s.results.push(RunResult { id: f[1].into(), ok: f[0] == "OK", detail: f[2].trim().into() });
                }
            }
            continue;
        }
        match line {
            "HAVECRON" => s.available = true,
            "RUNNING" => s.running = true,
            "LOG" => in_log = true,
            l if l.starts_with("CRON\t") => {
                s.enabled = true;
                // "0 4 * * * /opt/homelab/bin/homelab-backup # ..."
                s.hour = l[5..].split_whitespace().nth(1).and_then(|h| h.parse().ok());
            }
            _ => {}
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn script_is_complete() {
        let s = server_script();
        assert!(!s.contains("__"), "leftover placeholder");
        assert!(s.contains("ID=\"$1\""));
        assert!(s.contains("NAMES=\"$2\""));
        assert!(s.contains("{{.Names}}"));
        assert!(s.contains("hm_stacks"));
        assert!(s.contains("${names// /}"));
    }

    #[test]
    fn parses_status() {
        let out = "HAVECRON\nCRON\t0 4 * * * /opt/homelab/bin/homelab-backup # homelab-manager nightly backup\nLOG\n=== 2026-12-04 04:00:01\nOK\tjellyfin\tjellyfin-20261204-040001.tar.gz\nFAIL\tn8n\tNothing to back up\n";
        let s = parse_status(out);
        assert!(s.available && s.enabled && !s.running);
        assert_eq!(s.hour, Some(4));
        assert_eq!(s.last_run.as_deref(), Some("2026-12-04 04:00:01"));
        assert_eq!(s.results.len(), 2);
        assert!(s.results[0].ok);
        assert!(!s.results[1].ok);
    }

    #[test]
    fn off_when_no_cron_line() {
        let s = parse_status("HAVECRON\nLOG\n");
        assert!(s.available && !s.enabled && s.hour.is_none() && s.results.is_empty());
    }
}
