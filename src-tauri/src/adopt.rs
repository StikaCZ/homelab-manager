//! "Servers you already have". Any Docker Compose server on the machine shows
//! up in the app by itself, wherever its folder is (Docker remembers the folder).
//! The ones that don't yet are stacks that have never been started, or were
//! taken down with `docker compose down`: this finds them, or takes a folder you
//! type, and creates their containers in place. Nothing is moved or copied.

use serde::{Deserialize, Serialize};

use crate::docker::{is_valid_id, safe_dir, sh_q};
use crate::ssh;

/// Prints a JSON list of compose folders that have no containers yet.
const SCAN: &str = r###"
import glob, json, os, re, subprocess
def sh(a):
    try:
        return subprocess.run(a, capture_output=True, text=True, timeout=60).stdout
    except Exception:
        return ""
HOME = os.path.expanduser("~")
NAMES = ("compose.yaml", "compose.yml", "docker-compose.yaml", "docker-compose.yml")
known_dirs, known_names = set(), set()
fmt = '{{.Label "com.docker.compose.project"}}\t{{.Label "com.docker.compose.project.working_dir"}}'
for line in sh(["docker", "ps", "-a", "--format", fmt]).splitlines():
    f = line.split("\t")
    if len(f) >= 2 and f[0]:
        known_names.add(f[0]); known_dirs.add(f[1])
out = []
pats = ["/opt/homelab/*/", "/opt/stacks/*/", "/opt/*/", "/srv/*/", HOME + "/*/", HOME + "/docker/*/", HOME + "/stacks/*/"]
for d in sorted(set(p for g in pats for p in glob.glob(g))):
    d = d.rstrip("/")
    if d in known_dirs or d in ("/opt/homelab/bin", "/opt/homelab/backups", "/opt/homelab/.trash"):
        continue
    for n in NAMES:
        p = os.path.join(d, n)
        if not os.path.isfile(p):
            continue
        try:
            text = open(p, errors="replace").read()
        except OSError:
            break
        if "homelab-manager" in text:
            break   # the web version of this app itself
        m = re.search(r"^name:\s*['\"]?([A-Za-z0-9_-]+)", text, re.M)
        proj = m.group(1).lower() if m else re.sub(r"[^a-z0-9_-]", "", os.path.basename(d).lower())
        problems = []
        if proj in known_names:
            problems.append("there's already a server called %s" % proj)
        out.append({"project": proj, "dir": d, "file": n, "problems": problems})
        break
out.sort(key=lambda c: (bool(c["problems"]), c["project"]))
print(json.dumps(out))
"###;

/// Creates the containers of the compose project in folder $D, without starting
/// them, and prints its project name. Nothing in the folder changes.
const ADD: &str = r###"
set -u
cd "$D" 2>/dev/null || { echo "There's no folder $D." >&2; exit 1; }
F=
for n in compose.yaml compose.yml docker-compose.yml docker-compose.yaml; do [ -f "$n" ] && { F=$n; break; }; done
[ -n "$F" ] || { echo "There's no compose file in $D (looked for compose.yaml, compose.yml, docker-compose.yml)." >&2; exit 1; }
grep -q 'homelab-manager' "$F" && { echo "That's this app itself." >&2; exit 1; }
NAME=$(docker compose -f "$F" config 2>/tmp/hm-add.log | sed -n 's/^name: *//p' | head -1)
[ -n "$NAME" ] || { tail -3 /tmp/hm-add.log >&2; echo "Docker couldn't read that compose file." >&2; exit 1; }
OTHER=$(docker ps -a --filter "label=com.docker.compose.project=$NAME" --format '{{.Label "com.docker.compose.project.working_dir"}}' | head -1)
if [ -n "$OTHER" ]; then
  [ "$OTHER" = "$D" ] && { echo "@@NAME@@$NAME"; echo "@@ALREADY@@"; exit 0; }
  echo "There's already a server called $NAME (in $OTHER). Give this one another name: add the line  name: something  at the top of its compose file." >&2; exit 1
fi
if [ "$START" = 1 ]; then
  docker compose -f "$F" up -d >/tmp/hm-add.log 2>&1 || { tail -3 /tmp/hm-add.log >&2; echo "It didn't start." >&2; exit 1; }
else
  docker compose -f "$F" up --no-start >/tmp/hm-add.log 2>&1 || { tail -3 /tmp/hm-add.log >&2; echo "Docker couldn't set it up." >&2; exit 1; }
fi
echo "@@NAME@@$NAME"
"###;

#[derive(Deserialize, Serialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Candidate {
    project: String,
    dir: String,
    file: String,
    /// Why it can't be added (empty = it can).
    problems: Vec<String>,
}

/// The app's own rules on top of what the server reported.
fn finish(mut c: Candidate) -> Candidate {
    if !is_valid_id(&c.project) || c.project.len() > 32 {
        c.problems.push(format!("its name ({}) has characters the app can't use; add a line like  name: {}  at the top of its compose file", c.project, "myserver"));
    } else if crate::catalog::RESERVED.contains(&c.project.as_str()) {
        c.problems.push(format!("\"{}\" is used by the app itself", c.project));
    }
    if !safe_dir(&c.dir) {
        c.problems.push("its folder name has unusual characters".into());
    }
    c
}

async fn scan() -> Result<Vec<Candidate>, String> {
    let out = ssh::run_with_input("python3 -".into(), SCAN.as_bytes().to_vec()).await?;
    let list: Vec<Candidate> = serde_json::from_str(out.trim().lines().last().unwrap_or("[]")).map_err(|_| format!("Unexpected answer: {}", out.trim()))?;
    Ok(list.into_iter().map(finish).collect())
}

/// Clean up a typed folder: trim, drop a trailing slash or a compose file name.
fn clean_dir(dir: &str) -> String {
    let mut d = dir.trim().trim_matches(|c| c == '"' || c == '\'').to_string();
    // Longest names first, so "docker-compose.yml" isn't cut as "compose.yml".
    for n in ["docker-compose.yaml", "docker-compose.yml", "compose.yaml", "compose.yml"] {
        if let Some(p) = d.strip_suffix(n) {
            d = p.to_string();
            break;
        }
    }
    while d.len() > 1 && d.ends_with('/') {
        d.pop();
    }
    d
}

async fn add_in_place(dir: &str, start: bool) -> Result<String, String> {
    let dir = clean_dir(dir);
    if dir.starts_with('~') {
        return Err("Type the full path, starting with / (for example /home/you/pihole). Tip: run pwd in that folder.".into());
    }
    if !safe_dir(&dir) || dir.matches('/').count() < 2 {
        return Err("That doesn't look like a folder path. Use the full path of the folder that has the compose file, like /home/you/pihole.".into());
    }
    let out = ssh::run_script(format!("D={}
START={}
{ADD}", sh_q(&dir), u8::from(start))).await?;
    let name = out.lines().find_map(|l| l.strip_prefix("@@NAME@@")).map(str::trim).unwrap_or_default().to_string();
    if !is_valid_id(&name) {
        return Err(format!("Docker calls it \"{name}\", which the app can't use. Add a line like  name: myserver  at the top of its compose file and try again."));
    }
    if out.contains("@@ALREADY@@") {
        return Ok(format!("{name} is already in the app."));
    }
    Ok(format!(
        "{name} added from {dir}{}. Its files stay where they are, and it gets backups, logs, updates and alerts like the others.",
        if start { " and started" } else { " (press Start when you want it running)" }
    ))
}

/// Compose folders on the server that the app can't see yet.
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn adopt_scan() -> Result<Vec<Candidate>, String> {
    scan().await
}

/// Add one the scan found, in its own folder.
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn adopt_run(project: String) -> Result<String, String> {
    // Look it up again on the server: never trust a folder path from the page.
    let c = scan().await?.into_iter().find(|c| c.project == project).ok_or("That server wasn't found any more. Look again.")?;
    if let Some(p) = c.problems.first() {
        return Err(format!("{} can't be added: {p}.", c.project));
    }
    add_in_place(&c.dir, false).await
}

/// Add the compose server in a folder you type (e.g. /home/you/pihole), where it is.
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn adopt_add(dir: String, start: bool) -> Result<String, String> {
    add_in_place(&dir, start).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_folders_are_cleaned() {
        assert_eq!(clean_dir(" /home/you/pihole/ "), "/home/you/pihole");
        assert_eq!(clean_dir("/home/you/pihole/compose.yaml"), "/home/you/pihole");
        assert_eq!(clean_dir("'/opt/stacks/n8n/docker-compose.yml'"), "/opt/stacks/n8n");
    }

    #[test]
    fn bad_names_are_problems() {
        let c = |p: &str, d: &str| finish(Candidate { project: p.into(), dir: d.into(), file: "compose.yaml".into(), problems: vec![] });
        assert!(!c("Bad Name", "/opt/stacks/x").problems.is_empty());
        assert!(!c("backups", "/opt/stacks/x").problems.is_empty());
        assert!(!c("n8n", "/opt/$(boom)").problems.is_empty());
        assert!(c("n8n", "/opt/stacks/n8n").problems.is_empty());
    }
}
