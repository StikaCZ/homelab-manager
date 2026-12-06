//! Weekly summary: once a week, a short report to your phone and/or Discord.
//!
//! /opt/homelab/bin/homelab-summary (Python) runs from the server user's crontab. It reads
//! player history (events.tsv), the nightly-backup log, the auto-update log and
//! the disk, and sends through the phone-alert settings (alerts.conf). Settings
//! live in /opt/homelab/summary.json; on/off and the time are the cron line.

use serde::{Deserialize, Serialize};

use crate::ssh;

pub(crate) const SCRIPT_PATH: &str = "/opt/homelab/bin/homelab-summary";
const CONF: &str = "/opt/homelab/summary.json";
const MARK: &str = "# homelab-manager weekly summary";

pub const SUMMARY: &str = r###"#!/usr/bin/env python3
# Installed by Homelab Manager: a weekly summary to your phone / Discord.
import calendar, json, os, re, shutil, sys, time, urllib.request
from collections import defaultdict

NOW = time.time()
WEEK = 7 * 86400
try:
    cfg = json.load(open("/opt/homelab/summary.json"))
except Exception:
    cfg = {}
name = cfg.get("name") or "Your homelab"
dry = "--print" in sys.argv

def ts(t):
    try:
        return calendar.timegm(time.strptime(t[:19], "%Y-%m-%dT%H:%M:%S"))
    except ValueError:
        return None

def hours(secs):
    h = secs / 3600
    return "%.0f h" % h if h >= 10 else ("%.1f h" % h if h >= 1 else "%d min" % max(1, round(secs / 60)))

def label(c):
    try:
        import subprocess
        v = subprocess.run(["docker", "inspect", "-f", '{{index .Config.Labels "homelab.name"}}', c], capture_output=True, text=True).stdout.strip()
        return v if v and v != "<no value>" else c
    except Exception:
        return c

# --- Players: sessions from join/leave events ---------------------------------
per_game, per_player, first_seen = defaultdict(float), defaultdict(float), {}
open_s = {}   # (game, name) -> start
try:
    lines = open("/opt/homelab/players/events.tsv").read().splitlines()
except OSError:
    lines = []
def close(key, end):
    start = open_s.pop(key, None)
    if start is None:
        return
    a, b = max(start, NOW - WEEK), min(end, NOW)
    if b > a:
        per_game[key[0]] += b - a
        per_player[key[1]] += b - a
for line in lines:
    f = line.split("\t")
    if len(f) < 4:
        continue
    t = ts(f[0])
    if t is None:
        continue
    game, what, who = f[1], f[2], re.sub(r"\x1b\[[0-9;?]*[A-Za-z]", "", f[3]).strip()
    if what == "join":
        first_seen.setdefault(who, t)
        if (game, who) in open_s:
            close((game, who), t)
        open_s[(game, who)] = t
    elif what == "leave":
        close((game, who), t)
    elif what in ("restart", "stop"):
        for k in [k for k in open_s if k[0] == game]:
            close(k, t)
for k in list(open_s):
    close(k, NOW)   # still online
players = sorted(per_player.items(), key=lambda x: -x[1])
new = sorted(n for n, t in first_seen.items() if t >= NOW - WEEK)

# --- Backups: nightly runs this week -------------------------------------------
ok = fail = 0
failed = set()
try:
    run_t = None
    for line in open("/opt/homelab/backups/nightly.log"):
        if line.startswith("=== "):
            try:
                run_t = time.mktime(time.strptime(line[4:23], "%Y-%m-%d %H:%M:%S"))
            except ValueError:
                run_t = None
        elif run_t and run_t >= NOW - WEEK:
            if line.startswith("OK\t"):
                ok += 1
            elif line.startswith("FAIL\t"):
                fail += 1
                failed.add(line.split("\t")[1])
except OSError:
    pass

# --- Automatic updates this week ------------------------------------------------
updated = []
try:
    for line in open("/opt/homelab/backups/autoupdate.log"):
        f = line.rstrip("\n").split("\t")
        if len(f) >= 3 and f[1] == "UPDATED":
            try:
                if time.mktime(time.strptime(f[0], "%Y-%m-%d %H:%M:%S")) >= NOW - WEEK:
                    updated.append(f[2])
            except ValueError:
                pass
except OSError:
    pass

# --- Disk -----------------------------------------------------------------------
du = shutil.disk_usage("/")
disk_pct = round(du.used * 100 / du.total)

# --- Message --------------------------------------------------------------------
out = []
if per_game:
    total = sum(per_game.values())
    out.append("🎮 %s played this week by %d player%s" % (hours(total), len(per_player), "" if len(per_player) == 1 else "s"))
    for g, s in sorted(per_game.items(), key=lambda x: -x[1])[:5]:
        out.append("   • %s: %s" % (label(g), hours(s)))
    if players:
        out.append("🏆 Most played: " + ", ".join("%s (%s)" % (n, hours(s)) for n, s in players[:3]))
    if new:
        out.append("👋 New this week: " + ", ".join(new[:8]) + (" +%d more" % (len(new) - 8) if len(new) > 8 else ""))
else:
    out.append("🎮 Nobody played this week.")
if ok or fail:
    out.append("💾 Backups: %d saved" % ok + (", %d failed (%s)" % (fail, ", ".join(sorted(failed))) if fail else ", all fine"))
else:
    out.append("💾 Backups: none this week (nightly backups are off?)")
if updated:
    uniq = sorted(set(updated))
    out.append("⬆️ Updated automatically: " + ", ".join(label(u) for u in uniq))
out.append("🗄 Disk: %d%% used, %.0f GB free" % (disk_pct, du.free / 1e9) + (" ⚠️" if disk_pct >= 85 else ""))
body = "\n".join(out)
title = "Weekly summary · " + name

if dry:
    print(title)
    print(body)
    sys.exit(0)

conf = {}
try:
    for line in open("/opt/homelab/alerts.conf"):
        k, _, v = line.strip().partition("=")
        conf[k] = v
except OSError:
    pass
def post(url, data, headers):
    urllib.request.urlopen(urllib.request.Request(url, data=data, headers=headers, method="POST"), timeout=15).close()
sent = 0
if cfg.get("phone", True) and conf.get("TOPIC"):
    post(conf.get("NTFY_URL", "https://ntfy.sh") + "/" + conf["TOPIC"], body.encode(),
         {"Title": title.encode("ascii", "replace").decode(), "Tags": "bar_chart", "Priority": "low"})
    sent += 1
if cfg.get("discord") and conf.get("DISCORD_WEBHOOK", "").startswith("https://"):
    post(conf["DISCORD_WEBHOOK"], json.dumps({"content": ("**%s**\n%s" % (title, body))[:1900]}).encode(), {"Content-Type": "application/json"})
    sent += 1
if not sent:
    sys.exit("Nowhere to send it: turn on phone alerts or add a Discord webhook on the Alerts page.")
"###;

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SummaryConfig {
    enabled: bool,
    /// 0 = Sunday … 6 = Saturday
    day: u8,
    hour: u8,
    phone: bool,
    discord: bool,
    /// Your homelab's name, used in the title.
    name: String,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct SummaryStatus {
    config: SummaryConfig,
    has_phone: bool,
    has_discord: bool,
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn summary_get() -> Result<SummaryStatus, String> {
    let out = ssh::run(format!(
        "cat {CONF} 2>/dev/null; echo; echo @@CRON@@; crontab -l 2>/dev/null | grep -F '{MARK}' | head -1; echo @@CONF@@; grep -E '^(TOPIC|DISCORD_WEBHOOK)=' /opt/homelab/alerts.conf 2>/dev/null; true"
    ))
    .await?;
    let (json_part, rest) = out.split_once("@@CRON@@").unwrap_or((&out, ""));
    let (cron, conf) = rest.split_once("@@CONF@@").unwrap_or((rest, ""));
    let v: serde_json::Value = serde_json::from_str(json_part.trim()).unwrap_or_default();
    // "0 18 * * 0 /opt/homelab/bin/homelab-summary # …" -> hour 18, day 0
    let f: Vec<&str> = cron.split_whitespace().collect();
    let enabled = f.len() >= 5;
    let hour = f.get(1).and_then(|h| h.parse().ok()).unwrap_or(18);
    let day = f.get(4).and_then(|d| d.parse().ok()).unwrap_or(0);
    let has = |k: &str| conf.lines().any(|l| l.strip_prefix(k).is_some_and(|x| x.len() > 1));
    Ok(SummaryStatus {
        config: SummaryConfig {
            enabled,
            day,
            hour,
            phone: v["phone"].as_bool().unwrap_or(true),
            discord: v["discord"].as_bool().unwrap_or(false),
            name: v["name"].as_str().unwrap_or("").to_string(),
        },
        has_phone: has("TOPIC="),
        has_discord: has("DISCORD_WEBHOOK=https"),
    })
}

async fn install(cfg: &SummaryConfig) -> Result<(), String> {
    let name: String = cfg.name.chars().filter(|c| !c.is_control()).take(40).collect();
    let json = serde_json::json!({ "phone": cfg.phone, "discord": cfg.discord, "name": name }).to_string();
    ssh::run_with_input(
        format!("mkdir -p /opt/homelab/bin && cat > {SCRIPT_PATH}.tmp && chmod 755 {SCRIPT_PATH}.tmp && mv -f {SCRIPT_PATH}.tmp {SCRIPT_PATH}"),
        SUMMARY.as_bytes().to_vec(),
    )
    .await?;
    ssh::run_with_input(format!("cat > {CONF}.tmp && mv -f {CONF}.tmp {CONF}"), json.into_bytes()).await?;
    Ok(())
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn summary_set(config: SummaryConfig) -> Result<(), String> {
    if config.day > 6 || config.hour > 23 {
        return Err("Pick a day and an hour.".into());
    }
    install(&config).await?;
    let line = if config.enabled { format!("echo '0 {} * * {} {SCRIPT_PATH} {MARK}'", config.hour, config.day) } else { "true".into() };
    ssh::run_script(format!(
        "command -v crontab >/dev/null || {{ echo \"cron isn't installed on the server. Install it once with: sudo apt install cron\" >&2; exit 1; }}\n\
         {{ crontab -l 2>/dev/null | grep -vF '{MARK}'; {line}; }} | crontab -\n"
    ))
    .await
    .map(|_| ())
}

/// Send one right now (uses the saved settings). Returns the text that was sent.
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn summary_send_now(config: SummaryConfig) -> Result<String, String> {
    install(&config).await?;
    ssh::run(format!("{SCRIPT_PATH} && {SCRIPT_PATH} --print")).await.map(|o| o.trim().to_string())
}
