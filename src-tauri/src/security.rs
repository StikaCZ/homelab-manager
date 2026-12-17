//! Security page: a read-only check of the server, plus the few fixes the app
//! can safely make itself (no sudo). Anything needing sudo is shown in the app
//! as a command for you to run, because the app never handles your password.

use serde::Serialize;
use serde_json::{json, Value};

use crate::ssh;

/// Gathers facts; prints a JSON list of {id, ok, detail, target}.
const FACTS: &str = r###"
import glob, json, os, re, subprocess
out = []
def add(id, ok, detail="", target=None):
    out.append({"id": id, "ok": ok, "detail": str(detail), "target": target})
def sh(args):
    try:
        return subprocess.run(args, capture_output=True, text=True, timeout=60).stdout
    except Exception:
        return ""
def bg(args):
    """Start a slow command now and read its answer later, so checks run side by side."""
    try:
        return subprocess.Popen(args, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
    except Exception:
        return None
def wait(p, limit=60):
    if p is None:
        return ""
    try:
        return p.communicate(timeout=limit)[0] or ""
    except Exception:
        p.kill()
        return ""

# The slow ones first, all at the same time.
import shutil
APT_SIM = bg(["apt-get", "-s", "-o", "Debug::NoLocking=1", "upgrade"]) if shutil.which("apt-get") else None
DOCKER_DIRS = bg(["docker", "ps", "-a", "--format", '{{.Label "com.docker.compose.project"}}\t{{.Label "com.docker.compose.project.working_dir"}}'])
DOCKER_IDS = bg(["docker", "ps", "-q"])
CRON = bg(["crontab", "-l"])

# --- SSH (sshd uses the first value it finds; Debian reads sshd_config.d first) ---
seen, readable = {}, True
for f in sorted(glob.glob("/etc/ssh/sshd_config.d/*.conf")) + ["/etc/ssh/sshd_config"]:
    try:
        for line in open(f):
            line = line.split("#", 1)[0].strip()
            parts = line.split(None, 1)
            if len(parts) < 2:
                continue
            k, v = parts[0].lower(), parts[1].strip().lower()
            if k == "match":
                break
            seen.setdefault(k, v)
    except PermissionError:
        readable = False
    except OSError:
        pass
pw = seen.get("passwordauthentication", "yes")
add("ssh_password", pw == "no" if readable else None, pw)
root = seen.get("permitrootlogin", "prohibit-password")
add("ssh_root", root in ("no", "prohibit-password", "without-password", "forced-commands-only"), root)

# --- Updates (auto_updates' detail says which package manager, for the fix) ---
pm = next((p for p, cmd in (("apt", "apt-get"), ("dnf", "dnf"), ("pacman", "pacman"), ("zypper", "zypper"), ("apk", "apk")) if shutil.which(cmd)), "other")
if pm == "apt":
    installed = os.path.exists("/usr/bin/unattended-upgrade")
    enabled = False
    for f in glob.glob("/etc/apt/apt.conf.d/*"):
        try:
            if re.search(r'Unattended-Upgrade\s+"1"', open(f).read()):
                enabled = True
        except OSError:
            pass
    add("auto_updates", installed and enabled, "apt")
    sim = wait(APT_SIM)
    n = sum(1 for l in sim.splitlines() if l.startswith("Inst ") and "security" in l.lower())
    add("pending_updates", n == 0, n)
elif pm == "dnf":
    timers = sh(["systemctl", "is-enabled", "dnf-automatic-install.timer", "dnf-automatic.timer", "dnf5-automatic.timer"])
    add("auto_updates", "enabled" in timers.split(), "dnf")
    try:
        p = subprocess.run(["dnf", "-q", "check-update", "--security"], capture_output=True, text=True, timeout=120)
        n = len([l for l in p.stdout.splitlines() if l.strip() and l[0].isalnum()]) if p.returncode == 100 else 0
    except Exception:
        n = 0
    add("pending_updates", n == 0, n)
else:
    # Arch, Alpine, openSUSE…: updates are up to you; not counted against the score.
    add("auto_updates", None, pm)
    add("pending_updates", None, pm)

# --- Minecraft servers ---
dirs = {}
for line in wait(DOCKER_DIRS).splitlines():
    f = line.split("\t")
    if len(f) == 2 and f[1].startswith("/"):
        dirs.setdefault(f[0], f[1])
for sid in ("minecraft", "paper", "modpack"):
    p = "%s/data/server.properties" % dirs.get(sid, "/opt/homelab/" + sid)
    if not os.path.exists(p):
        continue
    props = {}
    for line in open(p, errors="replace"):
        if "=" in line and not line.startswith("#"):
            k, v = line.rstrip("\n").split("=", 1)
            props[k] = v
    add("mc_online_mode", props.get("online-mode", "true") == "true", props.get("online-mode", "true"), sid)
    add("mc_whitelist", props.get("white-list") == "true", props.get("enforce-whitelist", ""), sid)

# --- Terraria ---
tc = os.path.expanduser("~/tModLoaderServer/serverconfig.txt")
if os.path.exists(tc):
    pwd = ""
    for line in open(tc, errors="replace"):
        if line.startswith("password="):
            pwd = line.split("=", 1)[1].strip()
    add("tm_password", bool(pwd), "", "terraria")

# --- Containers with full control of the server ---
risky = []
ids = wait(DOCKER_IDS).split()
if ids:
    try:
        for c in json.loads(sh(["docker", "inspect"] + ids) or "[]"):
            name = c.get("Name", "").lstrip("/")
            priv = (c.get("HostConfig") or {}).get("Privileged")
            sock = any("docker.sock" in (m.get("Source") or "") for m in c.get("Mounts") or [])
            if (priv or sock) and name != "homelab-manager":   # the web version itself (local mode)
                risky.append(name + (" (privileged)" if priv else " (controls Docker)"))
            if name == "vaultwarden":
                env = (c.get("Config") or {}).get("Env") or []
                add("vw_signups", "SIGNUPS_ALLOWED=true" not in env, "", "vaultwarden")
    except Exception:
        pass
add("docker_risky", not risky, ", ".join(risky))

# --- Safety net ---
cron = wait(CRON)
add("nightly", "# homelab-manager nightly backup" in cron)
add("alerts", "# homelab-manager alerts" in cron)
print(json.dumps(out))
"###;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SecurityReport {
    checks: Value,
    /// Servers reachable from the internet through playit: [{id, address}]
    tunnels: Value,
    /// Jellyfin users without a password (None = couldn't check: no API key).
    jellyfin_no_password: Option<Vec<String>>,
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn security_check() -> Result<SecurityReport, String> {
    // The server check, the playit tunnels and Jellyfin all at once, not one after another.
    let jellyfin = async {
        if crate::settings::load().jellyfin_key.is_none() {
            return None;
        }
        crate::jellyfin::run_helper("users", json!({})).await.ok().and_then(|v| {
            v["noPassword"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
        })
    };
    let (out, tunnels, jellyfin_no_password) = tokio::join!(
        ssh::run_with_input("python3 -".into(), FACTS.as_bytes().to_vec()),
        async { crate::public::list_tunnels().await.unwrap_or_else(|_| json!([])) },
        jellyfin,
    );
    let out = out?;
    let checks: Value = serde_json::from_str(out.trim().lines().last().unwrap_or("[]")).map_err(|_| format!("Unexpected answer: {}", out.trim()))?;
    Ok(SecurityReport { checks, tunnels, jellyfin_no_password })
}

const MC: [&str; 3] = ["minecraft", "paper", "modpack"];

/// Fixes the app can do itself. `target` is the server id.
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn security_fix(action: String, target: String) -> Result<String, String> {
    match action.as_str() {
        "mc_online_mode" => {
            let t = MC.iter().find(|m| **m == target).ok_or("Unknown server.")?;
            let props = crate::docker::sh_q(&format!("{}/data/server.properties", crate::docker::stack_dir(t).await?));
            ssh::run(format!("sed -i 's/^online-mode=.*/online-mode=true/' {props}")).await?;
            Ok("Online mode is on. Restart the server to apply it: only real Minecraft accounts can join after that.".into())
        }
        "mc_whitelist" => {
            let t = MC.iter().find(|m| **m == target).ok_or("Unknown server.")?;
            let props = crate::docker::sh_q(&format!("{}/data/server.properties", crate::docker::stack_dir(t).await?));
            if *t == "minecraft" {
                // Whitelist everyone who has played before, then switch it on live (no restart).
                let names = ssh::run(format!(
                    "awk -F'\\t' '$2==\"{t}\" && $3==\"join\" {{print $4}}' /opt/homelab/players/events.tsv 2>/dev/null | sort -u | head -200"
                ))
                .await
                .unwrap_or_default();
                let mut cmds: Vec<String> = names
                    .lines()
                    .map(str::trim)
                    .filter(|n| !n.is_empty() && n.len() <= 16 && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
                    .map(|n| format!("whitelist add {n}"))
                    .collect();
                let count = cmds.len();
                cmds.push("whitelist on".into());
                let out = ssh::run_script(crate::players::mc_rcon_script(&cmds)).await?;
                ssh::run(format!("sed -i 's/^enforce-whitelist=.*/enforce-whitelist=true/' {props}")).await?;
                if out.contains("##RCONOFF##") || out.contains("##RCONAUTH##") {
                    ssh::run(format!("sed -i 's/^white-list=.*/white-list=true/' {props}")).await?;
                    return Ok("Whitelist switched on in the settings. Restart the Minecraft server to apply it, then add players in the Players tab.".into());
                }
                return Ok(format!(
                    "Whitelist is on. {count} player{} who played before {} added, so nobody you know is locked out. Add new friends in the Players tab.",
                    if count == 1 { "" } else { "s" },
                    if count == 1 { "was" } else { "were" }
                ));
            }
            ssh::run(format!("sed -i -e 's/^white-list=.*/white-list=true/' -e 's/^enforce-whitelist=.*/enforce-whitelist=true/' {props}")).await?;
            Ok("Whitelist switched on. Restart the server to apply it, then add your friends with: whitelist add <name> (Players tab or console).".into())
        }
        "vw_signups" => {
            if target != "vaultwarden" {
                return Err("Unknown server.".into());
            }
            let dir = crate::docker::sh_q(&crate::docker::stack_dir("vaultwarden").await?);
            // Every way it can be written: SIGNUPS_ALLOWED: "true" / true / 'true', - SIGNUPS_ALLOWED=true, and .env files.
            let out = ssh::run_script(format!(
                r#"cd {dir} || exit 1
for f in compose.yaml compose.yml docker-compose.yml docker-compose.yaml .env; do
  [ -f "$f" ] && sed -i -E "s/(SIGNUPS_ALLOWED[[:space:]]*[:=][[:space:]]*)([\"']?)true([\"']?)/\1\2false\3/I" "$f"
done
docker compose -p vaultwarden up -d >/dev/null 2>&1
docker inspect -f '{{{{range .Config.Env}}}}{{{{println .}}}}{{{{end}}}}' vaultwarden 2>/dev/null | grep -qix 'SIGNUPS_ALLOWED=true' && echo STILL_OPEN
true
"#
            ))
            .await?;
            if out.contains("STILL_OPEN") {
                return Err("Couldn't close sign-ups automatically: Vaultwarden still has SIGNUPS_ALLOWED=true. Set it to false in its settings by hand.".into());
            }
            Ok("Sign-ups are closed. Existing accounts keep working; nobody new can make one.".into())
        }
        _ => Err("That one has to be fixed by hand.".into()),
    }
}
