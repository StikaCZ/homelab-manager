//! Disk clean-up: what's using space on the server, and safe ways to free it.
//!
//! Only these can be deleted, and only exactly these:
//! - unused Docker images (`docker image prune -a`: images no container uses),
//! - the trash folder (/opt/homelab/.trash, where "Remove server" puts things),
//! - old folders you listed yourself in ~/.config/homelab-manager/leftovers.txt.
//!
//! Root-owned leftovers are removed through a throwaway alpine container (the
//! docker group already allows that), so no sudo password is needed.

use serde::Serialize;

use crate::ssh;

/// Old folders you want offered for clean-up: one per line in
/// ~/.config/homelab-manager/leftovers.txt as `path<TAB>what it is`.
/// Only exactly these can be deleted. Empty for most people.
fn leftovers() -> Vec<(String, String)> {
    let file = crate::settings::home().join(".config/homelab-manager/leftovers.txt");
    std::fs::read_to_string(file)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .map(|(p, w)| (p.trim().to_string(), w.trim().to_string()))
        .filter(|(p, _)| safe_leftover(p))
        .collect()
}

/// Absolute, at least two levels deep, and nothing a shell could misread.
fn safe_leftover(p: &str) -> bool {
    p.starts_with('/')
        && p.trim_end_matches('/').matches('/').count() >= 2
        && !p.contains("..")
        && p.chars().all(|c| c.is_ascii_alphanumeric() || "/._-".contains(c))
}

#[derive(Serialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct DiskReport {
    total: u64,
    used: u64,
    backups: Vec<(String, u64)>,
    trash: Vec<(String, u64)>,
    images_total: u64,
    images_reclaimable: u64,
    leftovers: Vec<Leftover>,
    /// Some folders took too long to measure; their sizes are left out.
    partial: bool,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Leftover {
    path: String,
    what: String,
    size: u64,
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn disk_report() -> Result<DiskReport, String> {
    let list = leftovers();
    let leftover_paths: String = list.iter().map(|(p, _)| p.as_str()).collect::<Vec<_>>().join(" ");
    // Everything is measured in ONE alpine container (root-owned folders too),
    // all folders at once, each with a time limit, so a huge folder can't make
    // the page hang. A folder that runs out of time is reported as "?".
    let out = ssh::run_script(format!(
        r#"
echo @@DF@@; df -B1 --output=size,used / | tail -1
timeout 25 docker run --rm -v /:/h:ro alpine:3 sh -c '
m() {{ s=$(timeout 20 du -sb "/h$2" 2>/dev/null | cut -f1); printf "%s\t%s\t%s\n" "$1" "$2" "${{s:-?}}"; }}
for d in /h/opt/homelab/backups/*/; do [ -d "$d" ] && m B "${{d#/h}}" & done
for d in /h/opt/homelab/.trash/*/; do [ -d "$d" ] && m T "${{d#/h}}" & done
for p in {leftover_paths}; do [ -e "/h$p" ] && m L "$p" & done
wait' > /tmp/hm-du.txt 2>/dev/null
echo @@BACKUPS@@; awk -F'\t' '$1=="B"{{n=$2; sub(/\/$/,"",n); sub(/.*\//,"",n); print n"\t"$3}}' /tmp/hm-du.txt
echo @@TRASH@@; awk -F'\t' '$1=="T"{{n=$2; sub(/\/$/,"",n); sub(/.*\//,"",n); print n"\t"$3}}' /tmp/hm-du.txt
echo @@LEFT@@; awk -F'\t' '$1=="L"{{print $2"\t"$3}}' /tmp/hm-du.txt
rm -f /tmp/hm-du.txt
echo @@IMAGES@@; timeout 20 docker system df --format '{{{{.Type}}}}\t{{{{.Size}}}}\t{{{{.Reclaimable}}}}' 2>/dev/null | grep '^Images'
true
"#
    ))
    .await?;
    Ok(parse_report(&out, &list))
}

fn section<'a>(out: &'a str, name: &str) -> &'a str {
    let m = format!("@@{name}@@");
    let Some(i) = out.find(&m) else { return "" };
    let rest = &out[i + m.len()..];
    &rest[..rest.find("\n@@").unwrap_or(rest.len())]
}

fn pairs(text: &str) -> Vec<(String, u64)> {
    text.lines()
        .filter_map(|l| l.split_once('\t'))
        .map(|(a, b)| (a.to_string(), b.trim().parse().unwrap_or(0)))
        .collect()
}

/// "12.3GB" / "512MB (41%)" -> bytes
fn human_to_bytes(s: &str) -> u64 {
    let s = s.split_whitespace().next().unwrap_or("");
    let i = s.find(|c: char| c.is_ascii_alphabetic()).unwrap_or(s.len());
    let n: f64 = s[..i].parse().unwrap_or(0.0);
    let mult = match &s[i..] {
        "kB" | "KB" => 1e3,
        "MB" => 1e6,
        "GB" => 1e9,
        "TB" => 1e12,
        _ => 1.0,
    };
    (n * mult).round() as u64
}

fn parse_report(out: &str, list: &[(String, String)]) -> DiskReport {
    let mut r = DiskReport::default();
    let mut df = section(out, "DF").split_whitespace().filter_map(|v| v.parse::<u64>().ok());
    r.total = df.next().unwrap_or(0);
    r.used = df.next().unwrap_or(0);
    r.partial = out.lines().any(|l| l.ends_with("\t?"));
    r.backups = pairs(section(out, "BACKUPS"));
    r.trash = pairs(section(out, "TRASH"));
    if let Some(line) = section(out, "IMAGES").lines().find(|l| l.starts_with("Images")) {
        let f: Vec<&str> = line.split('\t').collect();
        r.images_total = f.get(1).map(|v| human_to_bytes(v)).unwrap_or(0);
        r.images_reclaimable = f.get(2).map(|v| human_to_bytes(v)).unwrap_or(0);
    }
    r.leftovers = pairs(section(out, "LEFT"))
        .into_iter()
        .filter_map(|(path, size)| {
            list.iter().find(|(p, _)| *p == path).map(|(p, what)| Leftover { path: p.clone(), what: what.clone(), size })
        })
        .collect();
    r
}

/// what: "images" | "trash" | a path from the leftovers file
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn disk_clean(what: String) -> Result<String, String> {
    match what.as_str() {
        "images" => {
            let out = ssh::run("docker image prune -a -f 2>&1 | tail -1".into()).await?;
            Ok(format!("Removed unused Docker images. {}", out.trim()))
        }
        "trash" => {
            ssh::run("[ -d /opt/homelab/.trash ] && docker run --rm -v /opt/homelab/.trash:/t alpine:3 sh -c 'rm -rf /t/* /t/.[!.]* 2>/dev/null; true'; true".into()).await?;
            Ok("Emptied the trash.".into())
        }
        path => {
            let list = leftovers();
            let (p, _) = list.iter().find(|(p, _)| p == path).ok_or("That folder isn't on the list of leftovers.")?;
            // Mount the parent and remove the one entry inside it.
            let (parent, name) = p.rsplit_once('/').ok_or("Bad path.")?;
            let parent = if parent.is_empty() { "/" } else { parent };
            ssh::run(format!(
                "[ -e '{p}' ] || {{ echo 'Already gone.'; exit 0; }}; docker run --rm -v '{parent}':/p alpine:3 rm -rf '/p/{name}' && echo removed"
            ))
            .await?;
            Ok(format!("Deleted {p}."))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report() {
        let out = "@@DF@@\n478000000000 52000000000\n@@BACKUPS@@\nminecraft\t3000000000\nn8n\t5000000\n@@TRASH@@\n@@IMAGES@@\nImages\t12.3GB\t4.1GB (33%)\n@@LEFT@@\n/srv/old-server\t700000000\n/etc\t5\n/path/to\t?\n";
        let list = vec![("/srv/old-server".to_string(), "Old server".to_string()), ("/path/to".to_string(), "Placeholder folder".to_string())];
        let r = parse_report(out, &list);
        assert_eq!(r.total, 478_000_000_000);
        assert_eq!(r.backups.len(), 2);
        assert_eq!(r.images_total, 12_300_000_000);
        assert_eq!(r.images_reclaimable, 4_100_000_000);
        assert_eq!(r.leftovers.len(), 2, "only listed leftovers are reported");
        assert!(r.partial);
    }

    #[test]
    fn leftover_paths_are_checked() {
        assert!(safe_leftover("/srv/old-server"));
        assert!(safe_leftover("/path/to"));
        assert!(!safe_leftover("/etc"));
        assert!(!safe_leftover("/home/x/../.."));
        assert!(!safe_leftover("/home/x/it's"));
        assert!(!safe_leftover("relative/path"));
    }
}
