//! "Servers you already have": find compose stacks that live outside
//! /opt/homelab (Dockge's /opt/stacks, folders in your home, …) and move them in,
//! so the app manages them like the rest.
//!
//! Moving keeps everything: the folder goes as a whole (so ./data comes along),
//! full paths like /mnt/media stay where they are, and the compose project name
//! stays the same (so named Docker volumes keep their data). Folders the app
//! can't move without sudo get a command for you to run instead.

use serde::{Deserialize, Serialize};

use crate::docker::is_valid_id;
use crate::ssh;

/// Prints a JSON list of candidates.
const SCAN: &str = r###"
import glob, json, os, re, subprocess
def sh(a):
    try:
        return subprocess.run(a, capture_output=True, text=True, timeout=60).stdout
    except Exception:
        return ""
ROOT = "/opt/homelab"
HOME = os.path.expanduser("~")
NAMES = ("compose.yaml", "compose.yml", "docker-compose.yaml", "docker-compose.yml")
found = {}   # dir -> candidate

fmt = '{{.Label "com.docker.compose.project"}}\t{{.Label "com.docker.compose.project.working_dir"}}\t{{.Label "com.docker.compose.project.config_files"}}\t{{.State}}\t{{.Image}}\t{{.Names}}'
for line in sh(["docker", "ps", "-a", "--format", fmt]).splitlines():
    f = line.split("\t")
    if len(f) < 6 or not f[0] or not f[1]:
        continue
    c = found.setdefault(f[1], {"project": f[0], "dir": f[1], "files": f[2], "running": 0, "containers": [], "images": []})
    if f[0] != c["project"]:
        c["shared"] = True
    if f[3] == "running":
        c["running"] += 1
    c["containers"].append(f[5])
    c["images"].append(f[4])

# Stacks that are stopped and have no containers: look for compose files.
for d in sorted(set(glob.glob("/opt/stacks/*/") + glob.glob("/opt/*/") + glob.glob(HOME + "/*/") + glob.glob(HOME + "/docker/*/"))):
    d = d.rstrip("/")
    if d in found or d.startswith(ROOT):
        continue
    for n in NAMES:
        p = os.path.join(d, n)
        if os.path.isfile(p):
            try:
                m = re.search(r"^name:\s*['\"]?([A-Za-z0-9_-]+)", open(p, errors="replace").read(), re.M)
            except OSError:
                m = None
            proj = m.group(1).lower() if m else re.sub(r"[^a-z0-9_-]", "", os.path.basename(d).lower())
            found[d] = {"project": proj, "dir": d, "files": p, "running": 0, "containers": [], "images": []}
            break

out = []
for d, c in found.items():
    if d == ROOT or d.startswith(ROOT + "/") or not os.path.isdir(d):
        continue
    if any("homelab-manager" in i for i in c["images"]):
        continue   # the web version of this app: never move ourselves
    problems = []
    files = [x for x in c["files"].split(",") if x]
    file = os.path.basename(files[0]) if files else ""
    if len(files) > 1:
        problems.append("it uses several compose files")
    elif files and os.path.dirname(files[0]) != d:
        problems.append("its compose file is in a different folder")
    elif file not in NAMES:
        problems.append("its compose file has an unusual name (%s)" % file)
    if d in ("/", HOME, "/opt", "/opt/stacks", "/root", "/home", "/srv") or d.count("/") < 2:
        problems.append("its compose file isn't in a folder of its own (%s)" % d)
    if c.get("shared"):
        problems.append("it shares its folder with another server")
    if os.path.exists(os.path.join(ROOT, c["project"])):
        problems.append("there's already a server called %s" % c["project"])
    try:
        if file and re.search(r"(^|[\s'\"=:])\.\./", open(os.path.join(d, file), errors="replace").read()):
            problems.append("it uses folders outside its own (../), which would break when moved")
    except OSError:
        problems.append("its compose file can't be read")
    parent = os.path.dirname(d)
    same_disk = os.path.isdir(ROOT) and os.stat(d).st_dev == os.stat(ROOT).st_dev
    sudo = not (os.access(parent, os.W_OK) and os.access(d, os.W_OK) and os.access(ROOT, os.W_OK) and same_disk)
    out.append({"project": c["project"], "dir": d, "file": file, "running": c["running"],
                "containers": c["containers"], "problems": problems, "needsSudo": sudo})
out.sort(key=lambda c: (bool(c["problems"]), c["project"]))
print(json.dumps(out))
"###;

#[derive(Deserialize, Serialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Candidate {
    project: String,
    dir: String,
    file: String,
    running: u32,
    containers: Vec<String>,
    /// Why it can't be moved in (empty = it can).
    problems: Vec<String>,
    /// The app can't move it itself (folder owned by root, or on another disk).
    #[serde(default)]
    needs_sudo: bool,
    /// When needs_sudo: the command to run yourself.
    #[serde(default)]
    sudo_command: Option<String>,
}

fn q(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// The app's own rules on top of what the server reported.
fn finish(mut c: Candidate) -> Candidate {
    if !is_valid_id(&c.project) || c.project.len() > 32 {
        c.problems.push(format!("its name ({}) can't be used as a folder name here", c.project));
    } else if crate::catalog::RESERVED.contains(&c.project.as_str()) {
        c.problems.push(format!("\"{}\" is used by the app itself", c.project));
    }
    if c.problems.is_empty() && c.needs_sudo {
        let id = &c.project;
        let rename = if c.file == "compose.yaml" { String::new() } else { format!(" && sudo mv {} compose.yaml", q(&c.file)) };
        let start = if c.running > 0 { " && docker compose up -d" } else { "" };
        c.sudo_command = Some(format!(
            "cd {dir} && docker compose -p {id} -f {file} down && sudo mv {dir} /opt/homelab/{id} && cd /opt/homelab/{id}{rename}{start}",
            dir = q(&c.dir),
            file = q(&c.file),
        ));
    }
    c
}

async fn scan() -> Result<Vec<Candidate>, String> {
    let out = ssh::run_with_input("python3 -".into(), SCAN.as_bytes().to_vec()).await?;
    let list: Vec<Candidate> = serde_json::from_str(out.trim().lines().last().unwrap_or("[]")).map_err(|_| format!("Unexpected answer: {}", out.trim()))?;
    Ok(list.into_iter().map(finish).collect())
}

/// Servers on the server that the app doesn't manage yet.
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn adopt_scan() -> Result<Vec<Candidate>, String> {
    scan().await
}

/// Stop it, move its folder to /opt/homelab/<project>, start it again.
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn adopt_run(project: String) -> Result<String, String> {
    // Look it up again on the server: never trust a folder path from the page.
    let c = scan().await?.into_iter().find(|c| c.project == project).ok_or("That server wasn't found any more. Scan again.")?;
    if let Some(p) = c.problems.first() {
        return Err(format!("{} can't be moved in: {p}.", c.project));
    }
    if c.needs_sudo {
        return Err("This one needs sudo: run the command shown for it.".into());
    }
    let id = &c.project;
    let script = format!(
        r##"
set -u
SRC={dir}; DST=/opt/homelab/{id}; F={file}
[ -e "$DST" ] && {{ echo "There's already a server called {id}." >&2; exit 1; }}
cd "$SRC" || exit 1
if ! docker compose -p {id} -f "$F" down >/tmp/hm-adopt.log 2>&1; then
  tail -3 /tmp/hm-adopt.log >&2; echo "Couldn't stop it, so nothing was moved." >&2; exit 1
fi
cd /
if ! mv "$SRC" "$DST" 2>/tmp/hm-adopt.log; then
  cd "$SRC" && [ {running} -gt 0 ] && docker compose -p {id} -f "$F" up -d >/dev/null 2>&1
  echo "Couldn't move it ($(tail -1 /tmp/hm-adopt.log)). It's back where it was." >&2; exit 1
fi
cd "$DST"
[ "$F" = compose.yaml ] || mv "$F" compose.yaml
if [ {running} -gt 0 ]; then
  docker compose up -d >/tmp/hm-adopt.log 2>&1 || {{ tail -3 /tmp/hm-adopt.log >&2; echo "It's moved to $DST, but didn't start again. Try Start in the app." >&2; exit 1; }}
fi
echo OK
"##,
        dir = q(&c.dir),
        file = q(&c.file),
        running = c.running,
    );
    ssh::run_script(script).await?;
    Ok(format!(
        "{id} moved to /opt/homelab/{id}{}. It now gets backups, logs, updates and alerts like the others.",
        if c.running > 0 { " and started again" } else { "" }
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cand(project: &str, file: &str, sudo: bool) -> Candidate {
        Candidate {
            project: project.into(),
            dir: "/opt/stacks/it's".into(),
            file: file.into(),
            running: 1,
            containers: vec![],
            problems: vec![],
            needs_sudo: sudo,
            sudo_command: None,
        }
    }

    #[test]
    fn sudo_command_is_quoted() {
        let c = finish(cand("minecraft", "docker-compose.yml", true));
        let cmd = c.sudo_command.unwrap();
        assert!(cmd.contains("'/opt/stacks/it'\\''s'"));
        assert!(cmd.contains("sudo mv 'docker-compose.yml' compose.yaml"));
        assert!(cmd.ends_with("docker compose up -d"));
    }

    #[test]
    fn bad_names_are_problems() {
        assert!(!finish(cand("Bad Name", "compose.yaml", false)).problems.is_empty());
        assert!(!finish(cand("backups", "compose.yaml", false)).problems.is_empty());
        assert!(finish(cand("n8n", "compose.yaml", false)).problems.is_empty());
    }
}
