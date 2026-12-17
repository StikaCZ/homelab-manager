//! Updates and backups for a stack in /opt/homelab.
//!
//! Backups go to /opt/homelab/backups/<id>/<id>-<date>.tar.gz and the 7 newest
//! are kept. The service is stopped while the archive is written (so game
//! worlds and databases are consistent), then started again if it was running.
//! The archive is made by a throwaway `alpine` container with `--volumes-from`,
//! so it can read every data folder and Docker volume of the service, even
//! root-owned ones, without the app needing sudo.

use serde::Serialize;

use crate::docker::{is_valid_id, stack_containers};
use crate::ssh;

pub(crate) const KEEP: usize = 7;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateResult {
    /// false = already on the newest image, nothing was restarted.
    updated: bool,
}

#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Backup {
    file: String,
    size: u64,
    /// Unix seconds.
    created: u64,
}

const UPDATE_SCRIPT: &str = r#"
set -u
ID=__ID__
__HM_SH__
D=$(hm_dir "$ID")
before=$(dc images -q 2>/dev/null | sort | tr '\n' ' ')
dc pull -q || exit 1
dc up -d >/dev/null 2>/tmp/hm-up.err || { tail -3 /tmp/hm-up.err >&2; exit 1; }
after=$(dc images -q 2>/dev/null | sort | tr '\n' ' ')
if [ "$before" = "$after" ]; then echo same; else echo updated; fi
"#;

// Shared by backup and restore. What gets archived: the paths in the optional
// `homelab.backup` label, or else every mount of the service except caches.
pub(crate) const COMMON: &str = r#"
set -u
ID=__ID__
NAMES="__NAMES__"
__HM_SH__
D=$(hm_dir "$ID")
DEST=/opt/homelab/backups/$ID
PATHS=""; SKIP=0
for n in $NAMES; do
  custom=$(docker inspect -f '{{index .Config.Labels "homelab.backup"}}' "$n" 2>/dev/null)
  if [ "$custom" = "skip" ]; then
    SKIP=1
  elif [ -n "$custom" ] && [ "$custom" != "<no value>" ]; then
    PATHS="$PATHS $custom"
  else
    PATHS="$PATHS $(docker inspect -f '{{range .Mounts}}{{if .RW}}{{.Destination}} {{end}}{{end}}' "$n" | tr ' ' '\n' | grep -vi cache | grep -v -e docker.sock -e '^/proc' -e '^/sys' -e '^/dev' -e '^/etc/localtime' -e '^/run' | tr '\n' ' ')"
  fi
done
VF=""; for n in $NAMES; do VF="$VF --volumes-from $n"; done
if [ -z "$(echo $PATHS)" ]; then
  [ "$SKIP" = 1 ] && { echo "skipped (this service keeps its own backups)"; exit 0; }
  # No data folders (e.g. playit.gg: everything is in compose.yaml and .env):
  # back up the server's own folder instead.
  [ -n "$D" ] && [ -d "$D" ] && [ "$D" != "/" ] || { echo "Nothing to back up: this service has no data folders." >&2; exit 1; }
  PATHS="$D"; VF="-v $D:$D"
fi
RUNNING=$(dc ps -q --status running | wc -l)
"#;

pub(crate) const BACKUP_SCRIPT: &str = r#"
mkdir -p "$DEST" || exit 1
FILE="$ID-$(date +%Y%m%d-%H%M%S).tar.gz"
[ "$RUNNING" -gt 0 ] && dc stop >/dev/null 2>&1
# Caches the game rebuilds by itself are left out (Distant Horizons' far view, live map pictures).
docker run --rm $VF -v "$DEST":/backup alpine:3 tar czf "/backup/$FILE" --exclude='*/DistantHorizons.sqlite*' --exclude='*/squaremap/web/tiles' $PATHS 2>/tmp/hm-backup.err
RC=$?
[ "$RUNNING" -gt 0 ] && dc start >/dev/null 2>&1
if [ $RC -ne 0 ]; then
  grep -v 'Removing leading' /tmp/hm-backup.err | tail -3 >&2
  docker run --rm -v "$DEST":/backup alpine:3 rm -f "/backup/$FILE"
  exit $RC
fi
docker run --rm -v "$DEST":/backup alpine:3 sh -c 'cd /backup && ls -1t *.tar.gz | grep -v before-restore | tail -n +__KEEP_PLUS_ONE__ | xargs -r rm -f'
echo "$FILE"
"#;

// Restore = stop, safety copy of the current data, empty the backed-up folders,
// unpack the backup, start again. If unpacking fails, the safety copy is put back.
const RESTORE_SCRIPT: &str = r#"
FILE="__FILE__"
[ -f "$DEST/$FILE" ] || { echo "Backup $FILE wasn't found on the server." >&2; exit 1; }
[ "$RUNNING" -gt 0 ] && dc stop >/dev/null 2>&1
start_again() { [ "$RUNNING" -gt 0 ] && dc start >/dev/null 2>&1; true; }

# Safety copy of the current data (only the newest one is kept).
SAFETY="$ID-before-restore-$(date +%Y%m%d-%H%M%S).tar.gz"
docker run --rm -e KEEP="$FILE" -v "$DEST":/backup alpine:3 sh -c \
  'for f in /backup/*-before-restore-*.tar.gz; do [ -e "$f" ] && [ "${f##*/}" != "$KEEP" ] && rm -f "$f"; done; true'
if ! docker run --rm $VF -v "$DEST":/backup alpine:3 tar czf "/backup/$SAFETY" --exclude='*/DistantHorizons.sqlite*' --exclude='*/squaremap/web/tiles' $PATHS 2>/tmp/hm-restore.err; then
  start_again
  echo "Couldn't make a safety copy of the current data, so nothing was restored." >&2
  grep -v 'Removing leading' /tmp/hm-restore.err | tail -2 >&2
  exit 1
fi

HELPER='
restore() {
  tar tzf "/backup/$1" > /tmp/list || return 1
  for P in $PATHS; do
    [ -z "$P" ] || [ "$P" = "/" ] && continue
    rel=${P#/}
    if grep -q -e "^$rel/" -e "^$rel\$" /tmp/list; then
      if [ -d "$P" ]; then find "$P" -mindepth 1 -maxdepth 1 -exec rm -rf {} + || return 1
      else rm -f "$P"; fi
    fi
  done
  tar xzf "/backup/$1" -C / || return 1
}
if restore "$FILE"; then exit 0; fi
restore "$SAFETY" && exit 3
exit 4
'
docker run --rm $VF -e PATHS="$PATHS" -e FILE="$FILE" -e SAFETY="$SAFETY" -v "$DEST":/backup:ro alpine:3 sh -c "$HELPER" 2>/tmp/hm-restore.err
RC=$?
start_again
case $RC in
  0) echo restored ;;
  3) echo "The restore failed, so the data from just before was put back. Nothing changed." >&2; exit 1 ;;
  *) echo "The restore failed, and putting the previous data back failed too. A safety copy is on the server: $DEST/$SAFETY" >&2
     tail -2 /tmp/hm-restore.err >&2; exit 1 ;;
esac
"#;

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn update_service(id: String) -> Result<UpdateResult, String> {
    // For the activity log (Logs tab → What the app did).
    let log_svc = id.clone();
    let log_note = "Updated to the newest version".to_string();
    let r = update_service_inner(id).await;
    if r.is_ok() {
        crate::activity::log(&log_svc, &log_note).await;
    }
    r
}

async fn update_service_inner(id: String) -> Result<UpdateResult, String> {
    stack_containers(&id).await?;
    let out = ssh::run_script(UPDATE_SCRIPT.replace("__ID__", &id).replace("__HM_SH__", crate::docker::HM_SH)).await?;
    Ok(UpdateResult { updated: out.trim().ends_with("updated") })
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn backup_service(id: String) -> Result<String, String> {
    // For the activity log (Logs tab → What the app did).
    let log_svc = id.clone();
    let log_note = "Made a backup".to_string();
    let r = backup_service_inner(id).await;
    if r.is_ok() {
        crate::activity::log(&log_svc, &log_note).await;
    }
    r
}

async fn backup_service_inner(id: String) -> Result<String, String> {
    let names = stack_containers(&id).await?;
    let script = [COMMON, BACKUP_SCRIPT]
        .concat()
        .replace("__HM_SH__", crate::docker::HM_SH)
        .replace("__ID__", &id)
        .replace("__NAMES__", &names.join(" "))
        .replace("__KEEP_PLUS_ONE__", &(KEEP + 1).to_string());
    let out = ssh::run_script(script).await?;
    Ok(out.trim().lines().last().unwrap_or("").to_string())
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn restore_backup(id: String, file: String) -> Result<(), String> {
    // For the activity log (Logs tab → What the app did).
    let log_svc = id.clone();
    let log_note = format!("Restored backup {file}");
    let r = restore_backup_inner(id, file).await;
    if r.is_ok() {
        crate::activity::log(&log_svc, &log_note).await;
    }
    r
}

async fn restore_backup_inner(id: String, file: String) -> Result<(), String> {
    if !is_valid_backup_name(&id, &file) {
        return Err(format!("'{file}' isn't a backup of {id}."));
    }
    let names = stack_containers(&id).await?;
    let script = [COMMON, RESTORE_SCRIPT]
        .concat()
        .replace("__HM_SH__", crate::docker::HM_SH)
        .replace("__ID__", &id)
        .replace("__NAMES__", &names.join(" "))
        .replace("__FILE__", &file);
    ssh::run_script(script).await.map(|_| ())
}

/// "<id>-20261203-180731.tar.gz" or "<id>-before-restore-20261203-180731.tar.gz"
fn is_valid_backup_name(id: &str, file: &str) -> bool {
    let Some(rest) = file.strip_prefix(&format!("{id}-")) else { return false };
    let Some(stamp) = rest.strip_suffix(".tar.gz") else { return false };
    let stamp = stamp.strip_prefix("before-restore-").unwrap_or(stamp);
    stamp.len() == 15
        && stamp.chars().enumerate().all(|(i, c)| if i == 8 { c == '-' } else { c.is_ascii_digit() })
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn list_backups(id: String) -> Result<Vec<Backup>, String> {
    if !is_valid_id(&id) {
        return Err(format!("'{id}' isn't a valid service name."));
    }
    let out = ssh::run(format!(
        "find /opt/homelab/backups/{id} -maxdepth 1 -name '*.tar.gz' -printf '%f\\t%s\\t%T@\\n' 2>/dev/null || true"
    ))
    .await?;
    Ok(parse_backups(&out))
}

fn parse_backups(out: &str) -> Vec<Backup> {
    let mut list: Vec<Backup> = out
        .lines()
        .filter_map(|l| {
            let mut it = l.split('\t');
            let file = it.next()?.to_string();
            let size = it.next()?.parse().ok()?;
            let created = it.next()?.parse::<f64>().ok()? as u64;
            Some(Backup { file, size, created })
        })
        .collect();
    list.sort_by(|a, b| b.created.cmp(&a.created));
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_sorts_backups() {
        let out = "n8n-20261201-100000.tar.gz\t1048576\t1796200000.5\nn8n-20261203-100000.tar.gz\t2097152\t1796370000.1\njunk\n";
        let b = parse_backups(out);
        assert_eq!(b.len(), 2);
        assert_eq!(b[0].file, "n8n-20261203-100000.tar.gz");
        assert_eq!(b[0].size, 2_097_152);
        assert_eq!(b[1].created, 1_796_200_000);
    }

    #[test]
    fn backup_names() {
        assert!(is_valid_backup_name("n8n", "n8n-20261203-180731.tar.gz"));
        assert!(is_valid_backup_name("n8n", "n8n-before-restore-20261203-180731.tar.gz"));
        assert!(!is_valid_backup_name("n8n", "jellyfin-20261203-180731.tar.gz"));
        assert!(!is_valid_backup_name("n8n", "n8n-20261203-180731.tar.gz; rm -rf /"));
        assert!(!is_valid_backup_name("n8n", "n8n-../../etc.tar.gz"));
        assert!(!is_valid_backup_name("n8n", "n8n-2026120-1807311.tar.gz"));
    }

    #[test]
    fn scripts_have_no_leftover_placeholders() {
        let h = crate::docker::HM_SH;
        let s = [COMMON, BACKUP_SCRIPT].concat().replace("__HM_SH__", h).replace("__ID__", "n8n").replace("__NAMES__", "n8n").replace("__KEEP_PLUS_ONE__", "8");
        assert!(!s.contains("__"));
        let r = [COMMON, RESTORE_SCRIPT].concat().replace("__HM_SH__", h).replace("__ID__", "n8n").replace("__NAMES__", "n8n").replace("__FILE__", "n8n-20261203-180731.tar.gz");
        assert!(!r.contains("__"));
        assert!(!UPDATE_SCRIPT.replace("__ID__", "n8n").replace("__HM_SH__", h).contains("__"));
    }
}
