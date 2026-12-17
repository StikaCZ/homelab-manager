//! Shop editor extras: sales stats, item details, version history, price profiles, adding
//! items, category names/order, and the rare shop (locks + Black Market) settings.
//! Files live next to the shop's own (config/economycraft/) except the rare shop, which is
//! the bank helper's (/opt/homelab/rare-shop.json, /opt/homelab/extras.json).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::shopedit::{data_dir, read_both, run_rules, write, ShopRules, PRICES};
use crate::ssh;

const ECO: &str = "config/economycraft";
const PROFILES: &str = "config/economycraft/homelab-profiles";
const RARE: &str = "/opt/homelab/rare-shop.json";
const EXTRAS: &str = "/opt/homelab/extras.json";

fn q(s: &str) -> String {
    crate::docker::sh_q(s)
}

fn item_id_ok(i: &str) -> bool {
    let mut parts = i.splitn(2, ':');
    let (a, b) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    !a.is_empty() && !b.is_empty() && i.len() <= 100
        && a.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "_-.".contains(c))
        && b.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "_-./".contains(c))
}

// ---------------------------------------------------------------- sales and item details

/// Last 7 days per item: [sold to the shop, $ paid out, bought from the shop, $ taken in].
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn shop_sales(id: String) -> Result<BTreeMap<String, [i64; 4]>, String> {
    let out = run_rules(&id, "sales", &ShopRules::default(), Vec::new()).await?;
    serde_json::from_value(out["items"].clone()).map_err(|e| e.to_string())
}

#[derive(Serialize, Deserialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Ingredient {
    id: String,
    count: u32,
    per: u32,
}

#[derive(Serialize, Deserialize, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ItemInfo {
    made_from: Vec<Ingredient>,
    used_in: Vec<String>,
    material_buy: Option<f64>,
    material_sell: Option<f64>,
    suggested_buy: Option<i64>,
    suggested_sell: Option<i64>,
}

/// What an item is made from, what uses it, and a suggested price from its parts.
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn shop_item_info(id: String, item: String) -> Result<ItemInfo, String> {
    if !item_id_ok(&item) {
        return Err("That isn't an item id.".into());
    }
    let dir = data_dir(&id).await?;
    let req = serde_json::json!({"dir": dir, "mode": "item", "item": item, "rules": ShopRules::default(), "changes": []});
    let script = include_str!("shoprules.py");
    let out = ssh::run_with_input(format!("python3 -c {}", q(script)), req.to_string().into_bytes()).await?;
    serde_json::from_str(out.trim()).map_err(|_| format!("Couldn't read the item details: {}", out.trim().lines().last().unwrap_or("")))
}

// ---------------------------------------------------------------- version history

#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    /// File name of the backup (prices.json.before-...).
    file: String,
    /// When it was made (unix seconds).
    time: i64,
    /// What was about to change when it was taken ("app", "wood", "revert"…).
    label: String,
    size: u64,
}

fn history_label(file: &str) -> String {
    let tag = file.trim_start_matches("prices.json.before-");
    // tag-YYYYMMDD-HHMMSS
    let mut parts: Vec<&str> = tag.split('-').collect();
    while parts.last().is_some_and(|p| p.chars().all(|c| c.is_ascii_digit())) {
        parts.pop();
    }
    let t = parts.join(" ");
    match t.as_str() {
        "app" => "Saved in the app".into(),
        "" => "Backup".into(),
        other => format!("Before: {other}"),
    }
}

/// Every saved copy of the price list, newest first.
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn shop_history(id: String) -> Result<Vec<HistoryEntry>, String> {
    let dir = data_dir(&id).await?;
    let out = ssh::run(format!("cd {}/{ECO} && for f in prices.json.before-*; do [ -f \"$f\" ] && stat -c '%Y %s %n' \"$f\"; done; true", q(&dir))).await?;
    let mut list: Vec<HistoryEntry> = out
        .lines()
        .filter_map(|l| {
            let mut it = l.splitn(3, ' ');
            let time = it.next()?.parse().ok()?;
            let size = it.next()?.parse().ok()?;
            let file = it.next()?.to_string();
            Some(HistoryEntry { label: history_label(&file), file, time, size })
        })
        .collect();
    list.sort_by(|a, b| b.time.cmp(&a.time));
    Ok(list)
}

fn backup_name_ok(f: &str) -> bool {
    f.starts_with("prices.json.before-") && f.len() < 120 && f.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
}

/// Put an old copy back (the current prices are kept as another copy first).
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn shop_history_restore(id: String, file: String) -> Result<String, String> {
    if !backup_name_ok(&file) {
        return Err("That isn't a saved copy of the prices.".into());
    }
    let dir = data_dir(&id).await?;
    ssh::run(format!(
        "set -e; cd {}/{ECO}; [ -f {f} ]; python3 -c 'import json,sys; json.load(open(sys.argv[1]))' {f}; cp -p prices.json prices.json.before-restore-$(date +%Y%m%d-%H%M%S); cp {f} prices.json.tmp-app; mv -f prices.json.tmp-app prices.json",
        q(&dir),
        f = q(&file)
    ))
    .await?;
    crate::activity::log(&id, &format!("Shop prices restored from {file}")).await;
    Ok("Restored. Use it now: in Minecraft, as an op, /eco admin → Reload (or at the next restart).".into())
}

// ---------------------------------------------------------------- profiles

#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    name: String,
    time: i64,
}

fn profile_file(name: &str) -> Result<String, String> {
    let n = name.trim();
    if n.is_empty() || n.len() > 40 || !n.chars().all(|c| c.is_ascii_alphanumeric() || " _-".contains(c)) {
        return Err("Profile names: letters, numbers, spaces, - and _ (up to 40).".into());
    }
    Ok(format!("{}.json", n.replace(' ', "_")))
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn shop_profiles(id: String) -> Result<Vec<Profile>, String> {
    let dir = data_dir(&id).await?;
    let out = ssh::run(format!("cd {}/{PROFILES} 2>/dev/null && for f in *.json; do [ -f \"$f\" ] && stat -c '%Y %n' \"$f\"; done; true", q(&dir))).await?;
    let mut list: Vec<Profile> = out
        .lines()
        .filter_map(|l| {
            let (t, f) = l.split_once(' ')?;
            Some(Profile { name: f.trim_end_matches(".json").replace('_', " "), time: t.parse().ok()? })
        })
        .collect();
    list.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(list)
}

/// Save the whole current price list under a name ("Normal", "Event weekend"…).
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn shop_profile_save(id: String, name: String) -> Result<String, String> {
    let f = profile_file(&name)?;
    let dir = data_dir(&id).await?;
    ssh::run(format!("set -e; cd {}; mkdir -p {PROFILES}; cp {PRICES} {PROFILES}/{}", q(&dir), q(&f))).await?;
    Ok(format!("Saved the current prices as \"{}\".", name.trim()))
}

/// Switch the shop to a saved profile (the current prices are kept as a copy first).
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn shop_profile_apply(id: String, name: String) -> Result<String, String> {
    let f = profile_file(&name)?;
    let dir = data_dir(&id).await?;
    ssh::run(format!(
        "set -e; cd {}; [ -f {PROFILES}/{f} ]; cp -p {PRICES} {PRICES}.before-profile-$(date +%Y%m%d-%H%M%S); cp {PROFILES}/{f} {PRICES}.tmp-app; mv -f {PRICES}.tmp-app {PRICES}",
        q(&dir),
        f = q(&f)
    ))
    .await?;
    crate::activity::log(&id, &format!("Shop prices switched to profile {}", name.trim())).await;
    Ok(format!("Switched to \"{}\". Use it now: /eco admin → Reload in game (or at the next restart).", name.trim()))
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn shop_profile_delete(id: String, name: String) -> Result<String, String> {
    let f = profile_file(&name)?;
    let dir = data_dir(&id).await?;
    ssh::run(format!("cd {}/{PROFILES} && rm -f -- {}", q(&dir), q(&f))).await?;
    Ok(format!("Deleted the profile \"{}\".", name.trim()))
}

// ---------------------------------------------------------------- items and categories

/// Add an item the shop doesn't list yet (any item id, modded too).
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn shop_item_add(id: String, item: String, category: String, buy: i64, sell: i64) -> Result<String, String> {
    let item = item.trim().to_lowercase();
    let item = if item.contains(':') { item } else { format!("minecraft:{item}") };
    if !item_id_ok(&item) {
        return Err("Use an item id like minecraft:oak_log or naturalist:antler.".into());
    }
    if !(0..=1_000_000_000).contains(&buy) || !(0..=1_000_000_000).contains(&sell) || (buy > 0 && sell >= buy) {
        return Err("The buy price must be more than the sell price (or 0 = not for sale).".into());
    }
    let (dir, _, mut p) = read_both(&id).await?;
    if let Some(o) = p.as_object_mut() {
        o.remove("_homelab_rules");
    }
    if category.is_empty() || category.len() > 60 || category.starts_with('_') || !category.chars().all(|c| c.is_ascii_alphanumeric() || "_. -".contains(c)) {
        return Err("Pick a category for it.".into());
    }
    // An item hidden earlier ("removed") can be added back.
    if p.get(&item).is_some_and(|v| v.is_object() && v["removed"].as_bool() != Some(true)) {
        return Err(format!("{item} is already in the shop; change its price in the list."));
    }
    p[&item] = serde_json::json!({"category": category, "stack": 64, "unit_buy": buy, "unit_sell": sell});
    write(&dir, PRICES, &p, "app").await?;
    Ok(format!("Added {item}. Use it now: /eco admin → Reload in game (or at the next restart)."))
}

/// Rename a category (what players see in /shop); empty = its key.
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn shop_category_rename(id: String, key: String, label: String) -> Result<String, String> {
    if label.len() > 40 || label.chars().any(char::is_control) {
        return Err("Category names: up to 40 characters.".into());
    }
    let (dir, _, mut p) = read_both(&id).await?;
    if let Some(o) = p.as_object_mut() {
        o.remove("_homelab_rules");
    }
    if !p["_categories"].is_object() {
        p["_categories"] = Value::Object(Default::default());
    }
    let e = p["_categories"].as_object_mut().ok_or("Bad price list.")?.entry(key.clone()).or_insert_with(|| serde_json::json!({"enabled": true}));
    if label.trim().is_empty() {
        if let Some(o) = e.as_object_mut() {
            o.remove("name");
        }
    } else {
        e["name"] = label.trim().into();
    }
    write(&dir, PRICES, &p, "app").await?;
    Ok("Category renamed. Use it now: /eco admin → Reload in game (or at the next restart).".into())
}

/// Order of the categories in /shop.
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn shop_categories_order(id: String, keys: Vec<String>) -> Result<String, String> {
    let (dir, _, mut p) = read_both(&id).await?;
    let obj = p.as_object_mut().ok_or("Bad price list.")?;
    obj.remove("_homelab_rules");
    let cats = obj.get("_categories").and_then(Value::as_object).cloned().unwrap_or_default();
    let mut ordered = serde_json::Map::new();
    for k in &keys {
        let v = cats.get(k).cloned().unwrap_or_else(|| serde_json::json!({"enabled": true}));
        ordered.insert(k.clone(), v);
    }
    for (k, v) in cats {
        ordered.entry(k).or_insert(v);
    }
    obj.insert("_categories".into(), Value::Object(ordered));
    write(&dir, PRICES, &p, "app").await?;
    Ok("Category order saved. Use it now: /eco admin → Reload in game (or at the next restart).".into())
}

// ---------------------------------------------------------------- rare shop: locks and Black Market

#[derive(Serialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct RareGroup {
    key: String,
    name: String,
    how: String,
    /// Smithing templates: each one unlocks on its own (items can't be added here).
    each: bool,
}

#[derive(Serialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct RareInfo {
    groups: Vec<RareGroup>,
    /// Locked item -> its group key.
    locked: BTreeMap<String, String>,
    /// Items the Black Market never offers.
    black_market_exclude: Vec<String>,
}

/// The file as JSON; `Null` only when it doesn't exist. A connection problem or a damaged file is an error,
/// so nothing is ever saved over a file we couldn't read.
pub(crate) async fn read_json(path: &str) -> Result<Value, String> {
    let out = ssh::run(format!("if [ -f {path} ]; then cat {path}; else echo null; fi")).await?;
    serde_json::from_str(out.trim()).map_err(|_| format!("{path} on the server is damaged (not valid JSON), so it wasn't changed."))
}

/// Save JSON safely: keep a copy of the old file, and only swap the new one in if it arrived whole.
pub(crate) async fn write_json(path: &str, v: &Value) -> Result<(), String> {
    let text = serde_json::to_string_pretty(v).map_err(|e| e.to_string())? + "\n";
    ssh::run_with_input(
        format!("set -e; cp -p {path} {path}.before-app 2>/dev/null || true; cat > {path}.tmp; python3 -c 'import json,sys; json.load(open(sys.argv[1]))' {path}.tmp; mv -f {path}.tmp {path}"),
        text.into_bytes(),
    )
    .await
    .map(|_| ())
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn rare_get() -> Result<RareInfo, String> {
    let shop = read_json(RARE).await?;
    if shop.is_null() {
        return Ok(RareInfo::default());
    }
    let groups: Vec<RareGroup> = shop["groups"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|g| RareGroup {
            key: g["key"].as_str().unwrap_or("").into(),
            name: g["name"].as_str().unwrap_or("").into(),
            how: g["how"].as_str().unwrap_or("").into(),
            each: g["each"].as_bool().unwrap_or(false),
        })
        .collect();
    let mut locked = BTreeMap::new();
    for it in shop["items"].as_array().into_iter().flatten() {
        let gi = it["group"].as_u64().unwrap_or(0) as usize;
        if let (Some(id), Some(g)) = (it["id"].as_str(), groups.get(gi)) {
            locked.insert(id.to_string(), g.key.clone());
        }
    }
    let extras = read_json(EXTRAS).await?;
    let black_market_exclude = extras["blackMarketExclude"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(str::to_string)).collect();
    Ok(RareInfo { groups, locked, black_market_exclude })
}

/// Lock an item behind an unlock group (or `None` to unlock it for everyone).
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn rare_item_set(item: String, group: Option<String>) -> Result<String, String> {
    if !item_id_ok(&item) {
        return Err("That isn't an item id.".into());
    }
    let mut shop = read_json(RARE).await?;
    if shop.is_null() {
        return Err("The rare shop isn't set up on this server.".into());
    }
    let gi = match &group {
        Some(k) => {
            let i = shop["groups"].as_array().and_then(|g| g.iter().position(|x| x["key"] == k.as_str())).ok_or("Unknown unlock group.")?;
            if shop["groups"][i]["each"].as_bool().unwrap_or(false) {
                return Err("Smithing templates unlock one by one; items can't be added to that group.".into());
            }
            Some(i)
        }
        None => None,
    };
    // base price for the Black Market = the shop's current buy price
    let (_, _, prices) = read_both("minecraft").await?;
    let base = prices[&item]["unit_buy"].as_i64().unwrap_or(0);
    let stack = prices[&item]["stack"].as_i64().unwrap_or(64);
    let items = shop["items"].as_array_mut().ok_or("Bad rare shop file.")?;
    items.retain(|it| it["id"] != item.as_str());
    if let Some(i) = gi {
        if base <= 0 {
            return Err("Give it a buy price first (the Black Market sells locked items at a multiple of it).".into());
        }
        let key = shop["groups"][i]["key"].as_str().unwrap_or("").to_string();
        let name = item.split(':').nth(1).unwrap_or(&item).split('_').map(|w| {
            let mut c = w.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        }).collect::<Vec<_>>().join(" ");
        let entry = serde_json::json!({"id": item, "name": name, "group": i, "tag": format!("hl.e.{key}"), "base": base, "dynamic": false, "stack": stack});
        shop["items"].as_array_mut().ok_or("Bad rare shop file.")?.push(entry);
    }
    write_json(RARE, &shop).await?;
    Ok(match group {
        Some(g) => format!("Locked: players need the \"{g}\" unlock to buy it at normal price."),
        None => "Unlocked for everyone.".into(),
    })
}

/// Keep an item out of the Black Market (or let it appear again).
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn rare_black_market_set(item: String, allowed: bool) -> Result<String, String> {
    if !item_id_ok(&item) {
        return Err("That isn't an item id.".into());
    }
    let mut extras = read_json(EXTRAS).await?;
    if !extras.is_object() {
        extras = serde_json::json!({});
    }
    let mut list: Vec<String> = extras["blackMarketExclude"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(str::to_string)).collect();
    list.retain(|i| i != &item);
    if !allowed {
        list.push(item);
    }
    extras["blackMarketExclude"] = serde_json::json!(list);
    write_json(EXTRAS, &extras).await?;
    Ok(if allowed { "It can appear in the Black Market again (from the next daily stock).".into() } else { "It won't appear in the Black Market (from the next daily stock).".into() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks() {
        assert!(item_id_ok("minecraft:oak_log") && item_id_ok("naturalist:antler"));
        assert!(!item_id_ok("oak_log") && !item_id_ok("a:b c") && !item_id_ok("x:$(rm)"));
        assert_eq!(history_label("prices.json.before-wood-20261213-121840"), "Before: wood");
        assert_eq!(history_label("prices.json.before-app-20261213-121840"), "Saved in the app");
        assert!(backup_name_ok("prices.json.before-wood-20261213-121840"));
        assert!(!backup_name_ok("prices.json; rm -rf /") && !backup_name_ok("../x"));
        assert_eq!(profile_file("Event weekend").unwrap(), "Event_weekend.json");
        assert!(profile_file("../x").is_err());
    }
}
