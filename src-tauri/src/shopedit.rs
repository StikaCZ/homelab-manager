//! Shop editor (Economy tab → Edit shop), for EconomyCraft:
//! - settings (config/economycraft/config.json): any existing value can be
//!   changed, keeping its type (number stays number, on/off stays on/off);
//! - item prices and categories (config/economycraft/prices.json).
//! - price rules (shoprules.py, run on the server): change one price and the items made
//!   from it follow; the app shows every follow-on change before saving.
//! Every save keeps a copy of the old file. Changes load at the next restart.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::players::section;
use crate::ssh;

const CONFIG: &str = "config/economycraft/config.json";
pub(crate) const PRICES: &str = "config/economycraft/prices.json";
/// The app's own price-rule settings, next to the shop's files.
const RULES: &str = "config/economycraft/homelab-rules.json";
const RULES_PY: &str = include_str!("shoprules.py");

/// How prices follow each other when one changes.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ShopRules {
    /// Apply the rules when saving prices (shows the follow-on changes first).
    pub enabled: bool,
    /// Changing an item's buy price sets its sell price to `sell_percent` of it (unless you set the sell price too).
    pub sell_follows_buy: bool,
    pub sell_percent: f64,
    /// Crafted items move with their ingredients (same % change).
    pub crafted_follow: bool,
    /// Round buy prices ($1,250 rather than $1,237).
    pub nice_numbers: bool,
    /// Items the rules never change (like a price you set on purpose).
    pub fixed: Vec<String>,
    /// Prices by rarity: each tier's multipliers, and items moved to another tier by hand.
    pub rarity: RaritySettings,
}

/// One rarity tier's price settings ("adjust by rarity" multiplies the baseline prices).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct RarityTier {
    /// common | uncommon | rare | epic | legendary
    pub name: String,
    /// Buy price = baseline buy price x this.
    pub buy: f64,
    /// Sell price = baseline sell price x this.
    pub sell: f64,
    /// Off = can't be bought in the shop at all.
    pub buyable: bool,
    /// Off = the shop won't buy it from players.
    pub sellable: bool,
}

impl Default for RarityTier {
    fn default() -> Self {
        RarityTier { name: String::new(), buy: 1.0, sell: 1.0, buyable: true, sellable: true }
    }
}

pub const TIERS: [&str; 5] = ["common", "uncommon", "rare", "epic", "legendary"];

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct RaritySettings {
    pub tiers: Vec<RarityTier>,
    /// Item id -> tier, for items you moved by hand.
    pub overrides: BTreeMap<String, String>,
}

impl Default for RaritySettings {
    fn default() -> Self {
        RaritySettings { tiers: TIERS.iter().map(|t| RarityTier { name: t.to_string(), ..Default::default() }).collect(), overrides: BTreeMap::new() }
    }
}

impl Default for ShopRules {
    fn default() -> Self {
        ShopRules { enabled: true, sell_follows_buy: true, sell_percent: 25.0, crafted_follow: true, nice_numbers: true, fixed: Vec::new(), rarity: RaritySettings::default() }
    }
}

/// One price change in a preview, and why it changes.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PriceDiff {
    id: String,
    old_buy: i64,
    old_sell: i64,
    buy: i64,
    sell: i64,
    #[serde(default)]
    why: String,
}

#[derive(Serialize, Deserialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct PricePreview {
    changes: Vec<PriceDiff>,
    #[serde(default)]
    notes: Vec<String>,
}

#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ShopItem {
    id: String,
    category: String,
    buy: i64,
    sell: i64,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct ShopCategory {
    name: String,
    /// Item id shown as its icon ("minecraft:diamond"), if set.
    icon: Option<String>,
    enabled: bool,
    /// Display name set in the shop (empty = the key).
    #[serde(default)]
    label: Option<String>,
    /// Items in it / buyable in it.
    #[serde(default)]
    items: u32,
    #[serde(default)]
    buyable: u32,
}

#[derive(Serialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct ShopData {
    settings: Value,
    items: Vec<ShopItem>,
    categories: Vec<ShopCategory>,
    rules: ShopRules,
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct PriceChange {
    id: String,
    buy: i64,
    sell: i64,
    /// The sell price was set by hand (so "sell follows buy" leaves it alone).
    #[serde(default)]
    sell_edited: bool,
    /// Move the item to this category too.
    #[serde(default)]
    category: Option<String>,
}

pub(crate) async fn data_dir(id: &str) -> Result<String, String> {
    Ok(if id == "minecraft" { "/opt/homelab/minecraft/data".into() } else { format!("{}/data", crate::docker::stack_dir(id).await?) })
}

pub(crate) async fn read_both(id: &str) -> Result<(String, Value, Value), String> {
    let dir = data_dir(id).await?;
    let q = crate::docker::sh_q(&dir);
    let out = ssh::run(format!("cd {q} && echo @@C@@ && cat {CONFIG} && echo && echo @@P@@ && cat {PRICES} && echo && echo @@R@@ && (cat {RULES} 2>/dev/null; true) && echo && echo @@END@@")).await?;
    let c: Value = serde_json::from_str(section(&out, "C").trim()).map_err(|_| "The shop's settings file couldn't be read. Is EconomyCraft installed?".to_string())?;
    let p: Value = serde_json::from_str(section(&out, "P").trim()).map_err(|_| "The shop's price list couldn't be read.".to_string())?;
    let mut p = p;
    // The rules ride along in the price data under a key the mod never reads back.
    p["_homelab_rules"] = serde_json::from_str(section(&out, "R").trim()).unwrap_or(Value::Null);
    Ok((dir, c, p))
}

fn rules_of(p: &Value) -> ShopRules {
    serde_json::from_value(p["_homelab_rules"].clone()).unwrap_or_default()
}

pub(crate) async fn write(dir: &str, rel: &str, v: &Value, tag: &str) -> Result<(), String> {
    let text = serde_json::to_string_pretty(v).map_err(|e| e.to_string())? + "\n";
    let q = crate::docker::sh_q(dir);
    ssh::run_with_input(
        format!(
            "set -e; cd {q}; cp -p {rel} {rel}.before-{tag}-$(date +%Y%m%d-%H%M%S); cat > {rel}.tmp-app; \
             python3 -c 'import json,sys; json.load(open(sys.argv[1]))' {rel}.tmp-app; mv -f {rel}.tmp-app {rel}; \
             ls -1t {rel}.before-* 2>/dev/null | tail -n +61 | xargs -r rm -f"
        ),
        text.into_bytes(),
    )
    .await
    .map(|_| ())
}

fn categories(p: &Value) -> Vec<ShopCategory> {
    let mut by: BTreeMap<String, ShopCategory> = BTreeMap::new();
    for (k, v) in p.as_object().into_iter().flatten() {
        if k.starts_with('_') {
            continue;
        }
        let name = v["category"].as_str().unwrap_or("misc").to_string();
        let top = name.split('.').next().unwrap_or(&name).to_string();
        let mut names = vec![name.clone()];
        if top != name {
            names.push(top); // a subcategory counts for its parent too
        }
        for n in names {
            let c = by.entry(n.clone()).or_insert_with(|| ShopCategory { name: n, enabled: true, ..Default::default() });
            c.items += 1;
            if v["unit_buy"].as_i64().unwrap_or(0) > 0 {
                c.buyable += 1;
            }
        }
    }
    for (k, s) in p["_categories"].as_object().into_iter().flatten() {
        let c = by.entry(k.clone()).or_insert_with(|| ShopCategory { name: k.clone(), enabled: true, ..Default::default() });
        c.icon = s["icon"].as_str().map(str::to_string);
        c.enabled = s["enabled"].as_bool().unwrap_or(true);
        c.label = s["name"].as_str().filter(|n| !n.is_empty()).map(str::to_string);
    }
    let order: Vec<String> = p["_categories"].as_object().map(|o| o.keys().cloned().collect()).unwrap_or_default();
    let mut list: Vec<ShopCategory> = by.into_values().collect();
    list.sort_by_key(|c| order.iter().position(|k| k == &c.name).unwrap_or(usize::MAX));
    list
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn shop_get(id: String) -> Result<ShopData, String> {
    let (_, c, p) = read_both(&id).await?;
    let mut items: Vec<ShopItem> = p
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(k, v)| !k.starts_with('_') && v.is_object() && v["removed"].as_bool() != Some(true))
        .map(|(k, v)| ShopItem {
            id: k.clone(),
            category: v["category"].as_str().unwrap_or("misc").to_string(),
            buy: v["unit_buy"].as_i64().unwrap_or(0),
            sell: v["unit_sell"].as_i64().unwrap_or(0),
        })
        .collect();
    items.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(ShopData { settings: c, categories: categories(&p), rules: rules_of(&p), items })
}

/// Changes existing settings only, keeping each value's type.
fn merge_settings(current: &mut Value, new: &Value) -> Result<(), String> {
    match (current, new) {
        (Value::Object(cur), Value::Object(n)) => {
            for (k, v) in n {
                match cur.get_mut(k) {
                    Some(c) => merge_settings(c, v).map_err(|e| format!("{k}: {e}"))?,
                    None => return Err(format!("'{k}' isn't a setting of this shop")),
                }
            }
            Ok(())
        }
        (c @ Value::Bool(_), Value::Bool(b)) => {
            *c = Value::Bool(*b);
            Ok(())
        }
        (c @ Value::Number(_), Value::Number(n)) => {
            let f = n.as_f64().unwrap_or(0.0);
            if !f.is_finite() || f < 0.0 {
                return Err("must be 0 or more".into());
            }
            *c = Value::Number(n.clone());
            Ok(())
        }
        (c @ Value::String(_), Value::String(s)) => {
            if s.len() > 100 || s.chars().any(char::is_control) {
                return Err("text is too long or has line breaks".into());
            }
            *c = Value::String(s.clone());
            Ok(())
        }
        _ => Err("must keep the same kind of value".into()),
    }
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn shop_settings_set(id: String, settings: Value) -> Result<String, String> {
    let (dir, mut c, _) = read_both(&id).await?;
    merge_settings(&mut c, &settings)?;
    if let Some(t) = c["economy"]["tax_rate"].as_f64() {
        if t > 1.0 {
            return Err("Tax is a share of 1 (0.15 = 15%), so it can't be more than 1.".into());
        }
    }
    write(&dir, CONFIG, &c, "app").await?;
    crate::activity::log(&id, "Shop settings changed in the app").await;
    Ok("Shop settings saved. They load when Minecraft restarts.".into())
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn shop_prices_set(id: String, changes: Vec<PriceChange>) -> Result<String, String> {
    if changes.is_empty() {
        return Ok("Nothing to save.".into());
    }
    let (dir, _, mut p) = read_both(&id).await?;
    if let Some(o) = p.as_object_mut() {
        o.remove("_homelab_rules");
    }
    for ch in &changes {
        if ch.buy < 0 || ch.sell < 0 || ch.buy > 1_000_000_000 || ch.sell > 1_000_000_000 {
            return Err(format!("{}: prices must be between 0 and 1,000,000,000.", short(&ch.id)));
        }
        // Buying must cost more than selling, or people buy and sell for free money.
        if ch.buy > 0 && ch.sell >= ch.buy {
            return Err(format!("{}: the buy price must be more than the sell price, or people could buy and sell it for free money.", short(&ch.id)));
        }
        let e = p.get_mut(&ch.id).filter(|v| v.is_object()).ok_or_else(|| format!("{} isn't in the shop.", short(&ch.id)))?;
        e["unit_buy"] = ch.buy.into();
        e["unit_sell"] = ch.sell.into();
        if let Some(c) = ch.category.as_deref().filter(|c| !c.is_empty()) {
            if c.len() > 60 || c.starts_with('_') || !c.chars().all(|x| x.is_ascii_alphanumeric() || "_. -".contains(x)) {
                return Err(format!("{}: '{c}' isn't a category name.", short(&ch.id)));
            }
            e["category"] = c.into();
        }
    }
    write(&dir, PRICES, &p, "app").await?;
    crate::activity::log(&id, &format!("Shop prices changed in the app ({} items)", changes.len())).await;
    Ok(format!("Saved {} price{}. Use them now: in Minecraft, as an op, /eco admin → Reload (no restart). Or they load at the next restart.", changes.len(), if changes.len() == 1 { "" } else { "s" }))
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn shop_category_set(id: String, name: String, icon: Option<String>, enabled: bool) -> Result<String, String> {
    if name.is_empty() || name.len() > 60 || name.starts_with('_') {
        return Err("That isn't a category.".into());
    }
    let icon = icon.map(|i| i.trim().to_lowercase()).filter(|i| !i.is_empty()).map(|i| if i.contains(':') { i } else { format!("minecraft:{i}") });
    if let Some(i) = &icon {
        if i.len() > 80 || !i.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "_:./".contains(c)) {
            return Err("The icon must be an item id, like minecraft:diamond.".into());
        }
    }
    let (dir, _, mut p) = read_both(&id).await?;
    if let Some(o) = p.as_object_mut() {
        o.remove("_homelab_rules");
    }
    if !p["_categories"].is_object() {
        p["_categories"] = Value::Object(Default::default());
    }
    let cats = p["_categories"].as_object_mut().ok_or("Bad price list.")?;
    let e = cats.entry(name.clone()).or_insert_with(|| Value::Object(Default::default()));
    e["enabled"] = enabled.into();
    match icon {
        Some(i) => e["icon"] = i.into(),
        None => {
            if let Some(o) = e.as_object_mut() {
                o.remove("icon");
            }
        }
    }
    write(&dir, PRICES, &p, "app").await?;
    crate::activity::log(&id, &format!("Shop category {name} changed in the app")).await;
    Ok(format!("Saved the {name} category. It loads when Minecraft restarts."))
}

fn check_rules(r: &ShopRules) -> Result<(), String> {
    if !(0.0..=90.0).contains(&r.sell_percent) {
        return Err("Sell price must be between 0% and 90% of the buy price.".into());
    }
    if r.fixed.len() > 5000 || r.fixed.iter().any(|i| i.len() > 100 || !i.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "_:./".contains(c))) {
        return Err("The fixed-price list has something that isn't an item id.".into());
    }
    for t in &r.rarity.tiers {
        if !TIERS.contains(&t.name.as_str()) {
            return Err(format!("'{}' isn't a rarity.", t.name));
        }
        if !(0.0..=100.0).contains(&t.buy) || !(0.0..=100.0).contains(&t.sell) {
            return Err(format!("{}: multipliers must be between 0 and 100.", t.name));
        }
    }
    if r.rarity.overrides.len() > 5000 || r.rarity.overrides.iter().any(|(k, v)| k.len() > 100 || !TIERS.contains(&v.as_str())) {
        return Err("A rarity override isn't a known rarity.".into());
    }
    Ok(())
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn shop_rules_set(id: String, rules: ShopRules) -> Result<String, String> {
    check_rules(&rules)?;
    let dir = data_dir(&id).await?;
    let text = serde_json::to_string_pretty(&rules).map_err(|e| e.to_string())? + "\n";
    let q = crate::docker::sh_q(&dir);
    ssh::run_with_input(format!("cd {q} && cat > {RULES}.tmp-app && mv -f {RULES}.tmp-app {RULES}"), text.into_bytes()).await?;
    Ok("Price rules saved.".into())
}

/// What saving these changes would do once the price rules run: every price that changes, and why.
/// Nothing is written.
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn shop_prices_preview(id: String, changes: Vec<PriceChange>, rules: ShopRules) -> Result<PricePreview, String> {
    check_rules(&rules)?;
    if changes.len() > 5000 {
        return Err("Too many changes at once.".into());
    }
    let changes: Vec<Value> = changes.iter().map(|c| serde_json::json!({"id": c.id, "buy": c.buy, "sell": c.sell, "sellEdited": c.sell_edited})).collect();
    let out = run_rules(&id, "preview", &rules, changes).await?;
    serde_json::from_value(out).map_err(|e| e.to_string())
}

/// Runs shoprules.py on the server with a request; returns its JSON answer.
pub(crate) async fn run_rules(id: &str, mode: &str, rules: &ShopRules, changes: Vec<Value>) -> Result<Value, String> {
    let dir = data_dir(id).await?;
    let req = serde_json::json!({"dir": dir, "mode": mode, "rules": rules, "changes": changes});
    let out = ssh::run_with_input(format!("python3 -c {}", crate::docker::sh_q(RULES_PY)), req.to_string().into_bytes()).await?;
    serde_json::from_str(out.trim()).map_err(|_| format!("The price rules couldn't run: {}", out.trim().lines().last().unwrap_or("no output")))
}

/// Each item's rarity tier (worked out from what it's made of, plus your own changes).
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn shop_rarity(id: String, rules: ShopRules) -> Result<BTreeMap<String, String>, String> {
    check_rules(&rules)?;
    let out = run_rules(&id, "rarity", &rules, Vec::new()).await?;
    serde_json::from_value(out["items"].clone()).map_err(|e| e.to_string())
}

/// Every price set from the baseline times its rarity tier's multipliers: what would change. Saves nothing.
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn shop_rarity_adjust(id: String, rules: ShopRules) -> Result<PricePreview, String> {
    check_rules(&rules)?;
    let out = run_rules(&id, "adjust", &rules, Vec::new()).await?;
    serde_json::from_value(out).map_err(|e| e.to_string())
}

/// Use the shop's current prices as the baseline that "adjust by rarity" starts from.
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn shop_rarity_rebase(id: String) -> Result<String, String> {
    run_rules(&id, "rebase", &ShopRules::default(), Vec::new()).await?;
    Ok("The current prices are now the starting point for rarity adjusting.".into())
}

const EXTRAS: &str = "/opt/homelab/extras.json";

/// Prices of the server's extras (homelab datapack + bank helper): paid teleports and the Black Market.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ServerExtras {
    /// /trigger tpa: go to a player.
    pub tp_cost: i64,
    /// /trigger tphere: bring a player to you.
    pub here_cost: i64,
    /// /trigger home: back to your bed / respawn anchor.
    pub home_cost: i64,
    /// Black Market price = normal price x this.
    pub black_market_multiplier: f64,
    /// Items in each Black Market stock.
    pub black_market_slots: i64,
    /// New Black Market stock every this many hours (1, 2, 3, 4, 6, 8, 12 or 24).
    pub black_market_hours: i64,
}

impl Default for ServerExtras {
    fn default() -> Self {
        ServerExtras { tp_cost: 1000, here_cost: 1000, home_cost: 500, black_market_multiplier: 2.0, black_market_slots: 6, black_market_hours: 24 }
    }
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn extras_get() -> Result<ServerExtras, String> {
    let out = ssh::run(format!("cat {EXTRAS} 2>/dev/null; true")).await?;
    Ok(serde_json::from_str(out.trim()).unwrap_or_default())
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn extras_set(extras: ServerExtras) -> Result<String, String> {
    if !(0..=1_000_000).contains(&extras.tp_cost) || !(0..=1_000_000).contains(&extras.here_cost) || !(0..=1_000_000).contains(&extras.home_cost) {
        return Err("Teleport prices must be between $0 and $1,000,000.".into());
    }
    if !(1.0..=20.0).contains(&extras.black_market_multiplier) {
        return Err("The Black Market multiplier must be between 1x and 20x.".into());
    }
    if !(1..=30).contains(&extras.black_market_slots) {
        return Err("The Black Market can have 1 to 30 items.".into());
    }
    if ![1, 2, 3, 4, 6, 8, 12, 24].contains(&extras.black_market_hours) {
        return Err("The Black Market can restock every 1, 2, 3, 4, 6, 8, 12 or 24 hours.".into());
    }
    // Merge into the file so settings kept elsewhere (like the Black Market's excluded items) survive.
    let mut file = crate::shoptools::read_json(EXTRAS).await?;
    if !file.is_object() {
        file = Value::Object(Default::default());
    }
    if let (Some(o), Value::Object(new)) = (file.as_object_mut(), serde_json::to_value(&extras).map_err(|e| e.to_string())?) {
        o.extend(new);
    }
    crate::shoptools::write_json(EXTRAS, &file).await?;
    crate::activity::log("minecraft", "Teleport / Black Market prices changed in the app").await;
    Ok("Saved. Teleport prices change within a minute; Black Market changes apply from its next new stock.".into())
}

fn short(id: &str) -> &str {
    id.split(':').nth(1).unwrap_or(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn settings_keep_their_kind() {
        let mut c = json!({"economy": {"tax_rate": 0.1, "starting_balance": 1000}, "shop": {"enabled": true}});
        merge_settings(&mut c, &json!({"economy": {"tax_rate": 0.15}})).unwrap();
        assert_eq!(c["economy"]["tax_rate"], 0.15);
        assert!(merge_settings(&mut c, &json!({"shop": {"enabled": "yes"}})).is_err());
        assert!(merge_settings(&mut c, &json!({"new_thing": 1})).is_err());
        assert!(merge_settings(&mut c, &json!({"economy": {"starting_balance": -5}})).is_err());
    }

    #[test]
    fn rules_defaults_and_checks() {
        let r: ShopRules = serde_json::from_value(json!(null)).unwrap_or_default();
        assert!(r.enabled && r.crafted_follow && r.sell_percent == 25.0);
        assert!(check_rules(&ShopRules { sell_percent: 95.0, ..Default::default() }).is_err());
        assert!(check_rules(&ShopRules { fixed: vec!["minecraft:shulker_box".into()], ..Default::default() }).is_ok());
        assert!(check_rules(&ShopRules { fixed: vec!["rm -rf /".into()], ..Default::default() }).is_err());
        assert!(RULES_PY.contains("homelab-manager shop rules"));
        assert_eq!(r.rarity.tiers.len(), 5);
        let mut bad = ShopRules::default();
        bad.rarity.tiers[0].buy = 500.0;
        assert!(check_rules(&bad).is_err());
        let mut odd = ShopRules::default();
        odd.rarity.overrides.insert("minecraft:diamond".into(), "mythic".into());
        assert!(check_rules(&odd).is_err());
        // a rules file from before rarity existed still loads
        let old: ShopRules = serde_json::from_value(json!({"enabled": false, "sellPercent": 30})).unwrap();
        assert!(!old.enabled && old.sell_percent == 30.0 && old.rarity.tiers.len() == 5);
    }

    #[test]
    fn extras_defaults() {
        let e: ServerExtras = serde_json::from_value(json!({"tpCost": 500})).unwrap();
        assert_eq!((e.tp_cost, e.here_cost, e.home_cost, e.black_market_slots, e.black_market_hours), (500, 1000, 500, 6, 24));
    }

    #[test]
    fn category_counts() {
        let p = json!({"_categories": {"ores": {"icon": "minecraft:diamond", "enabled": true}},
            "minecraft:diamond": {"category": "ores", "unit_buy": 252, "unit_sell": 84},
            "minecraft:oak_log": {"category": "blocks.wood", "unit_buy": 12, "unit_sell": 4},
            "minecraft:stick": {"category": "blocks.wood", "unit_buy": 0, "unit_sell": 0}});
        let c = categories(&p);
        let ores = c.iter().find(|x| x.name == "ores").unwrap();
        assert_eq!((ores.items, ores.buyable, ores.icon.as_deref()), (1, 1, Some("minecraft:diamond")));
        let blocks = c.iter().find(|x| x.name == "blocks").unwrap();
        assert_eq!((blocks.items, blocks.buyable), (2, 1));
        assert_eq!(c.iter().find(|x| x.name == "blocks.wood").unwrap().items, 2);
    }
}
