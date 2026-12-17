//! Player monitoring and moderation for the game servers.
//!
//! One shape for all games (who's online, recent activity, bans), with a small
//! adapter per game:
//! - Rust:      the image's built-in `rcon` tool (WebRCON), plus `docker logs`.
//! - Minecraft: Source RCON on 127.0.0.1:25575 (enabled in server.properties),
//!              spoken by a tiny Python client on the server, plus `docker logs`.
//! - Terraria:  commands written into the server console through a named pipe
//!              (/tmp/console in the container), plus `docker logs`.
//! History comes from the container logs, so it covers the time since the
//! server last started. All player names, ids and reasons are checked before
//! they're put into a command.

use serde::Serialize;

use crate::ssh;

const LOG_LINES: u32 = 4000;
const MAX_EVENTS: usize = 600;

#[derive(Serialize, Debug, PartialEq, Default, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Player {
    /// What actions use: Steam id for Rust, the name otherwise.
    id: String,
    name: String,
    ping: Option<u32>,
    address: Option<String>,
    connected_secs: Option<u64>,
    /// Rust anti-hack violation level (0 = clean).
    violation: Option<f64>,
}

#[derive(Serialize, Debug, PartialEq, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    /// ISO timestamp from Docker.
    time: String,
    /// join | leave | chat | warn | kick | ban
    kind: &'static str,
    player: String,
    text: String,
}

#[derive(Serialize, Debug, PartialEq, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Ban {
    id: String,
    name: String,
    reason: Option<String>,
}

#[derive(Serialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    online: Vec<Player>,
    /// Newest first.
    events: Vec<Event>,
    bans: Vec<Ban>,
    /// Minecraft only.
    whitelist: Option<Vec<String>>,
    /// Which actions this game supports.
    actions: Vec<&'static str>,
    /// Setup hints or partial failures, shown above the lists.
    notes: Vec<String>,
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn players_snapshot(game: String) -> Result<Snapshot, String> {
    match game.as_str() {
        "rust" => rust_snapshot().await,
        "minecraft" => mc_snapshot().await,
        "terraria" => tm_snapshot().await,
        _ => Err(format!("No player tools for '{game}'.")),
    }
}

/// action: kick | ban | unban | whitelist_add | whitelist_remove
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn players_action(game: String, action: String, id: String, name: String, reason: String) -> Result<String, String> {
    // For the activity log (Logs tab → What the app did).
    let log_svc = game.clone();
    let who = if name.is_empty() { id.clone() } else { name.clone() };
    let log_note = match action.as_str() {
        "kick" => format!("Kicked {who}"),
        "ban" => format!("Banned {who}"),
        "unban" => format!("Unbanned {who}"),
        "whitelist_add" => format!("Added {who} to the whitelist"),
        "whitelist_remove" => format!("Removed {who} from the whitelist"),
        a => format!("{a} {who}"),
    };
    let r = players_action_inner(game, action, id, name, reason).await;
    if r.is_ok() {
        crate::activity::log(&log_svc, &log_note).await;
    }
    r
}

async fn players_action_inner(game: String, action: String, id: String, name: String, reason: String) -> Result<String, String> {
    let reason = clean_reason(&reason);
    match game.as_str() {
        "rust" => rust_action(&action, &id, &name, &reason).await,
        "minecraft" => mc_action(&action, &id, &reason).await,
        "terraria" => tm_action(&action, &name).await,
        _ => Err(format!("No player tools for '{game}'.")),
    }
}

/// Admin tools beyond kick/ban. `tool` is one of a fixed list per game (see
/// PlayersView's TOOLS); `id`/`name` say which player (empty for server-wide
/// tools); `text` is a chat message, a value (difficulty) or, for "console", a
/// command typed by you. Everything is checked before it goes into a command.
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn players_tool(game: String, tool: String, id: String, name: String, text: String) -> Result<String, String> {
    // For the activity log (Logs tab → What the app did).
    let log_svc = game.clone();
    let log_note = match tool.as_str() {
        "console" => format!("Console: {text}"),
        "say" => format!("Said in chat: {text}"),
        t if name.is_empty() && id.is_empty() => format!("Admin tool: {t}"),
        t => format!("Admin tool: {t} for {}", if name.is_empty() { &id } else { &name }),
    };
    let r = players_tool_inner(game, tool, id, name, text).await;
    if r.is_ok() {
        crate::activity::log(&log_svc, &log_note).await;
    }
    r
}

async fn players_tool_inner(game: String, tool: String, id: String, name: String, text: String) -> Result<String, String> {
    match game.as_str() {
        "rust" => rust_tool(&tool, &id, &name, &text).await,
        "minecraft" => mc_tool(&tool, &id, &text).await,
        "terraria" => tm_tool(&tool, &text).await,
        _ => Err(format!("No admin tools for '{game}'.")),
    }
}

/// Chat messages and console lines: one line, no quotes, backslashes or shell characters.
fn clean_text(t: &str, max: usize) -> Result<String, String> {
    let t: String = t
        .chars()
        .filter(|c| !c.is_control() && !"\"'`$\\;|<>".contains(*c))
        .take(max)
        .collect::<String>()
        .trim()
        .to_string();
    if t.is_empty() {
        Err("Type something first.".into())
    } else {
        Ok(t)
    }
}

// ---------------------------------------------------------------- helpers

/// Reasons go inside quotes in game commands: keep only harmless characters.
fn clean_reason(r: &str) -> String {
    r.chars()
        .filter(|c| c.is_ascii_alphanumeric() || " .,!?-_()".contains(*c))
        .take(80)
        .collect::<String>()
        .trim()
        .to_string()
}

/// Split "2026-12-03T19:00:00.123456789Z message" into (time, message).
fn split_ts(line: &str) -> (&str, &str) {
    match line.split_once(' ') {
        Some((t, m)) if t.len() >= 20 && t.as_bytes().get(4) == Some(&b'-') => (t, m),
        _ => ("", line),
    }
}

/// Text after the last "]: " (Minecraft/NeoForge log prefix), or the whole line.
fn after_prefix(msg: &str) -> &str {
    let m = msg.rfind("]: ").map(|i| &msg[i + 3..]).unwrap_or(msg).trim();
    // Newer Minecraft writes server messages as "System chat: Bob joined the game".
    m.strip_prefix("System chat: ").unwrap_or(m)
}

fn newest_first(mut events: Vec<Event>) -> Vec<Event> {
    events.reverse();
    events.truncate(MAX_EVENTS);
    events
}

/// Output sections separated by "@@NAME@@" marker lines.
pub(crate) fn section<'a>(out: &'a str, name: &str) -> &'a str {
    let marker = format!("@@{name}@@");
    let Some(start) = out.find(&marker) else { return "" };
    let rest = &out[start + marker.len()..];
    let end = rest.find("\n@@").unwrap_or(rest.len());
    rest[..end].trim_matches('\n')
}

/// RCON replies inside a section use "##R0##" markers.
pub(crate) fn rsection<'a>(out: &'a str, name: &str) -> &'a str {
    let marker = format!("##{name}##");
    let Some(start) = out.find(&marker) else { return "" };
    let rest = &out[start + marker.len()..];
    let end = rest.find("\n##").unwrap_or(rest.len());
    rest[..end].trim_matches('\n')
}

// ---------------------------------------------------------------- Rust

fn rust_id(id: &str) -> Result<&str, String> {
    if id.len() == 17 && id.chars().all(|c| c.is_ascii_digit()) {
        Ok(id)
    } else {
        Err(format!("'{id}' isn't a Steam ID."))
    }
}

async fn rust_snapshot() -> Result<Snapshot, String> {
    let out = ssh::run_script(format!(
        r#"
echo @@STATE@@; docker inspect -f '{{{{.State.Running}}}}' rust 2>/dev/null
echo @@PLAYERS@@; timeout 10 docker exec rust rcon playerlist 2>&1 | head -c 200000
echo; echo @@BANS@@; timeout 10 docker exec rust rcon banlistex 2>&1 | head -c 100000
echo; echo @@LOGS@@; docker logs --timestamps --tail {LOG_LINES} rust 2>&1
"#
    ))
    .await?;
    let mut snap = Snapshot { actions: vec!["kick", "ban", "unban"], ..Default::default() };
    if section(&out, "STATE").trim() != "true" {
        snap.notes.push("The Rust server isn't running, so nobody is online. History is from its last run.".into());
    } else {
        match parse_rust_players(section(&out, "PLAYERS")) {
            Some(p) => snap.online = p,
            None => snap.notes.push("Couldn't read the player list from the server (it may still be starting).".into()),
        }
        snap.bans = parse_rust_bans(section(&out, "BANS"));
    }
    snap.events = newest_first(section(&out, "LOGS").lines().filter_map(parse_rust_event).collect());
    Ok(snap)
}

/// `playerlist` answers with a JSON array.
fn parse_rust_players(text: &str) -> Option<Vec<Player>> {
    let start = text.find('[')?;
    let end = text.rfind(']')?;
    let arr: Vec<serde_json::Value> = serde_json::from_str(&text[start..=end]).ok()?;
    Some(
        arr.iter()
            .map(|p| Player {
                id: p["SteamID"].as_str().unwrap_or_default().to_string(),
                name: p["DisplayName"].as_str().unwrap_or("?").to_string(),
                ping: p["Ping"].as_u64().map(|v| v as u32),
                address: p["Address"].as_str().map(|a| a.rsplit_once(':').map(|(ip, _)| ip).unwrap_or(a).to_string()),
                connected_secs: p["ConnectedSeconds"].as_u64(),
                // (sic) Rust spells it "VoiationLevel"
                violation: p["VoiationLevel"].as_f64().or(p["ViolationLevel"].as_f64()),
            })
            .collect(),
    )
}

/// `banlistex` lines look like: 1 76561198000000000 "Name" "reason" -1
fn parse_rust_bans(text: &str) -> Vec<Ban> {
    text.lines()
        .filter_map(|l| {
            let id = l.split_whitespace().find(|w| w.len() == 17 && w.chars().all(|c| c.is_ascii_digit()))?;
            let quoted: Vec<&str> = l.split('"').skip(1).step_by(2).collect();
            Some(Ban {
                id: id.to_string(),
                name: quoted.first().copied().filter(|s| !s.is_empty()).unwrap_or(id).to_string(),
                reason: quoted.get(1).filter(|s| !s.is_empty()).map(|s| s.to_string()),
            })
        })
        .collect()
}

fn parse_rust_event(line: &str) -> Option<Event> {
    let (time, msg) = split_ts(line);
    let msg = msg.trim();
    let ev = |kind, player: &str, text: &str| Some(Event { time: time.into(), kind, player: player.trim().into(), text: text.trim().into() });
    // "Name[7656...]" -> "Name"
    let strip_id = |s: &str| s.split('[').next().unwrap_or(s).trim().to_string();

    if let Some(rest) = msg.strip_prefix("[CHAT] ") {
        let (who, said) = rest.split_once(" : ").unwrap_or((rest, ""));
        return ev("chat", &strip_id(who), said);
    }
    let lower = msg.to_lowercase();
    if ["violation", "antihack", "flyhack", "speedhack", "noclip", "eye_history", "projectile_"].iter().any(|k| lower.contains(k)) {
        return ev("warn", &strip_id(msg.split(':').next().unwrap_or("")).replace("Kicking ", ""), msg);
    }
    if lower.contains("banned") {
        return ev("ban", "", msg);
    }
    if lower.starts_with("kicking ") || lower.contains(" kicked") {
        return ev("kick", &strip_id(msg.trim_start_matches("Kicking ")), msg);
    }
    if let Some(i) = msg.find(" has entered the game") {
        return ev("join", &strip_id(&msg[..i]), "joined");
    }
    if let Some(i) = msg.find(" joined [") {
        // "7656.../Name joined [windows/7656...]"
        let who = msg[..i].rsplit('/').next().unwrap_or("");
        return ev("join", who, "joined");
    }
    if let Some(i) = msg.find(" disconnecting: ") {
        let who = msg[..i].rsplit('/').next().unwrap_or("");
        return ev("leave", &strip_id(who), &msg[i + 16..]);
    }
    None
}

async fn rust_action(action: &str, id: &str, name: &str, reason: &str) -> Result<String, String> {
    let id = rust_id(id)?;
    let name = clean_reason(name);
    let reason = if reason.is_empty() { "No reason given".to_string() } else { reason.to_string() };
    let cmds: Vec<String> = match action {
        "kick" => vec![format!("kick {id} \"{reason}\"")],
        "ban" => vec![format!("banid {id} \"{name}\" \"{reason}\""), format!("kick {id} \"Banned: {reason}\""), "server.writecfg".into()],
        "unban" => vec![format!("unban {id}"), "server.writecfg".into()],
        _ => return Err(format!("Rust can't do '{action}'.")),
    };
    let script: String = cmds
        .iter()
        .map(|c| format!("timeout 10 docker exec rust rcon '{c}' >/dev/null 2>&1 || {{ echo 'The server did not accept the command (is it running?).' >&2; exit 1; }}\n"))
        .collect();
    ssh::run_script(script).await?;
    Ok(match action {
        "kick" => format!("Kicked {name}."),
        "ban" => format!("Banned {name}."),
        _ => format!("Unbanned {name}."),
    })
}

async fn rust_rcon(cmds: &[String]) -> Result<String, String> {
    let script: String = cmds
        .iter()
        .map(|c| format!("timeout 10 docker exec rust rcon '{c}' 2>&1 || {{ echo 'The server did not accept the command (is it running?).' >&2; exit 1; }}\n"))
        .collect();
    ssh::run_script(script).await
}

async fn rust_tool(tool: &str, id: &str, name: &str, text: &str) -> Result<String, String> {
    let who = clean_reason(name);
    let (cmds, done): (Vec<String>, String) = match tool {
        "admin" => (vec![format!("ownerid {} \"{who}\" \"Made admin in Homelab Manager\"", rust_id(id)?), "server.writecfg".into()], format!("{who} is now an admin (owner). They may need to rejoin.")),
        "unadmin" => (vec![format!("removeowner {}", rust_id(id)?), "server.writecfg".into()], format!("{who} is no longer an admin.")),
        "moderator" => (vec![format!("moderatorid {} \"{who}\" \"Made moderator in Homelab Manager\"", rust_id(id)?), "server.writecfg".into()], format!("{who} is now a moderator. They may need to rejoin.")),
        "unmoderator" => (vec![format!("removemoderator {}", rust_id(id)?), "server.writecfg".into()], format!("{who} is no longer a moderator.")),
        "say" => (vec![format!("say \"{}\"", clean_text(text, 200)?)], "Message sent to everyone.".into()),
        "save" => (vec!["server.save".into()], "World saved.".into()),
        "day" => (vec!["env.time 12".into()], "It's midday now.".into()),
        "night" => (vec!["env.time 0".into()], "It's midnight now.".into()),
        "clear_weather" => (vec!["weather.load Clear".into()], "The weather is clear.".into()),
        "rain" => (vec!["weather.load Storm".into()], "A storm is coming.".into()),
        "fog_off" => (vec!["weather.fog 0".into()], "The fog is gone.".into()),
        "airdrop" => (vec!["spawn cargoplane".into()], "A cargo plane is on its way with an airdrop.".into()),
        "heli" => (vec!["spawn patrolhelicopter".into()], "A patrol helicopter is out.".into()),
        "players" => (vec!["status".into()], String::new()),
        "tp_to" => (vec![format!("teleport \"{}\" \"{}\"", rust_id(id)?, clean_reason(text))], format!("Teleported {who}.")),
        "give" => {
            // "wood 1000" -> inventory.giveto <id> wood 1000
            let mut it = text.split_whitespace();
            let item = it.next().unwrap_or("").to_lowercase();
            let count: u32 = it.next().map(|c| c.parse().map_err(|_| "The amount must be a number.".to_string())).transpose()?.unwrap_or(1);
            if item.is_empty() || item.len() > 60 || !item.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '_' || c == '-') || !(1..=100_000).contains(&count) {
                return Err("Enter an item short name and amount, e.g. wood 1000 or rifle.ak 1.".into());
            }
            (vec![format!("inventory.giveto {} {item} {count}", rust_id(id)?)], format!("Gave {who} {count} {item}."))
        }
        "console" => (vec![clean_text(text, 200)?], String::new()),
        _ => return Err(format!("Rust can't do '{tool}'.")),
    };
    let out = rust_rcon(&cmds).await?;
    Ok(if done.is_empty() { reply_or_done(&out) } else { done })
}

/// What the server answered, or "Done." when it said nothing.
fn reply_or_done(out: &str) -> String {
    let r: String = out.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n");
    if r.is_empty() {
        "Done.".into()
    } else {
        r.chars().take(1500).collect()
    }
}

// ---------------------------------------------------------------- Minecraft

const MC_PROPS: &str = "/opt/homelab/minecraft/data/server.properties";

/// Python Source-RCON client. Commands come in as JSON (no shell quoting).
pub(crate) fn mc_rcon_script(cmds: &[String]) -> String {
    let json = serde_json::to_string(cmds).unwrap_or_else(|_| "[]".into());
    format!(
        r###"python3 - <<'PY'
import json, socket, struct, sys
CMDS = json.loads({json:?})
props = {{}}
for line in open("{MC_PROPS}"):
    if "=" in line and not line.startswith("#"):
        k, v = line.rstrip("\n").split("=", 1); props[k] = v
if props.get("enable-rcon") != "true":
    print("##RCONOFF##"); sys.exit(0)
s = socket.create_connection(("127.0.0.1", int(props.get("rcon.port", "25575"))), 5)
def send(i, t, body):
    b = body.encode() + b"\0\0"; s.sendall(struct.pack("<iii", len(b) + 8, i, t) + b)
def read(n):
    d = b""
    while len(d) < n:
        part = s.recv(n - len(d))
        if not part: print("##RCONCLOSED##"); sys.exit(0)
        d += part
    return d
def recv():
    n = struct.unpack("<i", read(4))[0]; d = read(n)
    i, _ = struct.unpack("<ii", d[:8]); return i, d[8:-2].decode("utf-8", "replace")
send(1, 3, props.get("rcon.password", ""))
if recv()[0] == -1:
    print("##RCONAUTH##"); sys.exit(0)
for n, c in enumerate(CMDS):
    send(10 + n, 2, c)
    print("##R%d##" % n); print(recv()[1])
PY"###
    )
}

fn mc_name(n: &str) -> Result<&str, String> {
    if (1..=16).contains(&n.len()) && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        Ok(n)
    } else {
        Err(format!("'{n}' isn't a valid Minecraft name."))
    }
}

async fn mc_snapshot() -> Result<Snapshot, String> {
    let cmds = ["list".to_string(), "banlist players".to_string(), "whitelist list".to_string()];
    let out = ssh::run_script(format!(
        "echo @@STATE@@; docker inspect -f '{{{{.State.Running}}}}' minecraft 2>/dev/null\n\
         echo @@RCON@@; ( {}\n) 2>&1\n\
         echo @@LOGS@@; docker logs --timestamps --tail {LOG_LINES} minecraft 2>&1\n",
        mc_rcon_script(&cmds)
    ))
    .await?;
    let mut snap = Snapshot { actions: vec!["kick", "ban", "unban", "whitelist_add", "whitelist_remove"], ..Default::default() };
    let rcon = section(&out, "RCON");
    if section(&out, "STATE").trim() != "true" {
        snap.notes.push("The Minecraft server isn't running, so nobody is online. History is from its last run.".into());
    } else if rcon.contains("##RCONOFF##") {
        snap.notes.push("RCON is off, so the live list and kick/ban buttons can't work yet. Turn it on in server.properties (enable-rcon=true and an rcon.password), then restart once.".into());
        snap.actions.clear();
    } else if rcon.contains("##RCONAUTH##") || (!rsection(rcon, "R0").contains("There are") && (rcon.contains("Error") || rcon.contains("refused"))) {
        snap.notes.push(format!("Couldn't talk to the server over RCON: {}", rcon.lines().last().unwrap_or("")));
    } else {
        snap.online = parse_mc_list(rsection(rcon, "R0"));
        snap.bans = parse_mc_names(rsection(rcon, "R1"), ':')
            .into_iter()
            .map(|n| Ban { id: n.clone(), name: n, reason: None })
            .collect();
        snap.whitelist = Some(parse_mc_names(rsection(rcon, "R2"), ':'));
    }
    snap.events = newest_first(section(&out, "LOGS").lines().filter_map(parse_mc_event).collect());
    Ok(snap)
}

/// "There are 2 of a max of 10 players online: Sam, Bob"
fn parse_mc_list(text: &str) -> Vec<Player> {
    let Some((_, names)) = text.split_once(": ") else { return vec![] };
    names
        .split(',')
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(|n| Player { id: n.into(), name: n.into(), ..Default::default() })
        .collect()
}

/// "There are 2 whitelisted player(s): Sam, Bob" / "There are 1 ban(s):Sam was banned by Server: x"
fn parse_mc_names(text: &str, sep: char) -> Vec<String> {
    if text.contains("There are no") || text.contains("There are 0") {
        return vec![];
    }
    let Some((_, rest)) = text.split_once(sep) else { return vec![] };
    if text.contains("ban(s)") {
        // Every "<Name> was banned by …" (entries may run together without newlines, and a reason
        // can contain full stops), so take the word right before each " was banned".
        let mut out: Vec<String> = Vec::new();
        let mut from = 0;
        while let Some(i) = rest[from..].find(" was banned") {
            let at = from + i;
            let name: String = rest[..at].chars().rev().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect::<Vec<_>>().into_iter().rev().collect();
            if mc_name(&name).is_ok() && !out.contains(&name) {
                out.push(name);
            }
            from = at + 1;
        }
        return out;
    }
    rest.split(',').map(|n| n.trim().to_string()).filter(|n| mc_name(n).is_ok()).collect()
}

fn parse_mc_event(line: &str) -> Option<Event> {
    let (time, raw) = split_ts(line);
    let msg = after_prefix(raw);
    let ev = |kind, player: &str, text: &str| Some(Event { time: time.into(), kind, player: player.into(), text: text.into() });
    if let Some(name) = msg.strip_suffix(" joined the game") {
        return ev("join", name, "joined");
    }
    if let Some(name) = msg.strip_suffix(" left the game") {
        return ev("leave", name, "left");
    }
    if msg.starts_with('<') {
        if let Some((who, said)) = msg[1..].split_once("> ") {
            return ev("chat", who, said);
        }
    }
    let first = msg.split_whitespace().next().unwrap_or("");
    let lower = msg.to_lowercase();
    if lower.contains("moved too quickly") || lower.contains("moved wrongly") || lower.contains("flying is not enabled") || lower.contains("floating too long") {
        return ev("warn", first.trim_end_matches('!'), msg);
    }
    if lower.contains("lost connection: ") && (lower.contains("kick") || lower.contains("ban")) {
        return ev(if lower.contains("ban") { "ban" } else { "kick" }, first, msg);
    }
    if let Some(rest) = msg.strip_prefix("Kicked ") {
        return ev("kick", rest.split(':').next().unwrap_or(""), msg);
    }
    if let Some(rest) = msg.strip_prefix("Banned ") {
        return ev("ban", rest.split(':').next().unwrap_or(""), msg);
    }
    None
}

async fn mc_action(action: &str, name: &str, reason: &str) -> Result<String, String> {
    let name = mc_name(name)?;
    let cmd = match action {
        "kick" => format!("kick {name} {}", if reason.is_empty() { "Kicked by an admin" } else { reason }),
        "ban" => format!("ban {name} {}", if reason.is_empty() { "Banned by an admin" } else { reason }),
        "unban" => format!("pardon {name}"),
        "whitelist_add" => format!("whitelist add {name}"),
        "whitelist_remove" => format!("whitelist remove {name}"),
        _ => return Err(format!("Minecraft can't do '{action}'.")),
    };
    let out = ssh::run_script(mc_rcon_script(&[cmd])).await?;
    if out.contains("##RCONOFF##") {
        return Err("RCON is off on the Minecraft server. Turn it on in server.properties (enable-rcon=true and an rcon.password), then restart it.".into());
    }
    if out.contains("##RCONAUTH##") {
        return Err("The RCON password was rejected.".into());
    }
    let reply = rsection(&out, "R0").trim().to_string();
    Ok(if reply.is_empty() { format!("Done: {action} {name}.") } else { reply })
}

async fn mc_tool(tool: &str, name: &str, text: &str) -> Result<String, String> {
    let player = || mc_name(name);
    let cmd = match tool {
        "op" => format!("op {}", player()?),
        "deop" => format!("deop {}", player()?),
        "creative" => format!("gamemode creative {}", player()?),
        "survival" => format!("gamemode survival {}", player()?),
        "spectator" => format!("gamemode spectator {}", player()?),
        "heal" => format!("effect give {} minecraft:instant_health 1 10", player()?),
        "adventure" => format!("gamemode adventure {}", player()?),
        "feed" => format!("effect give {} minecraft:saturation 1 20", player()?),
        "night_vision" => format!("effect give {} minecraft:night_vision 600 0 true", player()?),
        "clear_effects" => format!("effect clear {}", player()?),
        "xp" => format!("xp add {} 10 levels", player()?),
        "smite" => format!("execute at {} run summon minecraft:lightning_bolt", player()?),
        "tp_to" => format!("tp {} {}", player()?, mc_name(text.trim())?),
        "tp_here" => format!("tp {} {}", mc_name(text.trim())?, player()?),
        "tp_xyz" => {
            let n: Vec<i64> = text.split_whitespace().map(|v| v.parse::<i64>().map_err(|_| "Enter X Y Z as numbers, e.g. 100 70 -200.".to_string())).collect::<Result<_, _>>()?;
            if n.len() != 3 || n.iter().any(|v| v.abs() > 30_000_000) || !(-64..=320).contains(&n[1]) {
                return Err("Enter X Y Z, e.g. 100 70 -200 (Y between -64 and 320).".into());
            }
            format!("tp {} {} {} {}", player()?, n[0], n[1], n[2])
        }
        "give" => {
            // "diamond 5" -> give Steve minecraft:diamond 5
            let mut it = text.split_whitespace();
            let item = it.next().unwrap_or("").trim_start_matches("minecraft:").to_lowercase();
            let count: u32 = it.next().map(|c| c.parse().map_err(|_| "The amount must be a number.".to_string())).transpose()?.unwrap_or(1);
            if item.is_empty() || item.len() > 60 || !item.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == ':') || !(1..=6400).contains(&count) {
                return Err("Enter an item and amount, e.g. diamond 5 (item names like oak_log, iron_ingot).".into());
            }
            let full = if item.contains(':') { item } else { format!("minecraft:{item}") };
            format!("give {} {full} {count}", player()?)
        }
        "say" => format!("say {}", clean_text(text, 200)?),
        "save" => "save-all".into(),
        "day" => "time set day".into(),
        "night" => "time set night".into(),
        "clear_weather" => "weather clear".into(),
        "rain" => "weather rain".into(),
        "thunder" => "weather thunder".into(),
        "noon" => "time set noon".into(),
        "midnight" => "time set midnight".into(),
        "clear_items" => "kill @e[type=minecraft:item]".into(),
        "clear_xp_orbs" => "kill @e[type=minecraft:experience_orb]".into(),
        "reload" => "reload".into(),
        "tps" => "neoforge tps".into(),
        "difficulty" => match text {
            "peaceful" | "easy" | "normal" | "hard" => format!("difficulty {text}"),
            _ => return Err("Pick peaceful, easy, normal or hard.".into()),
        },
        "whitelist_on" => "whitelist on".into(),
        "whitelist_off" => "whitelist off".into(),
        "console" => clean_text(text, 200)?.trim_start_matches('/').to_string(),
        _ => return Err(format!("Minecraft can't do '{tool}'.")),
    };
    let out = ssh::run_script(mc_rcon_script(&[cmd])).await?;
    if out.contains("##RCONOFF##") {
        return Err("RCON is off on the Minecraft server. Turn it on in server.properties (enable-rcon=true and an rcon.password), then restart it.".into());
    }
    if out.contains("##RCONAUTH##") {
        return Err("The RCON password was rejected.".into());
    }
    Ok(reply_or_done(rsection(&out, "R0")))
}

// ---------------------------------------------------------------- Terraria

/// Terraria names can have spaces; allow a safe subset.
fn tm_name(n: &str) -> Result<String, String> {
    let n = n.trim();
    if (1..=24).contains(&n.len()) && n.chars().all(|c| c.is_ascii_alphanumeric() || " _-.".contains(c)) {
        Ok(n.to_string())
    } else {
        Err(format!("'{n}' can't be used in a console command."))
    }
}

/// Write one line into the server console (needs the /tmp/console pipe, see compose.yaml).
async fn tm_console(cmd: &str) -> Result<(), String> {
    ssh::run_with_input(
        "docker exec terraria test -p /tmp/console 2>/dev/null || { echo 'The Terraria console pipe is not set up yet. See \"Terraria console\" in the README.' >&2; exit 1; }; \
         docker exec -i terraria sh -c 'cat > /tmp/console'"
            .into(),
        format!("{cmd}\n").into_bytes(),
    )
    .await
    .map(|_| ())
}

async fn tm_snapshot() -> Result<Snapshot, String> {
    let mut snap = Snapshot { actions: vec!["kick", "ban"], ..Default::default() };
    let running = ssh::run("docker inspect -f '{{.State.Running}}' terraria 2>/dev/null; docker exec terraria test -p /tmp/console 2>/dev/null && echo PIPE".into())
        .await
        .unwrap_or_default();
    if !running.contains("true") {
        snap.notes.push("Terraria isn't running, so nobody is online. History is from its last run.".into());
        snap.actions.clear();
    } else if !running.contains("PIPE") {
        snap.notes.push("The console pipe isn't set up yet, so the live list and kick/ban can't work. See \"Terraria console\" in the README (one restart).".into());
        snap.actions.clear();
    } else {
        // Ask the server who's playing, then read the answer from the log.
        let out = ssh::run_with_input(
            "T=$(date -u +%Y-%m-%dT%H:%M:%SZ); docker exec -i terraria sh -c 'cat > /tmp/console'; sleep 1.5; docker logs --since \"$T\" terraria 2>&1".into(),
            b"playing\n".to_vec(),
        )
        .await?;
        snap.online = parse_tm_playing(&out);
    }
    let logs = ssh::run(format!("docker logs --timestamps --tail {LOG_LINES} terraria 2>&1")).await?;
    snap.events = newest_first(logs.lines().filter_map(parse_tm_event).collect());
    Ok(snap)
}

/// Answer to `playing`: lines like "Sam (192.168.0.10:51234)"
fn parse_tm_playing(text: &str) -> Vec<Player> {
    text.lines()
        .filter_map(|l| {
            // The console colours its output ("\x1b[39;49mSteve (1.2.3.4:5)"): drop the codes first.
            let l = crate::history::strip_ansi(l);
            let l = l.trim().trim_start_matches(':').trim();
            let open = l.rfind(" (")?;
            let inner = l[open + 2..].strip_suffix(')')?;
            let ip = inner.rsplit_once(':').map(|(ip, _)| ip).unwrap_or(inner);
            if !ip.chars().all(|c| c.is_ascii_digit() || c == '.') || ip.is_empty() {
                return None;
            }
            let name = l[..open].trim();
            Some(Player { id: name.into(), name: name.into(), address: Some(ip.into()), ..Default::default() })
        })
        .collect()
}

fn parse_tm_event(line: &str) -> Option<Event> {
    let clean = crate::history::strip_ansi(line);
    let line = clean.as_str();
    let (time, msg) = split_ts(line);
    let msg = msg.trim().trim_start_matches(':').trim();
    let ev = |kind, player: &str, text: &str| Some(Event { time: time.into(), kind, player: player.into(), text: text.into() });
    if let Some(name) = msg.strip_suffix(" has joined.") {
        return ev("join", name, "joined");
    }
    if let Some(name) = msg.strip_suffix(" has left.") {
        return ev("leave", name, "left");
    }
    if msg.starts_with('<') {
        if let Some((who, said)) = msg[1..].split_once("> ") {
            return ev("chat", who, said);
        }
    }
    let lower = msg.to_lowercase();
    if lower.contains("cheating attempt") || lower.contains("cheat") {
        return ev("warn", "", msg);
    }
    if lower.contains(" was banned") || lower.starts_with("banned") {
        return ev("ban", msg.split(" was").next().unwrap_or(""), msg);
    }
    if lower.contains(" was kicked") || lower.starts_with("kicked") {
        return ev("kick", msg.split(" was").next().unwrap_or(""), msg);
    }
    None
}

async fn tm_action(action: &str, name: &str) -> Result<String, String> {
    let name = tm_name(name)?;
    match action {
        "kick" => tm_console(&format!("kick {name}")).await.map(|_| format!("Kicked {name}.")),
        "ban" => tm_console(&format!("ban {name}")).await.map(|_| format!("Banned {name}.")),
        _ => Err(format!("Terraria can't do '{action}' from here.")),
    }
}

async fn tm_tool(tool: &str, text: &str) -> Result<String, String> {
    let (cmd, done) = match tool {
        "say" => (format!("say {}", clean_text(text, 200)?), "Message sent to everyone."),
        "save" => ("save".to_string(), "World saved."),
        "dawn" | "noon" | "dusk" | "midnight" => (tool.to_string(), "Time changed."),
        "settle" => ("settle".to_string(), "Water and lava settled."),
        "console" => (clean_text(text, 200)?, "Sent to the console (its answer shows in the Logs tab)."),
        _ => return Err(format!("Terraria can't do '{tool}'.")),
    };
    tm_console(&cmd).await.map(|_| done.to_string())
}

// ---------------------------------------------------------------- tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_cleaned() {
        assert_eq!(clean_text("Hi 'all'; rm -rf $HOME", 200).unwrap(), "Hi all rm -rf HOME");
        assert!(clean_text("  ", 200).is_err());
    }

    #[test]
    fn reasons_are_cleaned() {
        assert_eq!(clean_reason("griefing; rm -rf / \"x\" 'y'"), "griefing rm -rf  x y");
    }

    #[test]
    fn sections() {
        let out = "@@A@@\none\n@@B@@\ntwo\nthree\n";
        assert_eq!(section(out, "A"), "one");
        assert_eq!(section(out, "B"), "two\nthree");
        assert_eq!(section(out, "C"), "");
    }

    #[test]
    fn rust_players_and_bans() {
        let pl = r#"[{"SteamID":"76561198000000001","DisplayName":"Sam","Ping":34,"Address":"192.168.0.10:5678","ConnectedSeconds":120,"VoiationLevel":0.5}]"#;
        let p = parse_rust_players(pl).unwrap();
        assert_eq!(p[0].name, "Sam");
        assert_eq!(p[0].address.as_deref(), Some("192.168.0.10"));
        assert_eq!(p[0].violation, Some(0.5));
        let b = parse_rust_bans("1 76561198000000002 \"Bob\" \"cheating\" -1\n");
        assert_eq!(b, vec![Ban { id: "76561198000000002".into(), name: "Bob".into(), reason: Some("cheating".into()) }]);
        assert!(rust_id("7656119800000000").is_err());
    }

    #[test]
    fn rust_events() {
        let e = parse_rust_event("2026-12-03T19:00:00.1Z [CHAT] Sam[76561198000000001] : hello all").unwrap();
        assert_eq!((e.kind, e.player.as_str(), e.text.as_str()), ("chat", "Sam", "hello all"));
        let e = parse_rust_event("2026-12-03T19:00:00.1Z 76561198000000001/Sam joined [windows/76561198000000001]").unwrap();
        assert_eq!((e.kind, e.player.as_str()), ("join", "Sam"));
        let e = parse_rust_event("2026-12-03T19:00:00.1Z Kicking Sam[76561198000000001]: FlyHack Violation Level 3").unwrap();
        assert_eq!(e.kind, "warn");
        assert!(parse_rust_event("2026-12-03T19:00:00.1Z Saving complete").is_none());
    }

    #[test]
    fn minecraft() {
        assert_eq!(parse_mc_list("There are 2 of a max of 10 players online: Sam, Bob_2").len(), 2);
        assert!(parse_mc_list("There are 0 of a max of 10 players online: ").is_empty());
        assert_eq!(parse_mc_names("There are 2 whitelisted player(s): Sam, Bob", ':'), vec!["Sam", "Bob"]);
        assert_eq!(parse_mc_names("There are no whitelisted players", ':'), Vec::<String>::new());
        // entries run together, and a reason with a full stop doesn't invent a player
        assert_eq!(
            parse_mc_names("There are 2 ban(s):Sam was banned by Server: Spam. ByeBob_2 was banned by Server: x", ':'),
            vec!["Sam"]
        );
        assert_eq!(
            parse_mc_names("There are 2 ban(s):\nSam was banned by Server: Spam. Bye\nBob_2 was banned by Server: x", ':'),
            vec!["Sam", "Bob_2"]
        );
        let e = parse_mc_event("2026-12-03T19:00:00.1Z [19:00:00] [Server thread/INFO] [net.minecraft.server.MinecraftServer/]: Sam joined the game").unwrap();
        assert_eq!((e.kind, e.player.as_str()), ("join", "Sam"));
        let e = parse_mc_event("2026-12-03T19:00:00.1Z [19:00:01] [Server thread/INFO] [minecraft/MinecraftServer]: <Sam> hi there").unwrap();
        assert_eq!((e.kind, e.text.as_str()), ("chat", "hi there"));
        let e = parse_mc_event("2026-12-03T19:00:00.1Z [19:00:02] [Server thread/WARN] [minecraft/ServerGamePacketListenerImpl]: Sam moved too quickly! 12,0,3").unwrap();
        assert_eq!((e.kind, e.player.as_str()), ("warn", "Sam"));
        // Minecraft 26.x: "System chat: …" and the console prompt's carriage return in the line
        let e = parse_mc_event("2026-12-14T17:39:27.0Z \x1b[m>....\r\x1b[K[17:39:27] [Server thread/INFO] [minecraft/MinecraftServer]: System chat: Steve left the game").unwrap();
        assert_eq!((e.kind, e.player.as_str()), ("leave", "Steve"));
        assert!(mc_name("Sam; op me").is_err());
        let s = mc_rcon_script(&["list".into()]);
        assert!(s.contains("json.loads(\"[\\\"list\\\"]\")"));
    }

    #[test]
    fn terraria_with_colour_codes() {
        let p = parse_tm_playing("\x1b[39;49m: Steve (192.168.1.20:51234)\x1b[0m\r\n");
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].name, "Steve");
        assert_eq!(p[0].address.as_deref(), Some("192.168.1.20"));
    }

    #[test]
    fn terraria() {
        let p = parse_tm_playing(": playing\nSam (192.168.0.10:51234)\nBig Bob (100.64.0.5:7777)\n2 players connected.\n");
        assert_eq!(p.len(), 2);
        assert_eq!(p[1].name, "Big Bob");
        assert_eq!(p[1].address.as_deref(), Some("100.64.0.5"));
        let e = parse_tm_event("2026-12-03T19:00:00.1Z Sam has joined.").unwrap();
        assert_eq!((e.kind, e.player.as_str()), ("join", "Sam"));
        assert!(tm_name("Bob; rm").is_err());
        assert!(tm_name("Big Bob").is_ok());
    }
}
