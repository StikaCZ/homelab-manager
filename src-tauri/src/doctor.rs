//! Minecraft health: why did it crash (in plain words), memory, lag, and a
//! friendly restart with an in-game countdown.
//!
//! - `mc_crash_check`: reads the newest crash report and the logs and turns them
//!   into findings like "Tectonic clashes with Terralith" or "It ran out of memory".
//! - `mc_memory` / `mc_memory_set`: Java's memory (-Xmx in user_jvm_args.txt) and
//!   the container limit (mem_limit in compose.yaml), changed together.
//! - `mc_lag`: ticks per second from `neoforge tps` (20 is perfect).
//! - `mc_lag_profile`: a 30-second spark profile, which says which mod is slow.
//! - `mc_restart_*`: warns players in chat, saves, then restarts
//!   (/opt/homelab/bin/homelab-restart, restart.py, runs in the background).

use serde::Serialize;

use crate::activity;
use crate::players::{mc_rcon_script, rsection, section};
use crate::ssh;

const DIR: &str = "/opt/homelab/minecraft";
const DATA: &str = "/opt/homelab/minecraft/data";
const RESTART_SCRIPT: &str = include_str!("restart.py");
const RESTART_PATH: &str = "/opt/homelab/bin/homelab-restart";
const RESTART_STATE: &str = "/opt/homelab/restart.json";
/// Prints "yes" if the countdown script is running (by its pid file, so the
/// check can't match the shell running it).
const RESTART_ALIVE: &str = "p=$(cat /opt/homelab/restart.pid 2>/dev/null); [ -n \"$p\" ] && grep -qa homelab-restart /proc/$p/cmdline 2>/dev/null";

const GB: u64 = 1024 * 1024 * 1024;

// ---------------------------------------------------------------- crash check

#[derive(Serialize, Debug, Default, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    /// "memory" | "mod" | "missing" | "clash" | "other"
    kind: String,
    title: String,
    detail: String,
    /// The mod's id ("tectonic"), when one mod is to blame.
    mod_id: Option<String>,
    /// Its jar in the mods folder, so the app can turn it off.
    mod_file: Option<String>,
}

#[derive(Serialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct CrashCheck {
    running: bool,
    /// Docker restarted it after it stopped by itself.
    restarts: u32,
    /// Running since (ISO time).
    started_at: Option<String>,
    /// The newest crash report: its file name and when (unix seconds).
    crash_file: Option<String>,
    crash_time: Option<u64>,
    /// The crash happened before the current start (so it's fixed or was a one-off).
    crash_is_old: bool,
    /// Crash reports in the last 24 hours.
    crashes_today: u32,
    findings: Vec<Finding>,
    /// The few log lines the findings came from.
    evidence: Vec<String>,
}

const CRASH_SCRIPT: &str = r#"
D=__DATA__
echo @@STATE@@; docker inspect -f '{{.State.Running}} {{.State.OOMKilled}} {{.State.ExitCode}} {{.RestartCount}} {{.State.StartedAt}}' minecraft 2>/dev/null
echo @@CRASH@@; f=$(ls -t "$D"/crash-reports/crash-*.txt 2>/dev/null | head -1); if [ -n "$f" ]; then echo "${f##*/}"; stat -c %Y "$f"; head -c 60000 "$f"; fi
echo @@COUNT@@; find "$D/crash-reports" -name 'crash-*.txt' -mmin -1440 2>/dev/null | wc -l
echo @@MODS@@; ls "$D/mods" 2>/dev/null
P='ERROR|FATAL|OutOfMemory|Caused by|Missing or unsupported|Mod ID:|Mod loading|has failed|incompatib|Suspected'
echo @@LOG@@; grep -aE "$P" "$D/logs/latest.log" 2>/dev/null | grep -v 'unsafe terrain read' | tail -n 60
echo @@PREV@@; p=$(ls -t "$D"/logs/*.log.gz 2>/dev/null | head -1); [ -n "$p" ] && zcat "$p" 2>/dev/null | grep -aE "$P" | grep -v 'unsafe terrain read' | tail -n 40
echo @@END@@
true
"#;

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn mc_crash_check() -> Result<CrashCheck, String> {
    let out = ssh::run_script(CRASH_SCRIPT.replace("__DATA__", DATA)).await?;
    Ok(parse_crash_check(&out))
}

fn parse_crash_check(out: &str) -> CrashCheck {
    let mut c = CrashCheck::default();
    let state: Vec<&str> = section(out, "STATE").split_whitespace().collect();
    c.running = state.first() == Some(&"true");
    let oom_killed = state.get(1) == Some(&"true");
    let exit_code: i32 = state.get(2).and_then(|v| v.parse().ok()).unwrap_or(0);
    c.restarts = state.get(3).and_then(|v| v.parse().ok()).unwrap_or(0);
    c.started_at = state.get(4).map(|s| s.to_string());
    c.crashes_today = section(out, "COUNT").trim().parse().unwrap_or(0);
    let mods: Vec<&str> = section(out, "MODS").lines().map(str::trim).filter(|l| l.ends_with(".jar")).collect();

    let crash = section(out, "CRASH");
    let mut lines = crash.lines();
    let report = if let (Some(name), Some(time)) = (lines.next(), lines.next()) {
        c.crash_file = Some(name.trim().to_string());
        c.crash_time = time.trim().parse().ok();
        crash.splitn(3, '\n').nth(2).unwrap_or("")
    } else {
        ""
    };
    if let (Some(t), Some(start)) = (c.crash_time, c.started_at.as_deref().and_then(iso_to_unix)) {
        c.crash_is_old = c.running && t < start;
    }

    let logs = format!("{}\n{}", section(out, "LOG"), section(out, "PREV"));
    let mut f = Vec::new();

    // 1. Out of memory: Docker killed it, Java gave up (-XX:+ExitOnOutOfMemoryError exits with 3), or the logs say so.
    if oom_killed || (!c.running && exit_code == 3) || logs.contains("OutOfMemoryError") || report.contains("OutOfMemoryError") {
        f.push(Finding {
            kind: "memory".into(),
            title: "It ran out of memory".into(),
            detail: "Java used all the memory it's allowed, so the server stopped. Give it more with the memory slider, or use fewer or lighter mods.".into(),
            ..Default::default()
        });
    }
    // 2. A mod failed to load (crash-…-fml.txt).
    f.extend(mod_loading_issues(report, &mods));
    // 3. A mod needs another mod that isn't there.
    f.extend(missing_dependencies(&format!("{report}\n{logs}")));
    // 4. An ordinary crash: the mod the report suspects.
    if !report.is_empty() && !f.iter().any(|x| x.mod_id.is_some() && x.kind != "missing") {
        if let Some(s) = suspected_mod(report, &mods) {
            f.push(s);
        }
    }
    // 5. Two mods registering the same thing.
    if (report.contains("Registry") || logs.contains("Registry")) && (report.contains("already registered") || report.contains("Duplicate") || logs.contains("already registered")) {
        f.push(Finding {
            kind: "clash".into(),
            title: "Two mods clash".into(),
            detail: "Two mods are trying to add the same thing. Turn off the mod you added most recently, then start again.".into(),
            ..Default::default()
        });
    }
    if f.is_empty() && !report.is_empty() {
        let desc = report.lines().find_map(|l| l.strip_prefix("Description:")).map(str::trim).unwrap_or("Minecraft crashed");
        f.push(Finding { kind: "other".into(), title: "The server crashed".into(), detail: format!("Minecraft says: \"{desc}\". The full report is in the Logs tab under Crash reports."), ..Default::default() });
    }
    // Same problem twice: keep the first.
    let mut seen = std::collections::HashSet::new();
    f.retain(|x| seen.insert((x.kind.clone(), x.mod_id.clone(), x.title.clone())));
    c.findings = f;

    c.evidence = report
        .lines()
        .chain(logs.lines())
        .map(str::trim)
        .filter(|l| l.contains("Failure message") || l.contains("Exception message") || l.contains("OutOfMemory") || l.contains("Mod ID:") || l.contains("Suspected") || l.starts_with("Description:"))
        .map(|l| l.chars().take(300).collect())
        .collect::<Vec<String>>();
    c.evidence.dedup();
    c.evidence.truncate(12);
    c
}

/// "2026-12-11T09:30:38.567752801Z" -> unix seconds (UTC, no time-zone library needed).
fn iso_to_unix(s: &str) -> Option<u64> {
    let (date, time) = s.split_once('T')?;
    let d: Vec<i64> = date.split('-').map(|x| x.parse().ok()).collect::<Option<_>>()?;
    let t: Vec<i64> = time.get(..8)?.split(':').map(|x| x.parse().ok()).collect::<Option<_>>()?;
    let (y, m, day) = (d.first()?, d.get(1)?, d.get(2)?);
    // Days from the civil date (Howard Hinnant's algorithm).
    let y = if *m <= 2 { y - 1 } else { *y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let secs = days * 86_400 + t.first()? * 3600 + t.get(1)? * 60 + t.get(2)?;
    u64::try_from(secs).ok()
}

/// The jar for a mod id: "tectonic" -> "tectonic-3.0.32-neoforge.jar".
fn jar_for(id: &str, mods: &[&str]) -> Option<String> {
    let norm = |s: &str| s.to_lowercase().replace(['_', '-', ' '], "");
    let id_n = norm(id);
    if id_n.len() < 3 {
        return None;
    }
    mods.iter()
        .find(|m| {
            let stem = m.split(|c: char| c == '-' || c == '+' || c.is_ascii_digit()).next().unwrap_or("");
            norm(stem) == id_n
        })
        .or_else(|| mods.iter().find(|m| norm(m).starts_with(&id_n)))
        .map(|m| m.to_string())
}

/// Java's exception name is noise for people: "java.lang.IllegalStateException: X" -> "X".
fn plain_message(m: &str) -> String {
    let m = m.trim();
    match m.split_once(": ") {
        Some((ex, rest)) if ex.contains('.') && !ex.contains(' ') => rest.trim().to_string(),
        _ => m.to_string(),
    }
}

/// "-- Mod loading issue for: tectonic --" blocks in a crash report.
fn mod_loading_issues(report: &str, mods: &[&str]) -> Vec<Finding> {
    let mut out = Vec::new();
    for block in report.split("-- Mod loading issue for: ").skip(1) {
        let id = block.split(" --").next().unwrap_or("").trim().to_string();
        let file = block.lines().find_map(|l| l.trim().strip_prefix("Mod file:")).map(|p| p.trim().rsplit('/').next().unwrap_or("").to_string()).filter(|s| s.ends_with(".jar"));
        let msg = block
            .lines()
            .find_map(|l| l.trim().strip_prefix("Exception message:"))
            .or_else(|| block.lines().find_map(|l| l.trim().strip_prefix("Failure message:")))
            .map(plain_message)
            .unwrap_or_default();
        let lower = msg.to_lowercase();
        let clash = lower.contains("compat") || lower.contains("incompatib") || lower.contains("conflict");
        out.push(Finding {
            kind: if clash { "clash" } else { "mod" }.into(),
            title: if clash { format!("{id} clashes with another mod") } else { format!("The mod {id} failed to load") },
            detail: if msg.is_empty() { "Turn it off or update it, then start the server again.".into() } else { format!("It says: \"{msg}\". Turn it off (or swap it for another version), then start the server again.") },
            mod_file: file.or_else(|| jar_for(&id, mods)),
            mod_id: Some(id),
        });
    }
    out
}

/// NeoForge: "Mod ID: 'geckolib', Requested by: 'naturalist', Expected range: '[4.0,)', Actual version: '[MISSING]'"
fn missing_dependencies(text: &str) -> Vec<Finding> {
    let q = |l: &str, k: &str| l.split(k).nth(1).and_then(|r| r.split('\'').nth(1)).map(str::to_string);
    let mut out: Vec<Finding> = Vec::new();
    for l in text.lines().filter(|l| l.contains("Mod ID:") && l.contains("Requested by")) {
        let (Some(need), Some(by)) = (q(l, "Mod ID:"), q(l, "Requested by:")) else { continue };
        let actual = q(l, "Actual version:").unwrap_or_default();
        let range = q(l, "Expected range:").unwrap_or_default();
        let missing = actual.contains("MISSING") || actual.is_empty();
        let title = if missing { format!("{by} needs {need}, which isn't installed") } else { format!("{by} needs a different version of {need}") };
        if out.iter().any(|f| f.title == title) {
            continue;
        }
        out.push(Finding {
            kind: "missing".into(),
            detail: if missing {
                format!("Install {need} from the Mods tab (search for it), or turn off {by}.")
            } else {
                format!("It wants {need} {range}, but {actual} is installed. Update one of them from the Mods tab.")
            },
            title,
            mod_id: Some(need),
            mod_file: None,
        });
    }
    out
}

/// A normal crash: "Suspected Mod(s): Name (id)" or the first mod in the stack trace.
fn suspected_mod(report: &str, mods: &[&str]) -> Option<Finding> {
    const NOT_MODS: [&str; 6] = ["minecraft", "neoforge", "fml", "mixinextras", "java.base", "loader"];
    let from_line = report.lines().find_map(|l| {
        let r = l.trim().strip_prefix("Suspected Mod")?;
        let r = r.split_once(':')?.1;
        let inside = r.split_once('(')?.1.split(')').next()?;
        Some(inside.trim().to_string())
    });
    let from_stack = || {
        report.lines().find_map(|l| {
            let r = l.split("TRANSFORMER/").nth(1)?;
            let id = r.split('@').next()?.trim();
            (!NOT_MODS.contains(&id) && !id.is_empty()).then(|| id.to_string())
        })
    };
    let id = from_line.or_else(from_stack)?;
    let desc = report.lines().find_map(|l| l.strip_prefix("Description:")).map(str::trim).unwrap_or("it crashed");
    Some(Finding {
        kind: "mod".into(),
        title: format!("Probably caused by {id}"),
        detail: format!("Minecraft says: \"{desc}\", and {id} was involved. Try turning it off or updating it."),
        mod_file: jar_for(&id, mods),
        mod_id: Some(id),
    })
}

// ---------------------------------------------------------------- memory

#[derive(Serialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct McMemory {
    /// Java's maximum (-Xmx), bytes.
    java_max: u64,
    /// Java's start size (-Xms), bytes.
    java_min: u64,
    /// The container's limit (mem_limit), bytes; 0 = none.
    container_limit: u64,
    /// What the container uses now (programs, not file cache), bytes.
    container_used: u64,
    /// Java's heap after its last clean-up: what the world really needs, bytes.
    heap_live: Option<u64>,
    heap_max: Option<u64>,
    /// The whole machine.
    host_total: u64,
    host_available: u64,
    /// The most the slider allows (leaves room for the system and other servers).
    max_allowed: u64,
    running: bool,
}

const MEMORY_SCRIPT: &str = r#"
D=__DATA__
echo @@JVM@@; grep -E '^-Xm[sx]' "$D/user_jvm_args.txt" 2>/dev/null
echo @@LIMIT@@; grep -E '^[[:space:]]*mem_limit:' __DIR__/compose.yaml 2>/dev/null | head -1
echo @@HOST@@; awk '/^MemTotal|^MemAvailable/{print $2*1024}' /proc/meminfo
echo @@USED@@; cid=$(docker inspect -f '{{.Id}}' minecraft 2>/dev/null); [ -n "$cid" ] && awk '$1=="anon"{print $2}' /sys/fs/cgroup/system.slice/docker-$cid.scope/memory.stat 2>/dev/null
echo @@RUN@@; docker inspect -f '{{.State.Running}}' minecraft 2>/dev/null
echo @@GC@@; tail -c 200000 "$D/logs/gc.log" 2>/dev/null | grep -aE 'Pause (Young|Full|Remark|Cleanup)' | grep -aE '[0-9]+M->[0-9]+M' | tail -n 5
echo @@END@@
"#;

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn mc_memory() -> Result<McMemory, String> {
    let out = ssh::run_script(MEMORY_SCRIPT.replace("__DATA__", DATA).replace("__DIR__", DIR)).await?;
    Ok(parse_memory(&out))
}

/// "6G", "6144M", "8g", "8589934592" -> bytes
fn size_to_bytes(s: &str) -> Option<u64> {
    let s = s.trim().trim_matches(|c: char| c == '"' || c == '\'');
    let (num, unit) = s.split_at(s.find(|c: char| c.is_ascii_alphabetic()).unwrap_or(s.len()));
    let n: f64 = num.trim().parse().ok()?;
    let mult = match unit.trim().to_ascii_lowercase().trim_end_matches('b') {
        "" => 1.0,
        "k" => 1024.0,
        "m" => 1024.0 * 1024.0,
        "g" => GB as f64,
        "t" => GB as f64 * 1024.0,
        _ => return None,
    };
    Some((n * mult) as u64)
}

fn parse_memory(out: &str) -> McMemory {
    let mut m = McMemory::default();
    for l in section(out, "JVM").lines() {
        if let Some(v) = l.trim().strip_prefix("-Xmx") {
            m.java_max = size_to_bytes(v).unwrap_or(0);
        } else if let Some(v) = l.trim().strip_prefix("-Xms") {
            m.java_min = size_to_bytes(v).unwrap_or(0);
        }
    }
    m.container_limit = section(out, "LIMIT").split_once(':').and_then(|(_, v)| size_to_bytes(v.split('#').next().unwrap_or(""))).unwrap_or(0);
    let mut host = section(out, "HOST").lines().filter_map(|l| l.trim().parse::<u64>().ok());
    m.host_total = host.next().unwrap_or(0);
    m.host_available = host.next().unwrap_or(0);
    m.container_used = section(out, "USED").trim().parse().unwrap_or(0);
    m.running = section(out, "RUN").trim() == "true";
    // "... Pause Young (Normal) (G1 Evacuation Pause) 5450M->5338M(6144M) 9.293ms"
    if let Some(l) = section(out, "GC").lines().last() {
        if let Some(i) = l.find("M->") {
            let after = &l[i + 3..];
            let live = after.split('M').next().and_then(|v| v.parse::<u64>().ok());
            let max = after.split('(').nth(1).and_then(|r| r.split('M').next()).and_then(|v| v.parse::<u64>().ok());
            m.heap_live = live.map(|v| v * 1024 * 1024);
            m.heap_max = max.map(|v| v * 1024 * 1024);
        }
    }
    // Leave 3 GB for Debian, Docker and the other servers; Java needs ~2 GB over its heap.
    m.max_allowed = (m.host_total.saturating_sub(3 * GB + 2 * GB) / GB * GB).max(2 * GB);
    m
}

/// Java gets `gb`; the container gets 2 GB more (Java needs room besides its heap).
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn mc_memory_set(gb: u32) -> Result<String, String> {
    let now = mc_memory().await?;
    let want = u64::from(gb) * GB;
    if gb < 2 || want > now.max_allowed {
        return Err(format!("Pick between 2 and {} GB. The rest of the server needs some memory too.", now.max_allowed / GB));
    }
    if now.java_max == 0 {
        return Err("Couldn't find -Xmx in user_jvm_args.txt, so the app can't change it safely.".into());
    }
    let limit = gb + 2;
    let xms = if now.java_min > want { format!(" -e 's/^-Xms.*/-Xms{gb}G/'") } else { String::new() };
    // Keep a copy of both files first; only lines that are already there are changed.
    let script = format!(
        "set -e\ncd {DIR}\ncp -f data/user_jvm_args.txt data/user_jvm_args.txt.bak-app\ncp -f compose.yaml compose.yaml.bak-app\n\
         sed -i -e 's/^-Xmx.*/-Xmx{gb}G/'{xms} data/user_jvm_args.txt\n\
         if grep -qE '^[[:space:]]*mem_limit:' compose.yaml; then sed -i -E 's/^([[:space:]]*mem_limit:)[[:space:]]*[^[:space:]#]+/\\1 {limit}g/' compose.yaml; fi\n\
         docker compose config -q\necho ok\n"
    );
    let out = ssh::run_script(script).await;
    if out.as_deref().map(|o| !o.contains("ok")).unwrap_or(true) {
        // Something went wrong: put both files back.
        let _ = ssh::run(format!("cd {DIR} && cp -f data/user_jvm_args.txt.bak-app data/user_jvm_args.txt && cp -f compose.yaml.bak-app compose.yaml; true")).await;
        return Err(format!("Couldn't change the memory, so nothing was changed. {}", out.err().unwrap_or_default()));
    }
    activity::log("minecraft", &format!("Memory set to {gb} GB for Java ({limit} GB for the container)")).await;
    Ok(format!("Java now gets {gb} GB (the container {limit} GB). It takes effect after a restart."))
}

// ---------------------------------------------------------------- lag

#[derive(Serialize, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WorldTps {
    name: String,
    tps: f64,
    /// Milliseconds per tick: under 50 keeps up.
    mspt: f64,
}

#[derive(Serialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct McLag {
    online: bool,
    note: Option<String>,
    overall: Option<WorldTps>,
    worlds: Vec<WorldTps>,
    players: u32,
}

/// "Overworld: 20.000 TPS (12.152 ms/tick)"
fn parse_tps(text: &str) -> Vec<WorldTps> {
    text.lines()
        .filter_map(|l| {
            let (name, rest) = l.split_once(':')?;
            let tps = rest.split("TPS").next()?.trim().parse().ok()?;
            let mspt = rest.split('(').nth(1)?.split("ms").next()?.trim().parse().ok()?;
            Some(WorldTps { name: name.trim().to_string(), tps, mspt })
        })
        .collect()
}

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

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn mc_lag() -> Result<McLag, String> {
    let rcon = mc_rcon_script(&["neoforge tps".into(), "list".into()]);
    let out = ssh::run_script(format!(
        "echo @@STATE@@; docker inspect -f '{{{{.State.Running}}}}' minecraft 2>/dev/null\n\
         echo @@RCON@@; if [ \"$(docker inspect -f '{{{{.State.Running}}}}' minecraft 2>/dev/null)\" = true ]; then ( {rcon}\n) 2>&1; fi\ntrue\n"
    ))
    .await?;
    let mut lag = McLag::default();
    let r = plain(section(&out, "RCON"));
    if section(&out, "STATE").trim() != "true" {
        lag.note = Some("The server is off.".into());
        return Ok(lag);
    }
    if r.contains("##RCON") || r.contains("Traceback") || r.contains("refused") {
        lag.note = Some("The server isn't answering yet (it may still be starting).".into());
        return Ok(lag);
    }
    lag.online = true;
    let mut all = parse_tps(rsection(&r, "R0"));
    if let Some(i) = all.iter().position(|w| w.name == "Overall") {
        lag.overall = Some(all.remove(i));
    }
    lag.worlds = all;
    lag.players = rsection(&r, "R1").split("There are ").nth(1).and_then(|s| s.split(' ').next()).and_then(|n| n.parse().ok()).unwrap_or(0);
    Ok(lag)
}

/// spark records for 30 seconds and uploads a report (spark.lucko.me) that shows
/// which mods take the most time. Returns its link.
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn mc_lag_profile() -> Result<String, String> {
    let has_spark = ssh::run(format!("ls {DATA}/mods | grep -ci '^spark.*\\.jar$'; true")).await?;
    if has_spark.trim() == "0" {
        return Err("This needs the spark mod. Install it from the Mods tab (search \"spark\"), restart, and try again.".into());
    }
    let rcon = mc_rcon_script(&["spark profiler start --timeout 30".into()]);
    // spark answers in the server log, not over RCON: wait, then find its link there.
    let out = ssh::run_script(format!(
        "( {rcon}\n) >/dev/null 2>&1\nsleep 40\ndocker logs --since 70s minecraft 2>&1 | grep -aoE 'https://spark\\.lucko\\.me/[A-Za-z0-9]+' | tail -1\ntrue\n"
    ))
    .await?;
    let link = out.trim().lines().last().unwrap_or("").trim().to_string();
    if !link.starts_with("https://spark.lucko.me/") {
        return Err("spark didn't give a link. Check the Logs tab for what it said, or try again.".into());
    }
    activity::log("minecraft", "Recorded a lag report with spark").await;
    Ok(link)
}

// ---------------------------------------------------------------- restart with countdown

#[derive(Serialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct RestartStatus {
    /// A countdown is going.
    active: bool,
    /// When the restart happens (unix seconds).
    at: Option<u64>,
    /// What it's doing: "counting", "saving", "restarting", "done", "cancelled", "failed".
    stage: Option<String>,
    note: Option<String>,
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn mc_restart_status() -> Result<RestartStatus, String> {
    let out = ssh::run(format!("cat {RESTART_STATE} 2>/dev/null; echo; echo @@ALIVE@@; {RESTART_ALIVE} && echo yes; true")).await?;
    let json = out.split("@@ALIVE@@").next().unwrap_or("").trim();
    let alive = section(&out, "ALIVE").trim() == "yes";
    let v: serde_json::Value = serde_json::from_str(json).unwrap_or_default();
    let stage = v["stage"].as_str().map(str::to_string);
    Ok(RestartStatus {
        active: alive && matches!(stage.as_deref(), Some("counting" | "saving" | "restarting")),
        at: v["at"].as_u64(),
        stage,
        note: v["note"].as_str().map(str::to_string),
    })
}

/// Warn players in chat for `minutes` (0 = now), save, then restart.
/// If nobody is online it restarts straight away.
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn mc_restart_countdown(minutes: u32, reason: String) -> Result<String, String> {
    if minutes > 30 {
        return Err("Pick up to 30 minutes.".into());
    }
    let reason: String = reason.chars().filter(|c| !c.is_control()).take(80).collect();
    ssh::run_with_input(
        format!("mkdir -p /opt/homelab/bin && cat > {RESTART_PATH}.tmp && chmod 755 {RESTART_PATH}.tmp && mv -f {RESTART_PATH}.tmp {RESTART_PATH}"),
        RESTART_SCRIPT.as_bytes().to_vec(),
    )
    .await?;
    // Arguments go through a file, so nothing in the reason can reach the shell.
    let args = serde_json::json!({ "seconds": minutes * 60, "reason": reason }).to_string();
    ssh::run_with_input("cat > /opt/homelab/restart-args.json".into(), args.into_bytes()).await?;
    ssh::run(format!("{RESTART_ALIVE} && kill \"$p\"; mkdir -p /opt/homelab/logs; cd {DIR} && nohup {RESTART_PATH} /opt/homelab/restart-args.json >> /opt/homelab/logs/restart.log 2>&1 < /dev/null & sleep 1; true")).await?;
    activity::log("minecraft", &if minutes == 0 { "Restart (saving first)".to_string() } else { format!("Restart in {minutes} min with a countdown in chat") }).await;
    Ok(if minutes == 0 { "Saving and restarting now.".into() } else { format!("Players are warned in chat. It restarts in {minutes} minute{} (sooner if everyone leaves).", if minutes == 1 { "" } else { "s" }) })
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn mc_restart_cancel() -> Result<String, String> {
    let st = mc_restart_status().await?;
    if st.stage.as_deref() != Some("counting") || !st.active {
        return Err("There's no countdown to cancel (or it's already restarting).".into());
    }
    ssh::run(format!("{RESTART_ALIVE} && kill -USR1 \"$p\"; true")).await?;
    activity::log("minecraft", "Cancelled the restart countdown").await;
    Ok("Cancelled. Players are told the restart is off.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    const FML: &str = "---- Minecraft Crash Report ----\nTime: 2026-12-10 21:42:59\nDescription: Mod loading failures have occurred; consult the issue messages for more details\n\n-- Head --\nThread: main\n-- Mod loading issue for: tectonic --\nDetails:\n\tMod file: /data/mods/tectonic-3.1.0+beta3-neoforge-26.3.jar\n\tFailure message: Tectonic (tectonic) has failed to load correctly\n\t\tjava.lang.IllegalStateException: This Tectonic beta doesn't have compat with Terralith, come back later.\n\tMod version: 3.1.0+beta3\n\tException message: java.lang.IllegalStateException: This Tectonic beta doesn't have compat with Terralith, come back later.\nStacktrace:\n\tat TRANSFORMER/tectonic@3.1.0+beta3/dev.worldgen.tectonic.Tectonic.init(Tectonic.java:80)\n";

    fn out(state: &str, crash: &str, log: &str) -> String {
        format!("@@STATE@@\n{state}\n@@CRASH@@\n{crash}\n@@COUNT@@\n5\n@@MODS@@\ntectonic-3.1.0+beta3-neoforge-26.3.jar\nterralith-2.5.jar\njustenoughbreeding-1.2.jar\n@@LOG@@\n{log}\n@@PREV@@\n\n@@END@@\n")
    }

    #[test]
    fn explains_mod_clash() {
        let c = parse_crash_check(&out("false false 1 4 2026-12-10T21:42:00Z", &format!("crash-x-fml.txt\n1765402979\n{FML}"), ""));
        assert!(!c.running);
        assert_eq!(c.restarts, 4);
        assert_eq!(c.crashes_today, 5);
        assert_eq!(c.findings.len(), 1);
        let f = &c.findings[0];
        assert_eq!(f.kind, "clash");
        assert_eq!(f.mod_id.as_deref(), Some("tectonic"));
        assert_eq!(f.mod_file.as_deref(), Some("tectonic-3.1.0+beta3-neoforge-26.3.jar"));
        assert!(f.detail.contains("doesn't have compat with Terralith"));
        assert!(!f.detail.contains("java.lang"));
    }

    #[test]
    fn explains_memory_and_missing() {
        let log = "[Server thread/ERROR] java.lang.OutOfMemoryError: Java heap space\n\tMod ID: 'geckolib', Requested by: 'naturalist', Expected range: '[4.0,)', Actual version: '[MISSING]'";
        let c = parse_crash_check(&out("true true 3 1 2026-12-10T21:42:00Z", "", log));
        assert!(c.findings.iter().any(|f| f.kind == "memory"));
        let m = c.findings.iter().find(|f| f.kind == "missing").unwrap();
        assert_eq!(m.title, "naturalist needs geckolib, which isn't installed");
        assert!(c.crash_file.is_none());
    }

    #[test]
    fn suspects_from_stack() {
        let report = "Description: Exception in server tick loop\n\tat TRANSFORMER/minecraft@26.3/net.Foo\n\tat TRANSFORMER/justenoughbreeding@1.2/x.Y\n";
        let c = parse_crash_check(&out("true false 0 0 2026-12-11T09:30:38.5Z", &format!("crash-2.txt\n1765400000\n{report}"), ""));
        let f = &c.findings[0];
        assert_eq!(f.mod_id.as_deref(), Some("justenoughbreeding"));
        assert_eq!(f.mod_file.as_deref(), Some("justenoughbreeding-1.2.jar"));
        // That crash was before this start.
        assert!(c.crash_is_old);
    }

    #[test]
    fn iso_time() {
        assert_eq!(iso_to_unix("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(iso_to_unix("2026-12-11T09:30:38.567752801Z"), Some(1_796_981_438));
    }

    #[test]
    fn memory() {
        let m = parse_memory("@@JVM@@\n-Xms2G\n-Xmx6G\n@@LIMIT@@\n    mem_limit: 8g                      # Java gets 6G\n@@HOST@@\n12000000000\n4000000000\n@@USED@@\n6500000000\n@@RUN@@\ntrue\n@@GC@@\n[x] GC(7162) Pause Remark 5450M->5338M(6144M) 9.293ms\n@@END@@\n");
        assert_eq!(m.java_max, 6 * GB);
        assert_eq!(m.java_min, 2 * GB);
        assert_eq!(m.container_limit, 8 * GB);
        assert_eq!(m.heap_live, Some(5338 * 1024 * 1024));
        assert_eq!(m.heap_max, Some(6144 * 1024 * 1024));
        assert_eq!(m.container_used, 6_500_000_000);
        assert!(m.running);
        assert_eq!(m.max_allowed, 6 * GB);
        assert_eq!(size_to_bytes("\"8G\""), Some(8 * GB));
        assert_eq!(size_to_bytes("6144m"), Some(6 * GB));
    }

    #[test]
    fn tps() {
        let t = parse_tps("Overworld: 20.000 TPS (12.152 ms/tick)\nThe End: 20.000 TPS (0.019 ms/tick)\nOverall: 18.5 TPS (54.0 ms/tick)\n");
        assert_eq!(t.len(), 3);
        assert_eq!(t[2], WorldTps { name: "Overall".into(), tps: 18.5, mspt: 54.0 });
    }

    #[test]
    fn restart_script_is_python() {
        assert!(RESTART_SCRIPT.starts_with("#!/usr/bin/env python3"));
    }
}
