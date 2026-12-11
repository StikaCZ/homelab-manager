//! Health of any server (Overview tab): is it up, how much CPU and memory it
//! uses (the usual cause of lag), restarts and out-of-memory kills, and the
//! newest errors in its logs. Works for every Docker stack, not just games.

use serde::Serialize;

use crate::docker::stack_containers;
use crate::players::section;
use crate::ssh;

#[derive(Serialize, Debug, Default, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ContainerHealth {
    name: String,
    /// "running", "exited", "restarting"…
    state: String,
    /// Docker's own health check: "healthy", "unhealthy", "starting", or none.
    health: Option<String>,
    restarts: u32,
    oom_killed: bool,
    exit_code: i32,
    started_at: Option<String>,
    /// Percent of the WHOLE server (all cores), not of one core.
    cpu: Option<f64>,
    mem_used: Option<u64>,
    /// Its memory limit (0 = none).
    mem_limit: u64,
}

#[derive(Serialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct ServiceHealth {
    containers: Vec<ContainerHealth>,
    /// CPU cores in the server.
    cores: u32,
    /// The server's memory.
    host_total: u64,
    host_available: u64,
    /// Error lines in the last hour of logs.
    errors_last_hour: u32,
    warnings_last_hour: u32,
    /// The newest few error lines.
    recent_errors: Vec<String>,
    /// Plain-words verdict: "good", "watch" or "bad", and why.
    verdict: String,
    notes: Vec<String>,
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn service_health(id: String) -> Result<ServiceHealth, String> {
    let names = stack_containers(&id).await?;
    if names.is_empty() {
        return Err("This server has no containers.".into());
    }
    let list = names.join(" ");
    let script = format!(
        "echo @@INSPECT@@\n\
         for c in {list}; do docker inspect -f '{{{{.Name}}}}|{{{{.State.Status}}}}|{{{{if .State.Health}}}}{{{{.State.Health.Status}}}}{{{{end}}}}|{{{{.RestartCount}}}}|{{{{.State.OOMKilled}}}}|{{{{.State.ExitCode}}}}|{{{{.State.StartedAt}}}}|{{{{.HostConfig.Memory}}}}' \"$c\" 2>/dev/null; done\n\
         echo @@STATS@@\n\
         timeout 15 docker stats --no-stream --format '{{{{.Name}}}}|{{{{.CPUPerc}}}}|{{{{.MemUsage}}}}' {list} 2>/dev/null\n\
         echo @@HOST@@\n\
         nproc; awk '/^MemTotal|^MemAvailable/{{print $2*1024}}' /proc/meminfo\n\
         L=$(timeout 15 docker compose -p {id} logs --no-color --no-log-prefix --since 1h 2>&1 | tail -n 5000)\n\
         echo @@ERRS@@\n\
         printf '%s\\n' \"$L\" | grep -aicE '{ERR}'\n\
         echo @@WARNS@@\n\
         printf '%s\\n' \"$L\" | grep -aicE '\\bwarn(ing)?\\b'\n\
         echo @@LAST@@\n\
         printf '%s\\n' \"$L\" | grep -aiE '{ERR}' | tail -n 6 | cut -c1-300\n\
         echo @@END@@\ntrue\n"
    );
    let out = ssh::run_script(script).await?;
    Ok(parse_health(&out))
}

/// What counts as an error line (case-insensitive).
const ERR: &str = r"\b(error|exception|fatal|panic|failed|crash|out of memory|oom)\b";

/// "512MiB", "1.5GiB", "800kB", "0B" -> bytes
fn docker_size(s: &str) -> Option<u64> {
    let s = s.trim();
    let i = s.find(|c: char| c.is_ascii_alphabetic())?;
    let n: f64 = s[..i].trim().parse().ok()?;
    let mult = match &s[i..] {
        "B" => 1.0,
        "KiB" => 1024.0,
        "MiB" => 1024.0 * 1024.0,
        "GiB" => 1024.0 * 1024.0 * 1024.0,
        "TiB" => 1024.0 * 1024.0 * 1024.0 * 1024.0,
        "kB" | "KB" => 1e3,
        "MB" => 1e6,
        "GB" => 1e9,
        "TB" => 1e12,
        _ => return None,
    };
    Some((n * mult) as u64)
}

fn parse_health(out: &str) -> ServiceHealth {
    let mut h = ServiceHealth::default();
    let mut host = section(out, "HOST").lines().map(str::trim);
    h.cores = host.next().and_then(|v| v.parse().ok()).unwrap_or(1).max(1);
    h.host_total = host.next().and_then(|v| v.parse().ok()).unwrap_or(0);
    h.host_available = host.next().and_then(|v| v.parse().ok()).unwrap_or(0);

    for l in section(out, "INSPECT").lines() {
        let f: Vec<&str> = l.split('|').collect();
        if f.len() < 8 {
            continue;
        }
        h.containers.push(ContainerHealth {
            name: f[0].trim_start_matches('/').to_string(),
            state: f[1].to_string(),
            health: Some(f[2].to_string()).filter(|s| !s.is_empty()),
            restarts: f[3].parse().unwrap_or(0),
            oom_killed: f[4] == "true",
            exit_code: f[5].parse().unwrap_or(0),
            started_at: Some(f[6].to_string()).filter(|s| !s.is_empty() && !s.starts_with("0001")),
            mem_limit: f[7].trim().parse().unwrap_or(0),
            ..Default::default()
        });
    }
    // "minecraft|123.45%|6.2GiB / 8GiB"
    for l in section(out, "STATS").lines() {
        let f: Vec<&str> = l.split('|').collect();
        if f.len() < 3 {
            continue;
        }
        if let Some(c) = h.containers.iter_mut().find(|c| c.name == f[0]) {
            c.cpu = f[1].trim_end_matches('%').parse::<f64>().ok().map(|v| v / f64::from(h.cores));
            c.mem_used = f[2].split('/').next().and_then(docker_size);
        }
    }
    h.errors_last_hour = section(out, "ERRS").trim().parse().unwrap_or(0);
    h.warnings_last_hour = section(out, "WARNS").trim().parse().unwrap_or(0);
    h.recent_errors = section(out, "LAST").lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect();

    // In plain words.
    let mut bad = false;
    let mut watch = false;
    for c in &h.containers {
        if c.state != "running" {
            if c.exit_code != 0 {
                bad = true;
                h.notes.push(format!("{} stopped with an error (code {}). Check the Logs tab.", c.name, c.exit_code));
            } else {
                watch = true;
                h.notes.push(format!("{} isn't running.", c.name));
            }
        }
        if c.state == "restarting" || c.restarts >= 3 {
            bad = true;
            h.notes.push(format!("{} keeps restarting ({} times). It's probably crashing on start; the Logs tab shows why.", c.name, c.restarts));
        }
        if c.oom_killed {
            bad = true;
            h.notes.push(format!("{} was stopped for using too much memory. Give it more (mem_limit) or make it do less.", c.name));
        }
        if c.health.as_deref() == Some("unhealthy") {
            bad = true;
            h.notes.push(format!("{}'s own health check is failing.", c.name));
        }
        if let (Some(used), limit) = (c.mem_used, c.mem_limit) {
            if limit > 0 && used as f64 > limit as f64 * 0.9 {
                watch = true;
                h.notes.push(format!("{} is using {}% of its memory limit. If it gets slow or crashes, raise the limit.", c.name, used * 100 / limit));
            }
        }
        if c.cpu.unwrap_or(0.0) > 80.0 {
            watch = true;
            h.notes.push(format!("{} is using most of the server's CPU right now, so everything may lag.", c.name));
        }
    }
    if h.host_total > 0 && h.host_available < h.host_total / 10 {
        watch = true;
        h.notes.push("The whole server is nearly out of memory. Stop something you don't use, or add RAM.".into());
    }
    if h.errors_last_hour >= 50 {
        watch = true;
        h.notes.push(format!("{} error lines in the last hour. Some apps log harmless errors, but have a look in the Logs tab.", h.errors_last_hour));
    }
    h.verdict = if bad { "bad" } else if watch { "watch" } else { "good" }.into();
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn health() {
        let out = "@@INSPECT@@\n/jellyfin|running|healthy|0|false|0|2026-12-11T09:30:38Z|0\n/db|restarting||5|true|137|2026-12-11T09:30:38Z|536870912\n@@STATS@@\njellyfin|200.00%|512MiB / 11.6GiB\ndb|1.5%|500MiB / 512MiB\n@@HOST@@\n4\n12000000000\n6000000000\n@@ERRS@@\n3\n@@WARNS@@\n7\n@@LAST@@\n[ERR] boom\n@@END@@\n";
        let h = parse_health(out);
        assert_eq!(h.cores, 4);
        assert_eq!(h.containers.len(), 2);
        let j = &h.containers[0];
        assert_eq!(j.name, "jellyfin");
        assert_eq!(j.health.as_deref(), Some("healthy"));
        assert_eq!(j.cpu, Some(50.0));
        assert_eq!(j.mem_used, Some(512 * 1024 * 1024));
        let d = &h.containers[1];
        assert!(d.oom_killed);
        assert_eq!(d.restarts, 5);
        assert_eq!(d.health, None);
        assert_eq!(h.errors_last_hour, 3);
        assert_eq!(h.recent_errors, vec!["[ERR] boom"]);
        assert_eq!(h.verdict, "bad");
        assert!(h.notes.iter().any(|n| n.contains("too much memory")));
        assert_eq!(docker_size("1.5GiB"), Some(1_610_612_736));
        assert_eq!(docker_size("0B"), Some(0));
    }
}
