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
    /// How many backup files each server has.
    backup_counts: Vec<(String, u64)>,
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

/// Measures what uses space. Folder sizes are remembered on the server
/// (~/.cache/homelab-manager/du-sizes) and only folders that changed since are
/// measured again, in ONE alpine container (root-owned folders too), all at once,
/// each with a time limit. The Docker images check runs at the same time.
/// A folder that runs out of time is reported as "?".
const REPORT: &str = r#"
CACHE="$HOME/.cache/homelab-manager/du-sizes"
mkdir -p "${CACHE%/*}" 2>/dev/null; touch "$CACHE" 2>/dev/null
T=$(mktemp -d)
( timeout 20 docker system df --format '{{.Type}}\t{{.Size}}\t{{.Reclaimable}}' 2>/dev/null | grep '^Images' > "$T/images" ) &
echo @@DF@@; df -B1 --output=size,used / | tail -1
now=$(date +%s)
: > "$T/sizes"; : > "$T/keys"; todo=""
add() {
  key=$(stat -c %Y "$2" "$2"/* 2>/dev/null | sort -n | tail -1)
  [ -n "$key" ] || key=0
  printf '%s\t%s\n' "$2" "$key" >> "$T/keys"
  hit=""
  [ $((now - key)) -gt 120 ] && hit=$(awk -F'\t' -v p="$2" -v k="$key" '$1==p && $2==k {print $3; exit}' "$CACHE" 2>/dev/null)
  if [ -n "$hit" ]; then printf '%s\t%s\t%s\n' "$1" "$2" "$hit" >> "$T/sizes"; else todo="$todo $1:$2"; fi
}
for d in /opt/homelab/backups/*/; do [ -d "$d" ] && add B "${d%/}"; done
for d in /opt/homelab/.trash/*/; do [ -d "$d" ] && add T "${d%/}"; done
for p in __LEFTOVERS__; do [ -e "$p" ] && add L "$p"; done
if [ -n "$todo" ]; then
  timeout 25 docker run --rm -v /:/h:ro alpine:3 sh -c '
for kp in "$@"; do k=${kp%%:*}; p=${kp#*:}; ( s=$(timeout 20 du -sb "/h$p" 2>/dev/null | cut -f1); printf "%s\t%s\t%s\n" "$k" "$p" "${s:-?}" ) & done; wait' sh $todo >> "$T/sizes" 2>/dev/null
fi
wait
echo @@BACKUPS@@; awk -F'\t' '$1=="B"{n=$2; sub(/.*\//,"",n); print n"\t"$3}' "$T/sizes"
echo @@BCOUNT@@; for d in /opt/homelab/backups/*/; do [ -d "$d" ] && printf '%s\t%s\n' "$(basename "$d")" "$(ls -1 "$d" 2>/dev/null | grep -c '\.tar\.gz$')"; done
echo @@TRASH@@; awk -F'\t' '$1=="T"{n=$2; sub(/.*\//,"",n); print n"\t"$3}' "$T/sizes"
echo @@LEFT@@; awk -F'\t' '$1=="L"{print $2"\t"$3}' "$T/sizes"
echo @@IMAGES@@; cat "$T/images" 2>/dev/null
# Remember real sizes of folders that stopped changing, for next time.
awk -F'\t' -v now="$now" 'NR==FNR{k[$1]=$2; next} $3 ~ /^[0-9]+$/ && ($2 in k) && now - k[$2] > 120 {print $2"\t"k[$2]"\t"$3}' "$T/keys" "$T/sizes" > "$CACHE.new" 2>/dev/null && mv -f "$CACHE.new" "$CACHE"
rm -rf "$T"
true
"#;

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn disk_report() -> Result<DiskReport, String> {
    let list = leftovers();
    let leftover_paths: String = list.iter().map(|(p, _)| p.as_str()).collect::<Vec<_>>().join(" ");
    let out = ssh::run_script(REPORT.replace("__LEFTOVERS__", &leftover_paths)).await?;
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
    r.backup_counts = pairs(section(out, "BCOUNT"));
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

/// what: "images" | "trash" | "backups:<server>" (keep only its newest backup) | a path from the leftovers file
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
        b if b.starts_with("backups:") => {
            let name = &b["backups:".len()..];
            if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.') || name.starts_with('.') {
                return Err("Bad server name.".into());
            }
            // Keep the newest real backup (a safety copy made before a restore only if there's nothing else).
            let out = ssh::run(format!(
                r#"d=/opt/homelab/backups/{name}; [ -d "$d" ] || {{ echo 'No backups for that server.' >&2; exit 1; }}
docker run --rm -v "$d":/b alpine:3 sh -c '
cd /b || exit 1
keep=$(ls -1t *.tar.gz 2>/dev/null | grep -v before-restore | head -1)
[ -n "$keep" ] || keep=$(ls -1t *.tar.gz 2>/dev/null | head -1)
[ -n "$keep" ] || {{ echo "0 0 -"; exit 0; }}
n=0; freed=0
for f in *.tar.gz; do [ "$f" = "$keep" ] && continue; s=$(stat -c %s "$f"); rm -f -- "$f" && n=$((n+1)) && freed=$((freed+s)); done
echo "$n $freed $keep"'"#
            ))
            .await?;
            let f: Vec<&str> = out.split_whitespace().collect();
            let (n, freed, keep) = (f.first().copied().unwrap_or("0"), f.get(1).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0), f.get(2).copied().unwrap_or("-"));
            crate::activity::log(name, &format!("Deleted {n} old backups (kept {keep})")).await;
            Ok(if n == "0" {
                format!("{name} only has one backup, so there was nothing to delete.")
            } else {
                format!("Deleted {n} old {name} backups and freed {:.1} GB. Kept the newest: {keep}.", freed as f64 / 1e9)
            })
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
        let out = "@@DF@@\n478000000000 52000000000\n@@BACKUPS@@\nminecraft\t3000000000\nn8n\t5000000\n@@BCOUNT@@\nminecraft\t7\nn8n\t1\n@@TRASH@@\n@@IMAGES@@\nImages\t12.3GB\t4.1GB (33%)\n@@LEFT@@\n/srv/old-server\t700000000\n/etc\t5\n/path/to\t?\n";
        let list = vec![("/srv/old-server".to_string(), "Old server".to_string()), ("/path/to".to_string(), "Placeholder folder".to_string())];
        let r = parse_report(out, &list);
        assert_eq!(r.total, 478_000_000_000);
        assert_eq!(r.backups.len(), 2);
        assert_eq!(r.backup_counts, vec![("minecraft".to_string(), 7), ("n8n".to_string(), 1)]);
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
