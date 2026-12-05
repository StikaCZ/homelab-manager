//! Mod manager for the Minecraft server (NeoForge).
//!
//! Mods are .jar files in the server's `mods` folder. Disabling moves a jar to
//! `mods-disabled` (NeoForge ignores it there), so nothing is lost by accident.
//! Every file name is checked before it reaches the server, and downloads are
//! only accepted from Modrinth's CDN with a matching SHA-512.
//! Changes take effect when the server restarts.

use serde::Serialize;

use crate::ssh;

/// Where the Minecraft stack keeps its mods.
const MC_DATA: &str = "/opt/homelab/minecraft/data";
/// What the server runs, used to filter Modrinth results.
pub const MC_LOADER: &str = "neoforge";
pub const MC_VERSION: &str = "1.21.1";

#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct McMod {
    file: String,
    enabled: bool,
    size: u64,
    /// Used to look the mod up on Modrinth (name, icon, project id).
    sha1: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McInfo {
    loader: &'static str,
    game_version: &'static str,
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub fn mc_info() -> McInfo {
    McInfo { loader: MC_LOADER, game_version: MC_VERSION }
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn mc_list_mods() -> Result<Vec<McMod>, String> {
    let out = ssh::run(format!(
        "cd {MC_DATA} && mkdir -p mods mods-disabled && for d in mods mods-disabled; do \
         for f in \"$d\"/*.jar; do [ -e \"$f\" ] || continue; \
         printf '%s\\t%s\\t%s\\t%s\\n' \"$d\" \"${{f##*/}}\" \"$(stat -c %s \"$f\")\" \"$(sha1sum \"$f\" | cut -d' ' -f1)\"; \
         done; done"
    ))
    .await?;
    Ok(parse_list(&out))
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn mc_set_enabled(file: String, enabled: bool) -> Result<(), String> {
    check_name(&file)?;
    let (from, to) = if enabled { ("mods-disabled", "mods") } else { ("mods", "mods-disabled") };
    ssh::run(format!(
        "cd {MC_DATA} && mkdir -p {to} && [ -e '{from}/{file}' ] && mv -f '{from}/{file}' '{to}/{file}'"
    ))
    .await
    .map(|_| ())
    .map_err(|e| if e.contains("without saying why") { format!("{file} wasn't found.") } else { e })
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn mc_remove_mod(file: String) -> Result<(), String> {
    check_name(&file)?;
    ssh::run(format!("cd {MC_DATA} && rm -f 'mods/{file}' 'mods-disabled/{file}'"))
        .await
        .map(|_| ())
}

/// Download a mod file from Modrinth straight onto the server.
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn mc_install_url(url: String, file: String, sha512: String) -> Result<(), String> {
    check_name(&file)?;
    if !url.starts_with("https://cdn.modrinth.com/data/")
        || !url.chars().all(|c| c.is_ascii_alphanumeric() || "/:._-+%".contains(c))
    {
        return Err("Only downloads from Modrinth are allowed.".into());
    }
    if sha512.len() != 128 || !sha512.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("Missing or invalid checksum for the download.".into());
    }
    ssh::run_script(format!(
        r#"set -u
cd {MC_DATA}/mods || exit 1
T=.download.tmp
if command -v curl >/dev/null; then curl -fsSL --max-time 300 -o "$T" '{url}'; else wget -q -T 300 -O "$T" '{url}'; fi || {{ rm -f "$T"; echo "Download failed." >&2; exit 1; }}
echo '{sha512}  '"$T" | sha512sum -c --quiet >/dev/null 2>&1 || {{ rm -f "$T"; echo "The download didn't match its checksum, so it was thrown away." >&2; exit 1; }}
rm -f '../mods-disabled/{file}'
mv -f "$T" '{file}'
"#
    ))
    .await
    .map(|_| ())
}

/// Upload a .jar from this PC. The file arrives as the raw request body; its
/// name comes in the `x-filename` header.
#[cfg(feature = "desktop")]
#[tauri::command]
pub async fn mc_upload_mod(request: tauri::ipc::Request<'_>) -> Result<(), String> {
    let tauri::ipc::InvokeBody::Raw(data) = request.body() else {
        return Err("No file was sent.".into());
    };
    let file = request
        .headers()
        .get("x-filename")
        .and_then(|v| v.to_str().ok())
        .ok_or("No file name was sent.")?
        .to_string();
    upload_mod(file, data.clone()).await
}

/// Shared by the desktop app and the web version.
pub async fn upload_mod(file: String, data: Vec<u8>) -> Result<(), String> {
    check_name(&file)?;
    if !data.starts_with(b"PK") {
        return Err(format!("{file} isn't a valid .jar file."));
    }
    ssh::run_with_input(
        format!(
            "cd {MC_DATA}/mods && cat > .upload.tmp && rm -f '../mods-disabled/{file}' && mv -f .upload.tmp '{file}'"
        ),
        data,
    )
    .await
    .map(|_| ())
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

fn parse_list(out: &str) -> Vec<McMod> {
    let mut mods: Vec<McMod> = out
        .lines()
        .filter_map(|l| {
            let mut it = l.split('\t');
            let dir = it.next()?;
            let file = it.next()?.to_string();
            let size = it.next()?.parse().ok()?;
            let sha1 = it.next()?.to_string();
            Some(McMod { file, enabled: dir == "mods", size, sha1 })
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
        let m = parse_list(out);
        assert_eq!(m.len(), 2);
        assert_eq!(m[0], McMod { file: "create.jar".into(), enabled: true, size: 100, sha1: "abc".into() });
        assert!(!m[1].enabled);
    }
}
