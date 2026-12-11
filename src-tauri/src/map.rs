//! "Map" tab: see each game's world.
//!
//! - Minecraft: a live map in the app (squaremap, see livemap.rs), plus the
//!   world seed (asked live over RCON, or from server.properties) and a link to
//!   Chunkbase's seed map, which draws biomes, villages, strongholds and more.
//! - Rust: the map picture the server itself uploads to Facepunch when it starts
//!   (found in its log), plus the seed and size and a link to RustMaps.
//! - Terraria: the world's name and size, and how to view it (TEdit).

use serde::Serialize;

use crate::ssh;

#[derive(Serialize, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Link {
    label: String,
    url: String,
}

#[derive(Serialize, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GameMap {
    seed: Option<String>,
    size: Option<String>,
    version: Option<String>,
    world: Option<String>,
    /// A picture of the map (Rust).
    image: Option<String>,
    links: Vec<Link>,
    note: Option<String>,
    /// The map picture is being drawn (look again in a few seconds).
    drawing: bool,
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn game_map(id: String) -> Result<GameMap, String> {
    match id.as_str() {
        "minecraft" | "paper" | "modpack" => minecraft(&id).await,
        "rust" => rust().await,
        "terraria" => terraria().await,
        other => {
            // Any other Minecraft server from the catalog (itzg image).
            let dir = crate::docker::stack_dir(other).await?;
            let n = ssh::run(format!("grep -c 'itzg/minecraft-server' {}/compose.yaml; true", crate::docker::sh_q(&dir))).await?;
            if n.trim() == "0" {
                return Err("No map for this server.".into());
            }
            minecraft(other).await
        }
    }
}

/// Desktop app: show Chunkbase (which can't be embedded in a page) in its own
/// app window. Only chunkbase.com tool pages; the window has no access to the app.
#[cfg(feature = "desktop")]
#[tauri::command]
pub async fn open_map_window(app: tauri::AppHandle, url: String) -> Result<(), String> {
    use tauri::Manager;
    if !url.starts_with("https://www.chunkbase.com/apps/") || url.len() > 300 {
        return Err("Only Chunkbase maps can be opened here.".into());
    }
    let parsed: tauri::Url = url.parse().map_err(|_| "That address isn't valid.".to_string())?;
    if let Some(w) = app.get_webview_window("seedmap") {
        w.navigate(parsed).map_err(|e| e.to_string())?;
        let _ = w.unminimize();
        let _ = w.set_focus();
        return Ok(());
    }
    tauri::WebviewWindowBuilder::new(&app, "seedmap", tauri::WebviewUrl::External(parsed))
        .title("Seed map (Chunkbase)")
        .inner_size(1280.0, 860.0)
        .build()
        .map_err(|e| format!("Couldn't open the map window: {e}"))?;
    Ok(())
}

/// "Seed: [-4172144997902289642]" -> "-4172144997902289642"
fn parse_seed(text: &str) -> Option<String> {
    let start = text.find('[')? + 1;
    let end = text[start..].find(']')? + start;
    let s = text[start..end].trim();
    (!s.is_empty() && s.len() <= 24 && s.trim_start_matches('-').chars().all(|c| c.is_ascii_digit())).then(|| s.to_string())
}

/// Chunkbase's version name: "1.21.1" -> "java_1_21"
fn chunkbase_platform(version: &str) -> String {
    let mut p = version.split('.');
    match (p.next(), p.next()) {
        (Some(a), Some(b)) => format!("java_{a}_{b}"),
        _ => "java_1_21".into(),
    }
}

async fn minecraft(id: &str) -> Result<GameMap, String> {
    let dir = crate::docker::stack_dir(id).await.unwrap_or_else(|_| format!("/opt/homelab/{id}"));
    let props = crate::docker::sh_q(&format!("{dir}/data/server.properties"));
    let version = if id == "minecraft" { Some(crate::mods::mc_game_version().await) } else { None };
    // The live answer is the real seed even when server.properties left it blank (random).
    let mut seed = None;
    if id == "minecraft" {
        if let Ok(out) = ssh::run_script(crate::players::mc_rcon_script(&["seed".to_string()])).await {
            seed = parse_seed(&out);
        }
    }
    let file = ssh::run(format!("grep -m1 -E '^(level-seed|level-name)=' {props} 2>/dev/null; grep -m1 '^level-name=' {props} 2>/dev/null; true")).await.unwrap_or_default();
    if seed.is_none() {
        seed = file.lines().find_map(|l| l.strip_prefix("level-seed=")).map(str::trim).filter(|s| !s.is_empty()).map(String::from);
    }
    let world = file.lines().find_map(|l| l.strip_prefix("level-name=")).map(|s| s.trim().to_string());
    let mut m = GameMap { version: version.clone(), world, ..Default::default() };
    match &seed {
        Some(s) => {
            let platform = chunkbase_platform(version.as_deref().unwrap_or("1.21"));
            m.links.push(Link { label: "Seed map (Chunkbase)".into(), url: format!("https://www.chunkbase.com/apps/seed-map#seed={s}&platform={platform}&dimension=overworld") });
            m.links.push(Link { label: "Find structures (Chunkbase)".into(), url: format!("https://www.chunkbase.com/apps/village-finder#seed={s}&platform={platform}") });
            m.seed = seed;
        }
        None => {
            m.note = Some(if id == "minecraft" {
                "Couldn't read the seed: start the server (with RCON on) and look again.".into()
            } else {
                "This world's seed is random and wasn't saved in server.properties. In the game, type /seed to see it.".into()
            });
        }
    }
    m.note = m.note.or(Some("The seed map shows how the world was generated: biomes, villages, strongholds, temples. Things players built aren't on it. Modded biomes may differ.".into()));
    Ok(m)
}

async fn rust() -> Result<GameMap, String> {
    let logs = ssh::run("docker logs rust 2>&1 | grep -E 'map-images/|proceduralmap\\.[0-9]+\\.[0-9]+' | tail -20; true".into()).await?;
    Ok(parse_rust(&logs))
}

fn parse_rust(logs: &str) -> GameMap {
    let mut m = GameMap::default();
    for line in logs.lines() {
        if let Some(i) = line.find("https://files.facepunch.com/rust/map-images/") {
            let url: String = line[i..].chars().take_while(|c| !c.is_whitespace()).collect();
            if url.ends_with(".jpg") || url.ends_with(".png") {
                m.image = Some(url);
            }
        }
        // (The uploaded files are named with a timestamp instead of the seed: skip those lines.)
        if let Some(i) = line.find("proceduralmap.").filter(|_| !line.contains("files.facepunch.com")) {
            let mut parts = line[i + "proceduralmap.".len()..].split('.');
            if let (Some(size), Some(seed)) = (parts.next(), parts.next()) {
                if size.chars().all(|c| c.is_ascii_digit()) && seed.chars().all(|c| c.is_ascii_digit()) && !size.is_empty() && !seed.is_empty() {
                    m.size = Some(size.to_string());
                    m.seed = Some(seed.to_string());
                }
            }
        }
    }
    if let (Some(size), Some(seed)) = (&m.size, &m.seed) {
        m.links.push(Link { label: "Open on RustMaps".into(), url: format!("https://rustmaps.com/map/{size}_{seed}") });
    }
    if m.image.is_none() {
        m.note = Some("The map picture appears once the server has finished starting (it uploads it to Facepunch).".into());
    }
    m
}

/// Draws a .wld into a PNG on the server (only the Python standard library).
const TERRARIA_MAP: &str = include_str!("terraria_map.py");
const TM_SCRIPT: &str = "/opt/homelab/bin/homelab-terraria-map";
const TM_OUT: &str = "/opt/homelab/.cache/terraria-map.png";

/// Single-quote for the remote shell.
fn q(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

async fn terraria() -> Result<GameMap, String> {
    let out = ssh::run("f=$(docker inspect -f '{{range .Args}}{{.}} {{end}}' terraria 2>/dev/null | grep -oE '[^ ]*serverconfig[^ ]*' | head -1); [ -n \"$f\" ] && grep -m2 -E '^(world|autocreate)=' \"$f\"; true".into()).await.unwrap_or_default();
    let world_path = out.lines().find_map(|l| l.strip_prefix("world=")).map(|s| s.trim().to_string());
    let world = world_path.as_deref().map(|p| p.rsplit('/').next().unwrap_or(p).trim_end_matches(".wld").to_string());
    let size = out.lines().find_map(|l| l.strip_prefix("autocreate=")).map(|s| match s.trim() { "1" => "Small", "2" => "Medium", "3" => "Large", o => o }.to_string());
    let mut m = GameMap {
        world,
        size,
        note: Some("Drawn from the world file, so it shows the world as of its last save (the server saves every few minutes). Modded blocks (tModLoader) show as empty space.".into()),
        ..Default::default()
    };
    let Some(path) = world_path.filter(|p| p.starts_with('/') && p.ends_with(".wld") && !p.contains('\'')) else {
        m.note = Some("Couldn't find the world file (the world= line in serverconfig.txt).".into());
        return Ok(m);
    };
    ssh::run_with_input(
        format!("mkdir -p /opt/homelab/bin /opt/homelab/.cache && cat > {TM_SCRIPT}.tmp && chmod 755 {TM_SCRIPT}.tmp && mv -f {TM_SCRIPT}.tmp {TM_SCRIPT}"),
        TERRARIA_MAP.as_bytes().to_vec(),
    )
    .await?;
    // Drawing takes a few seconds, so just do it when the picture is older than the world.
    let w = q(&path);
    let reply = ssh::run(format!(
        "W={w}; O={TM_OUT}; [ -f \"$W\" ] || {{ echo MISSING; exit 0; }}; \
         if [ ! -f \"$O\" ] || [ \"$W\" -nt \"$O\" ]; then timeout 300 python3 {TM_SCRIPT} \"$W\" \"$O\" >/dev/null 2>&1; fi; \
         if [ -f \"$O\" ]; then echo READY; base64 -w0 \"$O\"; else echo FAILED; cat \"$O.status\" 2>/dev/null || echo 'it stopped without saying why'; fi; true"
    ))
    .await?;
    let mut lines = reply.lines();
    match lines.next().unwrap_or("").trim() {
        "READY" => m.image = Some(format!("data:image/png;base64,{}", lines.next().unwrap_or("").trim())),
        "FAILED" => m.note = Some(format!("Couldn't draw the map: {}", lines.next().unwrap_or("").trim_start_matches("error: "))),
        "MISSING" => m.note = Some(format!("The world file isn't there: {path}")),
        _ => {}
    }
    Ok(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seeds_and_versions() {
        assert_eq!(parse_seed("##R0##\nSeed: [-4172144997902289642]\n"), Some("-4172144997902289642".into()));
        assert_eq!(parse_seed("Unknown command"), None);
        assert_eq!(chunkbase_platform("1.21.1"), "java_1_21");
    }

    #[test]
    fn rust_map_from_logs() {
        let logs = "rust  | [RustNav] Loading navmesh from path: server/homelab/proceduralmap.2000.12345.291.navmesh\n\
                    rust  | [Rust.MapCache-Images] Image uploaded to backend: https://files.facepunch.com/rust/map-images/abc/proceduralmap.2000.1796326393493.291_abc.jpg\n";
        let m = parse_rust(logs);
        assert_eq!(m.seed.as_deref(), Some("12345"));
        assert_eq!(m.size.as_deref(), Some("2000"));
        assert!(m.image.unwrap().ends_with(".jpg"));
        assert_eq!(m.links[0].url, "https://rustmaps.com/map/2000_12345");
    }
}
