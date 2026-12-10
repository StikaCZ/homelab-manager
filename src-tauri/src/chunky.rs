//! Chunky: generates the Minecraft world ahead of time, so exploring doesn't lag.
//! Talks to the Chunky mod over RCON (`chunky progress`, `chunky start`, …) and can
//! pause it while people are playing (/opt/homelab/bin/homelab-chunky, chunky.py,
//! every minute from the server user's crontab).

use serde::{Deserialize, Serialize};

use crate::players::{mc_rcon_script, rsection, section};
use crate::ssh;
use crate::ssh::CRON_CHECK;

const DATA: &str = "/opt/homelab/minecraft/data";
const SCRIPT: &str = include_str!("chunky.py");
const SCRIPT_PATH: &str = "/opt/homelab/bin/homelab-chunky";
const WANT: &str = "/opt/homelab/chunky-auto.want";
const MARK: &str = "# homelab-manager chunky";

#[derive(Serialize, Debug, Default, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ChunkyTask {
    world: String,
    /// "running", "paused" or "done".
    state: String,
    chunks: u64,
    percent: f64,
    eta: Option<String>,
    /// Chunks per second.
    rate: Option<f64>,
    shape: Option<String>,
    radius: Option<u32>,
    center: Option<(i64, i64)>,
}

#[derive(Serialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct ChunkyStatus {
    /// The Chunky mod is in the mods folder.
    installed: bool,
    /// The server is running and answered over RCON.
    online: bool,
    note: Option<String>,
    tasks: Vec<ChunkyTask>,
    /// What `chunky start` would do now (the last settings used).
    selection: Option<ChunkyTask>,
    players: u32,
    auto_pause: bool,
    /// An older pause-while-playing cron job (~/bin/chunky-auto) is also running.
    old_auto: bool,
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ChunkyStart {
    /// "overworld", "the_nether" or "the_end".
    world: String,
    /// "square" or "circle".
    shape: String,
    /// Blocks from the centre to the edge.
    radius: u32,
    /// "spawn", or a custom centre.
    center: String,
    x: Option<i64>,
    z: Option<i64>,
}

/// Minecraft colour codes (§a) come through RCON on some servers.
fn plain(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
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
    out
}

fn between<'a>(s: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let i = s.find(start)? + start.len();
    let rest = &s[i..];
    Some(rest[..rest.find(end).unwrap_or(rest.len())].trim())
}

/// "[Chunky] Task running for minecraft:overworld. Processed: 6440 chunks (4.53%), ETA: 1:55:36, Rate: 19.6 cps, Current: 32, 95"
fn parse_progress(text: &str) -> Vec<ChunkyTask> {
    text.lines()
        .filter(|l| l.contains("Task running for"))
        .map(|l| ChunkyTask {
            world: between(l, "Task running for ", ". ").unwrap_or("").to_string(),
            state: "running".into(),
            chunks: between(l, "Processed: ", " chunk").and_then(|n| n.replace(',', "").parse().ok()).unwrap_or(0),
            percent: between(l, "(", "%").and_then(|n| n.parse().ok()).unwrap_or(0.0),
            eta: between(l, "ETA: ", ",").map(str::to_string),
            rate: between(l, "Rate: ", " cps").and_then(|n| n.parse().ok()),
            ..Default::default()
        })
        .collect()
}

/// "[Chunky] Current selection\nWorld: minecraft:overworld\nShape: square\nCenter: 1352, 761\nRadius: 3000"
fn parse_selection(text: &str) -> Option<ChunkyTask> {
    let get = |k: &str| text.lines().find_map(|l| l.trim().strip_prefix(k)).map(str::trim);
    let world = get("World:")?.to_string();
    let center = get("Center:").and_then(|c| {
        let (x, z) = c.split_once(',')?;
        Some((x.trim().parse::<f64>().ok()? as i64, z.trim().parse::<f64>().ok()? as i64))
    });
    Some(ChunkyTask {
        world,
        shape: get("Shape:").map(str::to_string),
        radius: get("Radius:").and_then(|r| r.split(|c: char| c == ',' || c.is_whitespace()).next()?.parse::<f64>().ok()).map(|r| r as u32),
        center,
        ..Default::default()
    })
}

/// About how many chunks a job covers (Chunky only says the total while running).
fn total_chunks(shape: &str, radius: u32) -> f64 {
    let r = radius as f64 / 16.0;
    match shape {
        "circle" => std::f64::consts::PI * r * r,
        _ => (2.0 * r + 1.0).powi(2),
    }
}

/// A saved (paused or finished) job: config/chunky/tasks/minecraft/overworld.properties.
fn parse_saved(text: &str) -> Option<ChunkyTask> {
    let get = |k: &str| text.lines().find_map(|l| l.strip_prefix(k)?.strip_prefix('=')).map(str::trim);
    let world = get("world")?.to_string();
    if get("cancelled") == Some("true") {
        return None;
    }
    let shape = get("shape").unwrap_or("square").to_string();
    let radius = get("radius").and_then(|r| r.parse::<f64>().ok()).map(|r| r as u32);
    let chunks = get("chunks").and_then(|c| c.parse().ok()).unwrap_or(0);
    let done = get("complete") == Some("true");
    let percent = if done {
        100.0
    } else {
        radius.map(|r| (chunks as f64 / total_chunks(&shape, r) * 100.0).min(99.9)).unwrap_or(0.0)
    };
    let center = match (get("center-x").and_then(|x| x.parse::<f64>().ok()), get("center-z").and_then(|z| z.parse::<f64>().ok())) {
        (Some(x), Some(z)) => Some((x as i64, z as i64)),
        _ => None,
    };
    Some(ChunkyTask { world, state: if done { "done" } else { "paused" }.into(), chunks, percent, shape: Some(shape), radius, center, ..Default::default() })
}

fn rcon_error(out: &str) -> Option<String> {
    if out.contains("##RCONOFF##") {
        Some("RCON is off on the Minecraft server. Turn it on in server.properties (enable-rcon=true and an rcon.password), then restart it.".into())
    } else if out.contains("##RCONAUTH##") {
        Some("The RCON password was rejected.".into())
    } else if out.contains("Connection refused") || out.contains("Traceback") {
        Some("The Minecraft server didn't answer. It may still be starting; try again in a minute.".into())
    } else {
        None
    }
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn chunky_status() -> Result<ChunkyStatus, String> {
    let rcon = mc_rcon_script(&["chunky progress".into(), "chunky selection".into(), "list".into()]);
    let out = ssh::run_script(format!(
        "echo @@JAR@@; ls {DATA}/mods 2>/dev/null | grep -i '^chunky.*\\.jar$' | head -1\n\
         echo @@STATE@@; docker inspect -f '{{{{.State.Running}}}}' minecraft 2>/dev/null\n\
         echo @@CRON@@; crontab -l 2>/dev/null | grep -cF '{MARK}'; crontab -l 2>/dev/null | grep -vF '{MARK}' | grep -c 'chunky-auto'\n\
         echo @@SAVED@@; for f in {DATA}/config/chunky/tasks/*.properties {DATA}/config/chunky/tasks/*/*.properties; do [ -f \"$f\" ] && {{ echo '##TASK##'; head -c 4000 \"$f\"; echo; }}; done\n\
         echo @@RCON@@; if [ \"$(docker inspect -f '{{{{.State.Running}}}}' minecraft 2>/dev/null)\" = true ]; then ( {rcon}\n) 2>&1; fi\n\
         true\n"
    ))
    .await?;

    let mut st = ChunkyStatus { installed: !section(&out, "JAR").trim().is_empty(), ..Default::default() };
    let mut cron = section(&out, "CRON").lines().map(|l| l.trim().parse::<u32>().unwrap_or(0));
    st.auto_pause = cron.next().unwrap_or(0) > 0;
    st.old_auto = cron.next().unwrap_or(0) > 0;

    let rcon = plain(section(&out, "RCON"));
    let running = section(&out, "STATE").trim() == "true";
    if !running {
        st.note = Some("The Minecraft server is off. Start it to use Chunky.".into());
    } else if let Some(e) = rcon_error(&rcon) {
        st.note = Some(e);
    } else {
        st.online = true;
        let progress = rsection(&rcon, "R0");
        if progress.contains("Unknown") || progress.contains("Incorrect argument") {
            st.installed = false;
        }
        st.tasks = parse_progress(progress);
        st.selection = parse_selection(rsection(&rcon, "R1"));
        st.players = between(rsection(&rcon, "R2"), "There are ", " ").and_then(|n| n.parse().ok()).unwrap_or(0);
    }

    // Paused and finished jobs come from Chunky's saved files (a running job wins).
    for t in section(&out, "SAVED").split("##TASK##").filter_map(parse_saved) {
        if let Some(live) = st.tasks.iter_mut().find(|l| l.world == t.world) {
            live.shape = t.shape;
            live.radius = t.radius;
            live.center = t.center;
        } else {
            st.tasks.push(t);
        }
    }
    // A running job's shape and size: the selection it was started with.
    if let Some(sel) = &st.selection {
        for t in st.tasks.iter_mut().filter(|t| t.state == "running" && t.radius.is_none() && t.world == sel.world) {
            t.shape = sel.shape.clone();
            t.radius = sel.radius;
            t.center = sel.center;
        }
    }
    Ok(st)
}

async fn rcon(cmds: Vec<String>) -> Result<Vec<String>, String> {
    let out = ssh::run_script(mc_rcon_script(&cmds)).await?;
    if let Some(e) = rcon_error(&out) {
        return Err(e);
    }
    Ok((0..cmds.len()).map(|i| plain(rsection(&out, &format!("R{i}"))).trim().to_string()).collect())
}

/// Chunky asks "are you sure?" before replacing or deleting a job: say yes.
async fn with_confirm(cmds: Vec<String>) -> Result<String, String> {
    let mut replies = rcon(cmds).await?;
    let last = replies.pop().unwrap_or_default();
    if last.to_lowercase().contains("confirm") {
        return Ok(rcon(vec!["chunky confirm".into()]).await?.pop().unwrap_or_default());
    }
    Ok(last)
}

async fn set_want(on: bool) {
    let _ = ssh::run(format!("[ -d /opt/homelab ] && echo {} > {WANT}; true", if on { "on" } else { "off" })).await;
}

fn first_line(s: &str) -> String {
    s.lines().map(|l| l.trim_start_matches("[Chunky]").trim()).find(|l| !l.is_empty()).unwrap_or("Done.").to_string()
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn chunky_start(job: ChunkyStart) -> Result<String, String> {
    let world = match job.world.as_str() {
        "overworld" | "the_nether" | "the_end" => format!("minecraft:{}", job.world),
        _ => return Err("Pick the Overworld, the Nether or the End.".into()),
    };
    let shape = match job.shape.as_str() {
        "square" | "circle" => job.shape.as_str(),
        _ => return Err("Pick a square or a circle.".into()),
    };
    if !(100..=50_000).contains(&job.radius) {
        return Err("Pick a size between 100 and 50,000 blocks.".into());
    }
    let center = match (job.center.as_str(), job.x, job.z) {
        ("spawn", _, _) => "chunky spawn".to_string(),
        ("custom", Some(x), Some(z)) if x.abs() <= 30_000_000 && z.abs() <= 30_000_000 => format!("chunky center {x} {z}"),
        _ => return Err("Enter the centre's X and Z, or pick spawn.".into()),
    };
    let reply = with_confirm(vec![
        format!("chunky world {world}"),
        format!("chunky shape {shape}"),
        center,
        format!("chunky radius {}", job.radius),
        "chunky start".into(),
    ])
    .await?;
    let lower = reply.to_lowercase();
    if lower.contains("already running") {
        return Err("Chunky is already working on that world. Cancel it first to start a new one.".into());
    }
    set_want(true).await;
    Ok(if lower.contains("started") || reply.is_empty() { "Chunky started. It works in the background; you can close this.".into() } else { first_line(&reply) })
}

/// "pause", "continue" or "cancel".
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn chunky_action(action: String) -> Result<String, String> {
    let reply = match action.as_str() {
        "pause" => {
            set_want(false).await;
            rcon(vec!["chunky pause".into()]).await?.pop().unwrap_or_default()
        }
        "continue" => {
            let r = rcon(vec!["chunky continue".into()]).await?.pop().unwrap_or_default();
            set_want(true).await;
            r
        }
        "cancel" => {
            set_want(false).await;
            with_confirm(vec!["chunky cancel".into()]).await?
        }
        _ => return Err(format!("Chunky can't do '{action}'.")),
    };
    Ok(first_line(&reply))
}

/// Pause Chunky while anyone is playing and carry on when the server is empty.
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn chunky_auto(enabled: bool) -> Result<(), String> {
    if enabled {
        // Look after the job that's there now too, even if it was started in the game.
        set_want(true).await;
        ssh::run_with_input(
            format!("mkdir -p /opt/homelab/bin && cat > {SCRIPT_PATH}.tmp && chmod 755 {SCRIPT_PATH}.tmp && mv -f {SCRIPT_PATH}.tmp {SCRIPT_PATH}"),
            SCRIPT.as_bytes().to_vec(),
        )
        .await?;
    }
    // Turning it on also replaces an older hand-made chunky-auto job, so the two don't fight.
    let line = if enabled { format!("echo '* * * * * {SCRIPT_PATH} >/dev/null 2>&1 {MARK}'") } else { "true".into() };
    let old = if enabled { " | grep -v '/chunky-auto$'" } else { "" };
    ssh::run_script(format!("{CRON_CHECK}\n{{ crontab -l 2>/dev/null | grep -vF '{MARK}'{old}; {line}; }} | crontab -\n")).await.map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress() {
        let t = parse_progress("[Chunky] Task running for minecraft:overworld. Processed: 6440 chunks (4.53%), ETA: 1:55:36, Rate: 19.6 cps, Current: 32, 95\n");
        assert_eq!(t.len(), 1);
        assert_eq!(t[0].world, "minecraft:overworld");
        assert_eq!(t[0].chunks, 6440);
        assert_eq!(t[0].percent, 4.53);
        assert_eq!(t[0].eta.as_deref(), Some("1:55:36"));
        assert_eq!(t[0].rate, Some(19.6));
        assert!(parse_progress("[Chunky] No tasks running.").is_empty());
        assert_eq!(plain("§aTask §rrunning"), "Task running");
    }

    #[test]
    fn selection() {
        let s = parse_selection("[Chunky] Current selection\nWorld: minecraft:overworld\nShape: square\nCenter: 1352, 761\nRadius: 3000\n").unwrap();
        assert_eq!(s.world, "minecraft:overworld");
        assert_eq!(s.shape.as_deref(), Some("square"));
        assert_eq!(s.center, Some((1352, 761)));
        assert_eq!(s.radius, Some(3000));
    }

    #[test]
    fn saved() {
        let t = parse_saved("\nworld=minecraft:overworld\nshape=square\ncenter-x=0.0\ncenter-z=0.0\nradius=1000.0\nchunks=3000\ncomplete=false\n").unwrap();
        assert_eq!(t.state, "paused");
        assert_eq!(t.radius, Some(1000));
        assert!(t.percent > 10.0 && t.percent < 30.0);
        assert_eq!(parse_saved("world=minecraft:the_end\ncomplete=true\nchunks=5").unwrap().state, "done");
        assert!(parse_saved("world=minecraft:the_end\ncancelled=true").is_none());
    }

    #[test]
    fn script_is_python() {
        assert!(SCRIPT.starts_with("#!/usr/bin/env python3"));
    }
}
