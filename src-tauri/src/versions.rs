//! Which version each server runs, and switching versions (update or roll back).
//!
//! - Terraria:  tModLoader stable releases from GitHub. The server program in
//!              ~/tModLoaderServer/server is swapped (the previous one is kept
//!              as server.prev); world, mods and settings aren't touched.
//! - Minecraft: NeoForge 21.1.x (all for Minecraft 1.21.1, so mods and world
//!              stay compatible), installed with the official installer.
//! - Rust:      Steam only offers the newest build; "update" = restart.
//! - Others:    the Docker image tag (e.g. Jellyfin, n8n), from Docker Hub.
//!
//! Every switch makes a backup first (same as "Backup now").

use serde::Serialize;

use crate::docker::{service_action, stack_containers};
use crate::maintenance::backup_service;
use crate::ssh;

#[derive(Serialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct VersionInfo {
    /// docker | tmodloader | neoforge | rust
    kind: &'static str,
    /// What this is a version of, e.g. "tModLoader".
    product: String,
    current: Option<String>,
    latest: Option<String>,
    /// Newest first. Empty when only "update to newest" is possible.
    available: Vec<String>,
    note: Option<String>,
}

/// Fetch a URL on the server (curl or wget), stdout = body.
fn fetch(url: &str) -> String {
    format!("if command -v curl >/dev/null; then curl -fsSL --max-time 25 '{url}'; else wget -q -T 25 -O - '{url}'; fi")
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn versions_info(id: String) -> Result<VersionInfo, String> {
    stack_containers(&id).await?;
    match id.as_str() {
        "terraria" => tml_info().await,
        "minecraft" => neo_info().await,
        "rust" => Ok(VersionInfo {
            kind: "rust",
            product: "Rust".into(),
            note: Some("Rust installs the newest version from Steam every time it starts, so Update = Restart. Steam doesn't offer older Rust versions.".into()),
            ..Default::default()
        }),
        _ => docker_info(&id).await,
    }
}

/// Switch to `version` (use the `latest` value from versions_info to update).
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn versions_switch(id: String, version: String) -> Result<String, String> {
    stack_containers(&id).await?;
    if id == "rust" {
        service_action(id, "restart".into()).await?;
        return Ok("Rust restarted and installed the newest version from Steam.".into());
    }
    let info = versions_info(id.clone()).await?;
    if !info.available.contains(&version) {
        return Err(format!("{version} isn't an available {} version.", info.product));
    }
    if info.current.as_deref() == Some(version.as_str()) {
        return Ok(format!("Already on {} {version}.", info.product));
    }
    let backup = backup_service(id.clone()).await.map_err(|e| format!("The backup before switching failed, so nothing was changed: {e}"))?;
    match info.kind {
        "tmodloader" => tml_switch(&version).await?,
        "neoforge" => neo_switch(info.current.as_deref().unwrap_or(""), &version).await?,
        _ => docker_switch(&id, &version).await?,
    }
    Ok(format!("Switched to {} {version}. Backup made first: {backup}", info.product))
}

fn semver_key(v: &str) -> Vec<u64> {
    v.trim_start_matches('v').split(['.', '-']).map(|p| p.parse().unwrap_or(0)).collect()
}

fn sort_newest_first(list: &mut Vec<String>) {
    list.sort_by(|a, b| semver_key(b).cmp(&semver_key(a)));
    list.dedup();
}

// ---------------------------------------------------------------- Terraria / tModLoader

const TML: &str = "$HOME/tModLoaderServer";

async fn tml_info() -> Result<VersionInfo, String> {
    let out = ssh::run_script(format!(
        "echo @@CUR@@; cat {TML}/server/.homelab-version 2>/dev/null || docker logs terraria 2>&1 | grep -o 'tModLoader v[0-9.]*' | tail -1 | cut -d' ' -f2\n\
         echo @@REL@@; {}\n",
        fetch("https://api.github.com/repos/tModLoader/tModLoader/releases?per_page=40")
    ))
    .await?;
    let cur = out.split("@@REL@@").next().unwrap_or("").replace("@@CUR@@", "").trim().to_string();
    let rel = out.split("@@REL@@").nth(1).unwrap_or("[]");
    let mut available: Vec<String> = serde_json::from_str::<Vec<serde_json::Value>>(rel)
        .unwrap_or_default()
        .iter()
        .filter(|r| r["prerelease"] == false && r["draft"] == false)
        .filter(|r| r["assets"].as_array().is_some_and(|a| a.iter().any(|x| x["name"] == "tModLoader.zip")))
        .filter_map(|r| r["tag_name"].as_str().map(String::from))
        .filter(|t| is_tml_tag(t))
        .collect();
    sort_newest_first(&mut available);
    let mut info = VersionInfo {
        kind: "tmodloader",
        product: "tModLoader".into(),
        current: (!cur.is_empty()).then_some(cur),
        latest: available.first().cloned(),
        available,
        note: Some("Players' tModLoader must match the server. Steam updates the game for them, so after a Steam update, update the server too. After switching, use \"Update all mods\" in the Mods tab.".into()),
    };
    if info.available.is_empty() {
        info.note = Some("Couldn't get the list of tModLoader releases from GitHub.".into());
    }
    Ok(info)
}

fn is_tml_tag(t: &str) -> bool {
    t.starts_with('v') && t.len() <= 20 && t[1..].split('.').count() >= 3 && t[1..].chars().all(|c| c.is_ascii_digit() || c == '.')
}

async fn tml_switch(tag: &str) -> Result<(), String> {
    if !is_tml_tag(tag) {
        return Err(format!("'{tag}' isn't a tModLoader version."));
    }
    ssh::run_script(format!(
        r#"
set -u
T={TML}; NEW="$T/server.new"
rm -rf "$NEW" /tmp/hm-tml.zip; mkdir -p "$NEW"
URL=https://github.com/tModLoader/tModLoader/releases/download/{tag}/tModLoader.zip
if command -v curl >/dev/null; then curl -fsSL --max-time 600 -o /tmp/hm-tml.zip "$URL"; else wget -q -T 600 -O /tmp/hm-tml.zip "$URL"; fi || {{ echo "Download of tModLoader {tag} failed." >&2; exit 1; }}
python3 -m zipfile -e /tmp/hm-tml.zip "$NEW" || {{ echo "Couldn't unpack tModLoader {tag}." >&2; exit 1; }}
[ -f "$NEW/tModLoader.dll" ] || {{ echo "The download doesn't look like a tModLoader server." >&2; rm -rf "$NEW"; exit 1; }}
# keep the bundled .NET runtime (the container can't download one)
[ -d "$T/server/dotnet" ] && [ ! -d "$NEW/dotnet" ] && cp -a "$T/server/dotnet" "$NEW/"
find "$NEW" -name '*.sh' -exec chmod +x {{}} +
echo "{tag}" > "$NEW/.homelab-version"
cd /opt/homelab/terraria && docker compose stop >/dev/null 2>&1
rm -rf "$T/server.prev"; mv "$T/server" "$T/server.prev" && mv "$NEW" "$T/server"
docker compose start >/dev/null 2>&1 || {{ echo "tModLoader {tag} is installed, but Terraria didn't start again. The previous version is in server.prev." >&2; exit 1; }}
rm -f /tmp/hm-tml.zip
"#
    ))
    .await
    .map(|_| ())
}

// ---------------------------------------------------------------- Minecraft / NeoForge

const MC_DIR: &str = "/opt/homelab/minecraft";

async fn neo_info() -> Result<VersionInfo, String> {
    let out = ssh::run_script(format!(
        "echo @@CUR@@; grep -o 'neoforge/[0-9][0-9.]*/unix_args' {MC_DIR}/compose.yaml | head -1 | cut -d/ -f2\n\
         echo @@META@@; {}\n",
        fetch("https://maven.neoforged.net/releases/net/neoforged/neoforge/maven-metadata.xml")
    ))
    .await?;
    let cur = out.split("@@META@@").next().unwrap_or("").replace("@@CUR@@", "").trim().to_string();
    let meta = out.split("@@META@@").nth(1).unwrap_or("");
    // Same Minecraft version only: 21.1.x for 1.21.1
    let prefix = cur.rsplitn(2, '.').nth(1).map(|p| format!("{p}.")).unwrap_or_else(|| "21.1.".into());
    let mut available: Vec<String> = meta
        .split("<version>")
        .skip(1)
        .filter_map(|s| s.split("</version>").next())
        .filter(|v| v.starts_with(&prefix) && is_neo_version(v))
        .map(String::from)
        .collect();
    sort_newest_first(&mut available);
    available.truncate(40);
    Ok(VersionInfo {
        kind: "neoforge",
        product: "NeoForge".into(),
        current: (!cur.is_empty()).then_some(cur),
        latest: available.first().cloned(),
        note: Some(format!(
            "Only NeoForge {prefix}x is listed: all for the same Minecraft version, so your mods and world keep working. Players need a matching NeoForge."
        )),
        available,
    })
}

fn is_neo_version(v: &str) -> bool {
    v.len() <= 16 && v.split('.').count() == 3 && v.chars().all(|c| c.is_ascii_digit() || c == '.')
}

async fn neo_switch(old: &str, new: &str) -> Result<(), String> {
    if !is_neo_version(new) || !is_neo_version(old) {
        return Err("Unexpected NeoForge version.".into());
    }
    ssh::run_script(format!(
        r#"
set -u
cd {MC_DIR} || exit 1
J=/tmp/hm-neoforge-{new}-installer.jar
URL=https://maven.neoforged.net/releases/net/neoforged/neoforge/{new}/neoforge-{new}-installer.jar
if command -v curl >/dev/null; then curl -fsSL --max-time 300 -o "$J" "$URL"; else wget -q -T 300 -O "$J" "$URL"; fi || {{ echo "Download of the NeoForge {new} installer failed." >&2; exit 1; }}
docker compose stop >/dev/null 2>&1
docker run --rm -u 1000:1000 -e HOME=/tmp -v {MC_DIR}/data:/data -v "$J":/installer.jar:ro -w /data eclipse-temurin:21-jre \
  java -jar /installer.jar --installServer /data > /tmp/hm-neoforge.log 2>&1
if [ ! -f data/libraries/net/neoforged/neoforge/{new}/unix_args.txt ]; then
  tail -3 /tmp/hm-neoforge.log >&2; docker compose start >/dev/null 2>&1
  echo "The NeoForge {new} installer didn't finish, so the server was started again on {old}." >&2; exit 1
fi
sed -i 's#neoforge/{old}/unix_args.txt#neoforge/{new}/unix_args.txt#' compose.yaml
docker compose up -d >/dev/null 2>&1 || {{ echo "NeoForge {new} is installed but the server didn't start." >&2; exit 1; }}
rm -f "$J"
"#
    ))
    .await
    .map(|_| ())
}

// ---------------------------------------------------------------- Docker image services

async fn docker_info(id: &str) -> Result<VersionInfo, String> {
    let names = stack_containers(id).await?;
    let c = names.first().ok_or("No container.")?;
    let out = ssh::run(format!(
        "img=$(docker inspect -f '{{{{.Config.Image}}}}' {c}); echo \"$img\"; \
         docker image inspect -f '{{{{index .Config.Labels \"org.opencontainers.image.version\"}}}}' \"$img\" 2>/dev/null"
    ))
    .await?;
    let mut lines = out.lines();
    let image = lines.next().unwrap_or("").trim().to_string();
    let label_version = lines.next().unwrap_or("").trim().to_string();
    let (repo, tag) = split_image(&image);
    let hub = hub_repo(&repo);
    let tags_json = ssh::run(fetch(&format!("https://hub.docker.com/v2/repositories/{hub}/tags?page_size=100&ordering=last_updated"))).await.unwrap_or_default();
    let mut available: Vec<String> = serde_json::from_str::<serde_json::Value>(&tags_json)
        .ok()
        .and_then(|v| v["results"].as_array().cloned())
        .unwrap_or_default()
        .iter()
        .filter_map(|t| t["name"].as_str().map(String::from))
        .filter(|t| is_plain_version(t))
        .collect();
    sort_newest_first(&mut available);
    available.truncate(30);
    let latest = available.first().cloned();
    available.insert(0, "latest".into());
    let current = if tag == "latest" && !label_version.is_empty() && label_version != "<no value>" {
        Some(format!("latest ({label_version})"))
    } else {
        Some(tag.clone())
    };
    Ok(VersionInfo {
        kind: "docker",
        product: repo.rsplit('/').next().unwrap_or(&repo).to_string(),
        current,
        latest: latest.or(Some("latest".into())),
        available,
        note: Some(format!("Versions are tags of the {repo} Docker image. \"latest\" always follows new releases when you update.")),
    })
}

/// "docker.n8n.io/n8nio/n8n:1.2" -> ("docker.n8n.io/n8nio/n8n", "1.2"); no tag -> "latest"
fn split_image(image: &str) -> (String, String) {
    let (name, tag) = match image.rsplit_once(':') {
        Some((n, t)) if !t.contains('/') => (n, t),
        _ => (image, "latest"),
    };
    (name.to_string(), tag.to_string())
}

/// Docker Hub repo for an image name ("jellyfin/jellyfin", "docker.n8n.io/n8nio/n8n" -> "n8nio/n8n", "nginx" -> "library/nginx").
fn hub_repo(repo: &str) -> String {
    let parts: Vec<&str> = repo.split('/').collect();
    match parts.as_slice() {
        [one] => format!("library/{one}"),
        [first, rest @ ..] if first.contains('.') => rest.join("/"),
        _ => repo.to_string(),
    }
}

fn is_plain_version(t: &str) -> bool {
    !t.is_empty() && t.len() <= 20 && t.chars().next().is_some_and(|c| c.is_ascii_digit()) && t.chars().all(|c| c.is_ascii_digit() || c == '.') && t.contains('.')
}

async fn docker_switch(id: &str, tag: &str) -> Result<(), String> {
    if tag != "latest" && !is_plain_version(tag) {
        return Err(format!("'{tag}' isn't a version tag."));
    }
    // Rewrite the `image:` line in compose.yaml (python keeps it exact), then pull + recreate.
    let dir = crate::docker::sh_q(&crate::docker::stack_dir(id).await?);
    ssh::run_script(format!(
        r#"
set -u
D={dir}
F=
for n in compose.yaml compose.yml docker-compose.yml docker-compose.yaml; do [ -f "$D/$n" ] && {{ F="$D/$n"; break; }}; done
[ -n "$F" ] || {{ echo "Couldn't find the compose file in $D." >&2; exit 1; }}
python3 - "$F" "{tag}" <<'PY' || exit 1
import re, sys
path, tag = sys.argv[1], sys.argv[2]
text = open(path).read()
new, n = re.subn(r'^(\s*image:\s*)([^\s:#]+(?::\d+)?/?[^\s:#]*)(:[^\s#]+)?', lambda m: m.group(1) + m.group(2) + ':' + tag, text, count=1, flags=re.M)
if n != 1:
    print("Couldn't find the image line in compose.yaml", file=sys.stderr); sys.exit(1)
open(path, 'w').write(new)
PY
docker compose -p {id} -f "$F" pull -q || {{ echo "Couldn't download that version." >&2; exit 1; }}
docker compose -p {id} -f "$F" up -d >/dev/null 2>&1 || {{ echo "That version didn't start." >&2; exit 1; }}
"#
    ))
    .await
    .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn images() {
        assert_eq!(split_image("jellyfin/jellyfin:latest"), ("jellyfin/jellyfin".into(), "latest".into()));
        assert_eq!(split_image("jellyfin/jellyfin"), ("jellyfin/jellyfin".into(), "latest".into()));
        assert_eq!(split_image("docker.n8n.io/n8nio/n8n:1.80.0"), ("docker.n8n.io/n8nio/n8n".into(), "1.80.0".into()));
        assert_eq!(hub_repo("docker.n8n.io/n8nio/n8n"), "n8nio/n8n");
        assert_eq!(hub_repo("jellyfin/jellyfin"), "jellyfin/jellyfin");
        assert_eq!(hub_repo("nginx"), "library/nginx");
    }

    #[test]
    fn versions() {
        assert!(is_tml_tag("v2026.10.3.1"));
        assert!(!is_tml_tag("v2026.10.3.1;rm"));
        assert!(is_neo_version("21.1.247"));
        assert!(!is_neo_version("21.1.247-beta"));
        assert!(is_plain_version("10.11.3"));
        assert!(!is_plain_version("latest"));
        assert!(!is_plain_version("10.11.3-amd64"));
        let mut v = vec!["v2026.9.3.1".to_string(), "v2026.10.3.1".into(), "v2025.12.1.0".into()];
        sort_newest_first(&mut v);
        assert_eq!(v[0], "v2026.10.3.1");
    }
}
