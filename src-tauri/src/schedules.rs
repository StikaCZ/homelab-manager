//! Schedules: restart, start or stop a server at set times.
//!
//! Each schedule is one line in the server user's crontab on the server, tagged with
//! "# homelab-manager schedule" so the app only ever lists and removes its own
//! lines. Runs even when this PC is off. Example line:
//!   0 5 * * 1,2,3,4,5 docker compose -p minecraft restart >/dev/null 2>&1 # homelab-manager schedule
//! Docker finds the server by its name, so it works wherever its folder is.
//! (Older lines, `cd /opt/homelab/<name> && docker compose …`, are still read.)

use serde::{Deserialize, Serialize};

use crate::docker::{is_valid_id, stack_containers};
use crate::ssh;
use crate::ssh::CRON_CHECK;

const MARK: &str = "# homelab-manager schedule";

#[derive(Serialize, Deserialize, Debug, PartialEq, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Schedule {
    service: String,
    /// restart | start | stop
    action: String,
    /// 0 = Sunday … 6 = Saturday; empty = every day.
    days: Vec<u8>,
    hour: u8,
    minute: u8,
}

fn compose_verb(action: &str) -> Option<&'static str> {
    match action {
        "restart" => Some("restart"),
        "start" => Some("start"),
        "stop" => Some("stop"),
        _ => None,
    }
}

fn to_line(s: &Schedule) -> Result<String, String> {
    if !is_valid_id(&s.service) {
        return Err("Unknown server.".into());
    }
    let verb = compose_verb(&s.action).ok_or("Unknown action.")?;
    if s.hour > 23 || s.minute > 59 || s.days.iter().any(|d| *d > 6) {
        return Err("Pick a valid time and days.".into());
    }
    let mut days = s.days.clone();
    days.sort();
    days.dedup();
    let dow = if days.is_empty() || days.len() == 7 { "*".to_string() } else { days.iter().map(u8::to_string).collect::<Vec<_>>().join(",") };
    Ok(format!("{} {} * * {dow} docker compose -p {} {verb} >/dev/null 2>&1 {MARK}", s.minute, s.hour, s.service))
}

fn parse_line(line: &str) -> Option<Schedule> {
    if !line.trim_end().ends_with(MARK) {
        return None;
    }
    let f: Vec<&str> = line.split_whitespace().collect();
    if f.len() < 9 {
        return None;
    }
    let minute = f[0].parse().ok()?;
    let hour = f[1].parse().ok()?;
    let days = if f[4] == "*" { vec![] } else { f[4].split(',').filter_map(|d| d.parse().ok()).collect() };
    // New: "docker compose -p <name> <verb>"; old: "cd /opt/homelab/<name> && docker compose <verb>".
    let (service, rest) = if f[5] == "docker" && f[6] == "compose" && f[7] == "-p" {
        (f[8].to_string(), f[9..].join(" "))
    } else {
        let service = f[6].strip_prefix("/opt/homelab/")?.to_string();
        let cmd_start = line.find("&& ")? + 3;
        (service, line[cmd_start..].trim_start_matches("docker compose ").to_string())
    };
    if !is_valid_id(&service) {
        return None;
    }
    let action = match rest.as_str() {
        c if c.starts_with("restart") => "restart",
        c if c.starts_with("up -d") || c.starts_with("start") => "start",
        c if c.starts_with("stop") => "stop",
        _ => return None,
    };
    Some(Schedule { service, action: action.into(), days, hour, minute })
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn schedules_list() -> Result<Vec<Schedule>, String> {
    let out = ssh::run("crontab -l 2>/dev/null; true".into()).await?;
    let mut list: Vec<Schedule> = out.lines().filter_map(parse_line).collect();
    list.sort_by_key(|s| (s.hour, s.minute, s.service.clone()));
    Ok(list)
}

/// Replace all of the app's schedule lines with `list` (other crontab lines are kept).
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn schedules_save(list: Vec<Schedule>) -> Result<(), String> {
    let mut lines = Vec::new();
    for s in &list {
        stack_containers(&s.service).await?; // must be a real server
        lines.push(to_line(s)?);
    }
    let new_lines: String = lines.iter().map(|l| format!("echo '{l}'; ")).collect();
    ssh::run_script(format!(
        "{CRON_CHECK}\n\
         {{ crontab -l 2>/dev/null | grep -vF '{MARK}'; {new_lines} }} | crontab -\n"
    ))
    .await
    .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let s = Schedule { service: "minecraft".into(), action: "restart".into(), days: vec![], hour: 5, minute: 0 };
        let line = to_line(&s).unwrap();
        assert_eq!(line, "0 5 * * * docker compose -p minecraft restart >/dev/null 2>&1 # homelab-manager schedule");
        assert_eq!(parse_line(&line), Some(s.clone()));
        // Lines saved by older versions still read.
        assert_eq!(parse_line("0 5 * * * cd /opt/homelab/minecraft && docker compose restart >/dev/null 2>&1 # homelab-manager schedule"), Some(s));
        let w = Schedule { service: "rust".into(), action: "start".into(), days: vec![6, 5, 0, 6], hour: 18, minute: 30 };
        let parsed = parse_line(&to_line(&w).unwrap()).unwrap();
        assert_eq!(parsed.days, vec![0, 5, 6]);
        assert_eq!(parsed.action, "start");
    }

    #[test]
    fn rejects_bad_input() {
        let bad = Schedule { service: "x;rm".into(), action: "restart".into(), days: vec![], hour: 1, minute: 0 };
        assert!(to_line(&bad).is_err());
        let bad = Schedule { service: "rust".into(), action: "delete".into(), days: vec![], hour: 1, minute: 0 };
        assert!(to_line(&bad).is_err());
        assert!(parse_line("0 4 * * * /opt/homelab/bin/homelab-backup # homelab-manager nightly backup").is_none());
    }
}
