//! Game settings and worlds for Minecraft, Terraria and Rust.
//!
//! - Minecraft: /opt/homelab/minecraft/data/server.properties; worlds are
//!   folders in data/ with a level.dat; `level-name` picks the one that loads.
//! - Terraria:  ~/tModLoaderServer/serverconfig.txt; worlds are Worlds/*.wld;
//!   `world=` picks one, and `autocreate` + `worldname` + `seed` make a new one.
//! - Rust:      environment settings in /opt/homelab/rust/compose.yaml; each
//!   map is a seed + size (saves live side by side in server/homelab/).
//!
//! Files are edited by a small Python helper that receives the changes as JSON
//! (no shell quoting). Every value is validated here first. Loading or making
//! a world backs up first and never deletes the old world.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::docker::stack_containers;
use crate::maintenance::backup_service;
use crate::ssh;

const MC_PROPS: &str = "/opt/homelab/minecraft/data/server.properties";
const MC_DATA: &str = "/opt/homelab/minecraft/data";
/// Terraria's folders live in the server user's home (detected in setup).
fn tm_conf() -> String {
    format!("{}/tModLoaderServer/serverconfig.txt", crate::settings::load().server_home)
}
fn tm_worlds() -> String {
    format!("{}/tModLoaderServer/Worlds", crate::settings::load().server_home)
}
const RUST_COMPOSE: &str = "/opt/homelab/rust/compose.yaml";
const RUST_SAVES: &str = "/opt/homelab/rust/data/server/homelab";

#[derive(Serialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Field {
    key: &'static str,
    label: &'static str,
    /// number | text | bool | select
    kind: &'static str,
    value: String,
    options: Vec<(&'static str, &'static str)>,
    min: Option<i64>,
    max: Option<i64>,
    help: &'static str,
}

#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct World {
    /// What "load" uses: folder name (Minecraft), file name (Terraria), "size:seed" (Rust).
    id: String,
    name: String,
    detail: String,
    current: bool,
}

#[derive(Serialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct GameSettings {
    fields: Vec<Field>,
    worlds: Vec<World>,
    /// Which extra inputs "New world" needs: "size", "difficulty", "rustsize".
    new_world_options: Vec<&'static str>,
    running: bool,
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct NewWorld {
    name: String,
    seed: String,
    #[serde(default)]
    size: String,
    #[serde(default)]
    difficulty: String,
}

// ---------------------------------------------------------------- field definitions

fn num(key: &'static str, label: &'static str, min: i64, max: i64, help: &'static str) -> Field {
    Field { key, label, kind: "number", value: String::new(), options: vec![], min: Some(min), max: Some(max), help }
}
fn text(key: &'static str, label: &'static str, help: &'static str) -> Field {
    Field { key, label, kind: "text", value: String::new(), options: vec![], min: None, max: None, help }
}
fn boolean(key: &'static str, label: &'static str, help: &'static str) -> Field {
    Field { key, label, kind: "bool", value: String::new(), options: vec![], min: None, max: None, help }
}
fn select(key: &'static str, label: &'static str, options: Vec<(&'static str, &'static str)>, help: &'static str) -> Field {
    Field { key, label, kind: "select", value: String::new(), options, min: None, max: None, help }
}

fn fields_for(game: &str) -> Vec<Field> {
    match game {
        "minecraft" => vec![
            text("motd", "Message of the day", "Shown in the multiplayer server list."),
            num("max-players", "Max players", 1, 100, ""),
            select("difficulty", "Difficulty", vec![("peaceful", "Peaceful"), ("easy", "Easy"), ("normal", "Normal"), ("hard", "Hard")], ""),
            select("gamemode", "Game mode for new players", vec![("survival", "Survival"), ("creative", "Creative"), ("adventure", "Adventure"), ("spectator", "Spectator")], ""),
            boolean("pvp", "PvP", "Players can hurt each other."),
            boolean("white-list", "Whitelist only", "Only players on the whitelist (Players tab) can join."),
            boolean("allow-flight", "Allow flight", "Off = players flying without permission get kicked (anti-cheat)."),
            num("view-distance", "View distance (chunks)", 3, 32, "Lower = less CPU and memory."),
            num("spawn-protection", "Spawn protection (blocks)", 0, 64, "Only ops can build this close to spawn."),
        ],
        "terraria" => vec![
            text("motd", "Message of the day", ""),
            num("maxplayers", "Max players", 1, 255, ""),
            text("password", "Server password", "Leave empty for no password."),
            select("secure", "Cheat protection", vec![("1", "On"), ("0", "Off")], "Terraria's built-in protection against some cheats."),
        ],
        "rust" => vec![
            text("RUST_SERVER_NAME", "Server name", "Shown in the Rust server browser."),
            text("RUST_SERVER_DESCRIPTION", "Description", ""),
            num("RUST_SERVER_MAXPLAYERS", "Max players", 1, 200, ""),
        ],
        _ => vec![],
    }
}

/// Text that goes into a config line: no line breaks, quotes or control characters.
fn clean_text(v: &str, max: usize) -> String {
    v.chars().filter(|c| !c.is_control() && *c != '"' && *c != '\\').take(max).collect::<String>().trim().to_string()
}

fn validate(f: &Field, v: &str) -> Result<String, String> {
    match f.kind {
        "number" => {
            let n: i64 = v.trim().parse().map_err(|_| format!("{} must be a number.", f.label))?;
            if n < f.min.unwrap_or(i64::MIN) || n > f.max.unwrap_or(i64::MAX) {
                return Err(format!("{} must be between {} and {}.", f.label, f.min.unwrap_or(0), f.max.unwrap_or(0)));
            }
            Ok(n.to_string())
        }
        "bool" => match v {
            "true" | "false" => Ok(v.to_string()),
            _ => Err(format!("{} must be on or off.", f.label)),
        },
        "select" => f.options.iter().find(|(k, _)| *k == v).map(|(k, _)| k.to_string()).ok_or(format!("Invalid choice for {}.", f.label)),
        _ => Ok(clean_text(v, 120)),
    }
}

/// World/file names: letters, digits, - and _ only.
fn check_world_name(n: &str) -> Result<&str, String> {
    if (1..=32).contains(&n.len()) && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') && !n.starts_with('-') {
        Ok(n)
    } else {
        Err("World names can use letters, numbers, - and _ (up to 32 characters).".into())
    }
}

// ---------------------------------------------------------------- server-side file editing

/// Python helper: edit key=value files (props), or `KEY: "value"` lines in compose.yaml (env).
/// Receives {"file", "mode", "set": {k: v}, "unset": [k]} on stdin.
const EDITOR: &str = r##"python3 -c '
import json, os, re, sys
req = json.load(sys.stdin)
path, mode, sets, unset = req["file"], req["mode"], req["set"], set(req.get("unset", []))
lines = open(path).read().splitlines()
seen, out = set(), []
for line in lines:
    if mode == "props":
        key = line.split("=", 1)[0].strip() if ("=" in line and not line.lstrip().startswith("#")) else None
        if key in unset:
            continue
        if key in sets:
            out.append(key + "=" + sets[key]); seen.add(key); continue
    else:
        m = re.match(r"^(\s+)([A-Z_]+):\s", line)
        if m and m.group(2) in sets:
            out.append(m.group(1) + m.group(2) + ": " + json.dumps(sets[m.group(2)])); seen.add(m.group(2)); continue
    out.append(line)
missing = [k for k in sets if k not in seen]
if missing and mode == "props":
    out += [k + "=" + sets[k] for k in missing]
elif missing:
    sys.exit("Settings not found in compose.yaml: " + ", ".join(missing))
open(path + ".tmp", "w").write("\n".join(out) + "\n")
os.replace(path + ".tmp", path)
'"##;

async fn edit_file(file: &str, mode: &str, set: &HashMap<String, String>, unset: &[&str]) -> Result<(), String> {
    let body = serde_json::json!({ "file": file, "mode": mode, "set": set, "unset": unset });
    ssh::run_with_input(EDITOR.to_string(), body.to_string().into_bytes()).await.map(|_| ())
}

fn parse_kv(text: &str, sep: char) -> HashMap<String, String> {
    text.lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .filter_map(|l| l.split_once(sep))
        .map(|(k, v)| (k.trim().to_string(), v.trim().trim_matches('"').to_string()))
        .collect()
}

async fn is_running(id: &str) -> bool {
    ssh::run(format!("docker inspect -f '{{{{.State.Running}}}}' {id} 2>/dev/null")).await.map(|o| o.trim() == "true").unwrap_or(false)
}

/// Apply world changes: restart if running (Rust needs a recreate for new env).
async fn apply(id: &str, running: bool) -> Result<(), String> {
    let cmd: String = match (id, running) {
        ("rust", true) => "cd /opt/homelab/rust && docker compose up -d".into(),
        ("rust", false) => "cd /opt/homelab/rust && docker compose up --no-start".into(),
        (_, true) => format!("docker restart -t 120 {id}"),
        _ => return Ok(()),
    };
    ssh::run(format!("{cmd} >/dev/null 2>&1")).await.map(|_| ())
}

// ---------------------------------------------------------------- commands

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn game_settings(id: String) -> Result<GameSettings, String> {
    stack_containers(&id).await?;
    let running = is_running(&id).await;
    let mut fields = fields_for(&id);
    let (values, worlds, opts): (HashMap<String, String>, Vec<World>, Vec<&'static str>) = match id.as_str() {
        "minecraft" => {
            let out = ssh::run(format!(
                "cat {MC_PROPS}; echo @@WORLDS@@; for d in {MC_DATA}/*/; do [ -f \"$d/level.dat\" ] && printf '%s\\t%s\\t%s\\n' \"$(basename \"$d\")\" \"$(du -sh \"$d\" | cut -f1)\" \"$(date -r \"$d/level.dat\" +%Y-%m-%d)\"; done; true"
            ))
            .await?;
            let (props, list) = out.split_once("@@WORLDS@@").unwrap_or((out.as_str(), ""));
            let values = parse_kv(props, '=');
            let current = values.get("level-name").cloned().unwrap_or_default();
            let worlds = list
                .lines()
                .filter_map(|l| {
                    let f: Vec<&str> = l.split('\t').collect();
                    (f.len() == 3).then(|| World { id: f[0].into(), name: f[0].into(), detail: format!("{} · last played {}", f[1], f[2]), current: f[0] == current })
                })
                .collect();
            (values, worlds, vec![])
        }
        "terraria" => {
            let (tm_conf, tm_worlds) = (tm_conf(), tm_worlds());
            let out = ssh::run(format!(
                "cat {tm_conf}; echo @@WORLDS@@; for f in {tm_worlds}/*.wld; do [ -f \"$f\" ] && printf '%s\\t%s\\t%s\\n' \"$(basename \"$f\")\" \"$(du -h \"$f\" | cut -f1)\" \"$(date -r \"$f\" +%Y-%m-%d)\"; done; true"
            ))
            .await?;
            let (conf, list) = out.split_once("@@WORLDS@@").unwrap_or((out.as_str(), ""));
            let values = parse_kv(conf, '=');
            let current = values.get("world").map(|w| w.rsplit('/').next().unwrap_or(w).to_string()).unwrap_or_default();
            let worlds = list
                .lines()
                .filter_map(|l| {
                    let f: Vec<&str> = l.split('\t').collect();
                    (f.len() == 3).then(|| World {
                        id: f[0].into(),
                        name: f[0].trim_end_matches(".wld").into(),
                        detail: format!("{} · last saved {}", f[1], f[2]),
                        current: f[0] == current,
                    })
                })
                .collect();
            (values, worlds, vec!["size", "difficulty"])
        }
        "rust" => {
            let out = ssh::run(format!(
                "grep -E '^\\s+RUST_[A-Z_]+:' {RUST_COMPOSE}; echo @@WORLDS@@; ls -1 {RUST_SAVES}/*.sav 2>/dev/null | xargs -r -n1 basename; true"
            ))
            .await?;
            let (env, list) = out.split_once("@@WORLDS@@").unwrap_or((out.as_str(), ""));
            let values = parse_kv(env, ':');
            let cur = format!("{}:{}", values.get("RUST_SERVER_WORLDSIZE").cloned().unwrap_or_default(), values.get("RUST_SERVER_SEED").cloned().unwrap_or_default());
            let mut worlds: Vec<World> = list.lines().filter_map(|f| parse_rust_save(f, &cur)).collect();
            worlds.dedup_by(|a, b| a.id == b.id);
            if !worlds.iter().any(|w| w.current) {
                worlds.insert(0, World { id: cur.clone(), name: rust_map_name(&cur), detail: "current map (not saved yet)".into(), current: true });
            }
            (values, worlds, vec!["rustsize"])
        }
        _ => return Err(format!("No game settings for '{id}'.")),
    };
    for f in &mut fields {
        f.value = values.get(f.key).cloned().unwrap_or_default();
    }
    Ok(GameSettings { fields, worlds, new_world_options: opts, running })
}

/// "proceduralmap.2000.12345.262.sav" -> World { id: "2000:12345", ... }
fn parse_rust_save(file: &str, current: &str) -> Option<World> {
    let parts: Vec<&str> = file.split('.').collect();
    if parts.len() < 4 || parts[0] != "proceduralmap" {
        return None;
    }
    let id = format!("{}:{}", parts[1], parts[2]);
    Some(World { name: rust_map_name(&id), detail: "saved map".into(), current: id == current, id })
}

fn rust_map_name(id: &str) -> String {
    let (size, seed) = id.split_once(':').unwrap_or((id, ""));
    format!("Map {seed} (size {size})")
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn game_settings_save(id: String, values: HashMap<String, String>) -> Result<String, String> {
    stack_containers(&id).await?;
    let fields = fields_for(&id);
    let mut set = HashMap::new();
    for (k, v) in &values {
        let f = fields.iter().find(|f| f.key == k).ok_or(format!("Unknown setting '{k}'."))?;
        set.insert(k.clone(), validate(f, v)?);
    }
    if set.is_empty() {
        return Ok("Nothing to save.".into());
    }
    match id.as_str() {
        "minecraft" => edit_file(MC_PROPS, "props", &set, &[]).await?,
        "terraria" => edit_file(&tm_conf(), "props", &set, &[]).await?,
        "rust" => {
            edit_file(RUST_COMPOSE, "env", &set, &[]).await?;
            // Rust reads these at container creation: recreate (and keep it stopped if it was).
            apply("rust", is_running("rust").await).await?;
            return Ok("Saved. Rust picked up the new settings.".into());
        }
        _ => return Err(format!("No game settings for '{id}'.")),
    }
    Ok("Saved. Restart the server to apply.".into())
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn game_world_load(id: String, world: String) -> Result<String, String> {
    let settings = game_settings(id.clone()).await?;
    let w = settings.worlds.iter().find(|w| w.id == world).ok_or("That world doesn't exist.")?;
    if w.current {
        return Ok(format!("{} is already loaded.", w.name));
    }
    let backup = backup_service(id.clone()).await.map_err(|e| format!("The backup before switching failed, so nothing was changed: {e}"))?;
    let mut set = HashMap::new();
    match id.as_str() {
        "minecraft" => {
            set.insert("level-name".to_string(), check_world_name(&w.id)?.to_string());
            edit_file(MC_PROPS, "props", &set, &[]).await?;
        }
        "terraria" => {
            let tm_worlds = tm_worlds();
            let name = check_world_name(w.id.trim_end_matches(".wld"))?;
            set.insert("world".to_string(), format!("{tm_worlds}/{name}.wld"));
            edit_file(&tm_conf(), "props", &set, &["autocreate", "worldname", "seed"]).await?;
        }
        "rust" => {
            let (size, seed) = w.id.split_once(':').ok_or("Bad map id.")?;
            set.insert("RUST_SERVER_WORLDSIZE".to_string(), rust_size(size)?);
            set.insert("RUST_SERVER_SEED".to_string(), rust_seed(seed)?);
            edit_file(RUST_COMPOSE, "env", &set, &[]).await?;
        }
        _ => return Err(format!("No worlds for '{id}'.")),
    }
    apply(&id, settings.running).await?;
    Ok(format!(
        "Loaded {}.{} Backup made first: {backup}",
        w.name,
        if settings.running { " The server is restarting with it." } else { " It loads when you start the server." }
    ))
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn game_world_new(id: String, world: NewWorld) -> Result<String, String> {
    let settings = game_settings(id.clone()).await?;
    let name = check_world_name(world.name.trim())?.to_string();
    let seed = clean_text(&world.seed, 40);
    let backup = backup_service(id.clone()).await.map_err(|e| format!("The backup before switching failed, so nothing was changed: {e}"))?;
    let mut set = HashMap::new();
    match id.as_str() {
        "minecraft" => {
            if settings.worlds.iter().any(|w| w.id == name) {
                return Err(format!("A world called {name} already exists. Load it, or pick another name."));
            }
            set.insert("level-name".to_string(), name.clone());
            set.insert("level-seed".to_string(), seed.clone());
            edit_file(MC_PROPS, "props", &set, &[]).await?;
        }
        "terraria" => {
            let tm_worlds = tm_worlds();
            if settings.worlds.iter().any(|w| w.id == format!("{name}.wld")) {
                return Err(format!("A world called {name} already exists. Load it, or pick another name."));
            }
            let size = match world.size.as_str() { "small" => "1", "medium" => "2", "large" => "3", _ => return Err("Pick a world size.".into()) };
            let diff = match world.difficulty.as_str() { "classic" => "0", "expert" => "1", "master" => "2", "journey" => "3", _ => return Err("Pick a difficulty.".into()) };
            set.insert("world".to_string(), format!("{tm_worlds}/{name}.wld"));
            set.insert("autocreate".to_string(), size.to_string());
            set.insert("worldname".to_string(), name.clone());
            set.insert("difficulty".to_string(), diff.to_string());
            if seed.is_empty() {
                edit_file(&tm_conf(), "props", &set, &["seed"]).await?;
            } else {
                set.insert("seed".to_string(), seed.clone());
                edit_file(&tm_conf(), "props", &set, &[]).await?;
            }
        }
        "rust" => {
            set.insert("RUST_SERVER_WORLDSIZE".to_string(), rust_size(&world.size)?);
            set.insert("RUST_SERVER_SEED".to_string(), rust_seed(&seed)?);
            edit_file(RUST_COMPOSE, "env", &set, &[]).await?;
        }
        _ => return Err(format!("No worlds for '{id}'.")),
    }
    apply(&id, settings.running).await?;
    let what = if id == "rust" { "new map".to_string() } else { format!("new world {name}") };
    Ok(format!(
        "Set up the {what}. {}The old world is kept. Backup made first: {backup}",
        if settings.running { "The server is restarting and generating it (this can take a few minutes). " } else { "It's generated when you start the server. " }
    ))
}

/// Delete a world that isn't loaded, for good (older backups still have it until they're cleaned up).
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn game_world_delete(id: String, world: String) -> Result<String, String> {
    let settings = game_settings(id.clone()).await?;
    let w = settings.worlds.iter().find(|w| w.id == world).ok_or("That world doesn't exist (any more).")?;
    if w.current {
        return Err(format!("{} is the world the server uses. Load another one first, then delete this one.", w.name));
    }
    let script = match id.as_str() {
        "minecraft" => {
            let name = check_world_name(&w.id)?;
            // Only a real world folder (it has a level.dat), never anything else in data/.
            format!(r#"d={MC_DATA}/{name}; [ -f "$d/level.dat" ] || {{ echo 'Not a world folder.' >&2; exit 1; }}; rm -rf -- "$d""#)
        }
        "terraria" => {
            let name = check_world_name(w.id.trim_end_matches(".wld"))?;
            let dir = tm_worlds();
            format!(r#"cd "{dir}" && rm -f -- '{name}.wld' '{name}.wld.bak' '{name}.twld' '{name}.twld.bak' '{name}.wld.bad'"#)
        }
        "rust" => {
            let (size, seed) = w.id.split_once(':').ok_or("Bad map id.")?;
            let (size, seed) = (rust_size(size)?, rust_seed(seed)?);
            format!("cd {RUST_SAVES} && rm -f -- proceduralmap.{size}.{seed}.*")
        }
        _ => return Err(format!("No worlds for '{id}'.")),
    };
    ssh::run(script).await?;
    Ok(format!("Deleted {}. Older backups still have it until they're cleaned up.", w.name))
}

fn rust_size(v: &str) -> Result<String, String> {
    let n: u32 = v.trim().parse().map_err(|_| "Pick a map size.".to_string())?;
    if (1000..=6000).contains(&n) { Ok(n.to_string()) } else { Err("Rust map size must be between 1000 and 6000.".into()) }
}

fn rust_seed(v: &str) -> Result<String, String> {
    let n: u32 = v.trim().parse().map_err(|_| "Rust seeds are whole numbers (0 to 2147483647).".to_string())?;
    if n <= 2_147_483_647 { Ok(n.to_string()) } else { Err("Rust seeds go up to 2147483647.".into()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validation() {
        let f = &fields_for("minecraft")[1]; // max-players
        assert_eq!(validate(f, "20").unwrap(), "20");
        assert!(validate(f, "0").is_err());
        assert!(validate(f, "abc").is_err());
        let motd = &fields_for("minecraft")[0];
        assert_eq!(validate(motd, "Hi\nlevel-name=x \"q\"").unwrap(), "Hilevel-name=x q");
        let diff = &fields_for("minecraft")[2];
        assert!(validate(diff, "hard").is_ok());
        assert!(validate(diff, "nightmare").is_err());
    }

    #[test]
    fn names_and_seeds() {
        assert!(check_world_name("world_2").is_ok());
        assert!(check_world_name("../etc").is_err());
        assert!(check_world_name("my world").is_err());
        assert_eq!(rust_seed("12345").unwrap(), "12345");
        assert!(rust_seed("-1").is_err());
        assert!(rust_size("500").is_err());
    }

    #[test]
    fn rust_saves() {
        let w = parse_rust_save("proceduralmap.2000.12345.262.sav", "2000:12345").unwrap();
        assert_eq!(w.id, "2000:12345");
        assert!(w.current);
        assert!(parse_rust_save("player.blueprints.5.db", "").is_none());
    }

    #[test]
    fn kv() {
        let m = parse_kv("# c\nmax-players=10\nmotd=Hi there\n", '=');
        assert_eq!(m["max-players"], "10");
        assert_eq!(m["motd"], "Hi there");
        let e = parse_kv("      RUST_SERVER_SEED: \"12345\"\n", ':');
        assert_eq!(e["RUST_SERVER_SEED"], "12345");
    }
}
