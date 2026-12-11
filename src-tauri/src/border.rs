//! World border for Minecraft servers (World tab): see where it is (with
//! online players and Chunky's area for reference) and draw a new one.
//!
//! The size comes live from `worldborder get`; the centre from the world's
//! saved border data (Minecraft has no command that prints it):
//! dimensions/minecraft/overworld/data/minecraft/world_border.dat (26.x) or
//! level.dat (older), read by a tiny NBT reader. Changing it uses
//! `worldborder center` / `worldborder set`, then `save-all`.

use serde::Serialize;

use crate::ssh;

/// Minecraft's largest (= "no border").
const MAX_SIZE: f64 = 59_999_968.0;

#[derive(Serialize, Debug, Default, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Spot {
    name: String,
    x: f64,
    z: f64,
}

#[derive(Serialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Border {
    available: bool,
    note: Option<String>,
    center_x: f64,
    center_z: f64,
    /// Width in blocks (side of the square).
    size: f64,
    /// No border (Minecraft's maximum).
    off: bool,
    players: Vec<Spot>,
    /// Chunky's current area: centre and radius (blocks), square or circle.
    chunky: Option<(f64, f64, f64, String)>,
}

/// Reads the border centre from the saved world (prints "x z").
const READER: &str = r#"
import gzip, struct, sys
def load(path):
    d = gzip.open(path).read(); pos = [0]
    def rd(n):
        b = d[pos[0]:pos[0] + n]; pos[0] += n; return b
    def name():
        return rd(struct.unpack(">H", rd(2))[0]).decode("utf-8", "replace")
    found = {}
    def payload(t):
        if t == 1: return rd(1)
        if t == 2: return rd(2)
        if t == 3: return struct.unpack(">i", rd(4))[0]
        if t == 4: return struct.unpack(">q", rd(8))[0]
        if t == 5: return struct.unpack(">f", rd(4))[0]
        if t == 6: return struct.unpack(">d", rd(8))[0]
        if t == 7: return rd(struct.unpack(">i", rd(4))[0])
        if t == 8: return name()
        if t == 9:
            et = rd(1)[0]; n = struct.unpack(">i", rd(4))[0]
            for _ in range(n): payload(et)
            return None
        if t == 10:
            while True:
                tt = rd(1)[0]
                if tt == 0: return None
                k = name(); v = payload(tt)
                if k in ("center_x", "center_z", "BorderCenterX", "BorderCenterZ"): found[k] = v
        if t == 11: rd(4 * struct.unpack(">i", rd(4))[0]); return None
        if t == 12: rd(8 * struct.unpack(">i", rd(4))[0]); return None
        raise ValueError(t)
    t = rd(1)[0]; name(); payload(t)
    return found
for p in sys.argv[1:]:
    try:
        f = load(p)
    except Exception:
        continue
    x = f.get("center_x", f.get("BorderCenterX")); z = f.get("center_z", f.get("BorderCenterZ"))
    if x is not None and z is not None:
        print(x, z); break
"#;

async fn data_dir(id: &str) -> Result<String, String> {
    Ok(if id == "minecraft" { "/opt/homelab/minecraft/data".into() } else { format!("{}/data", crate::docker::stack_dir(id).await?) })
}

/// "The world border is currently 59999968 block(s) wide" -> 59999968
fn parse_size(reply: &str) -> Option<f64> {
    reply.split("currently").nth(1)?.split_whitespace().next()?.replace(',', "").parse().ok()
}

/// "Steve has the following entity data: [12.5d, 64.0d, -30.25d]" -> (12.5, -30.25)
fn parse_pos(reply: &str) -> Option<(f64, f64)> {
    let inner = reply.split('[').nth(1)?.split(']').next()?;
    let v: Vec<f64> = inner.split(',').filter_map(|s| s.trim().trim_end_matches(['d', 'D']).parse().ok()).collect();
    (v.len() == 3).then(|| (v[0], v[2]))
}

/// "There are 2 of a max of 10 players online: Steve, Alex" -> ["Steve", "Alex"]
fn parse_names(reply: &str) -> Vec<String> {
    reply
        .split_once(':')
        .map(|(_, list)| list.split(',').map(|n| n.trim().to_string()).filter(|n| !n.is_empty() && n.len() <= 16 && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')).collect())
        .unwrap_or_default()
}

/// Chunky's "Current selection" reply -> (x, z, radius, shape)
fn parse_chunky(reply: &str) -> Option<(f64, f64, f64, String)> {
    let get = |k: &str| reply.lines().find_map(|l| l.trim().strip_prefix(k)).map(str::trim);
    let (x, z) = get("Center:")?.split_once(',')?;
    let r: f64 = get("Radius:")?.split(|c: char| c == ',' || c.is_whitespace()).next()?.parse().ok()?;
    Some((x.trim().parse().ok()?, z.trim().parse().ok()?, r, get("Shape:").unwrap_or("square").to_string()))
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn mc_border(id: String) -> Result<Border, String> {
    let replies = match crate::gamerules::rcon(&id, &["worldborder get".into(), "list".into(), "chunky selection".into()]).await {
        Ok(r) => r,
        Err(e) => return Ok(Border { note: Some(e), ..Default::default() }),
    };
    let Some(size) = replies.first().and_then(|r| parse_size(r)) else {
        return Ok(Border { note: Some("Start the server to see and change its world border.".into()), ..Default::default() });
    };
    // Where online players are.
    let names = parse_names(replies.get(1).map(String::as_str).unwrap_or(""));
    let mut players = Vec::new();
    if !names.is_empty() {
        let cmds: Vec<String> = names.iter().map(|n| format!("data get entity {n} Pos")).collect();
        for (n, r) in names.iter().zip(crate::gamerules::rcon(&id, &cmds).await.unwrap_or_default()) {
            if let Some((x, z)) = parse_pos(&r) {
                players.push(Spot { name: n.clone(), x, z });
            }
        }
    }
    // The saved centre.
    let data = data_dir(&id).await?;
    let q = crate::docker::sh_q(&data);
    let out = ssh::run_with_input(
        format!(
            "cd {q} && w=$(grep -m1 '^level-name=' server.properties | cut -d= -f2-); w=${{w:-world}}; \
             python3 - \"$w/dimensions/minecraft/overworld/data/minecraft/world_border.dat\" \"$w/level.dat\" < /dev/stdin"
        ),
        READER.as_bytes().to_vec(),
    )
    .await
    .unwrap_or_default();
    let mut c = out.split_whitespace().filter_map(|v| v.parse::<f64>().ok());
    let (center_x, center_z) = (c.next().unwrap_or(0.0), c.next().unwrap_or(0.0));
    Ok(Border {
        available: true,
        note: None,
        center_x,
        center_z,
        size,
        off: size >= MAX_SIZE - 1.0,
        players,
        chunky: replies.get(2).and_then(|r| parse_chunky(r)),
    })
}

/// Sets the border: centre (blocks), width (blocks, 0 = remove it) and, to
/// grow or shrink it slowly, over how many seconds.
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn mc_border_set(id: String, x: f64, z: f64, size: f64, seconds: u32) -> Result<String, String> {
    if !x.is_finite() || !z.is_finite() || x.abs() > 29_000_000.0 || z.abs() > 29_000_000.0 {
        return Err("The centre must be within the world.".into());
    }
    let off = size <= 0.0;
    let size = if off { MAX_SIZE } else { size.round() };
    if !(16.0..=MAX_SIZE).contains(&size) {
        return Err("Pick a size of at least 16 blocks.".into());
    }
    if seconds > 86_400 {
        return Err("Pick up to a day for it to move.".into());
    }
    let (x, z) = if off { (0.0, 0.0) } else { (x.round(), z.round()) };
    let mut cmds = vec![format!("worldborder center {x} {z}"), if seconds > 0 && !off { format!("worldborder set {size} {seconds}") } else { format!("worldborder set {size}") }];
    cmds.push("save-all".into());
    let replies = crate::gamerules::rcon(&id, &cmds).await?;
    if let Some(bad) = replies.iter().find(|r| r.contains("Unknown") || r.contains("Incorrect")) {
        return Err(format!("The server didn't accept it: {}", bad.lines().next().unwrap_or("")));
    }
    let msg = if off {
        "The world border is off.".to_string()
    } else if seconds > 0 {
        format!("The border is moving to {size} blocks wide around {x}, {z} over {seconds} seconds.")
    } else {
        format!("The border is now {size} blocks wide around {x}, {z}.")
    };
    crate::activity::log(&id, &msg).await;
    Ok(msg)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replies() {
        assert_eq!(parse_size("The world border is currently 59999968 block(s) wide"), Some(59_999_968.0));
        assert_eq!(parse_size("The world border is currently 2,000 blocks wide"), Some(2000.0));
        assert_eq!(parse_pos("Steve has the following entity data: [12.5d, 64.0d, -30.25d]"), Some((12.5, -30.25)));
        assert_eq!(parse_names("There are 2 of a max of 10 players online: Steve, Alex_2"), vec!["Steve", "Alex_2"]);
        assert!(parse_names("There are 0 of a max of 10 players online: ").is_empty());
        assert_eq!(parse_chunky("[Chunky] Current selection\nWorld: minecraft:overworld\nShape: square\nCenter: 1024, 464\nRadius: 50000\n"), Some((1024.0, 464.0, 50000.0, "square".into())));
        assert!(READER.contains("world_border") || READER.contains("center_x"));
    }
}
