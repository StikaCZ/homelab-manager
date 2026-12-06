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
    restart: unless-stopped
    labels:
      homelab.name: "Status page"
      homelab.url: "http://LAN_IP:8099"
      homelab.backup: "/usr/share/nginx/html"
"#;

pub(crate) const GENERATOR: &str = r##"#!/usr/bin/env python3
# Installed by Homelab Manager: builds the public status page.
import html, json, os, re, subprocess, time
D = "/opt/homelab/status"
cfg = json.load(open(D + "/config.json"))
EV = "/opt/homelab/players/events.tsv"

def online_players(c):
    names, seen = [], False
    try:
        for line in open(EV):
            f = line.rstrip("\n").split("\t")
            if len(f) < 6 or f[1] != c:
                continue
            seen = True
            kind, name = f[2], re.sub(r"\x1b\[[0-9;?]*[A-Za-z]", "", f[3]).strip()
            if kind in ("restart", "stop"):
                names = []
            elif kind == "join" and name not in names:
                names.append(name)
            elif kind == "leave" and name in names:
                names.remove(name)
    except FileNotFoundError:
        return None
    return names if seen else None   # None: not a game (no player count)

rows, data = [], []
for s in cfg.get("servers", []):
    p = subprocess.run(["docker", "inspect", "-f", "{{.State.Running}} {{.State.StartedAt}}", s["id"]], capture_output=True, text=True)
    parts = p.stdout.split()
    up = bool(parts) and parts[0] == "true"
    players = online_players(s["id"]) if up else []
    count = None if players is None else len(players)
    item = {"name": s["name"], "online": up, "players": count, "address": s.get("address", ""), "how": s.get("how", "")}
    if cfg.get("showNames") and players:
        item["playerNames"] = players
    data.append(item)
    who = ""
    if up and count is not None:
        who = "%d playing" % count
        if cfg.get("showNames") and players:
            who += ": " + ", ".join(html.escape(n) for n in players)
    rows.append(
        '<section class="srv %s"><div class="top"><span class="dot"></span><h2>%s</h2><span class="state">%s</span></div>'
        '<p class="who">%s</p>%s%s</section>' % (
            "up" if up else "down", html.escape(s["name"]), "Online" if up else "Offline", who or "&nbsp;",
            ('<p class="addr"><code>%s</code></p>' % html.escape(s["address"])) if s.get("address") else "",
            ('<p class="how">%s</p>' % html.escape(s["how"])) if s.get("how") else ""))

title = html.escape(cfg.get("title") or "Our servers")
updated = time.strftime("%H:%M")
EMOJI = {"server": "🖥️", "house": "🏠", "castle": "🏰", "rocket": "🚀", "gamepad": "🎮", "mountain": "⛰️", "flame": "🔥", "tree": "🌲", "ghost": "👻",
         "cat": "🐱", "dog": "🐶", "zap": "⚡", "shield": "🛡️", "cloud": "☁️", "moon": "🌙", "crown": "👑", "bird": "🐦", "anchor": "⚓"}
ACCENT = {"blue": "#4c8dff", "green": "#3fb950", "purple": "#a371f7", "pink": "#db61a2", "orange": "#f0883e", "yellow": "#d4a72c", "red": "#e5534b", "teal": "#2ec4b6"}
import re, urllib.parse
emoji = EMOJI.get(cfg.get("icon") or "", "🎮")
col = cfg.get("color") or ""
accent = col if re.fullmatch(r"#[0-9a-fA-F]{6}", col) else ACCENT.get(col, "#66c0f4")
favicon = "data:image/svg+xml," + urllib.parse.quote("<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 100 100'><text y='.9em' font-size='90'>%s</text></svg>" % emoji)

# Look (chosen in the app): colours, background, list or grid, a message on top.
DARK = "--bg:#14171c;--card:#1b1f25;--border:#2a2e35;--text:#c8ccd2;--strong:#fff;--muted:#8f98a0;--code:#0e1013;"
LIGHT = "--bg:#f3f4f6;--card:#fff;--border:#dde1e6;--text:#2a3037;--strong:#0f1318;--muted:#66707a;--code:#eef1f4;"
MIDNIGHT = "--bg:#0b1020;--card:#121a30;--border:#1f2a48;--text:#cdd6f0;--strong:#fff;--muted:#8592b5;--code:#0a0f1d;"
theme = cfg.get("theme") or "dark"
if theme == "light":
    colours = ":root{%s}" % LIGHT
elif theme == "midnight":
    colours = ":root{%s}" % MIDNIGHT
elif theme == "auto":
    colours = ":root{%s}@media (prefers-color-scheme: light){:root{%s}}" % (DARK, LIGHT)
else:
    colours = ":root{%s}" % DARK
bg = cfg.get("background") or "glow"
BACKGROUNDS = {
    "plain": "var(--bg)",
    "glow": "radial-gradient(900px 400px at 50% -10%, ACC33, transparent 60%), var(--bg)",
    "gradient": "linear-gradient(160deg, ACC40, transparent 55%), var(--bg)",
    "stripes": "repeating-linear-gradient(135deg, ACC10 0 14px, transparent 14px 28px), var(--bg)",
}
background = BACKGROUNDS.get(bg, BACKGROUNDS["glow"]).replace("ACC", accent)
grid = cfg.get("layout") == "grid"
message = (cfg.get("message") or "").strip()
note = '<div class="note">%s</div>' % html.escape(message) if message else ""

CSS = """COLOURS
body{margin:0;font-family:system-ui,-apple-system,"Segoe UI",sans-serif;background:BACKGROUND;background-attachment:fixed;color:var(--text);min-height:100vh}
.logo{font-size:30px;margin-right:10px;vertical-align:-3px}
main{max-width:WIDTH;margin:0 auto;padding:40px 20px}h1{color:var(--strong);margin:0 0 4px}.sub{color:var(--muted);margin:0 0 26px}
.list{display:GRIDDISPLAY;grid-template-columns:repeat(auto-fill,minmax(280px,1fr));gap:12px}
.srv{background:var(--card);border:1px solid var(--border);border-radius:12px;padding:16px 18px;margin-bottom:SRVGAP}
.top{display:flex;align-items:center;gap:10px}.top h2{flex:1;margin:0;font-size:18px;color:var(--strong)}
.dot{width:10px;height:10px;border-radius:50%;background:#5d6b78}.up .dot{background:#3fb950;box-shadow:0 0 8px #3fb950}
.state{font-size:13px;font-weight:600;color:var(--muted)}.up .state{color:#3fb950}
.who{margin:8px 0 0;font-size:14px}.addr{margin:8px 0 0}code{background:var(--code);padding:4px 10px;border-radius:6px;color:ACCENT;font-size:15px}
.how{margin:6px 0 0;font-size:13px;color:var(--muted)}footer{color:var(--muted);font-size:12px;margin-top:20px;text-align:center}
.note{background:var(--card);border:1px solid ACCENT;border-left:4px solid ACCENT;border-radius:10px;padding:12px 16px;margin:0 0 18px;color:var(--strong)}
"""
css = (CSS.replace("COLOURS", colours).replace("BACKGROUND", background).replace("ACCENT", accent)
       .replace("WIDTH", "1000px" if grid else "760px").replace("GRIDDISPLAY", "grid" if grid else "block")
       .replace("SRVGAP", "0" if grid else "12px"))
page = ("<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">"
        "<meta http-equiv=\"refresh\" content=\"60\"><title>" + title + "</title><link rel=\"icon\" href=\"" + favicon + "\"><style>" + css + "</style></head>"
        "<body><main><h1><span class=\"logo\">" + emoji + "</span>" + title + "</h1><p class=\"sub\">Updated " + updated + " · refreshes by itself</p>"
        + note + "<div class=\"list\">" + ("\n".join(rows) or "<p>No servers listed yet.</p>") + "</div><footer>" + title + "</footer></main></body></html>\n")
os.makedirs(D + "/site", exist_ok=True)
open(D + "/site/index.html.tmp", "w").write(page)
os.replace(D + "/site/index.html.tmp", D + "/site/index.html")
json.dump({"title": cfg.get("title"), "updated": updated, "servers": data}, open(D + "/site/status.json", "w"))
"##;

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
    ssh::run_with_input(format!("[ -f {DIR}/compose.yaml ] || cat > {DIR}/compose.yaml"), COMPOSE.replace("LAN_IP", &lan).into_bytes()).await?;
    // 4. cron + first build + start
    ssh::run_script(format!(
        "command -v crontab >/dev/null || {{ echo \"cron isn't installed on the server. Install it once with: sudo apt install cron\" >&2; exit 1; }}\n\
         {{ crontab -l 2>/dev/null | grep -vF '{MARK}'; echo '*/2 * * * * {GEN_PATH} {MARK}'; }} | crontab -\n\
         {GEN_PATH} || {{ echo 'Building the page failed.' >&2; exit 1; }}\n\
         cd {DIR} && docker compose up -d >/tmp/hm-status.log 2>&1 || {{ tail -2 /tmp/hm-status.log >&2; exit 1; }}\n"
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
        assert!(COMPOSE.contains("container_name: status\n"));
        assert_eq!(clean("Hi\nthere", 60), "Hithere");
    }
}
