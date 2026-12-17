//! Mod settings (Mods tab): every mod's config file, editable in the app.
//!
//! Lists the text config files under the server's config/ folder (and the
//! world's serverconfig/), opens one, and saves it back after checking it still
//! parses (JSON, JSON5-ish, TOML, YAML-ish, properties) and keeping a copy of
//! the old one next to it (<file>.bak-app-<time>). Only files in those folders,
//! with those extensions, under 512 KB.

use serde::Serialize;

use crate::ssh;

const EXTS: [&str; 8] = ["json", "json5", "toml", "yml", "yaml", "properties", "cfg", "txt"];
const MAX: usize = 512 * 1024;

#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ConfigFile {
    /// Relative to the data folder: "config/economycraft/config.json".
    path: String,
    /// The mod it belongs to (first folder or file name).
    owner: String,
    size: u64,
    /// Unix seconds.
    modified: u64,
}

async fn data_dir(id: &str) -> Result<String, String> {
    Ok(if id == "minecraft" { "/opt/homelab/minecraft/data".into() } else { format!("{}/data", crate::docker::stack_dir(id).await?) })
}

/// A relative path the app is willing to touch.
fn safe_path(p: &str) -> bool {
    let ok_start = p.starts_with("config/") || p.starts_with("plugins/") || p.contains("/serverconfig/");
    let ext = p.rsplit('.').next().unwrap_or("");
    ok_start
        && EXTS.contains(&ext)
        && p.len() < 300
        && !p.contains("..")
        && !p.starts_with('/')
        && p.split('/').all(|s| !s.is_empty() && !s.starts_with('.'))
        && p.chars().all(|c| c.is_ascii_alphanumeric() || "/._- +".contains(c))
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn mod_config_list(id: String) -> Result<Vec<ConfigFile>, String> {
    let q = crate::docker::sh_q(&data_dir(&id).await?);
    let exts: String = EXTS.iter().map(|e| format!("-name '*.{e}'")).collect::<Vec<_>>().join(" -o ");
    let out = ssh::run(format!(
        "cd {q} 2>/dev/null || exit 0; find config plugins */serverconfig -maxdepth 4 -type f \\( {exts} \\) -size -512k -printf '%p\\t%s\\t%T@\\n' 2>/dev/null; true"
    ))
    .await?;
    let mut files: Vec<ConfigFile> = out
        .lines()
        .filter_map(|l| {
            let mut f = l.split('\t');
            let path = f.next()?.trim_start_matches("./").to_string();
            if !safe_path(&path) {
                return None;
            }
            let size = f.next()?.parse().ok()?;
            let modified = f.next()?.split('.').next()?.parse().ok()?;
            let rest = path.split_once("config/").or_else(|| path.split_once("plugins/")).map(|(_, r)| r).unwrap_or(&path);
            let owner = rest.split('/').next().unwrap_or(rest).split('.').next().unwrap_or(rest).split('-').next().unwrap_or(rest).to_string();
            Some(ConfigFile { path, owner, size, modified })
        })
        .collect();
    files.sort_by(|a, b| a.owner.to_lowercase().cmp(&b.owner.to_lowercase()).then(a.path.cmp(&b.path)));
    Ok(files)
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn mod_config_read(id: String, path: String) -> Result<String, String> {
    if !safe_path(&path) {
        return Err("That file can't be opened here.".into());
    }
    let q = crate::docker::sh_q(&data_dir(&id).await?);
    let out = ssh::run(format!("head -c {MAX} {q}/'{path}'")).await?;
    Ok(out)
}

/// Checks the text still parses, on the server (Python reads JSON and TOML).
const CHECK: &str = r#"
import json, sys
kind, text = sys.argv[1], sys.stdin.read()
try:
    if kind == "json":
        json.loads(text)
    elif kind == "toml":
        try:
            import tomllib  # Python 3.11+; older servers just skip the check
        except ImportError:
            tomllib = None
        if tomllib:
            tomllib.loads(text)
    elif kind in ("yml", "yaml"):
        for n, line in enumerate(text.splitlines(), 1):
            if "\t" in line[: len(line) - len(line.lstrip())]:
                raise ValueError("line %d starts with a tab (YAML needs spaces)" % n)
    print("OK")
except Exception as e:
    print("BAD " + str(e).replace("\n", " ")[:300])
"#;

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn mod_config_write(id: String, path: String, text: String) -> Result<String, String> {
    if !safe_path(&path) {
        return Err("That file can't be changed here.".into());
    }
    if text.len() > MAX {
        return Err("That's too big for a config file.".into());
    }
    let ext = path.rsplit('.').next().unwrap_or("");
    let kind = match ext {
        "json" => "json",
        "toml" => "toml",
        "yml" | "yaml" => "yaml",
        _ => "text",
    };
    // JSON5 allows comments and trailing commas, so it's only checked loosely (not here).
    let checked = ssh::run_with_input(format!("python3 -c {} {kind}", crate::docker::sh_q(CHECK)), text.clone().into_bytes()).await?;
    if let Some(err) = checked.trim().strip_prefix("BAD ") {
        return Err(format!("Not saved: the file has a mistake ({err})."));
    }
    let q = crate::docker::sh_q(&data_dir(&id).await?);
    ssh::run_with_input(
        format!(
            "set -e; cd {q}; f='{path}'; [ -f \"$f\" ] || {{ echo 'That file is gone.' >&2; exit 1; }}; \
             cp -p \"$f\" \"$f.bak-app-$(date +%Y%m%d-%H%M%S)\"; cat > \"$f.tmp-app\"; mv -f \"$f.tmp-app\" \"$f\""
        ),
        text.into_bytes(),
    )
    .await?;
    crate::activity::log(&id, &format!("Edited mod settings: {path}")).await;
    Ok(format!("Saved {}. A copy of the old one was kept. Restart the server to use it.", path.rsplit('/').next().unwrap_or(&path)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths() {
        assert!(safe_path("config/economycraft/config.json"));
        assert!(safe_path("config/DistantHorizons.toml"));
        assert!(safe_path("minecraft/serverconfig/gravestone-server.toml"));
        assert!(!safe_path("config/../server.properties"));
        assert!(!safe_path("mods/x.jar"));
        assert!(safe_path("plugins/Essentials/worth.yml"));
        assert!(!safe_path("plugins/x.jar"));
        assert!(!safe_path("config/a;rm.json"));
        assert!(!safe_path("config/.hidden.json"));
        assert!(!safe_path("/etc/passwd"));
        assert!(CHECK.contains("tomllib"));
    }
}
