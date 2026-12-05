//! Plugin manager for the Rust server (Oxide/uMod).
//!
//! Plugins are single `<Name>.cs` files in oxide/plugins. Oxide loads a plugin
//! by itself when its file appears or changes, so no restart is needed.
//! Disabling moves the file to oxide/plugins-disabled (and tells Oxide to
//! unload it). Files are written through a throwaway alpine container so it
//! works whatever user owns the game files. Downloads only from umod.org.

use serde::Serialize;

use crate::ssh;

/// Host folder that holds oxide/.
const OXIDE: &str = "/opt/homelab/rust/data/oxide";
/// Run a shell snippet with oxide/ mounted at /o.
fn in_oxide(snippet: &str) -> String {
    format!(
        "[ -d {OXIDE} ] || {{ echo \"Oxide isn't installed yet: start the Rust server once so it can set itself up.\" >&2; exit 1; }}; \
         docker run --rm -v {OXIDE}:/o alpine:3 sh -c '{snippet}'"
    )
}
/// Tell a running server to unload a plugin (best effort; ignored if stopped).
fn unload(name: &str) -> String {
    format!("docker exec rust rcon 'oxide.unload {name}' >/dev/null 2>&1 || true")
}

#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RustPlugin {
    name: String,
    enabled: bool,
    size: u64,
    /// From the plugin's [Info("Name", "Author", "1.2.3")] line.
    version: Option<String>,
    author: Option<String>,
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn rust_list_plugins() -> Result<Vec<RustPlugin>, String> {
    let out = ssh::run(in_oxide(
        "mkdir -p /o/plugins /o/plugins-disabled; for d in plugins plugins-disabled; do for f in /o/$d/*.cs; do [ -e \"$f\" ] || continue; \
         printf \"%s\\t%s\\t%s\\t%s\\n\" \"$d\" \"$(basename \"$f\" .cs)\" \"$(wc -c < \"$f\")\" \"$(grep -m1 -o \"Info(.*)\" \"$f\")\"; done; done",
    ))
    .await?;
    Ok(parse_list(&out))
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn rust_set_enabled(name: String, enabled: bool) -> Result<(), String> {
    check_name(&name)?;
    let (from, to) = if enabled { ("plugins-disabled", "plugins") } else { ("plugins", "plugins-disabled") };
    let mv = in_oxide(&format!("mkdir -p /o/{to} && mv -f /o/{from}/{name}.cs /o/{to}/{name}.cs"));
    let after = if enabled { String::new() } else { format!("; {}", unload(&name)) };
    ssh::run(format!("{mv}{after}")).await.map(|_| ())
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn rust_remove_plugin(name: String) -> Result<(), String> {
    check_name(&name)?;
    ssh::run(format!(
        "{}; {}",
        in_oxide(&format!("rm -f /o/plugins/{name}.cs /o/plugins-disabled/{name}.cs")),
        unload(&name)
    ))
    .await
    .map(|_| ())
}

/// Download (or update) a plugin from umod.org. Oxide picks it up by itself.
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn rust_install_plugin(download_url: String) -> Result<String, String> {
    let name = download_url
        .strip_prefix("https://umod.org/plugins/")
        .and_then(|f| f.strip_suffix(".cs"))
        .ok_or("Only plugins from umod.org can be installed.")?
        .to_string();
    check_name(&name)?;
    let url = format!("https://umod.org/plugins/{name}.cs");
    ssh::run(in_oxide(&format!(
        "mkdir -p /o/plugins && cd /o/plugins && wget -q -T 60 -O .{name}.tmp {url} && grep -q \"namespace Oxide.Plugins\" .{name}.tmp \
         && rm -f /o/plugins-disabled/{name}.cs && mv -f .{name}.tmp {name}.cs && chown 1000:1000 {name}.cs \
         || {{ rm -f .{name}.tmp; echo \"Download of {name} failed or was not a plugin.\" >&2; exit 1; }}"
    )))
    .await?;
    Ok(name)
}

/// Search uMod for Rust plugins. Returns uMod's JSON as-is (the frontend reads it).
/// Runs on the server so the app doesn't depend on uMod allowing browser requests.
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn rust_search_plugins(query: String, page: u32) -> Result<String, String> {
    let q = encode(&query);
    let page = page.clamp(1, 100);
    let url = format!(
        "https://umod.org/plugins/search.json?query={q}&page={page}&sort=title&sortdir=asc&categories%5B%5D=rust"
    );
    ssh::run(format!(
        "if command -v curl >/dev/null; then curl -fsSL --max-time 20 '{url}'; else wget -q -T 20 -O - '{url}'; fi"
    ))
    .await
}

/// Percent-encode everything except letters and digits, so the result is
/// safe both in a URL and inside single quotes in a shell.
fn encode(s: &str) -> String {
    s.trim()
        .chars()
        .take(80)
        .flat_map(|c| {
            if c.is_ascii_alphanumeric() {
                vec![c.to_string()]
            } else {
                let mut buf = [0u8; 4];
                c.encode_utf8(&mut buf).bytes().map(|b| format!("%{b:02X}")).collect()
            }
        })
        .collect()
}

/// Oxide plugin names are C# class names.
fn check_name(name: &str) -> Result<(), String> {
    if !name.is_empty() && name.len() <= 80 && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        Ok(())
    } else {
        Err(format!("'{name}' isn't a valid plugin name."))
    }
}

fn parse_list(out: &str) -> Vec<RustPlugin> {
    let mut list: Vec<RustPlugin> = out
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.splitn(4, '\t').collect();
            if f.len() < 3 {
                return None;
            }
            let (version, author) = parse_info(f.get(3).copied().unwrap_or(""));
            Some(RustPlugin {
                name: f[1].to_string(),
                enabled: f[0] == "plugins",
                size: f[2].trim().parse().ok()?,
                version,
                author,
            })
        })
        .collect();
    list.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    list
}

/// `Info("Kits", "k1lly0u", "4.4.10")` -> (Some("4.4.10"), Some("k1lly0u"))
fn parse_info(s: &str) -> (Option<String>, Option<String>) {
    let quoted: Vec<&str> = s.split('"').skip(1).step_by(2).collect();
    (quoted.get(2).map(|v| v.to_string()), quoted.get(1).map(|v| v.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn info_line() {
        assert_eq!(parse_info(r#"Info("Kits", "k1lly0u", "4.4.10")"#), (Some("4.4.10".into()), Some("k1lly0u".into())));
        assert_eq!(parse_info(""), (None, None));
    }

    #[test]
    fn list() {
        let out = "plugins\tKits\t162000\tInfo(\"Kits\", \"k1lly0u\", \"4.4.10\")\nplugins-disabled\tRemover\t900\t\n";
        let l = parse_list(out);
        assert_eq!(l.len(), 2);
        assert!(l[0].enabled);
        assert_eq!(l[0].version.as_deref(), Some("4.4.10"));
        assert!(!l[1].enabled);
        assert_eq!(l[1].version, None);
    }

    #[test]
    fn names_and_encoding() {
        assert!(check_name("Kits").is_ok());
        assert!(check_name("Better_Chat2").is_ok());
        assert!(check_name("x';rm").is_err());
        assert_eq!(encode("auto kits"), "auto%20kits");
        assert_eq!(encode("a'b"), "a%27b");
    }
}
