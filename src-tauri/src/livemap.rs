//! Live map for Minecraft servers (Map tab), with squaremap: a light mod/plugin
//! that draws the world from above as a web page (players shown live), served
//! by the Minecraft server itself on port 8080 inside its container.
//!
//! The app installs the jar (Mods tab code, from Modrinth), publishes that port
//! on a free host port (8124 and up) in compose.yaml, and shows the page in the
//! Map tab. Drawing the existing world is started with squaremap's own commands.

use serde::Serialize;

use crate::docker::sh_q;
use crate::ssh;

/// squaremap's built-in web server, inside the container.
const INNER_PORT: u16 = 8080;
const MARK: &str = "# live map (squaremap), added by Homelab Manager";

#[derive(Serialize, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LiveMap {
    /// squaremap's jar is in the mods or plugins folder.
    installed: bool,
    /// The host port the map is published on.
    port: Option<u16>,
    running: bool,
    /// The map page answered.
    answering: bool,
    /// The server's LAN address (for the desktop app).
    lan_ip: String,
}

async fn folder(id: &str) -> Result<String, String> {
    if id == "minecraft" {
        Ok("/opt/homelab/minecraft".into())
    } else {
        crate::docker::stack_dir(id).await
    }
}

/// `- "8124:8080"   # live map …` -> 8124
fn published_port(compose: &str) -> Option<u16> {
    compose.lines().filter(|l| l.contains(MARK)).find_map(|l| {
        let inner = format!(":{INNER_PORT}\"");
        let i = l.find(&inner)?;
        let start = l[..i].rfind('"')? + 1;
        l[start..i].rsplit(':').next()?.parse().ok()
    })
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn live_map_status(id: String) -> Result<LiveMap, String> {
    let dir = folder(&id).await?;
    let q = sh_q(&dir);
    let container = if id == "minecraft" { "minecraft".to_string() } else { crate::docker::stack_containers(&id).await?.into_iter().next().unwrap_or_default() };
    let out = ssh::run_script(format!(
        "echo @@JAR@@; ls {q}/data/mods {q}/data/plugins 2>/dev/null | grep -ci '^squaremap.*\\.jar$'\n\
         echo @@COMPOSE@@; grep -F '{MARK}' {q}/compose.yaml 2>/dev/null\n\
         echo @@RUN@@; docker inspect -f '{{{{.State.Running}}}}' {container} 2>/dev/null\n\
         echo @@END@@\ntrue\n"
    ))
    .await?;
    let sec = |n: &str| crate::players::section(&out, n).trim().to_string();
    let mut m = LiveMap {
        installed: sec("JAR").parse::<u32>().unwrap_or(0) > 0,
        port: published_port(&sec("COMPOSE")),
        running: sec("RUN") == "true",
        lan_ip: crate::settings::load().lan_ip,
        ..Default::default()
    };
    if let (Some(p), true) = (m.port, m.running) {
        let code = ssh::run(format!("curl -s -o /dev/null -w '%{{http_code}}' --max-time 4 http://127.0.0.1:{p}/; true")).await.unwrap_or_default();
        m.answering = code.trim() == "200";
    }
    Ok(m)
}

/// After the jar is installed: publish the map's port and restart the server so it loads.
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn live_map_setup(id: String) -> Result<String, String> {
    let st = live_map_status(id.clone()).await?;
    if !st.installed {
        return Err("Install squaremap first (the button does that).".into());
    }
    let dir = folder(&id).await?;
    let q = sh_q(&dir);
    let port = match st.port {
        Some(p) => p,
        None => {
            // The first free port from 8124.
            let busy = ssh::run("ss -ltnH | awk '{print $4}' | sed 's/.*://'; grep -ho '\"[0-9]*:' /opt/homelab/*/compose.yaml 2>/dev/null | tr -d '\":'".into()).await.unwrap_or_default();
            let used: Vec<u16> = busy.lines().filter_map(|l| l.trim().parse().ok()).collect();
            let port = (8124..8200).find(|p| !used.contains(p)).ok_or("No free port found for the map.")?;
            // Add it under the service's ports: (or make a ports: section), keeping a copy first.
            let script = format!(
                r#"set -e
cd {q}
cp -f compose.yaml compose.yaml.bak-livemap
python3 - "{port}" <<'PY'
import re, sys
port, mark = sys.argv[1], "{MARK}"
lines = open("compose.yaml").read().split("\n")
out, done = [], False
for i, line in enumerate(lines):
    out.append(line)
    if not done and re.match(r"^\s+ports:\s*$", line):
        nxt = next((l for l in lines[i + 1:] if l.strip()), "")
        ind = re.match(r"^(\s*)", nxt).group(1) if nxt.strip().startswith("-") else re.match(r"^(\s*)", line).group(1) + "  "
        out.append(ind + '- "' + port + ':{INNER_PORT}"   ' + mark)
        done = True
if not done:
    for i, line in enumerate(out):
        if re.match(r"^\s+image:\s", line):
            ind = re.match(r"^(\s*)", line).group(1)
            out[i + 1:i + 1] = [ind + "ports:", ind + '  - "' + port + ':{INNER_PORT}"   ' + mark]
            done = True
            break
if not done:
    sys.exit("Couldn't find where to add the map's port in compose.yaml.")
open("compose.yaml", "w").write("\n".join(out))
PY
docker compose config -q || {{ cp -f compose.yaml.bak-livemap compose.yaml; echo "compose.yaml didn't check out, so it was put back." >&2; exit 1; }}
"#
            );
            ssh::run_script(script).await?;
            port
        }
    };
    // Recreate so the new port is used (and the mod loads). Warn players and save first.
    crate::docker::prepare_minecraft_stop(&id).await;
    ssh::run(format!("cd {q} && docker compose up -d >/dev/null 2>&1")).await?;
    crate::activity::log(&id, &format!("Set up the live map (squaremap) on port {port}")).await;
    Ok(format!("The live map is set up on port {port}. The server is restarting to load it; the map appears in a minute or two."))
}

/// "spawn" (draw 2,000 blocks around spawn), "all" (the whole existing world) or "cancel".
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn live_map_render(id: String, what: String) -> Result<String, String> {
    let world = "minecraft:overworld";
    let cmd = match what.as_str() {
        "spawn" => format!("squaremap radiusrender {world} 2000"),
        "all" => format!("squaremap fullrender {world}"),
        "cancel" => format!("squaremap cancelrender {world}"),
        _ => return Err("Unknown map action.".into()),
    };
    let reply = crate::gamerules::rcon(&id, &[cmd]).await?.pop().unwrap_or_default();
    if reply.contains("Unknown") || reply.contains("Incorrect") {
        return Err("The server doesn't know squaremap's commands yet. Restart it once after setting up the map.".into());
    }
    crate::activity::log(&id, &format!("Live map: {what}")).await;
    Ok(match what.as_str() {
        "spawn" => "Drawing 2,000 blocks around spawn. Refresh the map in a few minutes to see it fill in.".into(),
        "all" => "Drawing the whole world. On a big world this takes hours and uses CPU (best when Chunky is done). Areas appear as they finish.".into(),
        _ => "Stopped drawing. What's already drawn stays.".into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn port_from_compose() {
        let c = format!("      - \"25567:25566\"                  # LAN\n      - \"8124:8080\"   {MARK}\n");
        assert_eq!(published_port(&c), Some(8124));
        assert_eq!(published_port("      - \"8124:8080\"\n"), None);
    }
}
