//! Health check: a quick look for problems, shown at the top of the Servers page.
//!
//! Read-only. Looks at disk and memory, every container in /opt/homelab
//! (crashes, restart loops, out-of-memory kills), nightly backups (failed or
//! too old), and whether alerts and nightly backups are switched on.

use serde::Serialize;

use crate::ssh;

#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Issue {
    /// bad | warn | info
    level: String,
    /// disk | memory | crash | backup | alerts | reboot
    kind: String,
    /// The server it's about (stack id), if any.
    target: Option<String>,
    title: String,
    detail: String,
}

const SCRIPT: &str = r#"
say() { printf '%s\t%s\t%s\t%s\t%s\n' "$1" "$2" "$3" "$4" "$5"; }

pct=$(df --output=pcent / | tail -1 | tr -dc 0-9)
free=$(df -h --output=avail / | tail -1 | tr -d ' ')
if [ "$pct" -ge 95 ]; then say bad disk - "Disk ${pct}% full" "Only $free left. Servers can crash or corrupt saves when it's full."
elif [ "$pct" -ge 85 ]; then say warn disk - "Disk ${pct}% full" "$free left. Clearing old Docker images or the trash usually helps."; fi

tot=$(awk '/^MemTotal/{print $2}' /proc/meminfo); av=$(awk '/^MemAvailable/{print $2}' /proc/meminfo)
used=$(( (tot - av) * 100 / tot ))
[ "$used" -ge 92 ] && say warn memory - "Memory ${used}% used" "Stop a game server nobody is playing on, or new ones may fail to start."

for dir in /opt/homelab/*/; do
  [ -f "$dir/compose.yaml" ] || continue
  id=$(basename "$dir")
  for c in $(docker compose -f "$dir/compose.yaml" ps -a -q 2>/dev/null); do
    read -r name status code oom restarts <<<"$(docker inspect -f '{{.Name}} {{.State.Status}} {{.State.ExitCode}} {{.State.OOMKilled}} {{.RestartCount}}' "$c" | sed 's#^/##')"
    if [ "$status" = restarting ]; then say bad crash "$id" "$name keeps crashing" "It's stuck restarting over and over. Its logs show why."
    elif [ "$oom" = true ]; then say bad crash "$id" "$name ran out of memory" "It was stopped because it used more memory than allowed."
    elif [ "$status" = exited ] && ! echo " 0 130 137 143 " | grep -q " $code "; then say bad crash "$id" "$name crashed" "It stopped with error code $code. Its logs show why."
    elif [ "$status" = running ] && [ "${restarts:-0}" -ge 3 ]; then say warn crash "$id" "$name has restarted $restarts times" "It crashed and came back on its own. Worth a look at its logs."
    fi
  done
done

nightly=0; crontab -l 2>/dev/null | grep -qF '# homelab-manager nightly backup' && nightly=1
L=/opt/homelab/backups/nightly.log
if [ "$nightly" = 1 ]; then
  if [ -f "$L" ]; then
    awk '/^=== /{delete f} /^FAIL/{f[$2]=1} END{for (k in f) print k}' "$L" | while read -r s; do
      say bad backup "$s" "Last night's backup of $s failed" "Open Backups to see why, or make one by hand."
    done
  fi
  for d in /opt/homelab/backups/*/; do
    s=$(basename "$d"); [ "$s" = premigration ] && continue
    [ -f "/opt/homelab/$s/compose.yaml" ] || continue
    newest=$(find "$d" -maxdepth 1 -name '*.tar.gz' -printf '%T@\n' 2>/dev/null | sort -n | tail -1 | cut -d. -f1)
    [ -n "$newest" ] && [ $(( $(date +%s) - newest )) -gt 259200 ] && say warn backup "$s" "No backup of $s for $(( ($(date +%s) - newest) / 86400 )) days" "Nightly backups are on, but this one hasn't been saved lately."
  done
else
  say info backup - "Nightly backups are off" "Turn them on in Backups so a crash or bad update never costs you a world."
fi

crontab -l 2>/dev/null | grep -qF '# homelab-manager alerts' || say info alerts - "Phone alerts are off" "Turn them on to hear about crashes and a full disk even when this app is closed."
[ -f /var/run/reboot-required ] && say info reboot - "The server wants a restart" "Updates were installed that only take effect after a reboot."
true
"#;

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn health_check() -> Result<Vec<Issue>, String> {
    let out = ssh::run_script(SCRIPT.to_string()).await?;
    Ok(parse(&out))
}

fn parse(out: &str) -> Vec<Issue> {
    let rank = |l: &str| match l {
        "bad" => 0,
        "warn" => 1,
        _ => 2,
    };
    let mut v: Vec<Issue> = out
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.splitn(5, '\t').collect();
            if f.len() != 5 || !["bad", "warn", "info"].contains(&f[0]) {
                return None;
            }
            Some(Issue {
                level: f[0].into(),
                kind: f[1].into(),
                target: (f[2] != "-" && !f[2].is_empty()).then(|| f[2].to_string()),
                title: f[3].into(),
                detail: f[4].into(),
            })
        })
        .collect();
    v.sort_by_key(|i| rank(&i.level));
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_sorts() {
        let out = "info\talerts\t-\tPhone alerts are off\tTurn them on\nbad\tcrash\trust\trust crashed\tcode 1\njunk line\nwarn\tdisk\t-\tDisk 88% full\t50G left\n";
        let v = parse(out);
        assert_eq!(v.len(), 3);
        assert_eq!(v[0].level, "bad");
        assert_eq!(v[0].target.as_deref(), Some("rust"));
        assert_eq!(v[1].kind, "disk");
        assert_eq!(v[2].target, None);
    }
}
