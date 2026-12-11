//! More logs:
//! - The activity log: everything the app changed (restarts, mods, memory, worlds…),
//!   kept on the server in /opt/homelab/logs/activity.log, so the desktop app and the
//!   web version share one history.
//! - Extra log sources for the Logs tab: earlier runs, crash reports, background
//!   jobs (Chunky, restarts, nightly backups) and the activity log.

use serde::Serialize;

use crate::docker::is_valid_id;
use crate::ssh;

const LOG_DIR: &str = "/opt/homelab/logs";
const ACTIVITY: &str = "/opt/homelab/logs/activity.log";
const MC_DATA: &str = "/opt/homelab/minecraft/data";

/// Which copy of the app did it.
fn source() -> &'static str {
    if cfg!(feature = "web") {
        "web"
    } else {
        "desktop"
    }
}

/// Keeps one line safe: no tabs or line breaks, and not too long.
fn one_line(s: &str, max: usize) -> String {
    s.chars().map(|c| if c.is_control() { ' ' } else { c }).take(max).collect::<String>().trim().to_string()
}

/// Adds a line to the activity log. Never fails the action it describes.
pub async fn log(service: &str, what: &str) {
    let line = format!("{}\t{}\t{}\n", one_line(service, 40), source(), one_line(what, 300));
    // The server adds the time, so every copy of the app uses the same clock.
    // Trimmed to the last 5000 lines when it passes 6000.
    let _ = ssh::run_with_input(
        format!(
            "mkdir -p {LOG_DIR} && {{ printf '%s\\t' \"$(date -Is)\"; cat; }} >> {ACTIVITY} && \
             [ \"$(wc -l < {ACTIVITY})\" -gt 6000 ] && tail -n 5000 {ACTIVITY} > {ACTIVITY}.tmp && mv -f {ACTIVITY}.tmp {ACTIVITY}; true"
        ),
        line.into_bytes(),
    )
    .await;
}

#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LogSource {
    /// Passed back to `log_read`.
    key: String,
    label: String,
    /// "Earlier", "Crashes", "Background" or "App": groups in the picker.
    group: String,
}

fn src(key: impl Into<String>, label: impl Into<String>, group: &str) -> LogSource {
    LogSource { key: key.into(), label: label.into(), group: group.into() }
}

/// What else can be read for a server, besides its live output.
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn log_sources(id: String) -> Result<Vec<LogSource>, String> {
    if !is_valid_id(&id) {
        return Err(format!("'{id}' isn't a valid service name."));
    }
    let mut out = vec![src("activity", "What the app did (this server)", "App"), src("activity-all", "What the app did (everything)", "App")];
    let mc = id == "minecraft";
    let list = ssh::run(format!(
        "echo @@BG@@; ls {LOG_DIR} 2>/dev/null; [ -f /opt/homelab/backups/nightly.log ] && echo nightly.log\n\
         {}",
        if mc { format!("echo @@OLD@@; ls -t {MC_DATA}/logs/*.log.gz 2>/dev/null | head -15 | sed 's#.*/##'\necho @@CRASH@@; ls -t {MC_DATA}/crash-reports/*.txt 2>/dev/null | head -15 | sed 's#.*/##'\necho @@GC@@; [ -f {MC_DATA}/logs/latest.log ] && echo yes") } else { String::new() }
    ))
    .await
    .unwrap_or_default();
    let sec = |name: &str| crate::players::section(&list, name).lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_string).collect::<Vec<_>>();
    if mc {
        if !sec("GC").is_empty() {
            out.push(src("mc-latest", "Server log file (latest.log)", "Earlier"));
        }
        for f in sec("OLD").into_iter().filter(|f| safe_name(f)) {
            out.push(src(format!("mc-old:{f}"), format!("Earlier run: {}", f.trim_end_matches(".log.gz")), "Earlier"));
        }
        for f in sec("CRASH").into_iter().filter(|f| safe_name(f)) {
            let label = f.trim_start_matches("crash-").trim_end_matches(".txt").replace('_', " ");
            out.push(src(format!("mc-crash:{f}"), format!("Crash {label}"), "Crashes"));
        }
    }
    for f in sec("BG") {
        match f.as_str() {
            "chunky.log" if mc => out.push(src("bg:chunky.log", "Chunky / far view (background)", "Background")),
            "restart.log" if mc => out.push(src("bg:restart.log", "Restarts with countdown", "Background")),
            "move-disk.log" if mc => out.push(src("bg:move-disk.log", "Moving to another disk", "Background")),
            "nightly.log" => out.push(src("nightly", "Nightly backups", "Background")),
            _ => {}
        }
    }
    Ok(out)
}

/// File names from the server only ever reach a shell when they look like this.
fn safe_name(f: &str) -> bool {
    !f.is_empty() && f.len() < 120 && !f.starts_with('.') && f.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
}

/// The text of one log source (newest lines last).
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn log_read(id: String, key: String, lines: u32) -> Result<String, String> {
    if !is_valid_id(&id) {
        return Err(format!("'{id}' isn't a valid service name."));
    }
    let lines = lines.clamp(50, 5000);
    let (kind, arg) = key.split_once(':').unwrap_or((key.as_str(), ""));
    if !arg.is_empty() && !safe_name(arg) {
        return Err("That log name isn't allowed.".into());
    }
    let cmd = match kind {
        "activity" => {
            // Each line: time, server, app copy, what happened.
            let raw = ssh::run(format!("tail -n 20000 {ACTIVITY} 2>/dev/null; true")).await?;
            return Ok(format_activity(&raw, Some(&id), lines as usize));
        }
        "activity-all" => {
            let raw = ssh::run(format!("tail -n {lines} {ACTIVITY} 2>/dev/null; true")).await?;
            return Ok(format_activity(&raw, None, lines as usize));
        }
        "mc-latest" if id == "minecraft" => format!("tail -n {lines} {MC_DATA}/logs/latest.log"),
        "mc-old" if id == "minecraft" => format!("zcat {MC_DATA}/logs/{arg} | tail -n {lines}"),
        "mc-crash" if id == "minecraft" => format!("head -c 400000 {MC_DATA}/crash-reports/{arg}"),
        "bg" if matches!(arg, "chunky.log" | "restart.log" | "move-disk.log") => format!("tail -n {lines} {LOG_DIR}/{arg}"),
        "nightly" => format!("tail -n {lines} /opt/homelab/backups/nightly.log"),
        _ => return Err("That log isn't available.".into()),
    };
    let out = ssh::run(format!("{cmd} 2>/dev/null; true")).await?;
    Ok(out.replace('\r', ""))
}

/// "2026-12-11T13:40:02+00:00\tminecraft\tdesktop\tRestarted" -> "2026-12-11T13:40:02+00:00 [minecraft] Restarted (desktop)"
/// The Logs tab reads the ISO time at the start of each line.
fn format_activity(raw: &str, only: Option<&str>, max: usize) -> String {
    let rows: Vec<String> = raw
        .lines()
        .filter_map(|l| {
            let mut p = l.splitn(4, '\t');
            let (time, svc, from, what) = (p.next()?, p.next()?, p.next()?, p.next()?);
            if only.is_some_and(|o| o != svc) {
                return None;
            }
            Some(if only.is_some() { format!("{time} {what}  ({from})") } else { format!("{time} [{svc}] {what}  ({from})") })
        })
        .collect();
    let start = rows.len().saturating_sub(max);
    let mut out = rows[start..].join("\n");
    if out.is_empty() {
        out = "Nothing yet. Things you do in the app (restarts, mod changes, memory, worlds…) are listed here from now on.".into();
    }
    out.push('\n');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn activity_lines() {
        let raw = "2026-12-11T13:40:02+00:00\tminecraft\tdesktop\tRestarted\n2026-12-11T13:41:00+00:00\tjellyfin\tweb\tUpdated\nbroken line\n";
        assert_eq!(format_activity(raw, Some("minecraft"), 10), "2026-12-11T13:40:02+00:00 Restarted  (desktop)\n");
        assert_eq!(format_activity(raw, None, 1), "2026-12-11T13:41:00+00:00 [jellyfin] Updated  (web)\n");
        assert!(format_activity("", None, 5).starts_with("Nothing yet"));
        assert_eq!(one_line("a\tb\nc", 10), "a b c");
    }

    #[test]
    fn names() {
        assert!(safe_name("2026-11-15-1.log.gz"));
        assert!(safe_name("crash-2026-12-10_21.42.59-fml.txt"));
        assert!(!safe_name("../etc/passwd"));
        assert!(!safe_name("a b"));
        assert!(!safe_name("$(x)"));
    }
}
