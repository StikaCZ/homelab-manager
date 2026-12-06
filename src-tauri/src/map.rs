//! "Map" tab: see each game's world.
//!
//! - Minecraft: the world seed (asked live over RCON, or from server.properties)
//!   and a link to Chunkbase's seed map, which draws biomes, villages,
//!   strongholds and more for that seed.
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
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn game_map(id: String) -> Result<GameMap, String> {
    match id.as_str() {
        "minecraft" | "paper" | "modpack" => minecraft(&id).await,
        "rust" => rust().await,
        "terraria" => terraria().await,
        _ => Err("No map for this server.".into()),
    }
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
    let props = format!("/opt/homelab/{id}/data/server.properties");
    let version = if id == "minecraft" { Some(crate::mods::MC_VERSION.to_string()) } else { None };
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

async fn terraria() -> Result<GameMap, String> {
    let out = ssh::run("f=$(docker inspect -f '{{range .Args}}{{.}} {{end}}' terraria 2>/dev/null | grep -oE '[^ ]*serverconfig[^ ]*' | head -1); [ -n \"$f\" ] && grep -m2 -E '^(world|autocreate)=' \"$f\"; true".into()).await.unwrap_or_default();
    let world = out.lines().find_map(|l| l.strip_prefix("world=")).map(|p| p.rsplit('/').next().unwrap_or(p).trim_end_matches(".wld").to_string());
    let size = out.lines().find_map(|l| l.strip_prefix("autocreate=")).map(|s| match s.trim() { "1" => "Small", "2" => "Medium", "3" => "Large", o => o }.to_string());
    Ok(GameMap {
        world,
        size,
        note: Some("Terraria doesn't publish a map picture. To see the whole world, back it up (Backups & updates), copy the .wld file to your PC and open it in TEdit (free).".into()),
        links: vec![Link { label: "Get TEdit".into(), url: "https://www.binaryconstruct.com/tedit/".into() }],
        ..Default::default()
    })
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
