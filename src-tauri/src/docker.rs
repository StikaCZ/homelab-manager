//! Docker Compose stacks on the server.
//!
//! Any Docker Compose project on the machine is a "server", wherever its folder
//! is (/opt/homelab/<name> for ones the app made, but also Dockge's /opt/stacks,
//! ~/docker/…). Docker records each project's folder in a label, so commands run
//! in that folder with `-p <name>`. Safety: only the fixed commands below run,
//! names are checked, and folders with unusual characters are left alone.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::ssh;

/// Where servers made by the app go (and where unlabelled ones are looked for).
pub(crate) const STACK_ROOT: &str = "/opt/homelab";

/// Shell helpers for server scripts (inserted where a script says __HM_SH__):
///   hm_dir <name>   the folder of a compose project (Docker's label; else /opt/homelab/<name>)
///   hm_stacks       every compose project's name, except this app itself
///   dc <args>       docker compose for project $ID in its own folder (needs ID and D set)
pub(crate) const HM_SH: &str = r#"hm_dir() { local d; d=$(docker ps -a --filter "label=com.docker.compose.project=$1" --format '{{.Label "com.docker.compose.project.working_dir"}}' 2>/dev/null | head -1); echo "${d:-/opt/homelab/$1}"; }
hm_stacks() { docker ps -a --format '{{.Label "com.docker.compose.project"}}|{{.Label "com.docker.compose.project.working_dir"}}|{{.Image}}' 2>/dev/null | awk -F'|' '$1 != "" && $2 != "" && $3 !~ /stikacz\/homelab-manager/ {print $1}' | sort -u; }
dc() { (cd "$D" && docker compose -p "$ID" "$@"); }"#;

/// Folders we're willing to put in a shell command (between single quotes).
pub(crate) fn safe_dir(d: &str) -> bool {
    d.starts_with('/') && d.len() < 300 && !d.contains("..") && d.chars().all(|c| c.is_ascii_alphanumeric() || "/_.-+@ ".contains(c))
}

/// Single-quote for the remote shell.
pub(crate) fn sh_q(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// A server's real folder (from the list of servers), or an error if it isn't one.
pub(crate) async fn stack_dir(id: &str) -> Result<String, String> {
    if !is_valid_id(id) {
        return Err(format!("'{id}' isn't a valid service name."));
    }
    list_services().await?.into_iter().find(|s| s.id == id).map(|s| s.dir).ok_or_else(|| format!("'{id}' isn't one of your servers."))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionInfo {
    host: String,
    docker_version: String,
    /// The server's processor, from `uname -m` (x86_64, aarch64, armv7l…).
    arch: String,
    /// Local mode: managing this machine directly, without SSH.
    local: bool,
}

#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Service {
    /// Compose project name.
    id: String,
    /// The project's folder (where its compose file is).
    dir: String,
    /// Display name from the `homelab.name` label, or the id.
    name: String,
    /// Web UI from the `homelab.url` label, if any.
    url: Option<String>,
    /// running | stopped | restarting | partial | other docker states
    state: String,
    /// Docker's human status, e.g. "Up 4 days (healthy)".
    status: String,
    image: String,
    /// Published ports, e.g. ["8096/tcp", "7359/udp"].
    ports: Vec<String>,
    /// Container names in this stack (used to match up stats).
    containers: Vec<String>,
}

/// One line of `docker ps --format '{{json .}}'`.
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct PsLine {
    names: String,
    image: String,
    state: String,
    status: String,
    #[serde(default)]
    ports: String,
    #[serde(default)]
    labels: String,
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn check_connection() -> Result<ConnectionInfo, String> {
    let out = ssh::run("docker version --format '{{.Server.Version}}'; uname -m".into()).await?;
    let mut lines = out.lines().map(str::trim);
    Ok(ConnectionInfo {
        host: ssh::host(),
        docker_version: lines.next().unwrap_or("").into(),
        arch: lines.next().unwrap_or("").into(),
        local: ssh::local_user().is_some(),
    })
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn list_services() -> Result<Vec<Service>, String> {
    let out = ssh::run_limited("docker ps -a --filter label=com.docker.compose.project --format '{{json .}}'".into(), 60).await?;
    Ok(parse_services(&out))
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn service_action(id: String, action: String) -> Result<(), String> {
    // For the activity log (Logs tab → What the app did).
    let log_svc = id.clone();
    let log_note = match action.as_str() { "start" => "Started", "stop" => "Stopped", "restart" => "Restarted", _ => "Changed" }.to_string();
    let r = service_action_inner(id, action).await;
    if r.is_ok() {
        crate::activity::log(&log_svc, &log_note).await;
    }
    r
}

async fn service_action_inner(id: String, action: String) -> Result<(), String> {
    if !is_valid_id(&id) {
        return Err(format!("'{id}' isn't a valid service name."));
    }
    let verb = match action.as_str() {
        "start" => "up -d",
        "stop" => "stop",
        "restart" => "restart",
        _ => return Err(format!("Unknown action '{action}'.")),
    };
    // Only act on servers that really exist right now, in their own folder.
    let dir = stack_dir(&id).await?;
    // Minecraft: everything is saved first, so waiting 90 s (not 5 min) is plenty.
    let wait = if action != "start" && prepare_minecraft_stop(&id).await { " -t 90" } else { "" };
    ssh::run(format!("cd {} && docker compose -p {id} {verb}{wait}", sh_q(&dir))).await.map(|_| ())
}

/// Minecraft: before stopping or restarting, pause Chunky, tell the background
/// job to wait, and save everything. Otherwise Chunky (or Distant Horizons' own
/// generator, which switches itself on when Chunky pauses) keeps loading land,
/// Minecraft's final save never finishes, and Docker waits 5 minutes then kills
/// it. Returns true when the world was saved, so a short stop timeout is safe.
pub(crate) async fn prepare_minecraft_stop(id: &str) -> bool {
    if !matches!(id, "minecraft" | "paper" | "fabric" | "forge" | "vanilla" | "modpack") {
        return false;
    }
    if id == "minecraft" {
        let _ = ssh::run("touch /opt/homelab/chunky-hold".into()).await;
    }
    // Anyone online gets a 10-second warning in chat first, so nobody is cut off mid-fight.
    if let Ok(r) = crate::gamerules::rcon(id, &["list".into()]).await {
        let online = r.first().and_then(|l| l.split_whitespace().nth(2)).and_then(|n| n.parse::<u32>().ok()).unwrap_or(0);
        if online > 0 {
            let _ = crate::gamerules::rcon(
                id,
                &[r#"tellraw @a {"text":"⚠ The server is restarting in 10 seconds. Your progress is being saved.","color":"gold"}"#.into()],
            )
            .await;
            tokio::time::sleep(std::time::Duration::from_secs(10)).await;
        }
    }
    match crate::gamerules::rcon(id, &["chunky pause".into(), "save-all flush".into()]).await {
        Ok(replies) => replies.last().is_some_and(|r| r.to_lowercase().contains("saved")),
        Err(_) => false,
    }
}

/// The last `lines` log lines of a stack (read-only). The UI polls this every
/// couple of seconds, which keeps things simple: no long-lived streams to manage.
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn get_logs(id: String, lines: u32) -> Result<String, String> {
    if !is_valid_id(&id) {
        return Err(format!("'{id}' isn't a valid service name."));
    }
    let lines = lines.clamp(50, 5000);
    // Logs don't need the compose file: Docker finds the project by its name.
    let raw = ssh::run(format!("docker compose -p {id} logs --no-color --no-log-prefix --timestamps --tail {lines}")).await?;
    Ok(clean_log(&raw))
}

/// Strip terminal colour codes and carriage-return redraws (game servers with a
/// TTY print progress bars that way) so the text reads cleanly.
fn clean_log(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for line in raw.lines() {
        // A '\r' means the line was redrawn; only the final version matters.
        let line = line.trim_end_matches('\r');
        let line = line.rsplit('\r').next().unwrap_or(line);
        let mut chars = line.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '\u{1b}' {
                // ESC [ ... final-byte   (CSI sequences: colours, cursor moves)
                if chars.peek() == Some(&'[') {
                    chars.next();
                    while let Some(&n) = chars.peek() {
                        chars.next();
                        if ('@'..='~').contains(&n) {
                            break;
                        }
                    }
                } else {
                    chars.next();
                }
            } else if c == '\t' || !c.is_control() {
                out.push(c);
            }
        }
        out.push('\n');
    }
    out
}

/// Container names of a server that really exists, or an error.
/// Every maintenance action goes through this check first.
pub(crate) async fn stack_containers(id: &str) -> Result<Vec<String>, String> {
    if !is_valid_id(id) {
        return Err(format!("'{id}' isn't a valid service name."));
    }
    let services = list_services().await?;
    let svc = services
        .into_iter()
        .find(|s| s.id == id)
        .ok_or_else(|| format!("'{id}' isn't one of your servers."))?;
    // Names are interpolated into a script, so be strict about them too.
    if let Some(bad) = svc.containers.iter().find(|n| {
        n.is_empty() || !n.chars().all(|c| c.is_ascii_alphanumeric() || "_.-".contains(c))
    }) {
        return Err(format!("Unexpected container name '{bad}'."));
    }
    Ok(svc.containers)
}

pub(crate) fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
        && !id.starts_with(['-', '_'])
}

fn parse_labels(raw: &str) -> BTreeMap<&str, &str> {
    raw.split(',')
        .filter_map(|kv| kv.split_once('='))
        .collect()
}

/// "0.0.0.0:8096->8096/tcp, [::]:8096->8096/tcp" -> ["8096/tcp"]
fn parse_ports(raw: &str) -> Vec<String> {
    let mut ports: Vec<String> = raw
        .split(", ")
        .filter_map(|p| {
            let (host, container) = p.split_once("->")?;
            let host_port = host.rsplit(':').next()?;
            let proto = container.split('/').nth(1).unwrap_or("tcp");
            Some(format!("{host_port}/{proto}"))
        })
        .collect();
    ports.sort();
    ports.dedup();
    ports
}

fn parse_services(out: &str) -> Vec<Service> {
    let mut by_id: BTreeMap<String, Vec<(PsLine, Option<String>, Option<String>)>> = BTreeMap::new();
    let mut dirs: BTreeMap<String, String> = BTreeMap::new();

    for line in out.lines().filter(|l| !l.trim().is_empty()) {
        let Ok(ps) = serde_json::from_str::<PsLine>(line) else { continue };
        let labels = parse_labels(&ps.labels);
        let Some(project) = labels.get("com.docker.compose.project").map(|s| s.to_string()) else {
            continue;
        };
        // Any compose project with a sensible folder; not this app itself (you'd
        // be able to stop the page you're using).
        let dir = labels.get("com.docker.compose.project.working_dir").copied().unwrap_or("");
        if !safe_dir(dir) || !is_valid_id(&project) || ps.image.contains("stikacz/homelab-manager") {
            continue;
        }
        let name = labels.get("homelab.name").map(|s| s.to_string());
        let url = labels.get("homelab.url").map(|s| s.to_string());
        dirs.entry(project.clone()).or_insert_with(|| dir.to_string());
        by_id.entry(project).or_default().push((ps, name, url));
    }

    let mut services: Vec<Service> = by_id
        .into_iter()
        .map(|(id, containers)| {
            let running = containers.iter().filter(|(c, ..)| c.state == "running").count();
            let state = if running == containers.len() {
                "running".to_string()
            } else if running > 0 {
                "partial".to_string()
            } else {
                match containers[0].0.state.as_str() {
                    "exited" | "created" | "dead" => "stopped".to_string(),
                    other => other.to_string(),
                }
            };
            let first = &containers[0];
            Service {
                name: first.1.clone().unwrap_or_else(|| id.clone()),
                url: first.2.clone(),
                state,
                status: first.0.status.clone(),
                image: first.0.image.clone(),
                ports: parse_ports(
                    &containers.iter().map(|(c, ..)| c.ports.as_str()).collect::<Vec<_>>().join(", "),
                ),
                containers: containers.iter().map(|(c, ..)| c.names.clone()).collect(),
                dir: dirs.get(&id).cloned().unwrap_or_else(|| format!("{STACK_ROOT}/{id}")),
                id,
            }
        })
        .collect();
    services.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    services
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{"Command":"\"/jellyfin/jellyfin\"","Image":"jellyfin/jellyfin:latest","Labels":"com.docker.compose.project=jellyfin,com.docker.compose.project.working_dir=/opt/homelab/jellyfin,homelab.name=Jellyfin,homelab.url=http://192.168.1.50:8096,com.docker.compose.service=jellyfin","Names":"jellyfin","Ports":"0.0.0.0:7359->7359/udp, [::]:7359->7359/udp, 0.0.0.0:8096->8096/tcp, [::]:8096->8096/tcp","State":"running","Status":"Up 2 hours (healthy)"}
{"Image":"jacobsmile/tmodloader1.4:latest","Labels":"com.docker.compose.project=terraria,com.docker.compose.project.working_dir=/opt/homelab/terraria","Names":"terraria","Ports":"","State":"exited","Status":"Exited (0) 3 minutes ago"}
{"Image":"something","Labels":"com.docker.compose.project=other,com.docker.compose.project.working_dir=/home/you/other","Names":"other","Ports":"","State":"running","Status":"Up"}
{"Image":"ghcr.io/stikacz/homelab-manager:latest","Labels":"com.docker.compose.project=homelab-manager-web,com.docker.compose.project.working_dir=/home/you/homelab-manager-web","Names":"homelab-manager","Ports":"","State":"running","Status":"Up"}
{"Image":"x","Labels":"com.docker.compose.project=weird,com.docker.compose.project.working_dir=/tmp/$(rm -rf ~)","Names":"weird","Ports":"","State":"running","Status":"Up"}
not json"#;

    #[test]
    fn parses_stacks_in_any_folder() {
        let s = parse_services(SAMPLE);
        assert_eq!(s.len(), 3); // not the app itself, not the folder with odd characters
        assert_eq!(s[1].id, "other");
        assert_eq!(s[1].dir, "/home/you/other");
        let s: Vec<_> = s.into_iter().filter(|x| x.id != "other").collect();
        assert_eq!(s[0].name, "Jellyfin");
        assert_eq!(s[0].state, "running");
        assert_eq!(s[0].url.as_deref(), Some("http://192.168.1.50:8096"));
        assert_eq!(s[0].ports, vec!["7359/udp", "8096/tcp"]);
        assert_eq!(s[0].containers, vec!["jellyfin"]);
        assert_eq!(s[1].id, "terraria");
        assert_eq!(s[1].name, "terraria");
        assert_eq!(s[1].state, "stopped");
    }

    #[test]
    fn cleans_colours_and_redraws() {
        let raw = "\u{1b}[32mINFO\u{1b}[0m started\nLoading 10%\rLoading 50%\rLoading 100%\r\nplain\ttab\n";
        assert_eq!(clean_log(raw), "INFO started\nLoading 100%\nplain\ttab\n");
    }

    #[test]
    fn rejects_bad_ids() {
        assert!(is_valid_id("n8n"));
        assert!(is_valid_id("my-stack_2"));
        assert!(!is_valid_id(""));
        assert!(!is_valid_id("-rf"));
        assert!(!is_valid_id("a;rm -rf /"));
        assert!(!is_valid_id("../etc"));
        assert!(!is_valid_id("Jellyfin"));
    }
}
