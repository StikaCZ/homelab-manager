//! Mods for the other game servers (Mods tab), one place for each game's own way:
//!
//! - Valheim: Thunderstore packages (BepInEx), unpacked into config/bepinex/plugins.
//! - Don't Starve Together: Steam Workshop items, written to
//!   dedicated_server_mods_setup.lua (download) and modoverrides.lua (turn on).
//! - Project Zomboid: Steam Workshop items, written to WorkshopItems= and Mods=
//!   in the server's .ini (Mod IDs read from each item's Workshop page).
//! - Luanti: ContentDB (searchable), unpacked into mods/ and turned on in world.mt.
//!
//! Downloads happen on the server with curl, only from those sites. Files are
//! written through a throwaway alpine container (the docker group already
//! allows that), because game containers often own their files as root.

use serde::Serialize;
use serde_json::Value;

use crate::docker::{sh_q, stack_dir};
use crate::ssh;

#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GameMod {
    /// What `game_mods_remove` takes.
    id: String,
    name: String,
    version: Option<String>,
    /// Its page (Thunderstore, Steam Workshop, ContentDB).
    url: Option<String>,
}

#[derive(Serialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct GameMods {
    /// "thunderstore", "workshop" or "contentdb".
    source: String,
    /// Where to find more ("Browse").
    browse_url: String,
    /// What to paste into "Add".
    paste_hint: String,
    /// Search works in the app (ContentDB only).
    can_search: bool,
    mods: Vec<GameMod>,
    /// Plain-words notes (e.g. players need the same mods).
    notes: Vec<String>,
}

#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GameModHit {
    /// What to pass to `game_mods_add`.
    reference: String,
    title: String,
    description: String,
    author: String,
    icon: Option<String>,
    downloads: Option<u64>,
}

/// Which games have a Mods tab here.
fn source_for(id: &str) -> Option<&'static str> {
    match id {
        "valheim" => Some("thunderstore"),
        "dst" | "zomboid" => Some("workshop"),
        "luanti" => Some("contentdb"),
        _ => None,
    }
}

/// Steam app ids, to check a pasted Workshop item is for the right game.
fn steam_app(id: &str) -> u64 {
    match id {
        "dst" => 322_330,
        "zomboid" => 108_600,
        _ => 0,
    }
}

const VALHEIM_PLUGINS: &str = "config/bepinex/plugins";
const DST_SETUP: &str = "data/serverfiles/mods/dedicated_server_mods_setup.lua";
const DST_CLUSTER: &str = "data/.klei/DoNotStarveTogether/Cluster_1";
const LUANTI_MODS: &str = "data/mods";
const LUANTI_WORLD: &str = "data/worlds/world/world.mt";
/// The list of Workshop items the app manages (kept next to compose.yaml).
const WORKSHOP_LIST: &str = "workshop-mods.txt";

// ---------------------------------------------------------------- helpers

/// Runs a script as root in a container with the server's folder at /w.
pub(crate) async fn in_folder(dir: &str, script: &str) -> Result<String, String> {
    ssh::run_with_input(format!("docker run --rm -i -v {}:/w alpine:3 sh -s", sh_q(dir)), script.as_bytes().to_vec()).await
}

/// Reads a file in the server's folder ("" if it isn't there).
pub(crate) async fn read(dir: &str, rel: &str) -> Result<String, String> {
    in_folder(dir, &format!("cat '/w/{rel}' 2>/dev/null; true\n")).await
}

/// Writes a file in the server's folder, owned like the folder it's in (so the game can still change it).
pub(crate) async fn write(dir: &str, rel: &str, content: &str) -> Result<(), String> {
    let b64 = base64(content.as_bytes());
    in_folder(
        dir,
        &format!(
            "set -e\nf='/w/{rel}'\nmkdir -p \"$(dirname \"$f\")\"\necho '{b64}' | base64 -d > \"$f\"\nchown \"$(stat -c %u:%g \"$(dirname \"$f\")\")\" \"$f\"\n"
        ),
    )
    .await
    .map(|_| ())
}

pub(crate) fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (u32::from(c[0]) << 16) | (u32::from(*c.get(1).unwrap_or(&0)) << 8) | u32::from(*c.get(2).unwrap_or(&0));
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if c.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}

/// GET a JSON page on the server (only the mod sites below are ever asked).
async fn get_json(url: &str) -> Result<Value, String> {
    let allowed = ["https://thunderstore.io/api/", "https://content.luanti.org/api/"];
    if !allowed.iter().any(|a| url.starts_with(a)) || !url_safe(url) {
        return Err("That address isn't allowed.".into());
    }
    let out = ssh::run(format!("curl -fsSL --max-time 30 '{url}'")).await.map_err(|_| "Couldn't reach the mod site. Check the server is online.".to_string())?;
    serde_json::from_str(&out).map_err(|_| "The mod site sent something unexpected.".to_string())
}

fn url_safe(u: &str) -> bool {
    u.len() < 400 && u.chars().all(|c| c.is_ascii_alphanumeric() || "/:._-+%?=&".contains(c))
}

/// A safe single name (folder, package part).
fn safe_name(s: &str) -> bool {
    !s.is_empty() && s.len() <= 100 && !s.starts_with(['.', '-']) && s.chars().all(|c| c.is_ascii_alphanumeric() || "_.-".contains(c))
}

/// Steam Workshop details for some item ids (title, game, description).
async fn workshop_details(ids: &[String]) -> Result<Vec<Value>, String> {
    if ids.is_empty() {
        return Ok(vec![]);
    }
    let mut form = format!("itemcount={}", ids.len());
    for (i, id) in ids.iter().enumerate() {
        form.push_str(&format!("&publishedfileids%5B{i}%5D={id}"));
    }
    let out = ssh::run(format!("curl -fsSL --max-time 30 -d '{form}' https://api.steampowered.com/ISteamRemoteStorage/GetPublishedFileDetails/v1/"))
        .await
        .map_err(|_| "Couldn't reach Steam. Check the server is online.".to_string())?;
    let v: Value = serde_json::from_str(&out).map_err(|_| "Steam sent something unexpected.".to_string())?;
    Ok(v["response"]["publishedfiledetails"].as_array().cloned().unwrap_or_default())
}

/// "https://steamcommunity.com/sharedfiles/filedetails/?id=123456" or "123456" -> "123456".
fn workshop_id(reference: &str) -> Option<String> {
    let r = reference.trim();
    let digits = |s: &str| s.chars().take_while(char::is_ascii_digit).collect::<String>();
    let id = if let Some(i) = r.find("id=") { digits(&r[i + 3..]) } else { digits(r) };
    (id.len() >= 5 && id.len() <= 20 && (r.contains("id=") || id.len() == r.len())).then_some(id)
}

/// Project Zomboid pages say "Mod ID: Foo" (sometimes several).
fn zomboid_mod_ids(description: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for l in description.lines() {
        let l = l.replace("[b]", "").replace("[/b]", "");
        if let Some(i) = l.find("Mod ID:") {
            let id = l[i + 7..].trim().trim_end_matches(|c: char| !c.is_ascii_alphanumeric()).to_string();
            if !id.is_empty() && id.len() <= 80 && id.chars().all(|c| c.is_ascii_alphanumeric() || " _-.'&()".contains(c)) && !id.contains(';') && !out.contains(&id) {
                out.push(id);
            }
        }
    }
    out
}

/// Workshop list file: "id\tmod ids (;)\ttitle" per line.
fn parse_workshop_list(text: &str) -> Vec<(String, String, String)> {
    text.lines()
        .filter_map(|l| {
            let mut p = l.splitn(3, '\t');
            let id = p.next()?.trim().to_string();
            (!id.is_empty() && id.chars().all(|c| c.is_ascii_digit())).then(|| (id, p.next().unwrap_or("").to_string(), p.next().unwrap_or("").to_string()))
        })
        .collect()
}

fn workshop_list_text(items: &[(String, String, String)]) -> String {
    items.iter().map(|(id, m, t)| format!("{id}\t{m}\t{}\n", t.replace(['\t', '\n'], " "))).collect()
}

// ---------------------------------------------------------------- list

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn game_mods_list(id: String) -> Result<GameMods, String> {
    let source = source_for(&id).ok_or("This game doesn't have a Mods tab yet.")?;
    let dir = stack_dir(&id).await?;
    let mut g = GameMods { source: source.into(), ..Default::default() };
    match id.as_str() {
        "valheim" => {
            g.browse_url = "https://thunderstore.io/c/valheim/".into();
            g.paste_hint = "Paste a Thunderstore link, e.g. https://thunderstore.io/c/valheim/p/RandyKnapp/EpicLoot/".into();
            let out = in_folder(&dir, &format!(
                "cd '/w/{VALHEIM_PLUGINS}' 2>/dev/null || exit 0\nfor d in */; do d=${{d%/}}; m=\"$d/manifest.json\"; [ -f \"$m\" ] || continue; v=$(grep -o '\"version_number\"[^,}}]*' \"$m\" | head -1 | cut -d'\"' -f4); printf '%s\\t%s\\n' \"$d\" \"$v\"; done\n"
            ))
            .await?;
            for l in out.lines() {
                let (folder, version) = l.split_once('\t').unwrap_or((l, ""));
                let (ns, name) = folder.split_once('-').unwrap_or(("", folder));
                g.mods.push(GameMod {
                    id: folder.to_string(),
                    name: name.replace('_', " "),
                    version: Some(version.to_string()).filter(|v| !v.is_empty()),
                    url: (!ns.is_empty()).then(|| format!("https://thunderstore.io/c/valheim/p/{ns}/{name}/")),
                });
            }
            let compose = ssh::run(format!("grep -c 'BEPINEX' {}/compose.yaml; true", sh_q(&dir))).await.unwrap_or_default();
            if compose.trim() == "0" {
                g.notes.push("Mod support (BepInEx) gets switched on when you add the first mod. Restart Valheim afterwards.".into());
            }
            g.notes.push("Most Valheim mods must be installed on players' PCs too (easiest with r2modman or the Thunderstore app, using the same mods).".into());
        }
        "dst" | "zomboid" => {
            let app = steam_app(&id);
            g.browse_url = format!("https://steamcommunity.com/app/{app}/workshop/");
            g.paste_hint = "Paste a Steam Workshop link, e.g. https://steamcommunity.com/sharedfiles/filedetails/?id=123456789".into();
            let list = parse_workshop_list(&ssh::run(format!("cat {}/{WORKSHOP_LIST} 2>/dev/null; true", sh_q(&dir))).await.unwrap_or_default());
            for (wid, mods, title) in list {
                g.mods.push(GameMod {
                    name: if title.is_empty() { format!("Workshop item {wid}") } else { title },
                    version: (!mods.is_empty()).then(|| format!("Mod ID: {}", mods.replace(';', ", "))),
                    url: Some(format!("https://steamcommunity.com/sharedfiles/filedetails/?id={wid}")),
                    id: wid,
                });
            }
            g.notes.push("The server downloads Workshop mods when it starts, and players get them automatically when they join.".into());
            if id == "dst" {
                g.notes.push("Mods are turned on with their default settings. To change a mod's settings, edit modoverrides.lua in the cluster's Master folder.".into());
            }
        }
        "luanti" => {
            g.browse_url = "https://content.luanti.org/packages/?type=mod".into();
            g.paste_hint = "Search below, or paste a ContentDB link, e.g. https://content.luanti.org/packages/TenPlus1/mobs/".into();
            g.can_search = true;
            let out = in_folder(&dir, &format!(
                "cd '/w/{LUANTI_MODS}' 2>/dev/null || exit 0\nfor d in */; do d=${{d%/}}; t=$(grep -m1 '^title *=' \"$d/mod.conf\" \"$d/modpack.conf\" 2>/dev/null | head -1 | cut -d= -f2-); a=$(cat \"$d/.contentdb\" 2>/dev/null); printf '%s\\t%s\\t%s\\n' \"$d\" \"$t\" \"$a\"; done\n"
            ))
            .await?;
            for l in out.lines() {
                let mut p = l.splitn(3, '\t');
                let folder = p.next().unwrap_or("").to_string();
                let title = p.next().unwrap_or("").trim().to_string();
                let from = p.next().unwrap_or("").trim().to_string();
                g.mods.push(GameMod {
                    name: if title.is_empty() { folder.clone() } else { title },
                    version: None,
                    url: (from.contains('/') && safe_ref(&from)).then(|| format!("https://content.luanti.org/packages/{from}/")),
                    id: folder,
                });
            }
            g.notes.push("Players don't need to install anything: Luanti sends mods to them when they join.".into());
        }
        _ => {}
    }
    Ok(g)
}

/// "author/name" with safe parts.
fn safe_ref(r: &str) -> bool {
    r.split_once('/').is_some_and(|(a, n)| safe_name(a) && safe_name(n))
}

// ---------------------------------------------------------------- search (ContentDB)

fn percent(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn game_mods_search(id: String, query: String) -> Result<Vec<GameModHit>, String> {
    if id != "luanti" {
        return Err("Search isn't available for this game: use Browse, then paste a link.".into());
    }
    let q: String = query.chars().take(60).collect();
    let v = get_json(&format!("https://content.luanti.org/api/packages/?type=mod&type=modpack&q={}&limit=40&sort=score&order=desc", percent(q.trim()))).await?;
    Ok(v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| {
            let author = p["author"].as_str()?;
            let name = p["name"].as_str()?;
            Some(GameModHit {
                reference: format!("{author}/{name}"),
                title: p["title"].as_str().unwrap_or(name).to_string(),
                description: p["short_description"].as_str().unwrap_or("").to_string(),
                author: author.to_string(),
                icon: p["thumbnail"].as_str().map(str::to_string),
                downloads: p["downloads"].as_u64(),
            })
        })
        .collect())
}

// ---------------------------------------------------------------- add

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn game_mods_add(id: String, reference: String) -> Result<String, String> {
    source_for(&id).ok_or("This game doesn't have a Mods tab yet.")?;
    let dir = stack_dir(&id).await?;
    let msg = match id.as_str() {
        "valheim" => valheim_add(&dir, &reference).await?,
        "dst" | "zomboid" => workshop_add(&id, &dir, &reference).await?,
        "luanti" => luanti_add(&dir, &reference).await?,
        _ => return Err("This game doesn't have a Mods tab yet.".into()),
    };
    crate::activity::log(&id, &msg).await;
    Ok(msg)
}

/// "https://thunderstore.io/c/valheim/p/RandyKnapp/EpicLoot/", "RandyKnapp/EpicLoot" or "RandyKnapp-EpicLoot" -> ("RandyKnapp", "EpicLoot").
fn thunderstore_ref(reference: &str) -> Option<(String, String)> {
    let r = reference.trim().trim_end_matches('/');
    let parts: Vec<&str> = r.split('/').filter(|s| !s.is_empty()).collect();
    let (ns, name) = if let Some(i) = parts.iter().position(|p| *p == "p" || *p == "package") {
        (*parts.get(i + 1)?, *parts.get(i + 2)?)
    } else if parts.len() == 2 {
        (parts[0], parts[1])
    } else {
        let (a, b) = r.split_once('-')?;
        (a, b.split('-').next()?)
    };
    (safe_name(ns) && safe_name(name)).then(|| (ns.to_string(), name.to_string()))
}

async fn valheim_add(dir: &str, reference: &str) -> Result<String, String> {
    let (ns, name) = thunderstore_ref(reference).ok_or("Paste a Thunderstore link like https://thunderstore.io/c/valheim/p/RandyKnapp/EpicLoot/")?;
    // Switch on BepInEx (the image's mod loader) the first time.
    let compose = format!("{}/compose.yaml", sh_q(dir));
    let switched = ssh::run(format!(
        "grep -q BEPINEX {compose} && echo had || {{ sed -i 's/^\\([[:space:]]*\\)SERVER_PUBLIC:.*/&\\n\\1BEPINEX: \"true\"/' {compose} && grep -q BEPINEX {compose} && echo added; }}"
    ))
    .await
    .unwrap_or_default();

    // The package and everything it needs (BepInEx itself comes with the server image).
    let mut todo = vec![(ns.clone(), name.clone(), None::<String>)];
    let mut done: Vec<String> = Vec::new();
    while let Some((n, p, version)) = todo.pop() {
        let key = format!("{n}-{p}");
        if done.contains(&key) || p.starts_with("BepInExPack") || done.len() > 20 {
            continue;
        }
        let info = get_json(&format!("https://thunderstore.io/api/experimental/package/{n}/{p}/")).await.map_err(|_| format!("Couldn't find {n}/{p} on Thunderstore."))?;
        let latest = &info["latest"];
        let ver = version.unwrap_or_else(|| latest["version_number"].as_str().unwrap_or("").to_string());
        if !ver.chars().all(|c| c.is_ascii_digit() || c == '.') || ver.is_empty() {
            return Err(format!("{n}/{p} has an unexpected version."));
        }
        let url = format!("https://thunderstore.io/package/download/{n}/{p}/{ver}/");
        let out = in_folder(dir, &format!(
            "set -e\nwget -q -T 120 -O /tmp/m.zip '{url}' || {{ echo DOWNLOADFAIL; exit 0; }}\nd='/w/{VALHEIM_PLUGINS}/{key}'\nrm -rf \"$d\"; mkdir -p \"$d\"\nunzip -o -q /tmp/m.zip -d \"$d\"\necho OK\n"
        ))
        .await?;
        if !out.contains("OK") {
            return Err(format!("Couldn't download {n}/{p}."));
        }
        done.push(key);
        for d in latest["dependencies"].as_array().into_iter().flatten().filter_map(Value::as_str) {
            // "ValheimModding-Jotunn-2.30.3"
            let mut it = d.rsplitn(2, '-');
            let (Some(v), Some(np)) = (it.next(), it.next()) else { continue };
            if let Some((dn, dp)) = np.split_once('-') {
                if safe_name(dn) && safe_name(dp) {
                    todo.push((dn.to_string(), dp.to_string(), Some(v.to_string())));
                }
            }
        }
    }
    let extra = done.len().saturating_sub(1);
    let mut msg = format!("Installed {name}{}.", if extra > 0 { format!(" and {extra} mod{} it needs", if extra == 1 { "" } else { "s" }) } else { String::new() });
    if switched.contains("added") {
        msg.push_str(" Mod support (BepInEx) was switched on.");
    }
    msg.push_str(" Restart Valheim to load it.");
    Ok(msg)
}

async fn workshop_add(id: &str, dir: &str, reference: &str) -> Result<String, String> {
    let wid = workshop_id(reference).ok_or("Paste a Steam Workshop link (…filedetails/?id=123456789) or the item's number.")?;
    let details = workshop_details(std::slice::from_ref(&wid)).await?;
    let d = details.first().ok_or("Steam didn't answer about that item.")?;
    if d["result"].as_i64() != Some(1) {
        return Err("Steam couldn't find that Workshop item (it may be private or removed).".into());
    }
    let app = d["consumer_app_id"].as_u64().unwrap_or(0);
    if app != steam_app(id) {
        return Err("That Workshop item is for a different game.".into());
    }
    let title = d["title"].as_str().unwrap_or("").to_string();
    let mod_ids = if id == "zomboid" {
        let ids = zomboid_mod_ids(d["description"].as_str().unwrap_or(""));
        if ids.is_empty() {
            return Err(format!("Couldn't find the Mod ID on {title}'s page. If it's a map or a collection, add its mods one by one."));
        }
        ids.join(";")
    } else {
        String::new()
    };
    let path = format!("{}/{WORKSHOP_LIST}", sh_q(dir));
    let mut list = parse_workshop_list(&ssh::run(format!("cat {path} 2>/dev/null; true")).await.unwrap_or_default());
    if list.iter().any(|(w, _, _)| *w == wid) {
        return Err(format!("{title} is already added."));
    }
    list.push((wid, mod_ids, title.clone()));
    workshop_apply(id, dir, &list).await?;
    ssh::run_with_input(format!("cat > {path}"), workshop_list_text(&list).into_bytes()).await?;
    Ok(format!("Added {title}. Restart the server: it downloads the mod when it starts."))
}

/// Writes the game's own config files from the list.
async fn workshop_apply(id: &str, dir: &str, list: &[(String, String, String)]) -> Result<(), String> {
    match id {
        "dst" => {
            let mut setup = String::from("-- Written by Homelab Manager (Mods tab). Mods to download when the server starts.\n");
            for (w, _, t) in list {
                setup.push_str(&format!("ServerModSetup(\"{w}\") -- {}\n", t.replace(['\n', '\r'], " ")));
            }
            write(dir, DST_SETUP, &setup).await?;
            let mut overrides = String::from("-- Written by Homelab Manager (Mods tab): the mods that are turned on.\nreturn {\n");
            for (w, _, _) in list {
                overrides.push_str(&format!("  [\"workshop-{w}\"] = {{ enabled = true }},\n"));
            }
            overrides.push_str("}\n");
            // Every shard (Master, Caves) needs it; Master is made if the server hasn't started yet.
            let shards = in_folder(dir, &format!("for d in '/w/{DST_CLUSTER}'/*/; do [ -f \"$d/server.ini\" ] && basename \"$d\"; done; true\n")).await?;
            let mut names: Vec<String> = shards.lines().map(str::trim).filter(|s| safe_name(s)).map(str::to_string).collect();
            if names.is_empty() {
                names.push("Master".into());
            }
            for s in names {
                write(dir, &format!("{DST_CLUSTER}/{s}/modoverrides.lua"), &overrides).await?;
            }
            Ok(())
        }
        "zomboid" => {
            let env = ssh::run(format!("grep -m1 '^SERVER_NAME=' {}/.env; true", sh_q(dir))).await?;
            let name = env.trim().trim_start_matches("SERVER_NAME=").trim_matches('"').to_string();
            if !safe_name(&name) {
                return Err("Couldn't read the world name from the server's settings.".into());
            }
            let rel = format!("data/Server/{name}.ini");
            let ini = read(dir, &rel).await?;
            if ini.trim().is_empty() {
                return Err("Start the server once first (it makes its settings file), then add mods.".into());
            }
            let items: Vec<&str> = list.iter().map(|(w, _, _)| w.as_str()).collect();
            let mods: Vec<&str> = list.iter().flat_map(|(_, m, _)| m.split(';')).filter(|m| !m.is_empty()).collect();
            write(dir, &rel, &set_ini(&ini, &[("WorkshopItems", items.join(";")), ("Mods", mods.join(";"))])).await
        }
        _ => Ok(()),
    }
}

/// Replaces `Key=...` lines (adds them if missing), keeping everything else.
fn set_ini(ini: &str, values: &[(&str, String)]) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut seen: Vec<&str> = Vec::new();
    for l in ini.lines() {
        if let Some((k, v)) = values.iter().find(|(k, _)| l.starts_with(&format!("{k}="))) {
            out.push(format!("{k}={v}"));
            seen.push(*k);
        } else {
            out.push(l.to_string());
        }
    }
    for (k, v) in values {
        if !seen.contains(k) {
            out.push(format!("{k}={v}"));
        }
    }
    out.join("\n") + "\n"
}

/// "https://content.luanti.org/packages/TenPlus1/mobs/" or "TenPlus1/mobs" -> "TenPlus1/mobs".
fn contentdb_ref(reference: &str) -> Option<String> {
    let r = reference.trim().trim_end_matches('/');
    let r = r.split("/packages/").nth(1).unwrap_or(r);
    let mut p = r.split('/');
    let (a, n) = (p.next()?, p.next()?);
    let s = format!("{a}/{n}");
    safe_ref(&s).then_some(s)
}

async fn luanti_add(dir: &str, reference: &str) -> Result<String, String> {
    let r = contentdb_ref(reference).ok_or("Search for a mod, or paste a ContentDB link like https://content.luanti.org/packages/TenPlus1/mobs/")?;
    let info = get_json(&format!("https://content.luanti.org/api/packages/{r}/")).await.map_err(|_| format!("Couldn't find {r} on ContentDB."))?;
    let title = info["title"].as_str().unwrap_or(&r).to_string();
    let kind = info["type"].as_str().unwrap_or("mod");
    if kind != "mod" && kind != "modpack" {
        return Err(format!("{title} is a {kind}, not a mod."));
    }
    let name = r.split('/').nth(1).unwrap_or("").to_string();
    let url = format!("https://content.luanti.org/packages/{r}/download/");
    // Unpack, find the folder with mod.conf/modpack.conf (or init.lua), and put it in mods/<name>.
    let out = in_folder(dir, &format!(
        "set -e\nwget -q -T 120 -O /tmp/m.zip '{url}' || {{ echo DOWNLOADFAIL; exit 0; }}\nrm -rf /tmp/x; mkdir -p /tmp/x; unzip -o -q /tmp/m.zip -d /tmp/x\n\
         src=$(dirname \"$(find /tmp/x -maxdepth 3 \\( -name mod.conf -o -name modpack.conf -o -name init.lua \\) | awk '{{ print length, $0 }}' | sort -n | head -1 | cut -d' ' -f2-)\")\n\
         [ -d \"$src\" ] || {{ echo NOMOD; exit 0; }}\n\
         d='/w/{LUANTI_MODS}/{name}'\nmkdir -p '/w/{LUANTI_MODS}'; rm -rf \"$d\"; cp -r \"$src\" \"$d\"\necho '{r}' > \"$d/.contentdb\"\n\
         chown -R \"$(stat -c %u:%g '/w/{LUANTI_MODS}')\" \"$d\"\necho OK\n"
    ))
    .await?;
    if out.contains("NOMOD") {
        return Err(format!("{title}'s download doesn't look like a Luanti mod."));
    }
    if !out.contains("OK") {
        return Err(format!("Couldn't download {title}."));
    }
    // Turn it on in the world (made at the first start).
    let world = read(dir, LUANTI_WORLD).await?;
    let mut note = String::new();
    if world.trim().is_empty() {
        note = " Start the server once, then add it again to turn it on in the world.".into();
    } else if kind == "mod" {
        write(dir, LUANTI_WORLD, &set_world_mod(&world, &name, true)).await?;
    } else {
        note = " It's a modpack: turn on the mods you want from it in data/worlds/world/world.mt (load_mod_<name> = true).".into();
    }
    Ok(format!("Installed {title}. Restart Luanti to load it.{note} If it needs other mods, Luanti's log says which: add those too."))
}

/// Sets `load_mod_<name> = true/false` in world.mt.
fn set_world_mod(world: &str, name: &str, on: bool) -> String {
    let key = format!("load_mod_{name}");
    let line = format!("{key} = {on}");
    let mut found = false;
    let mut out: Vec<String> = world
        .lines()
        .map(|l| {
            if l.split('=').next().map(str::trim) == Some(key.as_str()) {
                found = true;
                line.clone()
            } else {
                l.to_string()
            }
        })
        .collect();
    if !found {
        out.push(line);
    }
    out.join("\n") + "\n"
}

// ---------------------------------------------------------------- remove

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn game_mods_remove(id: String, item: String) -> Result<String, String> {
    source_for(&id).ok_or("This game doesn't have a Mods tab yet.")?;
    if !safe_name(&item) {
        return Err("That isn't a mod name.".into());
    }
    let dir = stack_dir(&id).await?;
    let msg = match id.as_str() {
        "valheim" => {
            in_folder(&dir, &format!("rm -rf '/w/{VALHEIM_PLUGINS}/{item}'\n")).await?;
            format!("Removed {item}. Restart Valheim to unload it.")
        }
        "dst" | "zomboid" => {
            let path = format!("{}/{WORKSHOP_LIST}", sh_q(&dir));
            let mut list = parse_workshop_list(&ssh::run(format!("cat {path} 2>/dev/null; true")).await.unwrap_or_default());
            let title = list.iter().find(|(w, _, _)| *w == item).map(|(_, _, t)| t.clone()).ok_or("That mod isn't in the list.")?;
            list.retain(|(w, _, _)| *w != item);
            workshop_apply(&id, &dir, &list).await?;
            ssh::run_with_input(format!("cat > {path}"), workshop_list_text(&list).into_bytes()).await?;
            format!("Removed {title}. Restart the server to unload it.")
        }
        "luanti" => {
            in_folder(&dir, &format!("rm -rf '/w/{LUANTI_MODS}/{item}'\n")).await?;
            let world = read(&dir, LUANTI_WORLD).await?;
            if !world.trim().is_empty() {
                write(&dir, LUANTI_WORLD, &set_world_mod(&world, &item, false)).await?;
            }
            format!("Removed {item}. Restart Luanti to unload it.")
        }
        _ => return Err("This game doesn't have a Mods tab yet.".into()),
    };
    crate::activity::log(&id, &msg).await;
    Ok(msg)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn references() {
        assert_eq!(thunderstore_ref("https://thunderstore.io/c/valheim/p/RandyKnapp/EpicLoot/"), Some(("RandyKnapp".into(), "EpicLoot".into())));
        assert_eq!(thunderstore_ref("RandyKnapp/EpicLoot"), Some(("RandyKnapp".into(), "EpicLoot".into())));
        assert_eq!(thunderstore_ref("RandyKnapp-EpicLoot-0.16.2"), Some(("RandyKnapp".into(), "EpicLoot".into())));
        assert_eq!(thunderstore_ref("https://thunderstore.io/c/valheim/p/a;b/c/"), None);
        assert_eq!(workshop_id("https://steamcommunity.com/sharedfiles/filedetails/?id=2847184248&searchtext="), Some("2847184248".into()));
        assert_eq!(workshop_id("2847184248"), Some("2847184248".into()));
        assert_eq!(workshop_id("12ab"), None);
        assert_eq!(contentdb_ref("https://content.luanti.org/packages/TenPlus1/mobs/"), Some("TenPlus1/mobs".into()));
        assert_eq!(contentdb_ref("TenPlus1/mobs"), Some("TenPlus1/mobs".into()));
        assert_eq!(contentdb_ref("../../etc"), None);
    }

    #[test]
    fn zomboid_ids() {
        let d = "Great mod!\n[b]Workshop ID: 2392709985[/b]\n[b]Mod ID: tsarslib[/b]\nMod ID: Brita_2\nMod ID: tsarslib";
        assert_eq!(zomboid_mod_ids(d), vec!["tsarslib", "Brita_2"]);
        assert!(zomboid_mod_ids("nothing here").is_empty());
    }

    #[test]
    fn config_files() {
        let ini = "PVP=true\nMods=old\nPublic=false";
        let out = set_ini(ini, &[("WorkshopItems", "1;2".into()), ("Mods", "a;b".into())]);
        assert_eq!(out, "PVP=true\nMods=a;b\nPublic=false\nWorkshopItems=1;2\n");
        assert_eq!(set_world_mod("gameid = minetest\nload_mod_mobs = false", "mobs", true), "gameid = minetest\nload_mod_mobs = true\n");
        assert_eq!(set_world_mod("gameid = minetest", "mobs", true), "gameid = minetest\nload_mod_mobs = true\n");
        let list = parse_workshop_list("123456\ta;b\tCool\tMod\nbad\n");
        assert_eq!(list, vec![("123456".into(), "a;b".into(), "Cool\tMod".into())]);
        assert_eq!(base64(b"hello"), "aGVsbG8=");
    }
}
