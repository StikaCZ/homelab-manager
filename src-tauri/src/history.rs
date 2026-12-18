//! Player history: who played, from which IP, when, and for how long.
//!
//! A small recorder (/opt/homelab/bin/homelab-players, Python) runs every
//! 2 minutes from the server user's crontab. It reads each game server's log since its
//! last run and appends joins/leaves to /opt/homelab/players/events.tsv:
//!   time \t server \t join|leave|restart|stop \t name \t ip \t steam-id
//! Restarts and stops end everyone's session. The app turns these events into
//! sessions and totals. IPs stay on the server; the app only displays them.

use std::collections::HashMap;

use serde::Serialize;

use crate::docker::is_valid_id;
use crate::ssh;
use crate::ssh::CRON_CHECK;

pub(crate) const SCRIPT_PATH: &str = "/opt/homelab/bin/homelab-players";
const EVENTS: &str = "/opt/homelab/players/events.tsv";
const MARK: &str = "# homelab-manager players";

/// The recorder. Plain Python; no Rust formatting inside.
pub(crate) const RECORDER: &str = r##"#!/usr/bin/env python3
# Installed by Homelab Manager: records players joining and leaving the game servers.
import calendar, fcntl, json, os, re, subprocess, time, urllib.request

DIR = "/opt/homelab/players"
EV, ST = DIR + "/events.tsv", DIR + "/state.json"
os.makedirs(DIR, exist_ok=True)
lock = open(DIR + "/.lock", "w")
try:
    fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
except OSError:
    raise SystemExit(0)
state = json.load(open(ST)) if os.path.exists(ST) else {}

KIND = {"minecraft": "mc", "paper": "mc", "terraria": "tml", "rust": "rust"}
TS = re.compile(r"^(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d)(?:\.\d+)?Z (.*)$")
MC_IN = re.compile(r"(\w{1,16})\[/([0-9a-fA-F.:]+):\d+\] logged in")
MC_OUT = re.compile(r"\]: (?:System chat: )?(\w{1,16}) left the game")
TM_CONN = re.compile(r"^[:\s]*([\d.]+):\d+ is connecting")
TM_IN = re.compile(r"^[:\s]*(.+?) has joined\.")
TM_OUT = re.compile(r"^[:\s]*(.+?) has left\.")
RU_IN = re.compile(r"([\d.]+):\d+/(\d{17})/(.+?) joined \[")
RU_OUT = re.compile(r"([\d.]+):\d+/(\d{17})/(.+?) disconnecting")

ANSI = re.compile(r"\x1b\[[0-9;?]*[A-Za-z]|\x1b\][^\x07]*\x07")

def clean(v):
    # Terraria's console colours its text: drop those codes so names are just names.
    return re.sub(r"[\t\r\n]", " ", ANSI.sub("", v or "")).strip()[:40]

def sh(args):
    p = subprocess.run(args, capture_output=True, text=True, errors="replace")
    return p.stdout + p.stderr

out = []
for c, kind in KIND.items():
    info = sh(["docker", "inspect", "-f", "{{.State.StartedAt}} {{.State.Running}}", c]).split()
    if len(info) != 2 or not info[0][:4].isdigit():
        continue
    started, running = info[0][:19], info[1] == "true"
    st = state.get(c, {})
    if st.get("started") and st["started"] != started:
        out.append((started, c, "restart", "", "", ""))
    since = st.get("since")
    logs = sh(["docker", "logs", "--timestamps"] + (["--since", since + "Z"] if since else []) + [c])
    newest, last_ip = since, ""
    # Split on newlines only: Minecraft's console redraws its prompt with a carriage return
    # inside each line, and splitting there would separate the message from its timestamp.
    last_t = None
    for raw in logs.split("\n"):
        m = TS.match(raw.replace("\r", ""))
        if m:
            t, msg = m.group(1), m.group(2)
            last_t = t
        elif last_t and raw.strip():
            # A message continued on the next line without its own timestamp (the console's
            # prompt redraw splits some lines): it belongs to the line before.
            t, msg = last_t, raw
        else:
            continue
        if since and t <= since:
            continue
        newest = t
        if kind == "mc":
            x = MC_IN.search(msg)
            if x:
                out.append((t, c, "join", x.group(1), x.group(2), ""))
                continue
            x = MC_OUT.search(msg)
            if x:
                out.append((t, c, "leave", x.group(1), "", ""))
        elif kind == "tml":
            x = TM_CONN.match(msg)
            if x:
                last_ip = x.group(1)
                continue
            x = TM_IN.match(msg)
            if x:
                out.append((t, c, "join", x.group(1), last_ip, ""))
                last_ip = ""
                continue
            x = TM_OUT.match(msg)
            if x:
                out.append((t, c, "leave", x.group(1), "", ""))
        else:
            x = RU_IN.search(msg)
            if x:
                out.append((t, c, "join", x.group(3), x.group(1), x.group(2)))
                continue
            x = RU_OUT.search(msg)
            if x:
                out.append((t, c, "leave", x.group(3), x.group(1), x.group(2)))
    if st.get("running") and not running:
        out.append((time.strftime("%Y-%m-%dT%H:%M:%S", time.gmtime()), c, "stop", "", "", ""))
    state[c] = {"since": newest, "started": started, "running": running}

# --- Join notifications ------------------------------------------------------
# Who's online per server (kept up to date even while notifications are off).
online, left = state.setdefault("_online", {}), state.setdefault("_left", {})
try:
    ncfg = json.load(open(DIR + "/notify.json"))
except Exception:
    ncfg = {}
conf = {}
try:
    for line in open("/opt/homelab/alerts.conf"):
        k, _, v = line.strip().partition("=")
        conf[k] = v
except OSError:
    pass
skip = {n.strip().lower() for n in ncfg.get("skip", []) if n.strip()}
labels, msgs, now = {}, [], time.time()

def label(c):
    if c not in labels:
        v = sh(["docker", "inspect", "-f", '{{index .Config.Labels "homelab.name"}}', c]).strip()
        labels[c] = v if v and v != "<no value>" and "Error" not in v else c
    return labels[c]

for t, c, what, name, ip, sid in out:
    people = set(online.get(c, []))
    if what in ("restart", "stop"):
        people = set()
    elif what == "join":
        people.add(name)
    elif what == "leave":
        people.discard(name)
    online[c] = sorted(people)
    if not ncfg.get("enabled") or what not in ("join", "leave") or name.lower() in skip:
        continue
    try:
        age = now - calendar.timegm(time.strptime(t, "%Y-%m-%dT%H:%M:%S"))
    except ValueError:
        continue
    if age > 900:  # old log lines (e.g. the first run reads the whole log): don't flood
        continue
    key = c + "/" + name
    others = [p for p in online[c] if p != name]
    if what == "join":
        if now - left.get(key, 0) < 600:  # quick reconnect: not news
            continue
        body = ("Also online: " + ", ".join(others)) if others else "First one on."
        msgs.append((name + " joined " + label(c), body, "**%s** joined **%s**" % (name, label(c))))
    else:
        left[key] = now
        if ncfg.get("leaves"):
            body = ("Still online: " + ", ".join(others)) if others else "Nobody's on now."
            msgs.append((name + " left " + label(c), body, "**%s** left **%s**" % (name, label(c))))

def post(url, data, headers):
    try:
        urllib.request.urlopen(urllib.request.Request(url, data=data, headers=headers, method="POST"), timeout=10).close()
    except Exception:
        pass

if len(msgs) > 4:  # lots at once: one summary instead of a burst
    msgs = [("%d players joined or left" % len(msgs), "; ".join(m[0] for m in msgs)[:900], "; ".join(m[2] for m in msgs)[:1800])]
for title, body, md in msgs:
    if ncfg.get("phone", True) and conf.get("TOPIC"):
        post(conf.get("NTFY_URL", "https://ntfy.sh") + "/" + conf["TOPIC"], body.encode(),
             {"Title": title.encode("ascii", "replace").decode(), "Tags": "video_game", "Priority": "default"})
    if ncfg.get("discord") and conf.get("DISCORD_WEBHOOK", "").startswith("https://"):
        post(conf["DISCORD_WEBHOOK"], json.dumps({"content": "🎮 " + md}).encode(), {"Content-Type": "application/json"})

if out:
    with open(EV, "a") as f:
        for e in out:
            f.write("\t".join(clean(v) for v in e) + "\n")
    lines = open(EV).read().splitlines()
    if len(lines) > 100000:
        open(EV, "w").write("\n".join(lines[-100000:]) + "\n")
json.dump(state, open(ST + ".tmp", "w"))
os.replace(ST + ".tmp", ST)
"##;

#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    start: String,
    /// None while still online.
    end: Option<String>,
    secs: u64,
    ip: String,
}

#[derive(Serialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct PlayerStats {
    name: String,
    steam_id: Option<String>,
    /// Newest first.
    ips: Vec<String>,
    first_seen: String,
    last_seen: String,
    sessions: usize,
    total_secs: u64,
    online: bool,
    /// Newest first, up to 50.
    recent: Vec<Session>,
}

#[derive(Serialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct History {
    tracking: bool,
    players: Vec<PlayerStats>,
}

/// Seconds between two "YYYY-MM-DDTHH:MM:SS" UTC timestamps.
fn secs_between(a: &str, b: &str) -> u64 {
    fn epoch(t: &str) -> Option<i64> {
        let d = |r: std::ops::Range<usize>| t.get(r)?.parse::<i64>().ok();
        let (y, mo, da, h, mi, s) = (d(0..4)?, d(5..7)?, d(8..10)?, d(11..13)?, d(14..16)?, d(17..19)?);
        // days from civil (Howard Hinnant's algorithm)
        let y2 = if mo <= 2 { y - 1 } else { y };
        let era = y2.div_euclid(400);
        let yoe = y2 - era * 400;
        let doy = (153 * (if mo > 2 { mo - 3 } else { mo + 9 }) + 2) / 5 + da - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        Some((era * 146097 + doe - 719468) * 86400 + h * 3600 + mi * 60 + s)
    }
    match (epoch(a), epoch(b)) {
        (Some(x), Some(y)) if y > x => (y - x) as u64,
        _ => 0,
    }
}

fn now_utc() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let days = secs.div_euclid(86400);
    let rem = secs.rem_euclid(86400);
    // civil from days (Hinnant)
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}", rem / 3600, rem % 3600 / 60, rem % 60)
}

/// Turn the event lines for one server into per-player stats.
fn build(events: &str, running: bool, now: &str) -> Vec<PlayerStats> {
    struct Open {
        start: String,
        ip: String,
    }
    let mut players: HashMap<String, PlayerStats> = HashMap::new();
    let mut open: HashMap<String, Open> = HashMap::new();

    let close = |players: &mut HashMap<String, PlayerStats>, key: &str, o: Open, end: &str| {
        if let Some(p) = players.get_mut(key) {
            let secs = secs_between(&o.start, end);
            p.total_secs += secs;
            p.sessions += 1;
            p.last_seen = end.to_string();
            p.recent.push(Session { start: o.start, end: Some(end.to_string()), secs, ip: o.ip });
        }
    };

    for line in events.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 6 {
            continue;
        }
        let (t, kind, ip, sid) = (f[0], f[2], f[4], f[5]);
        let name = strip_ansi(f[3]);
        let name = name.as_str();
        match kind {
            "restart" | "stop" => {
                for (key, o) in open.drain().collect::<Vec<_>>() {
                    close(&mut players, &key, o, t);
                }
            }
            "join" | "leave" if !name.is_empty() => {
                let key = if sid.is_empty() { name.to_lowercase() } else { sid.to_string() };
                let p = players.entry(key.clone()).or_insert_with(|| PlayerStats {
                    name: name.to_string(),
                    steam_id: (!sid.is_empty()).then(|| sid.to_string()),
                    ips: vec![],
                    first_seen: t.to_string(),
                    last_seen: t.to_string(),
                    sessions: 0,
                    total_secs: 0,
                    online: false,
                    recent: vec![],
                });
                p.name = name.to_string();
                p.last_seen = t.to_string();
                if !ip.is_empty() {
                    p.ips.retain(|x| x != ip);
                    p.ips.insert(0, ip.to_string());
                }
                if let Some(o) = open.remove(&key) {
                    close(&mut players, &key, o, t); // leave, or a re-join without a leave
                }
                if kind == "join" {
                    let ip = if ip.is_empty() { players[&key].ips.first().cloned().unwrap_or_default() } else { ip.to_string() };
                    open.insert(key, Open { start: t.to_string(), ip });
                }
            }
            _ => {}
        }
    }
    // Still-open sessions: online now if the server is running, otherwise unknown end.
    for (key, o) in open {
        if let Some(p) = players.get_mut(&key) {
            if running {
                let secs = secs_between(&o.start, now);
                p.online = true;
                p.total_secs += secs;
                p.sessions += 1;
                p.last_seen = now.to_string();
                p.recent.push(Session { start: o.start, end: None, secs, ip: o.ip });
            }
        }
    }
    let mut list: Vec<PlayerStats> = players
        .into_values()
        .map(|mut p| {
            p.recent.reverse();
            p.recent.truncate(50);
            p
        })
        .collect();
    list.sort_by(|a, b| b.online.cmp(&a.online).then(b.last_seen.cmp(&a.last_seen)));
    list
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn players_history(game: String) -> Result<History, String> {
    if !is_valid_id(&game) {
        return Err("Bad server name.".into());
    }
    let out = ssh::run(format!(
        "[ -x {SCRIPT_PATH} ] && crontab -l 2>/dev/null | grep -qF '{MARK}' && echo TRACKING; \
         echo @@RUN@@; docker inspect -f '{{{{.State.Running}}}}' {game} 2>/dev/null; \
         echo @@EV@@; grep -F \"$(printf '\\t{game}\\t')\" {EVENTS} 2>/dev/null | tail -n 50000; true"
    ))
    .await?;
    let tracking = out.lines().next() == Some("TRACKING");
    let running = out.split("@@RUN@@").nth(1).map(|s| s.split("@@EV@@").next().unwrap_or("").trim() == "true").unwrap_or(false);
    let events = out.split("@@EV@@").nth(1).unwrap_or("");
    Ok(History { tracking, players: build(events, running, &now_utc()) })
}

/// Install the recorder and run it every 2 minutes (and once right away).
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn players_tracking_enable() -> Result<(), String> {
    ssh::run_with_input(
        format!("mkdir -p /opt/homelab/bin && cat > {SCRIPT_PATH}.tmp && chmod 755 {SCRIPT_PATH}.tmp && mv -f {SCRIPT_PATH}.tmp {SCRIPT_PATH}"),
        RECORDER.as_bytes().to_vec(),
    )
    .await?;
    ssh::run_script(format!(
        "{CRON_CHECK}\n\
         {{ crontab -l 2>/dev/null | grep -vF '{MARK}'; echo '*/2 * * * * {SCRIPT_PATH} {MARK}'; }} | crontab -\n\
         {SCRIPT_PATH} || {{ echo 'The recorder failed on its first run.' >&2; exit 1; }}\n"
    ))
    .await
    .map(|_| ())
}

const NOTIFY: &str = "/opt/homelab/players/notify.json";

#[derive(serde::Deserialize, Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct JoinNotify {
    enabled: bool,
    /// Also when someone leaves.
    leaves: bool,
    /// Push to the phone (ntfy topic from Alerts).
    phone: bool,
    /// Post to the Discord webhook from Alerts.
    discord: bool,
    /// Player names to stay quiet about (e.g. yourself).
    skip: Vec<String>,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct JoinNotifyStatus {
    config: JoinNotify,
    /// Phone alerts are set up (there's an ntfy topic to send to).
    has_phone: bool,
    has_discord: bool,
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn join_notify_get() -> Result<JoinNotifyStatus, String> {
    let out = ssh::run(format!("cat {NOTIFY} 2>/dev/null; echo; echo @@CONF@@; grep -E '^(TOPIC|DISCORD_WEBHOOK)=' /opt/homelab/alerts.conf 2>/dev/null; true")).await?;
    let (json_part, conf) = out.split_once("@@CONF@@").unwrap_or((&out, ""));
    let config = serde_json::from_str(json_part.trim()).unwrap_or(JoinNotify { enabled: false, leaves: false, phone: true, discord: false, skip: vec![] });
    let has = |k: &str| conf.lines().any(|l| l.strip_prefix(k).is_some_and(|v| v.len() > 1));
    Ok(JoinNotifyStatus { config, has_phone: has("TOPIC="), has_discord: has("DISCORD_WEBHOOK=https") })
}

/// Save, and make sure the (updated) recorder is installed and running.
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn join_notify_set(config: JoinNotify) -> Result<(), String> {
    let mut c = config;
    c.skip = c.skip.iter().map(|s| s.trim().chars().filter(|ch| !ch.is_control()).take(40).collect::<String>()).filter(|s| !s.is_empty()).take(50).collect();
    let json = serde_json::to_string(&c).map_err(|e| e.to_string())?;
    ssh::run_with_input(format!("mkdir -p /opt/homelab/players && cat > {NOTIFY}.tmp && mv -f {NOTIFY}.tmp {NOTIFY}"), json.into_bytes()).await?;
    if c.enabled {
        players_tracking_enable().await?;
    }
    Ok(())
}

/// Drop terminal colour codes ("\x1b[39;49m") that Terraria's console puts around names.
pub(crate) fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\x1b' {
            if it.peek() == Some(&'[') {
                it.next();
                for d in it.by_ref() {
                    if d.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
            continue;
        }
        out.push(c);
    }
    out.trim().to_string()
}

#[cfg(test)]
mod tests {
    #[test]
    fn strips_colour_codes() {
        assert_eq!(super::strip_ansi("\x1b[39;49mSteve"), "Steve");
        assert_eq!(super::strip_ansi("Steve"), "Steve");
    }

    use super::*;

    #[test]
    fn time_maths() {
        assert_eq!(secs_between("2026-12-03T19:00:00", "2026-12-03T20:30:15"), 5415);
        assert_eq!(secs_between("2026-12-31T23:00:00", "2027-01-01T01:00:00"), 7200);
        assert_eq!(secs_between("bad", "2027-01-01T01:00:00"), 0);
        assert_eq!(now_utc().len(), 19);
    }

    #[test]
    fn sessions() {
        let ev = "\
2026-12-03T18:00:00\tminecraft\tjoin\tSam\t192.168.0.20\t
2026-12-03T19:00:00\tminecraft\tleave\tSam\t\t
2026-12-03T19:10:00\tminecraft\tjoin\tBob\t85.12.4.9\t
2026-12-03T19:40:00\tminecraft\trestart\t\t\t
2026-12-03T20:00:00\tminecraft\tjoin\tSam\t192.168.0.21\t
";
        let p = build(ev, true, "2026-12-03T20:30:00");
        let sam = p.iter().find(|x| x.name == "Sam").unwrap();
        assert!(sam.online);
        assert_eq!(sam.sessions, 2);
        assert_eq!(sam.total_secs, 3600 + 1800);
        assert_eq!(sam.ips, vec!["192.168.0.21", "192.168.0.20"]);
        assert_eq!(sam.recent[0].end, None);
        let bob = p.iter().find(|x| x.name == "Bob").unwrap();
        assert!(!bob.online);
        assert_eq!(bob.total_secs, 1800, "the restart ended Bob's session");
        assert_eq!(p[0].name, "Sam", "online players first");
    }

    #[test]
    fn rust_players_keyed_by_steam_id() {
        let ev = "2026-12-03T18:00:00\trust\tjoin\tOldName\t1.2.3.4\t76561198000000001\n2026-12-03T18:30:00\trust\tleave\tNewName\t1.2.3.4\t76561198000000001\n";
        let p = build(ev, false, "2026-12-03T20:00:00");
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].name, "NewName");
        assert_eq!(p[0].steam_id.as_deref(), Some("76561198000000001"));
    }
}
