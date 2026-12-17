//! Minecraft game rules (World tab): tick speed, how many players must sleep,
//! keep inventory, mob griefing… They live inside the world, so they're read
//! and changed live over RCON (`gamerule <name> [value]`): no restart needed.
//!
//! Minecraft 1.21.11+ renamed them (keepInventory -> keep_inventory, some got
//! new names entirely); both are known here, and whichever the server answers
//! to is used. Works for the main server and for the catalog's itzg servers
//! (through their built-in `rcon-cli`).

use serde::Serialize;

use crate::players::{mc_rcon_script, rsection};
use crate::ssh;

struct Rule {
    /// Name on new servers (1.21.11 and later).
    new: &'static str,
    /// Name on older servers ("" = not on older servers).
    old: &'static str,
    label: &'static str,
    /// "bool" or "number"
    kind: &'static str,
    min: i64,
    max: i64,
    group: &'static str,
    help: &'static str,
}

const fn b(new: &'static str, old: &'static str, label: &'static str, group: &'static str, help: &'static str) -> Rule {
    Rule { new, old, label, kind: "bool", min: 0, max: 0, group, help }
}
const fn n(new: &'static str, old: &'static str, label: &'static str, min: i64, max: i64, group: &'static str, help: &'static str) -> Rule {
    Rule { new, old, label, kind: "number", min, max, group, help }
}

const RULES: &[Rule] = &[
    // Day, night and sleep
    n("players_sleeping_percentage", "playersSleepingPercentage", "Players who must sleep to skip the night (%)", 0, 100, "Day, night & sleep", "100 = everyone, 50 = half, 0 = one person is enough."),
    b("advance_time", "doDaylightCycle", "Day/night cycle", "Day, night & sleep", "Off = time stands still."),
    b("advance_weather", "doWeatherCycle", "Weather changes", "Day, night & sleep", "Off = the weather stays as it is."),
    b("spawn_phantoms", "doInsomnia", "Phantoms", "Day, night & sleep", "Off = no phantoms for players who don't sleep."),
    // World
    n("random_tick_speed", "randomTickSpeed", "Tick speed (crops, trees, grass growth)", 0, 100, "World", "3 is normal. Higher = plants grow faster (and more CPU). 0 = nothing grows."),
    b("mob_griefing", "mobGriefing", "Mob griefing", "World", "Off = creepers don't break blocks, endermen don't take blocks, and so on."),
    n("fire_spread_radius_around_player", "", "Fire spread distance (blocks)", 0, 512, "World", "How far from players fire can spread. 0 = fire never spreads."),
    b("tnt_explodes", "", "TNT explodes", "World", ""),
    b("projectiles_can_break_blocks", "", "Projectiles break blocks", "World", "E.g. arrows breaking pots and chorus flowers."),
    b("water_source_conversion", "", "Infinite water", "World", "Two water sources make a new one."),
    b("lava_source_conversion", "", "Infinite lava", "World", ""),
    b("block_drops", "doTileDrops", "Blocks drop items", "World", ""),
    // Mobs
    b("spawn_mobs", "doMobSpawning", "Mobs spawn", "Mobs", "Off = no animals or monsters appear by themselves."),
    b("spawn_monsters", "", "Monsters spawn", "Mobs", "Off = animals still spawn, monsters don't."),
    b("spawn_patrols", "doPatrolSpawning", "Pillager patrols", "Mobs", ""),
    b("spawn_wandering_traders", "doTraderSpawning", "Wandering traders", "Mobs", ""),
    b("spawn_wardens", "doWardenSpawning", "Wardens", "Mobs", ""),
    b("raids", "", "Raids", "Mobs", ""),
    b("mob_drops", "doMobLoot", "Mobs drop loot", "Mobs", ""),
    b("universal_anger", "universalAnger", "Angry mobs attack everyone", "Mobs", "E.g. an angered wolf or piglin attacks any nearby player."),
    b("forgive_dead_players", "forgiveDeadPlayers", "Mobs forgive players who died", "Mobs", ""),
    n("max_entity_cramming", "maxEntityCramming", "Max mobs squashed in one block", 0, 100, "Mobs", "Mobs over this take damage. Stops huge mob piles lagging the server."),
    // Players
    b("keep_inventory", "keepInventory", "Keep inventory when you die", "Players", ""),
    b("pvp", "", "PvP", "Players", "Players can hurt each other."),
    b("immediate_respawn", "doImmediateRespawn", "Respawn straight away", "Players", "Skips the death screen."),
    b("natural_health_regeneration", "naturalRegeneration", "Health comes back by itself", "Players", "Off = only potions and golden apples heal."),
    n("respawn_radius", "spawnRadius", "Spawn spread (blocks)", 0, 128, "Players", "How far from spawn new players can appear."),
    b("fall_damage", "fallDamage", "Fall damage", "Players", ""),
    b("fire_damage", "fireDamage", "Fire damage", "Players", ""),
    b("drowning_damage", "drowningDamage", "Drowning damage", "Players", ""),
    b("freeze_damage", "freezeDamage", "Freezing damage (powder snow)", "Players", ""),
    b("ender_pearls_vanish_on_death", "enderPearlsVanishOnDeath", "Ender pearls vanish when you die", "Players", ""),
    b("allow_entering_nether_using_portals", "", "Nether portals work", "Players", ""),
    b("locator_bar", "locatorBar", "Locator bar", "Players", "Shows where other players are on the XP bar."),
    // Chat and admin
    b("show_death_messages", "showDeathMessages", "Death messages in chat", "Chat & admin", ""),
    b("show_advancement_messages", "announceAdvancements", "Advancements in chat", "Chat & admin", ""),
    b("send_command_feedback", "sendCommandFeedback", "Command replies in chat", "Chat & admin", ""),
    b("command_block_output", "commandBlockOutput", "Command blocks post in chat", "Chat & admin", ""),
    b("spectators_generate_chunks", "spectatorsGenerateChunks", "Spectators load new land", "Chat & admin", "Off = flying around in spectator mode can't make the server generate land."),
    b("player_movement_check", "", "Anti-cheat: player speed check", "Chat & admin", "Off can stop \"moved too quickly\" kicks with laggy players."),
    b("elytra_movement_check", "", "Anti-cheat: elytra speed check", "Chat & admin", ""),
];

#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RuleField {
    /// The name this server uses (passed back to `game_rule_set`).
    key: String,
    label: &'static str,
    kind: &'static str,
    value: String,
    min: Option<i64>,
    max: Option<i64>,
    group: &'static str,
    help: &'static str,
}

#[derive(Serialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct GameRules {
    /// The server is running and answered.
    available: bool,
    note: Option<String>,
    rules: Vec<RuleField>,
}

/// Is this a Minecraft server we can send commands to? Returns the itzg
/// container name for catalog servers, None for the main one.
async fn rcon_target(id: &str) -> Result<Option<String>, String> {
    if id == "minecraft" {
        return Ok(None);
    }
    let dir = crate::docker::stack_dir(id).await?;
    let image = ssh::run(format!("grep -c 'itzg/minecraft-server' {}/compose.yaml; true", crate::docker::sh_q(&dir))).await?;
    if image.trim() == "0" {
        return Err("Game rules are only for Minecraft servers.".into());
    }
    let names = crate::docker::stack_containers(id).await?;
    names.into_iter().next().map(Some).ok_or_else(|| "No container found.".into())
}

/// Runs commands; returns one reply per command (empty when the server didn't answer).
pub(crate) async fn rcon(id: &str, cmds: &[String]) -> Result<Vec<String>, String> {
    let out = match rcon_target(id).await? {
        None => ssh::run_script(mc_rcon_script(cmds)).await?,
        Some(c) => {
            // itzg images have rcon-cli; commands come in on stdin, one per line (all validated here).
            ssh::run_with_input(
                format!("docker exec -i {c} sh -c 'i=0; while IFS= read -r c; do echo \"##R$i##\"; rcon-cli $c 2>&1; i=$((i+1)); done'"),
                cmds.join("\n").into_bytes(),
            )
            .await?
        }
    };
    if out.contains("##RCONOFF##") || out.contains("##RCONAUTH##") {
        return Err("RCON isn't set up on this server, so game rules can't be read.".into());
    }
    Ok((0..cmds.len()).map(|i| strip_colours(rsection(&out, &format!("R{i}")))).collect())
}

fn strip_colours(s: &str) -> String {
    let mut out = String::new();
    let mut skip = false;
    for c in s.chars() {
        if skip {
            skip = false;
        } else if c == '§' {
            skip = true;
        } else {
            out.push(c);
        }
    }
    out.trim().to_string()
}

/// "Game rule keep_inventory is currently set to false" / "Gamerule keepInventory is currently set to: false" -> "false"
fn value_of(reply: &str) -> Option<String> {
    let v = reply.split("set to").nth(1)?.trim().trim_start_matches(':').trim();
    let v = v.split_whitespace().next()?;
    (!v.is_empty()).then(|| v.to_string())
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn game_rules(id: String) -> Result<GameRules, String> {
    let running = ssh::run(format!("docker inspect -f '{{{{.State.Running}}}}' {} 2>/dev/null; true", rcon_target(&id).await?.unwrap_or_else(|| "minecraft".into())))
        .await
        .map(|o| o.trim() == "true")
        .unwrap_or(false);
    if !running {
        return Ok(GameRules { note: Some("Start the server to see and change its game rules.".into()), ..Default::default() });
    }
    // New names first; an older server rejects them, then the old names are used.
    let mut replies = rcon(&id, &RULES.iter().map(|r| format!("gamerule {}", r.new)).collect::<Vec<_>>()).await?;
    let mut old = false;
    if replies.iter().filter_map(|r| value_of(r)).count() < 5 {
        let old_rules: Vec<String> = RULES.iter().map(|r| if r.old.is_empty() { "gamerule __none__".into() } else { format!("gamerule {}", r.old) }).collect();
        replies = rcon(&id, &old_rules).await?;
        old = true;
    }
    let rules: Vec<RuleField> = RULES
        .iter()
        .zip(replies.iter())
        .filter_map(|(r, reply)| {
            let value = value_of(reply)?;
            Some(RuleField {
                key: (if old { r.old } else { r.new }).to_string(),
                label: r.label,
                kind: r.kind,
                value,
                min: (r.kind == "number").then_some(r.min),
                max: (r.kind == "number").then_some(r.max),
                group: r.group,
                help: r.help,
            })
        })
        .collect();
    if rules.is_empty() {
        return Ok(GameRules { note: Some("The server didn't answer. It may still be starting; try again in a minute.".into()), ..Default::default() });
    }
    Ok(GameRules { available: true, note: None, rules })
}

/// Changes one game rule straight away (no restart).
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn game_rule_set(id: String, key: String, value: String) -> Result<String, String> {
    let rule = RULES.iter().find(|r| r.new == key || (!r.old.is_empty() && r.old == key)).ok_or("Unknown game rule.")?;
    let value = match rule.kind {
        "bool" if value == "true" || value == "false" => value,
        "number" => {
            let v: i64 = value.trim().parse().map_err(|_| format!("{} must be a number.", rule.label))?;
            if v < rule.min || v > rule.max {
                return Err(format!("{} must be between {} and {}.", rule.label, rule.min, rule.max));
            }
            v.to_string()
        }
        _ => return Err(format!("{} must be on or off.", rule.label)),
    };
    let reply = rcon(&id, &[format!("gamerule {key} {value}")]).await?.pop().unwrap_or_default();
    let low = reply.to_lowercase();
    if reply.contains("Incorrect") || reply.contains("Unknown") || reply.is_empty() || low.contains("failed to connect") || low.contains("connection refused") || low.contains("error") {
        return Err(format!("The server didn't accept it: {}", if reply.is_empty() { "no reply" } else { reply.lines().next().unwrap_or("") }));
    }
    let shown = match value.as_str() {
        "true" => "on",
        "false" => "off",
        v => v,
    };
    crate::activity::log(&id, &format!("Game rule: {} set to {shown}", rule.label)).await;
    Ok(format!("{} is now {shown}. It works straight away.", rule.label))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replies() {
        assert_eq!(value_of("Game rule keep_inventory is currently set to false").as_deref(), Some("false"));
        assert_eq!(value_of("Gamerule randomTickSpeed is currently set to: 3").as_deref(), Some("3"));
        assert_eq!(value_of("Incorrect argument for command"), None);
        assert_eq!(strip_colours("§aGame rule§r x"), "Game rule x");
    }

    #[test]
    fn table_is_sane() {
        let mut names = std::collections::HashSet::new();
        for r in RULES {
            assert!(names.insert(r.new), "{} twice", r.new);
            assert!(r.new.chars().all(|c| c.is_ascii_lowercase() || c == '_'));
            assert!(r.old.chars().all(|c| c.is_ascii_alphabetic()));
            assert!(r.kind == "bool" || (r.kind == "number" && r.min < r.max));
        }
    }
}
