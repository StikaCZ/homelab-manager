//! Mod manager for the Terraria server (tModLoader, ~/tModLoaderServer).
//!
//! Mods are Steam Workshop items downloaded with `steamcmd` into
//! steamapps/workshop/content/1281930/<id>/. Which ones load is decided by
//! Mods/enabled.json (a list of mod names). Mods/install.txt lists the workshop
//! IDs so the official manage-tModLoaderServer.sh keeps working too.
//! Changes take effect when the server restarts.

use serde::{Deserialize, Serialize};

use crate::ssh;

const PRELUDE: &str = r#"
set -u
T="$HOME/tModLoaderServer"
W="$T/steamapps/workshop/content/1281930"
E="$T/Mods/enabled.json"
I="$T/Mods/install.txt"
STEAMCMD=$(command -v steamcmd || echo /usr/games/steamcmd)
# one Terraria mod change at a time (two at once could lose a change or mix up downloads)
exec 9>/tmp/hm-tmod.lock; flock 9 2>/dev/null || true
# name of the .tmod inside a workshop item folder
modname() { find "$W/$1" -name '*.tmod' -printf '%f\n' 2>/dev/null | head -1 | sed 's/\.tmod$//'; }
# turn a mod on/off in enabled.json (python3 keeps the JSON valid)
setmod() {
  python3 - "$E" "$1" "$2" <<'PY'
import json, sys
path, name, on = sys.argv[1], sys.argv[2], sys.argv[3] == "on"
try:
    mods = json.load(open(path))
except FileNotFoundError:
    mods = []
mods = [m for m in mods if m != name]
if on:
    mods.append(name)
import os
json.dump(mods, open(path + ".tmp", "w"), indent=2)
os.replace(path + ".tmp", path)
PY
}
download() {  # workshop ids...
  args=""; for id in "$@"; do args="$args +workshop_download_item 1281930 $id"; done
  "$STEAMCMD" +force_install_dir "$T" +login anonymous $args +quit > /tmp/hm-steamcmd.log 2>&1
}
"#;

#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TmodMod {
    /// Steam Workshop id (None for a mod that's enabled but not downloaded).
    workshop_id: Option<String>,
    name: String,
    enabled: bool,
    /// Disk space used, including old versions steamcmd keeps.
    size: u64,
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn tm_list_mods() -> Result<Vec<TmodMod>, String> {
    let script = format!(
        "{PRELUDE}
for d in \"$W\"/*/; do
  [ -d \"$d\" ] || continue
  id=$(basename \"$d\")
  printf 'MOD\\t%s\\t%s\\t%s\\n' \"$id\" \"$(modname \"$id\")\" \"$(du -sb \"$d\" | cut -f1)\"
done
printf 'ENABLED\\t%s\\n' \"$(tr -d '\\n' < \"$E\" 2>/dev/null || echo '[]')\"
"
    );
    Ok(parse_list(&ssh::run_script(script).await?))
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn tm_set_enabled(name: String, enabled: bool) -> Result<(), String> {
    check_name(&name)?;
    let on = if enabled { "on" } else { "off" };
    ssh::run_script(format!("{PRELUDE}\nsetmod '{name}' {on}\n")).await.map(|_| ())
}

/// Download a Workshop mod (link or id) plus the mods its Workshop page lists as
/// required, add them to install.txt and switch them all on. Returns the names.
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn tm_install(link: String) -> Result<String, String> {
    let id = workshop_id(&link).ok_or("That doesn't look like a Steam Workshop link or ID.")?;
    // Required items from the mod's Workshop page (e.g. Infernum needs Calamity).
    let page = ssh::run(fetch_cmd(&format!("https://steamcommunity.com/sharedfiles/filedetails/?id={id}"))).await.unwrap_or_default();
    let mut ids = vec![id.clone()];
    for dep in required_items(&page, &id) {
        if !ids.contains(&dep) {
            ids.push(dep);
        }
    }
    let list = ids.join(" ");
    let out = ssh::run_script(format!(
        "{PRELUDE}
NEED=\"\"; for i in {list}; do [ -d \"$W/$i\" ] || NEED=\"$NEED $i\"; done
[ -n \"$NEED\" ] && download $NEED
name=$(modname {id})
if [ -z \"$name\" ]; then
  grep -iE 'error|fail' /tmp/hm-steamcmd.log | tail -2 >&2
  echo \"Steam didn't deliver a tModLoader mod for workshop item {id}. Check it's a tModLoader mod.\" >&2
  exit 1
fi
touch \"$I\"
for i in {list}; do
  n=$(modname $i); [ -n \"$n\" ] || continue
  grep -qx \"$i\" \"$I\" || echo \"$i\" >> \"$I\"
  setmod \"$n\" on
  echo \"$n\"
done
"
    ))
    .await?;
    let names: Vec<&str> = out.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    Ok(names.join(", "))
}

/// Run on the server: fetch a URL (curl, else wget), stdout = body.
fn fetch_cmd(url: &str) -> String {
    format!("if command -v curl >/dev/null; then curl -fsSL --max-time 20 -A 'Mozilla/5.0' '{url}'; else wget -q -T 20 -U 'Mozilla/5.0' -O - '{url}'; fi")
}

/// Workshop ids linked in the "Required items" box of a Workshop item page.
/// Only links that are themselves marked `requiredItem` count, so nearby links
/// (e.g. "more from this author") are never installed by accident.
fn required_items(page: &str, own: &str) -> Vec<String> {
    let Some(start) = page.find("RequiredItems") else { return vec![] };
    let section = &page[start..page.len().min(start + 8000)];
    let mut out: Vec<String> = Vec::new();
    let mut rest = section;
    while let Some(i) = rest.find("?id=") {
        rest = &rest[i + 4..];
        let id: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        let near = &rest[..rest.len().min(200)];
        if (6..=12).contains(&id.len()) && id != own && near.contains("requiredItem") && !out.contains(&id) {
            out.push(id);
        }
    }
    out
}

/// Workshop ids in a page, in order, without duplicates.
fn ids_in(html: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for marker in ["data-publishedfileid=\"", "filedetails/?id="] {
        let mut rest = html;
        while let Some(i) = rest.find(marker) {
            rest = &rest[i + marker.len()..];
            let id: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
            if (6..=12).contains(&id.len()) && !out.contains(&id) {
                out.push(id);
            }
        }
        if !out.is_empty() {
            break;
        }
    }
    out
}

#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WorkshopItem {
    id: String,
    title: String,
    image: Option<String>,
    subscriptions: u64,
    size: u64,
    description: String,
}

/// Title, preview picture etc. for Workshop ids (Steam's public API, no key needed).
async fn workshop_details(ids: &[String]) -> Result<Vec<WorkshopItem>, String> {
    let ids: Vec<&String> = ids.iter().filter(|i| workshop_id_strict(i).is_ok()).take(100).collect();
    if ids.is_empty() {
        return Ok(vec![]);
    }
    let mut form = format!("itemcount={}", ids.len());
    for (n, id) in ids.iter().enumerate() {
        form.push_str(&format!("&publishedfileids%5B{n}%5D={id}"));
    }
    let url = "https://api.steampowered.com/ISteamRemoteStorage/GetPublishedFileDetails/v1/";
    let out = ssh::run(format!(
        "if command -v curl >/dev/null; then curl -fsS --max-time 20 -d '{form}' '{url}'; else wget -q -T 20 -O - --post-data='{form}' '{url}'; fi"
    ))
    .await?;
    Ok(parse_details(&out))
}

fn parse_details(json: &str) -> Vec<WorkshopItem> {
    let v: serde_json::Value = serde_json::from_str(json).unwrap_or_default();
    v["response"]["publishedfiledetails"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter(|d| d["result"].as_i64() == Some(1))
                .map(|d| {
                    let desc: String = d["description"].as_str().unwrap_or("").replace(['\r', '\n'], " ");
                    WorkshopItem {
                        id: d["publishedfileid"].as_str().unwrap_or("").to_string(),
                        title: d["title"].as_str().unwrap_or("").to_string(),
                        image: d["preview_url"].as_str().filter(|u| u.starts_with("https://")).map(String::from),
                        subscriptions: d["lifetime_subscriptions"].as_u64().or(d["subscriptions"].as_u64()).unwrap_or(0),
                        size: d["file_size"].as_str().and_then(|s| s.parse().ok()).or(d["file_size"].as_u64()).unwrap_or(0),
                        description: strip_bbcode(&desc).chars().take(200).collect(),
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

/// "[b]Calamity[/b] adds..." -> "Calamity adds..."
fn strip_bbcode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '[' => in_tag = true,
            ']' if in_tag => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Icons and titles for installed mods (by Workshop id).
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn tm_workshop_info(ids: Vec<String>) -> Result<Vec<WorkshopItem>, String> {
    workshop_details(&ids).await
}

/// Search the tModLoader Steam Workshop. Empty query = trending this week.
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn tm_search(query: String) -> Result<Vec<WorkshopItem>, String> {
    let q: String = query
        .trim()
        .chars()
        .take(60)
        .flat_map(|c| {
            if c.is_ascii_alphanumeric() {
                vec![c.to_string()]
            } else {
                let mut b = [0u8; 4];
                c.encode_utf8(&mut b).bytes().map(|x| format!("%{x:02X}")).collect()
            }
        })
        .collect();
    let url = if q.is_empty() {
        "https://steamcommunity.com/workshop/browse/?appid=1281930&browsesort=trend&section=readytouseitems&days=7&numperpage=30".to_string()
    } else {
        format!("https://steamcommunity.com/workshop/browse/?appid=1281930&searchtext={q}&browsesort=textsearch&section=readytouseitems&numperpage=30")
    };
    let html = ssh::run(fetch_cmd(&url)).await?;
    let ids = ids_in(&html);
    if ids.is_empty() {
        return Ok(vec![]);
    }
    let mut items = workshop_details(&ids).await?;
    // keep Steam's order
    items.sort_by_key(|i| ids.iter().position(|x| *x == i.id).unwrap_or(usize::MAX));
    Ok(items)
}

/// Switch a mod off, forget it in install.txt and delete its download.
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn tm_remove(workshop_id: String) -> Result<(), String> {
    let id = workshop_id_strict(&workshop_id)?;
    ssh::run_script(format!(
        "{PRELUDE}
name=$(modname {id})
[ -n \"$name\" ] && setmod \"$name\" off
[ -f \"$I\" ] && sed -i '/^{id}$/d' \"$I\"
rm -rf \"$W/{id}\"
"
    ))
    .await
    .map(|_| ())
}

/// Re-download every installed Workshop mod (steamcmd only fetches what changed).
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn tm_update_all() -> Result<(), String> {
    ssh::run_script(format!(
        "{PRELUDE}
ids=$(ls \"$W\" 2>/dev/null | grep -E '^[0-9]+$' | tr '\\n' ' ')
[ -n \"$ids\" ] || exit 0
download $ids || {{ tail -3 /tmp/hm-steamcmd.log >&2; exit 1; }}
"
    ))
    .await
    .map(|_| ())
}

fn check_name(name: &str) -> Result<(), String> {
    if !name.is_empty() && name.len() <= 100 && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        Ok(())
    } else {
        Err(format!("'{name}' isn't a valid tModLoader mod name."))
    }
}

fn workshop_id_strict(id: &str) -> Result<&str, String> {
    if (6..=12).contains(&id.len()) && id.chars().all(|c| c.is_ascii_digit()) {
        Ok(id)
    } else {
        Err(format!("'{id}' isn't a Workshop ID."))
    }
}

/// "https://steamcommunity.com/sharedfiles/filedetails/?id=2824688072&searchtext=" -> "2824688072"
fn workshop_id(link: &str) -> Option<String> {
    let link = link.trim();
    let digits = if let Some(i) = link.find("id=") {
        &link[i + 3..]
    } else {
        link
    };
    let id: String = digits.chars().take_while(|c| c.is_ascii_digit()).collect();
    workshop_id_strict(&id).ok()?;
    // A bare value must be only digits; a link may have more after the id.
    if link.find("id=").is_none() && id.len() != link.len() {
        return None;
    }
    Some(id)
}

#[derive(Deserialize)]
#[serde(transparent)]
struct Enabled(Vec<String>);

fn parse_list(out: &str) -> Vec<TmodMod> {
    let mut enabled: Vec<String> = Vec::new();
    let mut mods: Vec<TmodMod> = Vec::new();
    for line in out.lines() {
        let mut it = line.splitn(2, '\t');
        match (it.next(), it.next()) {
            (Some("MOD"), Some(rest)) => {
                let f: Vec<&str> = rest.split('\t').collect();
                if f.len() == 3 && !f[1].is_empty() {
                    mods.push(TmodMod {
                        workshop_id: Some(f[0].to_string()),
                        name: f[1].to_string(),
                        enabled: false,
                        size: f[2].parse().unwrap_or(0),
                    });
                }
            }
            (Some("ENABLED"), Some(json)) => {
                enabled = serde_json::from_str::<Enabled>(json).map(|e| e.0).unwrap_or_default();
            }
            _ => {}
        }
    }
    for m in &mut mods {
        m.enabled = enabled.contains(&m.name);
    }
    // Enabled but not downloaded: show so it can be switched off or fixed.
    for name in enabled {
        if !mods.iter().any(|m| m.name == name) {
            mods.push(TmodMod { workshop_id: None, name, enabled: true, size: 0 });
        }
    }
    mods.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    mods
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workshop_parsing() {
        let html = r#"<a data-publishedfileid="2824688072" href="x"></a><a data-publishedfileid="3459129920"></a><a data-publishedfileid="2824688072"></a>"#;
        assert_eq!(ids_in(html), vec!["2824688072", "3459129920"]);
        let page = r#"<div class="requiredItemsContainer" id="RequiredItems"><a href="https://steamcommunity.com/workshop/filedetails/?id=2824688072" target="_blank"><div class="requiredItem">Calamity Mod</div></a></div><a href="?id=999999999">More from this author</a>"#;
        assert_eq!(required_items(page, "3459129920"), vec!["2824688072"]);
        assert!(required_items("no section here ?id=123456789", "1").is_empty());
        let json = r#"{"response":{"publishedfiledetails":[{"result":1,"publishedfileid":"2824688072","title":"Calamity Mod","preview_url":"https://images.example/x.png","lifetime_subscriptions":1500000,"file_size":"120256123","description":"[b]Big[/b] content mod"}]}}"#;
        let d = parse_details(json);
        assert_eq!(d[0].title, "Calamity Mod");
        assert_eq!(d[0].size, 120_256_123);
        assert_eq!(d[0].description, "Big content mod");
    }

    #[test]
    fn links() {
        assert_eq!(workshop_id("2824688072").as_deref(), Some("2824688072"));
        assert_eq!(
            workshop_id("https://steamcommunity.com/sharedfiles/filedetails/?id=2824688072&searchtext=calamity").as_deref(),
            Some("2824688072")
        );
        assert_eq!(workshop_id("  3459129920 ").as_deref(), Some("3459129920"));
        assert_eq!(workshop_id("12; rm -rf /"), None);
        assert_eq!(workshop_id("hello"), None);
        assert_eq!(workshop_id("123"), None);
    }

    #[test]
    fn names() {
        assert!(check_name("CalamityMod").is_ok());
        assert!(check_name("Calamity_Mod2").is_ok());
        assert!(check_name("x'; rm").is_err());
        assert!(check_name("").is_err());
    }

    #[test]
    fn parses_list() {
        let out = "MOD\t2824688072\tCalamityMod\t500\nMOD\t2563528791\tDirectionalMelee\t10\nMOD\t999999\t\t0\nENABLED\t[  \"CalamityMod\",  \"Ghost\"]\n";
        let m = parse_list(out);
        assert_eq!(m.len(), 3);
        assert_eq!(m[0].name, "CalamityMod");
        assert!(m[0].enabled);
        assert!(!m[1].enabled);
        assert_eq!(m[2], TmodMod { workshop_id: None, name: "Ghost".into(), enabled: true, size: 0 });
    }
}
