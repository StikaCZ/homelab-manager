//! Docker Compose stacks on the server.
//!
//! Safety model (deliberately simple): the app only manages stacks that live in
//! /opt/homelab/<name>/compose.yaml, only runs the fixed commands below, and
//! the stack name is checked before it goes anywhere near a shell.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::ssh;

const STACK_ROOT: &str = "/opt/homelab";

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
    /// Compose project name (= folder name under /opt/homelab).
    id: String,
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
    let out = ssh::run(
        "docker ps -a --filter label=com.docker.compose.project --format '{{json .}}'".into(),
    )
    .await?;
    Ok(parse_services(&out))
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn service_action(id: String, action: String) -> Result<(), String> {
    if !is_valid_id(&id) {
        return Err(format!("'{id}' isn't a valid service name."));
    }
    let verb = match action.as_str() {
        "start" => "up -d",
        "stop" => "stop",
        "restart" => "restart",
        _ => return Err(format!("Unknown action '{action}'.")),
    };
    // Only act on stacks that really exist under /opt/homelab right now.
    if !list_services().await?.iter().any(|s| s.id == id) {
        return Err(format!("'{id}' isn't a stack in {STACK_ROOT}."));
    }
    ssh::run(format!("docker compose -f {STACK_ROOT}/{id}/compose.yaml {verb}"))
        .await
        .map(|_| ())
}

/// The last `lines` log lines of a stack (read-only). The UI polls this every
/// couple of seconds, which keeps things simple: no long-lived streams to manage.
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn get_logs(id: String, lines: u32) -> Result<String, String> {
    if !is_valid_id(&id) {
        return Err(format!("'{id}' isn't a valid service name."));
    }
    let lines = lines.clamp(50, 5000);
    let raw = ssh::run(format!(
        "docker compose -f {STACK_ROOT}/{id}/compose.yaml logs --no-color --no-log-prefix --timestamps --tail {lines}"
    ))
    .await?;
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

/// Container names of a stack that really exists in /opt/homelab, or an error.
/// Every maintenance action goes through this check first.
pub(crate) async fn stack_containers(id: &str) -> Result<Vec<String>, String> {
    if !is_valid_id(id) {
        return Err(format!("'{id}' isn't a valid service name."));
    }
    let services = list_services().await?;
    let svc = services
        .into_iter()
        .find(|s| s.id == id)
        .ok_or_else(|| format!("'{id}' isn't a stack in {STACK_ROOT}."))?;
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

    for line in out.lines().filter(|l| !l.trim().is_empty()) {
        let Ok(ps) = serde_json::from_str::<PsLine>(line) else { continue };
        let labels = parse_labels(&ps.labels);
        let Some(project) = labels.get("com.docker.compose.project").map(|s| s.to_string()) else {
            continue;
        };
        // Only stacks in /opt/homelab/<project> are ours to manage.
        let dir = labels.get("com.docker.compose.project.working_dir").copied().unwrap_or("");
        if dir != format!("{STACK_ROOT}/{project}") || !is_valid_id(&project) {
            continue;
        }
        let name = labels.get("homelab.name").map(|s| s.to_string());
        let url = labels.get("homelab.url").map(|s| s.to_string());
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
not json"#;

    #[test]
    fn parses_stacks_in_opt_homelab_only() {
        let s = parse_services(SAMPLE);
        assert_eq!(s.len(), 2);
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
