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
    /// Heading it's shown under on the World tab.
    group: &'static str,
}

impl Field {
    fn group(mut self, g: &'static str) -> Self {
        self.group = g;
        self
    }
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
    /// Worlds can be listed, loaded and made here.
    has_worlds: bool,
    /// Minecraft: live game rules (gamerules.rs).
    game_rules: bool,
    /// Saving applies by itself (the server is recreated); otherwise it needs a restart.
    applies_live: bool,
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
    /// Terraria: "random" (or empty), "corruption" or "crimson".
    #[serde(default)]
    evil: String,
}

// ---------------------------------------------------------------- field definitions

fn num(key: &'static str, label: &'static str, min: i64, max: i64, help: &'static str) -> Field {
    Field { key, label, kind: "number", value: String::new(), options: vec![], min: Some(min), max: Some(max), help, group: "Basics" }
}
fn text(key: &'static str, label: &'static str, help: &'static str) -> Field {
    Field { key, label, kind: "text", value: String::new(), options: vec![], min: None, max: None, help, group: "Basics" }
}
fn boolean(key: &'static str, label: &'static str, help: &'static str) -> Field {
    Field { key, label, kind: "bool", value: String::new(), options: vec![], min: None, max: None, help, group: "Basics" }
}
fn select(key: &'static str, label: &'static str, options: Vec<(&'static str, &'static str)>, help: &'static str) -> Field {
    Field { key, label, kind: "select", value: String::new(), options, min: None, max: None, help, group: "Basics" }
}

/// Who may use a Journey mode power (Terraria's serverconfig: 0 locked, 1 host only, 2 everyone).
const JOURNEY: [(&str, &str); 3] = [("2", "Everyone"), ("1", "Only the host"), ("0", "Nobody")];

fn fields_for(game: &str) -> Vec<Field> {
    match game {
        "minecraft" => mc_fields(),
        "terraria" => vec![
            text("motd", "Message of the day", ""),
            num("maxplayers", "Max players", 1, 255, ""),
            text("password", "Server password", "Leave empty for no password."),
            select("secure", "Cheat protection", vec![("1", "On"), ("0", "Off")], "Terraria's built-in protection against some cheats."),
            select("npcstream", "Enemy smoothness", vec![("60", "Normal"), ("30", "Smoother (more internet use)"), ("15", "Smoothest (most internet use)"), ("0", "Off")], "Stops enemies from skipping around on screen. Smoother uses more of your upload.").group("Gameplay"),
            num("worldrollbackstokeep", "World save copies to keep", 0, 10, "Terraria keeps this many older copies of the world next to it (on top of the nightly backups).").group("Gameplay"),
            select("journeypermission_time_setfrozen", "Journey: freeze time", JOURNEY.to_vec(), "Only matters on Journey mode worlds.").group("Journey mode powers"),
            select("journeypermission_time_setspeed", "Journey: change time speed", JOURNEY.to_vec(), "").group("Journey mode powers"),
            select("journeypermission_godmode", "Journey: god mode", JOURNEY.to_vec(), "").group("Journey mode powers"),
            select("journeypermission_setspawnrate", "Journey: enemy spawn rate", JOURNEY.to_vec(), "").group("Journey mode powers"),
            select("journeypermission_setdifficulty", "Journey: change difficulty", JOURNEY.to_vec(), "").group("Journey mode powers"),
            select("journeypermission_biomespread_setfrozen", "Journey: stop biome spread", JOURNEY.to_vec(), "").group("Journey mode powers"),
            select("journeypermission_research", "Journey: research (duplicate items)", JOURNEY.to_vec(), "").group("Journey mode powers"),
        ],
        "tshock" => vec![
            text("ServerName", "Server name", "Shown to players instead of the world name. Leave empty to show the world name."),
            text("ServerPassword", "Server password", "Leave empty for no password."),
            num("MaxSlots", "Max players", 1, 255, ""),
            select("PvPMode", "PvP", vec![("normal", "Players choose"), ("always", "Always on"), ("disabled", "Off")], ""),
            boolean("EnableWhitelist", "Whitelist only", "Only players in whitelist.txt can join (add them with /whitelist in game)."),
            boolean("RequireLogin", "Players must log in", "Everyone needs a TShock account (/register, then /login) before they can play."),
            boolean("SpawnProtection", "Spawn protection", "Stops players (except admins) building near the spawn point.").group("Gameplay"),
            num("SpawnProtectionRadius", "Spawn protection size (tiles)", 0, 500, "").group("Gameplay"),
            num("DefaultMaximumSpawns", "Max enemies near each player", 0, 100, "Terraria's normal is 5.").group("Gameplay"),
            num("DefaultSpawnRate", "Enemy spawn delay", 1, 10000, "Lower = enemies spawn faster. Terraria's normal is 600.").group("Gameplay"),
            select("ForceTime", "Time of day", vec![("normal", "Normal day and night"), ("day", "Always day"), ("night", "Always night")], "").group("Gameplay"),
            boolean("DisableBuild", "No building", "Nobody (except admins) can place or break blocks.").group("Gameplay"),
            boolean("DisableHardmode", "No Hardmode", "Killing the Wall of Flesh won't start Hardmode.").group("Gameplay"),
            boolean("HardcoreOnly", "Hardcore characters only", "").group("Gameplay"),
            boolean("MediumcoreOnly", "Mediumcore characters only", "").group("Gameplay"),
            boolean("ForceHalloween", "Always Halloween", "").group("Events"),
            boolean("ForceXmas", "Always Christmas", "").group("Events"),
            num("BackupInterval", "TShock's own backups every (minutes)", 0, 1440, "0 = off. The app's nightly backups happen as well.").group("Backups"),
        ],
        "rust" => vec![
            text("RUST_SERVER_NAME", "Server name", "Shown in the Rust server browser."),
            text("RUST_SERVER_DESCRIPTION", "Description", ""),
            num("RUST_SERVER_MAXPLAYERS", "Max players", 1, 200, ""),
            num("RUST_SERVER_SAVE_INTERVAL", "Save every (seconds)", 60, 3600, "How often the map is saved. Lower = less lost after a crash, a little more lag.").group("Gameplay"),
            boolean("rust_pve", "PvE (players can't hurt each other)", "Turns off player-versus-player damage.").group("Gameplay"),
            select("rust_decay", "Building decay", vec![("1", "Normal"), ("0.5", "Half speed"), ("0.25", "Quarter speed"), ("0", "Off: bases never decay"), ("2", "Twice as fast")], "How quickly unprotected buildings fall apart.").group("Gameplay"),
        ],
        "valheim" => vec![
            text("SERVER_NAME", "Server name", "Shown in the server list."),
            text("WORLD_NAME", "World name", "Changing this starts (or loads) a different world."),
            text("SERVER_PASS", "Password", "At least 5 characters, and not part of the server name."),
            select("SERVER_PUBLIC", "Show in the public server list", vec![("false", "No (join by IP)"), ("true", "Yes")], ""),
            select("vh_preset", "World preset", vec![("", "Normal"), ("casual", "Casual"), ("easy", "Easy"), ("hard", "Hard"), ("hardcore", "Hardcore"), ("immersive", "Immersive"), ("hammer", "Hammer mode (no building cost)")], "A quick difficulty setting; the modifiers below fine-tune it.").group("World modifiers"),
            select("vh_combat", "Combat", vec![("", "Normal"), ("veryeasy", "Very easy"), ("easy", "Easy"), ("hard", "Hard"), ("veryhard", "Very hard")], "How hard enemies hit.").group("World modifiers"),
            select("vh_deathpenalty", "Death penalty", vec![("", "Normal"), ("casual", "Casual (keep everything)"), ("veryeasy", "Very easy"), ("easy", "Easy"), ("hard", "Hard"), ("hardcore", "Hardcore (lose everything)")], "What you lose when you die.").group("World modifiers"),
            select("vh_resources", "Resources", vec![("", "Normal"), ("muchless", "Much less"), ("less", "Less"), ("more", "More"), ("muchmore", "Much more"), ("most", "Most")], "How much you get from mining, chopping and killing.").group("World modifiers"),
            select("vh_raids", "Raids", vec![("", "Normal"), ("none", "None"), ("muchless", "Much less"), ("less", "Less"), ("more", "More"), ("muchmore", "Much more")], "How often your base gets attacked.").group("World modifiers"),
            select("vh_portals", "Portals", vec![("", "Normal"), ("casual", "Casual (take metals through)"), ("hard", "Hard (no portals in dungeons)"), ("veryhard", "Very hard (no portals)")], "").group("World modifiers"),
        ],
        "palworld" => {
            let rate = || vec![("0.5", "0.5x"), ("1", "1x (normal)"), ("1.5", "1.5x"), ("2", "2x"), ("3", "3x"), ("5", "5x"), ("10", "10x")];
            vec![
                text("SERVER_NAME", "Server name", ""),
                text("SERVER_PASSWORD", "Password", "Leave empty for no password."),
                num("PLAYERS", "Max players", 1, 32, ""),
                select("EXP_RATE", "XP rate", rate(), "How fast players and Pals level up.").group("Rates"),
                select("PAL_CAPTURE_RATE", "Capture rate", rate(), "How easy Pals are to catch.").group("Rates"),
                select("PAL_SPAWN_NUM_RATE", "Pal spawn amount", rate(), "More Pals in the world = more CPU.").group("Rates"),
                select("COLLECTION_DROP_RATE", "Gathering amount", rate(), "Wood, stone and ore per hit.").group("Rates"),
                select("ENEMY_DROP_ITEM_RATE", "Enemy drops", rate(), "").group("Rates"),
                select("WORK_SPEED_RATE", "Pal work speed", rate(), "").group("Rates"),
                select("DAYTIME_SPEEDRATE", "Day length speed", rate(), "Higher = days go by faster.").group("Day & night"),
                select("NIGHTTIME_SPEEDRATE", "Night length speed", rate(), "Higher = nights go by faster.").group("Day & night"),
                select("PAL_EGG_DEFAULT_HATCHING_TIME", "Egg hatching time (hours)", vec![("0", "Instant"), ("1", "1 hour"), ("6", "6 hours"), ("12", "12 hours"), ("24", "24 hours"), ("72", "72 hours (normal)")], "").group("Rates"),
                select("DEATH_PENALTY", "Death penalty", vec![("None", "Keep everything"), ("Item", "Drop items"), ("ItemAndEquipment", "Drop items and equipment"), ("All", "Drop everything, including Pals (normal)")], "").group("Players"),
                select("ENABLE_PLAYER_TO_PLAYER_DAMAGE", "PvP", vec![("False", "Off"), ("True", "On")], "").group("Players"),
                select("ENABLE_FRIENDLY_FIRE", "Friendly fire", vec![("False", "Off"), ("True", "On")], "").group("Players"),
                num("BASE_CAMP_WORKER_MAX_NUM", "Max Pals working at a base", 1, 50, "More = more CPU.").group("Players"),
            ]
        }
        "zomboid" => vec![
            text("PublicName", "Server name", "Shown in the server browser."),
            text("ServerWelcomeMessage", "Welcome message", "Shown in chat when someone joins."),
            num("MaxPlayers", "Max players", 1, 32, ""),
            text("Password", "Password", "Leave empty for no password."),
            boolean("PVP", "PvP", "Players can hurt each other.").group("Gameplay"),
            boolean("PauseEmpty", "Pause when nobody is on", "Time stops while the server is empty.").group("Gameplay"),
            boolean("SleepAllowed", "Sleeping allowed", "").group("Gameplay"),
            boolean("SleepNeeded", "Players need sleep", "").group("Gameplay"),
            boolean("GlobalChat", "Global chat", "").group("Gameplay"),
            boolean("AnnounceDeath", "Announce deaths", "").group("Gameplay"),
            boolean("NoFire", "No fire", "Fire can't start or spread.").group("Gameplay"),
            boolean("PlayerSafehouse", "Players can claim safehouses", "").group("Safehouses & loot"),
            boolean("SafehouseAllowLoot", "Others can loot safehouses", "").group("Safehouses & loot"),
            num("HoursForLootRespawn", "Loot respawns after (in-game hours)", 0, 8760, "0 = loot never comes back.").group("Safehouses & loot"),
            num("SaveWorldEveryMinutes", "Save every (minutes)", 0, 120, "0 = only Project Zomboid's own saves.").group("Server"),
            boolean("Public", "Show in the public server list", "").group("Server"),
            boolean("Open", "Anyone can join", "Off = only accounts you add (whitelist).").group("Server"),
        ],
        "factorio" => vec![
            text("name", "Server name", "Shown in the server browser."),
            text("description", "Description", ""),
            num("max_players", "Max players", 0, 255, "0 = no limit."),
            text("game_password", "Password", "Leave empty for no password."),
            boolean("auto_pause", "Pause when nobody is on", "").group("Gameplay"),
            num("afk_autokick_interval", "Kick players idle for (minutes)", 0, 240, "0 = never.").group("Gameplay"),
            num("autosave_interval", "Autosave every (minutes)", 1, 120, "").group("Saves"),
            num("autosave_slots", "Autosaves to keep", 1, 50, "").group("Saves"),
            boolean("non_blocking_saving", "Save without freezing the game", "Experimental in Factorio, but stops the save stutter.").group("Saves"),
            boolean("require_user_verification", "Require a Factorio account", "Off lets people join without logging in to factorio.com.").group("Server"),
        ],
        _ => vec![],
    }
}

/// server.properties, for every Minecraft server (grouped on the World tab).
fn mc_fields() -> Vec<Field> {
    vec![
        text("motd", "Message of the day", "Shown in the multiplayer server list."),
        num("max-players", "Max players", 1, 100, ""),
        select("difficulty", "Difficulty", vec![("peaceful", "Peaceful"), ("easy", "Easy"), ("normal", "Normal"), ("hard", "Hard")], ""),
        select("gamemode", "Game mode for new players", vec![("survival", "Survival"), ("creative", "Creative"), ("adventure", "Adventure"), ("spectator", "Spectator")], ""),
        boolean("hardcore", "Hardcore", "One life: players become spectators when they die."),
        boolean("pvp", "PvP", "Players can hurt each other (newer versions use the PvP game rule below instead)."),
        boolean("force-gamemode", "Always use that game mode", "Puts players back in the game mode above every time they join."),
        boolean("white-list", "Whitelist only", "Only players on the whitelist (Players tab) can join.").group("Players & safety"),
        boolean("enforce-whitelist", "Kick players not on the whitelist", "Also kicks people already online when the whitelist changes.").group("Players & safety"),
        boolean("allow-flight", "Allow flight", "Off = players flying without permission get kicked (anti-cheat). Turn on if mods add flying.").group("Players & safety"),
        num("spawn-protection", "Spawn protection (blocks)", 0, 64, "Only ops can build this close to spawn.").group("Players & safety"),
        num("player-idle-timeout", "Kick idle players after (minutes)", 0, 240, "0 = never.").group("Players & safety"),
        boolean("hide-online-players", "Hide who's online", "The server list won't show player names.").group("Players & safety"),
        boolean("enable-command-block", "Command blocks", "").group("Players & safety"),
        boolean("allow-nether", "Nether", "Off = no Nether at all.").group("World"),
        num("max-world-size", "World border radius (blocks)", 1000, 29999984, "How far from the centre players can go.").group("World"),
        boolean("generate-structures", "Structures (villages, temples…)", "Only affects land generated from now on.").group("World"),
        num("view-distance", "View distance (chunks)", 3, 32, "How far players see real land. Lower = less CPU and memory. Distant Horizons shows the rest.").group("Performance"),
        num("simulation-distance", "Simulation distance (chunks)", 3, 32, "How far from players mobs, crops and machines keep working. Lower = much less lag.").group("Performance"),
        num("entity-broadcast-range-percentage", "Entity visible range (%)", 10, 500, "How far away players see mobs. Lower = less network and lag.").group("Performance"),
        num("pause-when-empty-seconds", "Pause when empty after (seconds)", 0, 3600, "The world stops ticking when nobody is on. 0 = never pause. (Chunky still works.)").group("Performance"),
        boolean("sync-chunk-writes", "Safe chunk saving", "On = slower saves but safer after a power cut. Off = faster on hard drives.").group("Performance"),
        num("network-compression-threshold", "Network compression from (bytes)", -1, 1024, "256 is normal. -1 = off (uses more bandwidth, less CPU).").group("Performance"),
    ]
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
    at = next((i for i, l in enumerate(out) if re.match(r"^\s+environment:\s*$", l)), None)
    if at is None:
        sys.exit("No environment section in compose.yaml for: " + ", ".join(missing))
    ind = re.match(r"^(\s*)", out[at]).group(1) + "  "
    for k in reversed(missing):
        out.insert(at + 1, ind + k + ": " + json.dumps(sets[k]))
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
        (_, true) => {
            // Minecraft: pause Chunky and save first, or the final save may not finish before Docker stops it.
            crate::docker::prepare_minecraft_stop(id).await;
            format!("docker restart -t 120 {id}")
        }
        _ => return Ok(()),
    };
    ssh::run(format!("{cmd} >/dev/null 2>&1")).await.map(|_| ())
}

// ---------------------------------------------------------------- commands

/// What kind of settings a server has (the catalog's Minecraft servers count as "itzg").
async fn kind_of(id: &str) -> Result<&'static str, String> {
    Ok(match id {
        "minecraft" => "minecraft",
        "terraria" => "terraria",
        "tshock" => "tshock",
        "rust" => "rust",
        "valheim" => "valheim",
        "palworld" => "palworld",
        "zomboid" => "zomboid",
        "factorio" => "factorio",
        _ => {
            let dir = crate::docker::stack_dir(id).await?;
            let q = crate::docker::sh_q(&dir);
            if ssh::run(format!("grep -c 'ryshe/terraria' {q}/compose.yaml; true")).await?.trim() != "0" {
                return Ok("tshock");
            }
            let n = ssh::run(format!("grep -c 'itzg/minecraft-server' {q}/compose.yaml; true")).await?;
            if n.trim() == "0" {
                return Err(format!("No game settings for '{id}'."));
            }
            "itzg"
        }
    })
}

/// `KEY: "value"   # comment` lines of a compose file -> values.
fn parse_env(text: &str) -> HashMap<String, String> {
    text.lines()
        .filter_map(|l| {
            let (k, v) = l.trim().split_once(':')?;
            if k.is_empty() || !k.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_') {
                return None;
            }
            Some((k.to_string(), env_value(v)))
        })
        .collect()
}

fn env_value(raw: &str) -> String {
    let v = raw.trim();
    for q in ['"', '\''] {
        if let Some(rest) = v.strip_prefix(q) {
            return rest.split(q).next().unwrap_or("").to_string();
        }
    }
    v.split(" #").next().unwrap_or("").trim().to_string()
}

/// Startup arguments as tokens: "+server.pve true -modifier combat hard".
/// `key` is one or two tokens ("+server.pve", "-modifier combat"); returns the value after it.
fn arg_get(args: &str, key: &str) -> Option<String> {
    let t: Vec<&str> = args.split_whitespace().collect();
    let k: Vec<&str> = key.split_whitespace().collect();
    (0..t.len()).find(|&i| t[i..].starts_with(&k)).and_then(|i| t.get(i + k.len()).map(|v| v.to_string()))
}

/// Sets (or with None removes) `key value` in startup arguments, keeping everything else.
fn arg_set(args: &str, key: &str, value: Option<&str>) -> String {
    let t: Vec<&str> = args.split_whitespace().collect();
    let k: Vec<&str> = key.split_whitespace().collect();
    let mut out: Vec<&str> = Vec::new();
    let mut i = 0;
    while i < t.len() {
        if t[i..].starts_with(&k) {
            i += k.len() + 1;
            continue;
        }
        out.push(t[i]);
        i += 1;
    }
    let mut s = out.join(" ");
    if let Some(v) = value {
        s = format!("{s} {key} {v}").trim().to_string();
    }
    s
}

const VH_MODIFIERS: [&str; 5] = ["combat", "deathpenalty", "resources", "raids", "portals"];
const RUST_ARGS_DEFAULT: &str = "-batchmode -load -nographics +server.secure 1";

/// A select whose saved value is "2.000000" shows as the "2" option; empty shows the normal one.
fn normalise_select(f: &mut Field) {
    if f.kind != "select" || f.options.iter().any(|(k, _)| *k == f.value) {
        return;
    }
    let as_num = f.value.parse::<f64>().ok();
    let pick = f
        .options
        .iter()
        .find(|(k, _)| as_num.is_some() && k.parse::<f64>().ok() == as_num)
        .or_else(|| f.options.iter().find(|(k, l)| f.value.is_empty() && (k.is_empty() || l.contains("normal") || l.contains("Normal"))))
        .or_else(|| if f.value.eq_ignore_ascii_case("true") || f.value.eq_ignore_ascii_case("false") { f.options.iter().find(|(k, _)| k.eq_ignore_ascii_case(&f.value)) } else { None });
    if let Some((k, _)) = pick {
        f.value = k.to_string();
    }
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn game_settings(id: String) -> Result<GameSettings, String> {
    stack_containers(&id).await?;
    let kind = kind_of(&id).await?;
    let running = is_running(&id).await;
    let mut fields = fields_for(if kind == "itzg" { "minecraft" } else { kind });
    let (values, worlds, opts): (HashMap<String, String>, Vec<World>, Vec<&'static str>) = match kind {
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
            let mut values = parse_kv(conf, '=');
            // Terraria's own defaults for settings the file doesn't mention.
            for (k, v) in [("npcstream", "60"), ("worldrollbackstokeep", "2")] {
                values.entry(k.into()).or_insert_with(|| v.into());
            }
            for f in fields.iter().filter(|f| f.key.starts_with("journeypermission_")) {
                values.entry(f.key.into()).or_insert_with(|| "2".into());
            }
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
            (values, worlds, vec!["size", "difficulty", "evil"])
        }
        "rust" => {
            let out = ssh::run(format!(
                "grep -E '^\\s+RUST_[A-Z_]+:' {RUST_COMPOSE}; echo @@WORLDS@@; ls -1 {RUST_SAVES}/*.sav 2>/dev/null | xargs -r -n1 basename; true"
            ))
            .await?;
            let (env, list) = out.split_once("@@WORLDS@@").unwrap_or((out.as_str(), ""));
            let mut values = parse_env(env);
            let cur = format!("{}:{}", values.get("RUST_SERVER_WORLDSIZE").cloned().unwrap_or_default(), values.get("RUST_SERVER_SEED").cloned().unwrap_or_default());
            let mut worlds: Vec<World> = list.lines().filter_map(|f| parse_rust_save(f, &cur)).collect();
            worlds.dedup_by(|a, b| a.id == b.id);
            if !worlds.iter().any(|w| w.current) {
                worlds.insert(0, World { id: cur.clone(), name: rust_map_name(&cur), detail: "current map (not saved yet)".into(), current: true });
            }
            let args = ssh::run(format!("grep -E '^\\s+RUST_SERVER_STARTUP_ARGUMENTS:' {RUST_COMPOSE} | head -1; true")).await.unwrap_or_default();
            let args = parse_env(&args).remove("RUST_SERVER_STARTUP_ARGUMENTS").unwrap_or_else(|| RUST_ARGS_DEFAULT.into());
            values.insert("rust_pve".into(), arg_get(&args, "+server.pve").unwrap_or_else(|| "false".into()));
            values.insert("rust_decay".into(), arg_get(&args, "+decay.scale").unwrap_or_else(|| "1".into()));
            (values, worlds, vec!["rustsize"])
        }
        "tshock" => {
            let dir = crate::docker::stack_dir(&id).await?;
            let st = ts_read(&dir).await?;
            let worlds = st
                .worlds
                .iter()
                .map(|(f, size, date)| World { id: f.clone(), name: f.trim_end_matches(".wld").into(), detail: format!("{size} · last saved {date}"), current: *f == st.current })
                .collect();
            (st.values, worlds, vec!["size", "difficulty", "evil"])
        }
        "itzg" => {
            let dir = crate::docker::stack_dir(&id).await?;
            let props = ssh::run(format!("cat {}/data/server.properties 2>/dev/null; true", crate::docker::sh_q(&dir))).await?;
            (parse_kv(&props, '='), vec![], vec![])
        }
        "valheim" | "palworld" => {
            let dir = crate::docker::stack_dir(&id).await?;
            let env = ssh::run(format!("grep -E '^\\s+[A-Z_]+:' {}/compose.yaml; true", crate::docker::sh_q(&dir))).await?;
            let mut values = parse_env(&env);
            if kind == "valheim" {
                let args = values.get("SERVER_ARGS").cloned().unwrap_or_default();
                values.insert("vh_preset".into(), arg_get(&args, "-preset").unwrap_or_default());
                for m in VH_MODIFIERS {
                    values.insert(format!("vh_{m}"), arg_get(&args, &format!("-modifier {m}")).unwrap_or_default());
                }
            }
            (values, vec![], vec![])
        }
        "zomboid" => {
            let dir = crate::docker::stack_dir(&id).await?;
            let q = crate::docker::sh_q(&dir);
            let out = ssh::run(format!("n=$(grep -m1 '^SERVER_NAME=' {q}/.env | cut -d= -f2- | tr -d '\"'); cat {q}/data/Server/\"$n\".ini 2>/dev/null; true")).await?;
            if out.trim().is_empty() {
                return Err("Start Project Zomboid once first: it makes its settings file on the first start.".into());
            }
            (parse_kv(&out, '='), vec![], vec![])
        }
        "factorio" => {
            let dir = crate::docker::stack_dir(&id).await?;
            let text = crate::gamemods::read(&dir, FACTORIO_SETTINGS).await?;
            let v: serde_json::Value = serde_json::from_str(&text).map_err(|_| "Start Factorio once first: it makes its settings file on the first start.".to_string())?;
            let values = v.as_object().into_iter().flatten().map(|(k, v)| (k.clone(), v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string()))).collect();
            (values, vec![], vec![])
        }
        _ => return Err(format!("No game settings for '{id}'.")),
    };
    for f in &mut fields {
        f.value = values.get(f.key).cloned().unwrap_or_default();
        normalise_select(f);
    }
    let has_worlds = matches!(kind, "minecraft" | "terraria" | "tshock" | "rust");
    Ok(GameSettings {
        fields,
        worlds,
        new_world_options: opts,
        running,
        has_worlds,
        game_rules: matches!(kind, "minecraft" | "itzg"),
        applies_live: matches!(kind, "rust" | "valheim" | "palworld"),
    })
}

const FACTORIO_SETTINGS: &str = "data/config/server-settings.json";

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
    // For the activity log (Logs tab → What the app did).
    let log_svc = id.clone();
    let mut keys: Vec<&String> = values.keys().collect();
    keys.sort();
    let log_note = format!("Changed world settings: {}", keys.iter().map(|k| k.as_str()).collect::<Vec<_>>().join(", "));
    let r = game_settings_save_inner(id, values).await;
    if r.is_ok() {
        crate::activity::log(&log_svc, &log_note).await;
    }
    r
}

async fn game_settings_save_inner(id: String, values: HashMap<String, String>) -> Result<String, String> {
    stack_containers(&id).await?;
    let kind = kind_of(&id).await?;
    let fields = fields_for(if kind == "itzg" { "minecraft" } else { kind });
    let mut set = HashMap::new();
    for (k, v) in &values {
        let f = fields.iter().find(|f| f.key == k).ok_or(format!("Unknown setting '{k}'."))?;
        set.insert(k.clone(), validate(f, v)?);
    }
    if set.is_empty() {
        return Ok("Nothing to save.".into());
    }
    if kind == "tshock" {
        let dir = crate::docker::stack_dir(&id).await?;
        ts_save_settings(&dir, &fields, &set).await?;
        return Ok("Saved. Restart the server to apply.".into());
    }
    let dir = if kind == "minecraft" || kind == "terraria" { String::new() } else { crate::docker::stack_dir(&id).await? };
    let q = crate::docker::sh_q(&dir);
    match kind {
        "minecraft" => edit_file(MC_PROPS, "props", &set, &[]).await?,
        "terraria" => edit_file(&tm_conf(), "props", &set, &[]).await?,
        "itzg" => {
            // The image rewrites server.properties from its settings at every start unless told not to.
            let compose = format!("{dir}/compose.yaml");
            let had = ssh::run(format!("grep -c OVERRIDE_SERVER_PROPERTIES {q}/compose.yaml; true")).await?.trim() != "0";
            edit_file(&format!("{dir}/data/server.properties"), "props", &set, &[]).await?;
            if !had {
                edit_file(&compose, "env", &HashMap::from([("OVERRIDE_SERVER_PROPERTIES".to_string(), "false".to_string())]), &[]).await?;
                let running = is_running(&id).await;
                if running {
                    crate::docker::prepare_minecraft_stop(&id).await;
                }
                ssh::run(format!("cd {q} && docker compose up -d{} >/dev/null 2>&1", if running { "" } else { " --no-start" })).await?;
                return Ok(if running { "Saved. It restarted once to use the new settings.".into() } else { "Saved. They're used when it starts.".into() });
            }
        }
        "rust" | "valheim" | "palworld" => {
            let compose = if kind == "rust" { RUST_COMPOSE.to_string() } else { format!("{dir}/compose.yaml") };
            let mut env: HashMap<String, String> = set.iter().filter(|(k, _)| !k.starts_with("rust_") && !k.starts_with("vh_")).map(|(k, v)| (k.clone(), v.clone())).collect();
            // Settings that are really startup arguments.
            if kind == "rust" && set.keys().any(|k| k.starts_with("rust_")) {
                let cur = ssh::run(format!("grep -E '^\\s+RUST_SERVER_STARTUP_ARGUMENTS:' {RUST_COMPOSE} | head -1; true")).await.unwrap_or_default();
                let mut args = parse_env(&cur).remove("RUST_SERVER_STARTUP_ARGUMENTS").unwrap_or_else(|| RUST_ARGS_DEFAULT.into());
                if let Some(v) = set.get("rust_pve") {
                    args = arg_set(&args, "+server.pve", (v == "true").then_some("true"));
                }
                if let Some(v) = set.get("rust_decay") {
                    args = arg_set(&args, "+decay.scale", (v != "1").then_some(v.as_str()));
                }
                env.insert("RUST_SERVER_STARTUP_ARGUMENTS".into(), args);
            }
            if kind == "valheim" && set.keys().any(|k| k.starts_with("vh_")) {
                let cur = ssh::run(format!("grep -E '^\\s+SERVER_ARGS:' {q}/compose.yaml | head -1; true")).await.unwrap_or_default();
                let mut args = parse_env(&cur).remove("SERVER_ARGS").unwrap_or_default();
                if let Some(v) = set.get("vh_preset") {
                    args = arg_set(&args, "-preset", (!v.is_empty()).then_some(v.as_str()));
                }
                for m in VH_MODIFIERS {
                    if let Some(v) = set.get(&format!("vh_{m}")) {
                        args = arg_set(&args, &format!("-modifier {m}"), (!v.is_empty()).then_some(v.as_str()));
                    }
                }
                env.insert("SERVER_ARGS".into(), args);
            }
            if kind == "valheim" {
                if let Some(p) = env.get("SERVER_PASS") {
                    if p.len() < 5 {
                        return Err("The Valheim password needs at least 5 characters.".into());
                    }
                }
                // Valheim refuses to start when the password appears in the server name.
                if env.contains_key("SERVER_PASS") || env.contains_key("SERVER_NAME") {
                    let cur = ssh::run(format!("grep -E '^\\s+(SERVER_NAME|SERVER_PASS):' {q}/compose.yaml; true")).await.unwrap_or_default();
                    let mut now = parse_env(&cur);
                    now.extend(env.iter().filter(|(k, _)| *k == "SERVER_NAME" || *k == "SERVER_PASS").map(|(k, v)| (k.clone(), v.clone())));
                    if let (Some(name), Some(pass)) = (now.get("SERVER_NAME"), now.get("SERVER_PASS")) {
                        if !pass.is_empty() && name.to_lowercase().contains(&pass.to_lowercase()) {
                            return Err("Valheim won't start if the password is part of the server name. Change one of them.".into());
                        }
                    }
                }
            }
            edit_file(&compose, "env", &env, &[]).await?;
            // These are read when the container is made: recreate it (and keep it stopped if it was).
            let running = is_running(&id).await;
            let folder = if kind == "rust" { "/opt/homelab/rust".to_string() } else { q.clone() };
            ssh::run(format!("cd {folder} && docker compose up -d{} >/dev/null 2>&1", if running { "" } else { " --no-start" })).await?;
            return Ok(if running { "Saved. It restarted to use the new settings.".into() } else { "Saved. They're used when it starts.".into() });
        }
        "zomboid" => {
            let name = ssh::run(format!("grep -m1 '^SERVER_NAME=' {q}/.env | cut -d= -f2- | tr -d '\"'")).await?.trim().to_string();
            if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
                return Err("Couldn't read the world name from the server's settings.".into());
            }
            edit_file(&format!("{dir}/data/Server/{name}.ini"), "props", &set, &[]).await?;
        }
        "factorio" => {
            let text = crate::gamemods::read(&dir, FACTORIO_SETTINGS).await?;
            let mut v: serde_json::Value = serde_json::from_str(&text).map_err(|_| "Factorio's settings file couldn't be read.".to_string())?;
            let obj = v.as_object_mut().ok_or("Factorio's settings file looks wrong.")?;
            for (k, val) in &set {
                let f = fields.iter().find(|f| f.key == k).ok_or("Unknown setting.")?;
                obj.insert(
                    k.clone(),
                    match f.kind {
                        "number" => serde_json::json!(val.parse::<i64>().unwrap_or(0)),
                        "bool" => serde_json::json!(val == "true"),
                        _ => serde_json::json!(val),
                    },
                );
            }
            let pretty = serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?;
            crate::gamemods::write(&dir, FACTORIO_SETTINGS, &(pretty + "\n")).await?;
        }
        _ => return Err(format!("No game settings for '{id}'.")),
    }
    Ok("Saved. Restart the server to apply.".into())
}

/// Copies the file that says which world loads (server.properties, serverconfig.txt
/// or compose.yaml) to <file>.before-world-change, so switching can be undone by hand.
async fn settings_copy(id: &str) -> Result<String, String> {
    if kind_of(id).await? == "tshock" {
        let dir = crate::docker::stack_dir(id).await?;
        crate::gamemods::in_folder(&dir, "cp -f /w/compose.yaml /w/compose.yaml.before-world-change; [ -f /w/worlds/serverconfig.txt ] && cp -f /w/worlds/serverconfig.txt /w/worlds/serverconfig.txt.before-world-change; true\n")
            .await
            .map_err(|e| format!("Couldn't copy the settings first, so nothing was changed: {e}"))?;
        return Ok("(The previous settings are saved as compose.yaml.before-world-change.)".into());
    }
    let file = match id {
        "minecraft" => MC_PROPS.to_string(),
        "terraria" => tm_conf(),
        "rust" => RUST_COMPOSE.to_string(),
        _ => return Err(format!("No worlds for '{id}'.")),
    };
    let q = crate::docker::sh_q(&file);
    ssh::run(format!("cp -f {q} {q}.before-world-change")).await.map_err(|e| format!("Couldn't copy the settings first, so nothing was changed: {e}"))?;
    Ok(format!("(The previous settings are saved as {}.before-world-change.)", file.rsplit('/').next().unwrap_or("")))
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn game_world_load(id: String, world: String) -> Result<String, String> {
    // For the activity log (Logs tab → What the app did).
    let log_svc = id.clone();
    let log_note = format!("Switched to world {world}");
    let r = game_world_load_inner(id, world).await;
    if r.is_ok() {
        crate::activity::log(&log_svc, &log_note).await;
    }
    r
}

async fn game_world_load_inner(id: String, world: String) -> Result<String, String> {
    let settings = game_settings(id.clone()).await?;
    let w = settings.worlds.iter().find(|w| w.id == world).ok_or("That world doesn't exist.")?;
    if w.current {
        return Ok(format!("{} is already loaded.", w.name));
    }
    // Worlds are never deleted here (each is its own folder or save), so only the
    // settings file needs a copy first: seconds, instead of a full backup of every world.
    let backup = settings_copy(&id).await?;
    if kind_of(&id).await? == "tshock" {
        let name = check_world_name(w.id.trim_end_matches(".wld"))?;
        let dir = crate::docker::stack_dir(&id).await?;
        let conf = HashMap::from([("world".to_string(), format!("{TS_IN}/{name}.wld")), ("autocreate".to_string(), "2".to_string())]);
        ts_switch_world(&id, &dir, conf, settings.running).await?;
        return Ok(format!(
            "Loaded {}.{} The other worlds are kept. {backup}",
            w.name,
            if settings.running { " The server is restarting with it." } else { " It loads when you start the server." }
        ));
    }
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
        "Loaded {}.{} The other worlds are kept. {backup}",
        w.name,
        if settings.running { " The server is restarting with it." } else { " It loads when you start the server." }
    ))
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn game_world_new(id: String, world: NewWorld) -> Result<String, String> {
    // For the activity log (Logs tab → What the app did).
    let log_svc = id.clone();
    let log_note = "Made a new world".to_string();
    let r = game_world_new_inner(id, world).await;
    if r.is_ok() {
        crate::activity::log(&log_svc, &log_note).await;
    }
    r
}

async fn game_world_new_inner(id: String, world: NewWorld) -> Result<String, String> {
    let settings = game_settings(id.clone()).await?;
    // Any name is fine: the file/folder gets a safe version ("Gnu Server-1" -> "Gnu_Server-1"),
    // and Terraria still shows the name as typed.
    let shown = clean_text(&world.name, 40);
    let name = match safe_world_name(&shown) {
        n if n.is_empty() => free_world_name(&settings.worlds),
        n => n,
    };
    let shown = if shown.is_empty() { name.clone() } else { shown };
    let seed = clean_text(&world.seed, 40);
    let kind = kind_of(&id).await?;
    if matches!(kind, "terraria" | "tshock") && matches!(world.evil.as_str(), "corruption" | "crimson") {
        if settings.worlds.iter().any(|w| w.id.eq_ignore_ascii_case(&format!("{name}.wld"))) {
            return Err(format!("A world called {name} already exists. Load it, or pick another name."));
        }
        let backup = settings_copy(&id).await?;
        return terraria_generate(&id, kind, &shown, &world, &seed, settings.running, &backup).await;
    }
    // Worlds are never deleted here (each is its own folder or save), so only the
    // settings file needs a copy first: seconds, instead of a full backup of every world.
    let backup = settings_copy(&id).await?;
    let mut set = HashMap::new();
    match if kind == "tshock" { "tshock" } else { id.as_str() } {
        "tshock" => {
            if settings.worlds.iter().any(|w| w.id == format!("{name}.wld")) {
                return Err(format!("A world called {name} already exists. Load it, or pick another name."));
            }
            set.insert("world".to_string(), format!("{TS_IN}/{name}.wld"));
            set.insert("autocreate".to_string(), terraria_size(&world.size)?.into());
            set.insert("worldname".to_string(), shown.clone());
            set.insert("difficulty".to_string(), terraria_difficulty(&world.difficulty)?.into());
            if !seed.is_empty() {
                set.insert("seed".to_string(), seed.clone());
            }
            let dir = crate::docker::stack_dir(&id).await?;
            ts_switch_world(&id, &dir, set, settings.running).await?;
            return Ok(format!(
                "Set up the new world {name}. {}The old world is kept, so you can load it again any time. {backup}",
                if settings.running { "The server is restarting and generating it (this can take a few minutes). " } else { "It's generated when you start the server. " }
            ));
        }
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
            let size = terraria_size(&world.size)?;
            let diff = terraria_difficulty(&world.difficulty)?;
            set.insert("world".to_string(), format!("{tm_worlds}/{name}.wld"));
            set.insert("autocreate".to_string(), size.to_string());
            set.insert("worldname".to_string(), shown.clone());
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
        "Set up the {what}. {}The old world is kept, so you can load it again any time. {backup}",
        if settings.running { "The server is restarting and generating it (this can take a few minutes). " } else { "It's generated when you start the server. " }
    ))
}

/// Delete a world that isn't loaded, for good (older backups still have it until they're cleaned up).
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn game_world_delete(id: String, world: String) -> Result<String, String> {
    // For the activity log (Logs tab → What the app did).
    let log_svc = id.clone();
    let log_note = format!("Deleted world {world}");
    let r = game_world_delete_inner(id, world).await;
    if r.is_ok() {
        crate::activity::log(&log_svc, &log_note).await;
    }
    r
}

async fn game_world_delete_inner(id: String, world: String) -> Result<String, String> {
    let settings = game_settings(id.clone()).await?;
    let w = settings.worlds.iter().find(|w| w.id == world).ok_or("That world doesn't exist (any more).")?;
    if w.current {
        return Err(format!("{} is the world the server uses. Load another one first, then delete this one.", w.name));
    }
    if kind_of(&id).await? == "tshock" {
        let name = check_world_name(w.id.trim_end_matches(".wld"))?;
        let dir = crate::docker::stack_dir(&id).await?;
        crate::gamemods::in_folder(&dir, &format!("cd /w/worlds && rm -f -- '{name}.wld' '{name}.wld.bak' '{name}.wld.bak2' '{name}.wld.bad'\n")).await?;
        return Ok(format!("Deleted {}. Older backups still have it until they're cleaned up.", w.name));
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

/// A world's file/folder name from what was typed: spaces become _, other odd characters go.
fn safe_world_name(typed: &str) -> String {
    let s: String = typed
        .trim()
        .chars()
        .filter_map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { Some(c) } else if c.is_whitespace() { Some('_') } else { None })
        .take(32)
        .collect();
    s.trim_matches(|c| c == '-' || c == '_').to_string()
}

/// "world2", "world3"… the first that isn't taken (for "New world" with no name).
fn free_world_name(worlds: &[World]) -> String {
    let taken = |n: &str| worlds.iter().any(|w| w.id.trim_end_matches(".wld").eq_ignore_ascii_case(n));
    (2..).map(|i| format!("world{i}")).find(|n| !taken(n)).unwrap_or_else(|| "world2".into())
}

const WORLDGEN_PY: &str = include_str!("worldgen.py");

/// Makes a Terraria world with a chosen evil by answering the server's new-world questions
/// in a temporary copy of the server (config files can't choose the evil), then loads it.
async fn terraria_generate(id: &str, kind: &str, shown: &str, world: &NewWorld, seed: &str, running: bool, backup: &str) -> Result<String, String> {
    let size = terraria_size(&world.size)?;
    let diff = (terraria_difficulty(&world.difficulty)?.parse::<u8>().unwrap_or(0) + 1).to_string(); // the menu counts from 1
    let evil = if world.evil == "corruption" { "2" } else { "3" };
    let gen = format!("hm-worldgen-{id}");
    ssh::run(format!("docker rm -f {gen} >/dev/null 2>&1; true")).await?;
    let v = |s: &str| s.to_string();
    let (cmd, host_dir): (Vec<String>, String) = if kind == "tshock" {
        let dir = crate::docker::stack_dir(id).await?;
        let image = ssh::run(format!("docker inspect -f '{{{{.Config.Image}}}}' {id}")).await?.trim().to_string();
        // Its own throwaway settings (-configpath inside the container), so the real config and accounts aren't touched.
        (
            vec![v("docker"), v("run"), v("--rm"), v("-i"), v("--name"), gen.clone(), v("-m"), v("2g"), v("-v"), format!("{dir}/worlds:{TS_IN}"), v("--entrypoint"), v("/tshock/TShock.Server"), image, v("-configpath"), v("/tmp/hm-worldgen")],
            format!("{dir}/worlds"),
        )
    } else {
        // tModLoader loads every mod first (a few minutes), so mod worlds are generated properly.
        // Two copies won't fit in memory, so the real server is stopped while this runs.
        if running {
            ssh::run(format!("docker stop -t 90 {id} >/dev/null 2>&1; true")).await?;
        }
        let home = crate::settings::load().server_home;
        let tm = format!("{home}/tModLoaderServer");
        (
            vec![
                v("docker"), v("run"), v("--rm"), v("-i"), v("--name"), gen.clone(), v("--user"), v("1000:1000"), v("-e"), format!("HOME={home}"), v("-v"), format!("{tm}:{tm}"), v("-w"), format!("{tm}/server"),
                v("--entrypoint"), v("bash"), v("mcr.microsoft.com/dotnet/runtime-deps:8.0"), v("-c"),
                format!("./start-tModLoaderServer.sh -nosteam -tmlsavedirectory {tm} -steamworkshopfolder {tm}/steamapps/workshop"),
            ],
            tm_worlds(),
        )
    };
    let req = serde_json::json!({
        "cmd": cmd, "name": gen, "dir": host_dir, "timeout": 1500,
        "answers": [["Choose World:", "n"], ["Choose size:", size], ["Choose difficulty:", diff], ["Choose world evil:", evil], ["(?i)world name", shown], ["(?i)seed", seed],
            // Terraria 1.4.5+: a menu of special world types; Enter keeps "Normal".
            ["Skyblock\\s*\\n", "", true]],
    });
    let script = crate::gamemods::base64(WORLDGEN_PY.as_bytes());
    let made = ssh::run_with_input(format!("python3 -c \"$(echo {script} | base64 -d)\""), req.to_string().into_bytes()).await;
    let file = match made {
        Ok(out) => out.lines().last().unwrap_or("").trim().to_string(),
        Err(e) => {
            if kind == "terraria" && running {
                let _ = ssh::run(format!("docker start {id} >/dev/null 2>&1")).await;
            }
            return Err(format!("Couldn't make the world: {e}"));
        }
    };
    // Terraria names the file after the world (spaces become _): only refuse anything path-like.
    if !file.ends_with(".wld") || file.contains('/') || file.chars().any(|c| c.is_control() || c == '"' || c == '\'') {
        return Err(format!("The world was made, but its file name looks odd ({file}). Load it from the list instead."));
    }
    let stem = file.trim_end_matches(".wld").to_string();
    if kind == "tshock" {
        let dir = crate::docker::stack_dir(id).await?;
        let conf = HashMap::from([("world".to_string(), format!("{TS_IN}/{stem}.wld")), ("autocreate".to_string(), "2".to_string())]);
        ts_switch_world(id, &dir, conf, running).await?;
    } else {
        let set = HashMap::from([("world".to_string(), format!("{}/{stem}.wld", tm_worlds()))]);
        edit_file(&tm_conf(), "props", &set, &["autocreate", "worldname", "seed", "difficulty"]).await?;
        if running {
            ssh::run(format!("docker start {id} >/dev/null 2>&1")).await?;
        }
    }
    Ok(format!(
        "Made the new world {shown} with the {}. {}The old world is kept, so you can load it again any time. {backup}",
        if world.evil == "corruption" { "Corruption" } else { "Crimson" },
        if running { "The server is starting with it. " } else { "It loads when you start the server. " }
    ))
}

fn terraria_size(v: &str) -> Result<&'static str, String> {
    match v { "small" => Ok("1"), "medium" => Ok("2"), "large" => Ok("3"), _ => Err("Pick a world size.".into()) }
}

fn terraria_difficulty(v: &str) -> Result<&'static str, String> {
    match v { "classic" => Ok("0"), "expert" => Ok("1"), "master" => Ok("2"), "journey" => Ok("3"), _ => Err("Pick a difficulty.".into()) }
}

// ---------------------------------------------------------------- TShock
// Vanilla Terraria with TShock (the ryshe/terraria image). Its files belong to root, so
// they're read and written through a small container (gamemods::in_folder).
// Settings: worlds/config.json ("Settings"). Worlds: worlds/*.wld. Which world loads (and
// new-world options) live in worlds/serverconfig.txt, started with `-config`; servers
// set up with `-world ... -autocreate` in compose.yaml are switched over on the first change.

/// The worlds folder inside the container.
const TS_IN: &str = "/root/.local/share/Terraria/Worlds";

struct TsState {
    values: HashMap<String, String>,
    /// File name of the world that loads, like "world.wld".
    current: String,
    /// (file, size, date)
    worlds: Vec<(String, String, String)>,
    uses_config: bool,
}

async fn ts_read(dir: &str) -> Result<TsState, String> {
    let out = crate::gamemods::in_folder(
        dir,
        "cat /w/worlds/config.json 2>/dev/null; echo @@1@@; cat /w/worlds/serverconfig.txt 2>/dev/null; echo @@2@@; grep -E '^\\s+command:' /w/compose.yaml; echo @@3@@; \
         for f in /w/worlds/*.wld; do [ -f \"$f\" ] && printf '%s\\t%s\\t%s\\n' \"$(basename \"$f\")\" \"$(du -h \"$f\" | cut -f1)\" \"$(date -r \"$f\" +%Y-%m-%d)\"; done; true\n",
    )
    .await?;
    let (json, rest) = out.split_once("@@1@@").unwrap_or(("", ""));
    let (conf, rest) = rest.split_once("@@2@@").unwrap_or(("", ""));
    let (command, list) = rest.split_once("@@3@@").unwrap_or(("", ""));
    let v: serde_json::Value = serde_json::from_str(json.trim()).map_err(|_| "Start the TShock server once first: it makes its settings file on the first start.".to_string())?;
    let obj = v.get("Settings").unwrap_or(&v).as_object().ok_or("TShock's settings file looks wrong.")?;
    let values = obj
        .iter()
        .map(|(k, v)| (k.clone(), v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string())))
        .collect();
    let uses_config = command.contains("-config");
    let world_path = if uses_config {
        parse_kv(conf, '=').remove("world").unwrap_or_default()
    } else {
        // command: ["-world", "/root/.../world.wld", "-autocreate", "2"]
        command.split('"').skip_while(|p| *p != "-world").nth(2).unwrap_or("").to_string()
    };
    let current = world_path.rsplit('/').next().unwrap_or("").to_string();
    let worlds = list
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            (f.len() == 3).then(|| (f[0].to_string(), f[1].to_string(), f[2].to_string()))
        })
        .collect();
    Ok(TsState { values, current, worlds, uses_config })
}

async fn ts_save_settings(dir: &str, fields: &[Field], set: &HashMap<String, String>) -> Result<(), String> {
    let text = crate::gamemods::read(dir, "worlds/config.json").await?;
    let mut v: serde_json::Value = serde_json::from_str(&text).map_err(|_| "TShock's settings file couldn't be read.".to_string())?;
    let obj = match v.get_mut("Settings") {
        Some(s) => s,
        None => &mut v,
    }
    .as_object_mut()
    .ok_or("TShock's settings file looks wrong.")?;
    for (k, val) in set {
        let f = fields.iter().find(|f| f.key == k).ok_or("Unknown setting.")?;
        obj.insert(
            k.clone(),
            match f.kind {
                "number" => serde_json::json!(val.parse::<i64>().unwrap_or(0)),
                "bool" => serde_json::json!(val == "true"),
                _ => serde_json::json!(val),
            },
        );
    }
    if let Some(name) = set.get("ServerName") {
        obj.insert("UseServerName".into(), serde_json::json!(!name.is_empty()));
    }
    let pretty = serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?;
    crate::gamemods::write(dir, "worlds/config.json", &(pretty + "\n")).await
}

/// Points the server at a world: writes worlds/serverconfig.txt (keeping its other lines),
/// switches compose.yaml to `-config` if needed, then restarts (or recreates) it.
async fn ts_switch_world(id: &str, dir: &str, set: HashMap<String, String>, running: bool) -> Result<(), String> {
    let st = ts_read(dir).await?;
    let old = crate::gamemods::read(dir, "worlds/serverconfig.txt").await?;
    let mut lines: Vec<String> = old
        .lines()
        .filter(|l| {
            let k = l.split_once('=').map(|(k, _)| k.trim()).unwrap_or("");
            !["world", "autocreate", "worldname", "difficulty", "seed"].contains(&k)
        })
        .map(str::to_string)
        .collect();
    if lines.is_empty() {
        lines.push("# Made by Homelab Manager: which world TShock loads. Other server settings are in config.json.".into());
    }
    let mut keys: Vec<&String> = set.keys().collect();
    keys.sort();
    for k in keys {
        lines.push(format!("{k}={}", set[k]));
    }
    crate::gamemods::write(dir, "worlds/serverconfig.txt", &(lines.join("\n") + "\n")).await?;
    let q = crate::docker::sh_q(dir);
    if !st.uses_config {
        let compose = ssh::run(format!("cat {q}/compose.yaml")).await?;
        let mut changed = false;
        let new: Vec<String> = compose
            .lines()
            .map(|l| {
                if !changed && l.trim_start().starts_with("command:") {
                    changed = true;
                    let ind = &l[..l.len() - l.trim_start().len()];
                    format!("{ind}command: [\"-config\", \"{TS_IN}/serverconfig.txt\"]")
                } else {
                    l.to_string()
                }
            })
            .collect();
        if !changed {
            return Err("Couldn't find the start command in TShock's compose.yaml.".into());
        }
        ssh::run_with_input(format!("cat > {q}/compose.yaml.tmp && mv -f {q}/compose.yaml.tmp {q}/compose.yaml"), (new.join("\n") + "\n").into_bytes()).await?;
        // The start command is read when the container is made: recreate it (stopped if it was).
        ssh::run(format!("cd {q} && docker compose up -d{} >/dev/null 2>&1", if running { "" } else { " --no-start" })).await?;
        return Ok(());
    }
    apply(id, running).await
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
    fn free_names() {
        let w = |id: &str| World { id: id.into(), name: String::new(), detail: String::new(), current: false };
        assert_eq!(free_world_name(&[]), "world2");
        assert_eq!(safe_world_name("Gnu Server-1"), "Gnu_Server-1");
        assert_eq!(safe_world_name("  ★ Sam's world! "), "Sams_world");
        assert_eq!(safe_world_name("!!!"), "");
        assert_eq!(free_world_name(&[w("world.wld"), w("world2.wld"), w("World3")]), "world4");
    }

    #[test]
    fn env_and_args() {
        let env = parse_env("      RUST_SERVER_NAME: \"Homelab Rust\"\n      RUST_SERVER_SAVE_INTERVAL: \"300\"             # save every 5 minutes\n      TZ: Europe/London\n      lower: x\n");
        assert_eq!(env.get("RUST_SERVER_NAME").map(String::as_str), Some("Homelab Rust"));
        assert_eq!(env.get("RUST_SERVER_SAVE_INTERVAL").map(String::as_str), Some("300"));
        assert_eq!(env.get("TZ").map(String::as_str), Some("Europe/London"));
        assert!(!env.contains_key("lower"));
        let a = "-batchmode -load +server.secure 1 +decay.scale 0.5";
        assert_eq!(arg_get(a, "+decay.scale").as_deref(), Some("0.5"));
        assert_eq!(arg_set(a, "+decay.scale", None), "-batchmode -load +server.secure 1");
        assert_eq!(arg_set(a, "+server.pve", Some("true")), "-batchmode -load +server.secure 1 +decay.scale 0.5 +server.pve true");
        let v = "-crossplay -modifier combat hard -preset easy";
        assert_eq!(arg_get(v, "-modifier combat").as_deref(), Some("hard"));
        assert_eq!(arg_set(v, "-modifier combat", Some("veryhard")), "-crossplay -preset easy -modifier combat veryhard");
        assert_eq!(arg_set("", "-preset", Some("hard")), "-preset hard");
    }

    #[test]
    fn selects_match_saved_values() {
        let mut f = select("EXP_RATE", "XP", vec![("0.5", "0.5x"), ("1", "1x (normal)"), ("2", "2x")], "");
        f.value = "2.000000".into();
        normalise_select(&mut f);
        assert_eq!(f.value, "2");
        f.value = String::new();
        normalise_select(&mut f);
        assert_eq!(f.value, "1");
        let mut b = select("ENABLE_FRIENDLY_FIRE", "FF", vec![("False", "Off"), ("True", "On")], "");
        b.value = "false".into();
        normalise_select(&mut b);
        assert_eq!(b.value, "False");
    }

    #[test]
    fn every_game_has_fields() {
        for g in ["minecraft", "terraria", "rust", "valheim", "palworld", "zomboid", "factorio"] {
            let f = fields_for(g);
            assert!(!f.is_empty(), "{g}");
            let mut keys = std::collections::HashSet::new();
            assert!(f.iter().all(|x| keys.insert(x.key)), "{g} has a key twice");
        }
    }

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
