//! Mod manager for every Minecraft server: the main NeoForge one, and the ones
//! added from the catalog (Fabric, Forge, NeoForge, modpacks: mods; Paper:
//! plugins). Which loader and Minecraft version a server runs is worked out
//! from its files, so the right mods are offered for each.
//!
//! Mods are .jar files in the server's `mods` (or `plugins`) folder. Disabling
//! moves a jar to `mods-disabled` (the server ignores it there), so nothing is
//! lost by accident.
//! Every file name is checked before it reaches the server, and downloads are
//! only accepted from Modrinth's CDN with a matching SHA-512.
//! Changes take effect when the server restarts.

use serde::Serialize;

use crate::ssh;

/// Used when the server's version can't be read.
const MC_FALLBACK: &str = "1.21.1";

/// The NeoForge version in the server's compose.yaml ("21.1.228", "26.3.0.119").
pub async fn current_neoforge() -> Option<String> {
    let out = ssh::run("grep -o 'neoforge/[0-9][0-9.]*/unix_args' /opt/homelab/minecraft/compose.yaml 2>/dev/null | head -1 | cut -d/ -f2; true".into()).await.ok()?;
    let v = out.trim().to_string();
    neo_to_mc(&v).map(|_| v)
}

/// The Minecraft version a NeoForge version is for:
/// "21.1.228" -> "1.21.1", "21.0.5" -> "1.21", "26.3.0.119" -> "26.3", "26.1.2.130" -> "26.1.2".
pub fn neo_to_mc(neo: &str) -> Option<String> {
    if neo.is_empty() || neo.len() > 20 {
        return None;
    }
    let p: Vec<u32> = neo.split('.').map(|x| x.parse().ok()).collect::<Option<_>>()?;
    match p.as_slice() {
        [a, b, _] if *a < 26 => Some(if *b == 0 { format!("1.{a}") } else { format!("1.{a}.{b}") }),
        [a, b, c, _] if *a >= 26 => Some(if *c == 0 { format!("{a}.{b}") } else { format!("{a}.{b}.{c}") }),
        _ => None,
    }
}

/// The Minecraft version the server runs right now.
pub async fn mc_game_version() -> String {
    current_neoforge().await.and_then(|v| neo_to_mc(&v)).unwrap_or_else(|| MC_FALLBACK.into())
}

#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct McMod {
    file: String,
    enabled: bool,
    size: u64,
    /// Used to look the mod up on Modrinth (name, icon, project id).
    sha1: String,
}

#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct McInfo {
    /// Modrinth loader: "neoforge", "fabric", "forge", "quilt", "paper", or "vanilla" (no mods).
    loader: String,
    game_version: String,
    /// "26.3.0.119", for the players' modpack (NeoForge servers only).
    neoforge: Option<String>,
    /// "mods" or "plugins" (Paper).
    folder: String,
}

/// Where a Minecraft server keeps its files, and what it runs.
struct Target {
    /// Its data folder, shell-quoted.
    data: String,
    info: McInfo,
}

/// Works out a server's loader and version from its compose file and data folder.
async fn target(server: &str) -> Result<Target, String> {
    let dir = if server == "minecraft" { "/opt/homelab/minecraft".to_string() } else { crate::docker::stack_dir(server).await? };
    let data = crate::docker::sh_q(&format!("{dir}/data"));
    let compose = crate::docker::sh_q(&format!("{dir}/compose.yaml"));
    let out = ssh::run_script(format!(
        "cd {data} 2>/dev/null || {{ echo NODATA; exit 0; }}\n\
         echo @@TYPE@@; grep -E '^[[:space:]]*-?[[:space:]]*TYPE[:=]' {compose} 2>/dev/null | head -1\n\
         echo @@VERSION@@; grep -E '^[[:space:]]*-?[[:space:]]*VERSION[:=]' {compose} 2>/dev/null | head -1\n\
         echo @@NEOARGS@@; grep -o 'neoforge/[0-9][0-9.]*/unix_args' {compose} 2>/dev/null | head -1 | cut -d/ -f2\n\
         echo @@FILES@@; for d in libraries/net/neoforged libraries/net/minecraftforge libraries/net/fabricmc .fabric libraries/org/quiltmc plugins; do [ -e \"$d\" ] && echo \"$d\"; done; ls paper*.jar purpur*.jar 2>/dev/null | head -1\n\
         echo @@NEOLIB@@; ls libraries/net/neoforged/neoforge 2>/dev/null | sort -V | tail -1\n\
         echo @@LOG@@; grep -aom1 'Starting minecraft server version [0-9A-Za-z.\\-]*' logs/latest.log 2>/dev/null\n\
         echo @@END@@\n"
    ))
    .await?;
    if out.trim() == "NODATA" {
        return Err(format!("{server} has no data folder, so its mods can't be managed here."));
    }
    let neo_args = crate::players::section(&out, "NEOARGS").trim().to_string();
    let neo_lib = crate::players::section(&out, "NEOLIB").trim().to_string();
    let neoforge = [neo_args, neo_lib].into_iter().find(|v| neo_to_mc(v).is_some());
    Ok(Target { data, info: detect(&out, neoforge) })
}

/// The loader, folder and Minecraft version from `target`'s output (kept separate so it can be tested).
fn detect(out: &str, neoforge: Option<String>) -> McInfo {
    let sec = |n: &str| crate::players::section(out, n).trim().to_string();
    let env_value = |line: String| line.split(|c: char| c == ':' || c == '=').nth(1).map(|v| v.split('#').next().unwrap_or("").trim().trim_matches(|c: char| c == '"' || c == '\'').to_string()).unwrap_or_default();
    let ty = env_value(sec("TYPE")).to_ascii_uppercase();
    let files = sec("FILES");
    let has = |f: &str| files.lines().any(|l| l.trim() == f || l.trim().starts_with(f));
    let loader = match ty.as_str() {
        "PAPER" | "PURPUR" | "SPIGOT" | "BUKKIT" | "FOLIA" => "paper",
        "FABRIC" => "fabric",
        "QUILT" => "quilt",
        "FORGE" => "forge",
        "NEOFORGE" => "neoforge",
        "VANILLA" => "vanilla",
        _ if neoforge.is_some() || has("libraries/net/neoforged") => "neoforge",
        _ if has("libraries/net/minecraftforge") => "forge",
        _ if has("libraries/org/quiltmc") => "quilt",
        _ if has("libraries/net/fabricmc") || has(".fabric") => "fabric",
        _ if has("plugins") || has("paper") || has("purpur") => "paper",
        _ => "vanilla",
    };
    let from_log = sec("LOG").rsplit(' ').next().map(str::to_string).filter(|v| v.chars().next().is_some_and(|c| c.is_ascii_digit()));
    let from_env = Some(env_value(sec("VERSION"))).filter(|v| v.chars().next().is_some_and(|c| c.is_ascii_digit()));
    let from_neo = if loader == "neoforge" { neoforge.as_deref().and_then(neo_to_mc) } else { None };
    McInfo {
        loader: loader.into(),
        game_version: from_neo.or(from_log).or(from_env).unwrap_or_else(|| MC_FALLBACK.into()),
        neoforge: if loader == "neoforge" { neoforge } else { None },
        folder: if loader == "paper" { "plugins" } else { "mods" }.into(),
    }
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn mc_info(server: String) -> Result<McInfo, String> {
    Ok(target(&server).await?.info)
}

/// Desktop app: write a file the user picked in a Save dialog (the players' modpack).
#[cfg(feature = "desktop")]
#[tauri::command]
pub async fn save_file(path: String, data: Vec<u8>) -> Result<(), String> {
    if data.len() > 50_000_000 {
        return Err("That file is too big.".into());
    }
    std::fs::write(&path, data).map_err(|e| format!("Couldn't save {path}: {e}"))
}

/// Mods put aside when Minecraft was upgraded (data/mods-for-<old version>).
#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct OldMods {
    /// The Minecraft version they were for.
    game_version: String,
    mods: Vec<McMod>,
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn mc_old_mods(server: String) -> Result<Vec<OldMods>, String> {
    let t = target(&server).await?;
    let out = ssh::run(format!(
        "cd {} 2>/dev/null || exit 0; for d in mods-for-*; do [ -d \"$d\" ] || continue; \
         for f in \"$d\"/*.jar; do [ -e \"$f\" ] || continue; \
         printf '%s\\t%s\\t%s\\t%s\\n' \"$d\" \"${{f##*/}}\" \"$(stat -c %s \"$f\")\" \"$(sha1sum \"$f\" | cut -d' ' -f1)\"; \
         done; done",
        t.data
    ))
    .await?;
    Ok(parse_old(&out))
}

/// Delete a folder of put-aside mods (after their new versions are installed).
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn mc_old_mods_remove(server: String, game_version: String) -> Result<(), String> {
    if game_version.is_empty() || game_version.len() > 12 || !game_version.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return Err("Unexpected Minecraft version.".into());
    }
    let t = target(&server).await?;
    ssh::run(format!("cd {} && rm -rf 'mods-for-{game_version}'", t.data)).await.map(|_| ())
}

fn parse_old(out: &str) -> Vec<OldMods> {
    let mut groups: Vec<OldMods> = Vec::new();
    for l in out.lines() {
        let mut it = l.split('\t');
        let (Some(dir), Some(file), Some(size), Some(sha1)) = (it.next(), it.next(), it.next(), it.next()) else { continue };
        let Some(v) = dir.strip_prefix("mods-for-") else { continue };
        let m = McMod { file: file.to_string(), enabled: false, size: size.parse().unwrap_or(0), sha1: sha1.to_string() };
        match groups.iter_mut().find(|g| g.game_version == v) {
            Some(g) => g.mods.push(m),
            None => groups.push(OldMods { game_version: v.to_string(), mods: vec![m] }),
        }
    }
    groups
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn mc_list_mods(server: String) -> Result<Vec<McMod>, String> {
    let t = target(&server).await?;
    let on = t.info.folder.as_str();
    let out = ssh::run(format!(
        "cd {data} && mkdir -p {on} {on}-disabled && for d in {on} {on}-disabled; do \
         for f in \"$d\"/*.jar; do [ -e \"$f\" ] || continue; \
         printf '%s\\t%s\\t%s\\t%s\\n' \"$d\" \"${{f##*/}}\" \"$(stat -c %s \"$f\")\" \"$(sha1sum \"$f\" | cut -d' ' -f1)\"; \
         done; done",
        data = t.data
    ))
    .await?;
    Ok(parse_list(&out, on))
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn mc_set_enabled(server: String, file: String, enabled: bool) -> Result<(), String> {
    check_name(&file)?;
    let t = target(&server).await?;
    let on = t.info.folder.as_str();
    let off = format!("{on}-disabled");
    let (from, to) = if enabled { (off.as_str(), on) } else { (on, off.as_str()) };
    ssh::run(format!("cd {} && mkdir -p {to} && [ -e '{from}/{file}' ] && mv -f '{from}/{file}' '{to}/{file}'", t.data))
        .await
        .map_err(|e| if e.contains("without saying why") { format!("{file} wasn't found.") } else { e })?;
    crate::activity::log(&server, &format!("{} {file}", if enabled { "Turned on" } else { "Turned off" })).await;
    Ok(())
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn mc_remove_mod(server: String, file: String) -> Result<(), String> {
    check_name(&file)?;
    let t = target(&server).await?;
    let on = t.info.folder.as_str();
    ssh::run(format!("cd {} && rm -f '{on}/{file}' '{on}-disabled/{file}'", t.data)).await?;
    crate::activity::log(&server, &format!("Removed {file}")).await;
    Ok(())
}

/// Download a mod file from Modrinth straight onto the server.
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn mc_install_url(server: String, url: String, file: String, sha512: String) -> Result<(), String> {
    check_name(&file)?;
    if !url.starts_with("https://cdn.modrinth.com/data/")
        || !url.chars().all(|c| c.is_ascii_alphanumeric() || "/:._-+%".contains(c))
    {
        return Err("Only downloads from Modrinth are allowed.".into());
    }
    if sha512.len() != 128 || !sha512.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("Missing or invalid checksum for the download.".into());
    }
    let t = target(&server).await?;
    let on = t.info.folder.as_str();
    ssh::run_script(format!(
        r#"set -u
cd {data} && mkdir -p {on} && cd {on} || exit 1
T=$(mktemp .download.XXXXXX) || exit 1
if command -v curl >/dev/null; then curl -fsSL --max-time 300 -o "$T" '{url}'; else wget -q -T 300 -O "$T" '{url}'; fi || {{ rm -f "$T"; echo "Download failed." >&2; exit 1; }}
echo '{sha512}  '"$T" | sha512sum -c --quiet >/dev/null 2>&1 || {{ rm -f "$T"; echo "The download didn't match its checksum, so it was thrown away." >&2; exit 1; }}
rm -f '../{on}-disabled/{file}'
mv -f "$T" '{file}'
"#,
        data = t.data
    ))
    .await?;
    crate::activity::log(&server, &format!("Installed {file}")).await;
    Ok(())
}

/// Upload a .jar from this PC. The file arrives as the raw request body; its
/// name comes in the `x-filename` header and the server in `x-server`.
#[cfg(feature = "desktop")]
#[tauri::command]
pub async fn mc_upload_mod(request: tauri::ipc::Request<'_>) -> Result<(), String> {
    let tauri::ipc::InvokeBody::Raw(data) = request.body() else {
        return Err("No file was sent.".into());
    };
    let header = |k: &str| request.headers().get(k).and_then(|v| v.to_str().ok()).map(str::to_string);
    let file = header("x-filename").ok_or("No file name was sent.")?;
    let server = header("x-server").unwrap_or_else(|| "minecraft".into());
    upload_mod(server, file, data.clone()).await
}

/// Shared by the desktop app and the web version.
pub async fn upload_mod(server: String, file: String, data: Vec<u8>) -> Result<(), String> {
    check_name(&file)?;
    if !data.starts_with(b"PK") {
        return Err(format!("{file} isn't a valid .jar file."));
    }
    let t = target(&server).await?;
    let on = t.info.folder.as_str();
    ssh::run_with_input(
        format!("cd {} && mkdir -p {on} && cd {on} && T=$(mktemp .upload.XXXXXX) && cat > \"$T\" && rm -f '../{on}-disabled/{file}' && mv -f \"$T\" '{file}'", t.data),
        data,
    )
    .await?;
    crate::activity::log(&server, &format!("Uploaded {file}")).await;
    Ok(())
}

/// Mod jar names only: no paths, no quotes, nothing a shell would interpret.
fn check_name(file: &str) -> Result<(), String> {
    let ok = file.ends_with(".jar")
        && file.len() <= 200
        && !file.starts_with(['.', '-'])
        && file.chars().all(|c| c.is_ascii_alphanumeric() || "._+-".contains(c));
    if ok {
        Ok(())
    } else {
        Err(format!("'{file}' isn't an allowed mod file name (letters, digits and . _ + - only, ending in .jar)."))
    }
}

/// Lines of "<folder>\t<file>\t<size>\t<sha1>"; `on` is the enabled folder ("mods" or "plugins").
fn parse_list(out: &str, on: &str) -> Vec<McMod> {
    let mut mods: Vec<McMod> = out
        .lines()
        .filter_map(|l| {
            let mut it = l.split('\t');
            let dir = it.next()?;
            let file = it.next()?.to_string();
            let size = it.next()?.parse().ok()?;
            let sha1 = it.next()?.to_string();
            Some(McMod { file, enabled: dir == on, size, sha1 })
        })
        .collect();
    mods.sort_by(|a, b| a.file.to_lowercase().cmp(&b.file.to_lowercase()));
    mods
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert!(check_name("create-1.21.1-6.0.10.jar").is_ok());
        assert!(check_name("mmoecon-1.1.3+zelezo-counts.1-1.21.1-NeoForge.jar").is_ok());
        assert!(check_name("FarmersDelight-1.21.1-1.3.4.jar").is_ok());
        assert!(check_name("../server.jar").is_err());
        assert!(check_name("a b.jar").is_err());
        assert!(check_name("x'.jar").is_err());
        assert!(check_name("evil.sh").is_err());
        assert!(check_name(".hidden.jar").is_err());
    }

    #[test]
    fn parses_list() {
        let out = "mods\tcreate.jar\t100\tabc\nmods-disabled\tJade.jar\t50\tdef\nbad line\n";
        let m = parse_list(out, "mods");
        assert_eq!(m.len(), 2);
        assert_eq!(m[0], McMod { file: "create.jar".into(), enabled: true, size: 100, sha1: "abc".into() });
        assert!(!m[1].enabled);
    }

    #[test]
    fn minecraft_versions_from_neoforge() {
        assert_eq!(neo_to_mc("21.1.228").as_deref(), Some("1.21.1"));
        assert_eq!(neo_to_mc("21.0.5").as_deref(), Some("1.21"));
        assert_eq!(neo_to_mc("21.10.3").as_deref(), Some("1.21.10"));
        assert_eq!(neo_to_mc("26.3.0.119").as_deref(), Some("26.3"));
        assert_eq!(neo_to_mc("26.1.2.130").as_deref(), Some("26.1.2"));
        assert_eq!(neo_to_mc("26.3.0.1-beta"), None);
        assert_eq!(neo_to_mc(""), None);
    }

    #[test]
    fn detects_loader() {
        let paper = detect("@@TYPE@@\n      TYPE: PAPER\n@@VERSION@@\n      VERSION: LATEST\n@@NEOARGS@@\n\n@@FILES@@\nplugins\n@@NEOLIB@@\n\n@@LOG@@\nStarting minecraft server version 1.21.4\n@@END@@\n", None);
        assert_eq!((paper.loader.as_str(), paper.folder.as_str(), paper.game_version.as_str()), ("paper", "plugins", "1.21.4"));
        let fabric = detect("@@TYPE@@\n      - TYPE=FABRIC\n@@VERSION@@\n      VERSION: \"1.20.1\"\n@@FILES@@\n.fabric\n@@LOG@@\n\n@@END@@\n", None);
        assert_eq!((fabric.loader.as_str(), fabric.folder.as_str(), fabric.game_version.as_str()), ("fabric", "mods", "1.20.1"));
        let neo = detect("@@TYPE@@\n\n@@FILES@@\nlibraries/net/neoforged\n@@LOG@@\n\n@@END@@\n", Some("21.1.228".into()));
        assert_eq!((neo.loader.as_str(), neo.game_version.as_str(), neo.neoforge.as_deref()), ("neoforge", "1.21.1", Some("21.1.228")));
        let plain = detect("@@TYPE@@\n  TYPE: VANILLA\n@@FILES@@\n\n@@END@@\n", None);
        assert_eq!(plain.loader, "vanilla");
    }

    #[test]
    fn put_aside_mods() {
        let g = parse_old("mods-for-1.21.1\tcreate.jar\t10\tabc\nmods-for-1.21.1\tjei.jar\t5\tdef\nnope\tx.jar\t1\tz\n");
        assert_eq!(g.len(), 1);
        assert_eq!(g[0].game_version, "1.21.1");
        assert_eq!(g[0].mods.len(), 2);
    }
}
