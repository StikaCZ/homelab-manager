//! Server and container resource usage, gathered in one SSH round trip.

use serde::{Deserialize, Serialize};

use crate::ssh;

#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    host: HostStats,
    containers: Vec<ContainerStats>,
}

#[derive(Serialize, Debug, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct HostStats {
    /// Whole-machine CPU use over a half-second sample, 0–100.
    cpu_percent: f64,
    cpu_cores: u32,
    load1: f64,
    mem_total: u64,
    mem_used: u64,
    disk_total: u64,
    disk_used: u64,
    uptime_secs: u64,
}

#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ContainerStats {
    name: String,
    /// Docker's CPU %, where 100 = one full core.
    cpu_percent: f64,
    mem_used: u64,
}

/// One line of `docker stats --no-stream --format '{{json .}}'`.
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct StatsLine {
    name: String,
    #[serde(rename = "CPUPerc")]
    cpu_perc: String,
    mem_usage: String,
}

// Fixed, read-only script. Sections are separated by marker lines.
const SCRIPT: &str = "echo '##stat'; head -1 /proc/stat; sleep 0.5; head -1 /proc/stat; \
echo '##mem'; grep -E '^(MemTotal|MemAvailable):' /proc/meminfo; \
echo '##misc'; nproc; cut -d' ' -f1 /proc/loadavg; cut -d' ' -f1 /proc/uptime; \
echo '##disk'; df -B1 --output=size,used / | tail -1; \
echo '##docker'; docker stats --no-stream --format '{{json .}}'";

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn get_stats() -> Result<Stats, String> {
    let out = ssh::run_limited(SCRIPT.into(), 60).await?;
    Ok(parse(&out))
}

fn parse(out: &str) -> Stats {
    let mut host = HostStats::default();
    let mut containers = Vec::new();
    let mut section = "";
    let mut stat_lines: Vec<&str> = Vec::new();
    let mut misc: Vec<&str> = Vec::new();

    for line in out.lines() {
        if let Some(name) = line.strip_prefix("##") {
            section = name;
            continue;
        }
        match section {
            "stat" => stat_lines.push(line),
            "mem" => {
                // "MemTotal:       12195016 kB"
                let kb = line.split_whitespace().nth(1).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
                if line.starts_with("MemTotal") {
                    host.mem_total = kb * 1024;
                } else {
                    host.mem_used = host.mem_total.saturating_sub(kb * 1024);
                }
            }
            "misc" => misc.push(line.trim()),
            "disk" => {
                let mut it = line.split_whitespace().filter_map(|v| v.parse::<u64>().ok());
                host.disk_total = it.next().unwrap_or(0);
                host.disk_used = it.next().unwrap_or(0);
            }
            "docker" => {
                if let Ok(s) = serde_json::from_str::<StatsLine>(line) {
                    containers.push(ContainerStats {
                        name: s.name,
                        cpu_percent: s.cpu_perc.trim_end_matches('%').parse().unwrap_or(0.0),
                        mem_used: s.mem_usage.split('/').next().map(parse_size).unwrap_or(0),
                    });
                }
            }
            _ => {}
        }
    }

    if let [a, b] = stat_lines[..] {
        host.cpu_percent = cpu_between(a, b);
    }
    host.cpu_cores = misc.first().and_then(|v| v.parse().ok()).unwrap_or(0);
    host.load1 = misc.get(1).and_then(|v| v.parse().ok()).unwrap_or(0.0);
    host.uptime_secs = misc.get(2).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0) as u64;

    Stats { host, containers }
}

/// CPU busy % between two `cpu  user nice system idle iowait irq softirq steal` lines.
fn cpu_between(a: &str, b: &str) -> f64 {
    let nums = |l: &str| -> Vec<u64> { l.split_whitespace().skip(1).filter_map(|v| v.parse().ok()).collect() };
    let (a, b) = (nums(a), nums(b));
    if a.len() < 4 || b.len() < 4 {
        return 0.0;
    }
    let idle = |v: &[u64]| v[3] + v.get(4).copied().unwrap_or(0); // idle + iowait
    let total = |v: &[u64]| v.iter().take(8).sum::<u64>();
    let dt = total(&b[..]).saturating_sub(total(&a[..]));
    let di = idle(&b[..]).saturating_sub(idle(&a[..]));
    if dt == 0 {
        0.0
    } else {
        ((dt - di.min(dt)) as f64 / dt as f64 * 1000.0).round() / 10.0
    }
}

/// "412.5MiB" / "1.2GiB" / "800kB" -> bytes
fn parse_size(s: &str) -> u64 {
    let s = s.trim();
    let split = s.find(|c: char| c.is_ascii_alphabetic()).unwrap_or(s.len());
    let (num, unit) = s.split_at(split);
    let n: f64 = num.trim().parse().unwrap_or(0.0);
    let mult: f64 = match unit {
        "B" => 1.0,
        "kB" | "KB" => 1e3,
        "KiB" => 1024.0,
        "MB" => 1e6,
        "MiB" => 1024.0 * 1024.0,
        "GB" => 1e9,
        "GiB" => 1024.0 * 1024.0 * 1024.0,
        "TB" => 1e12,
        "TiB" => 1024f64.powi(4),
        _ => 1.0,
    };
    (n * mult) as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "##stat
cpu  1000 0 500 8000 100 0 0 0 0 0
cpu  1060 0 520 8100 120 0 0 0 0 0
##mem
MemTotal:       12000000 kB
MemAvailable:    8000000 kB
##misc
4
0.52
374400.25
##disk
478000000000 50000000000
##docker
{\"BlockIO\":\"0B / 0B\",\"CPUPerc\":\"2.35%\",\"Container\":\"abc\",\"ID\":\"abc\",\"MemPerc\":\"3.4%\",\"MemUsage\":\"412.5MiB / 11.44GiB\",\"Name\":\"jellyfin\",\"NetIO\":\"1kB / 2kB\",\"PIDs\":\"20\"}
not json
";

    #[test]
    fn parses_everything() {
        let s = parse(SAMPLE);
        // busy = (60+20) of total (60+20+100+20) = 80/200 = 40%
        assert_eq!(s.host.cpu_percent, 40.0);
        assert_eq!(s.host.cpu_cores, 4);
        assert_eq!(s.host.load1, 0.52);
        assert_eq!(s.host.mem_total, 12_000_000 * 1024);
        assert_eq!(s.host.mem_used, 4_000_000 * 1024);
        assert_eq!(s.host.disk_total, 478_000_000_000);
        assert_eq!(s.host.disk_used, 50_000_000_000);
        assert_eq!(s.host.uptime_secs, 374_400);
        assert_eq!(s.containers.len(), 1);
        assert_eq!(s.containers[0].name, "jellyfin");
        assert_eq!(s.containers[0].cpu_percent, 2.35);
        assert_eq!(s.containers[0].mem_used, (412.5 * 1024.0 * 1024.0) as u64);
    }

    #[test]
    fn sizes() {
        assert_eq!(parse_size("1.5GiB"), 1_610_612_736);
        assert_eq!(parse_size("800kB"), 800_000);
        assert_eq!(parse_size("0B"), 0);
    }
}
