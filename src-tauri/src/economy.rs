//! Economy tab (Minecraft): what people buy and sell in the server's shop mod,
//! who has the most money, and which items trade the most.
//!
//! Shop mods keep their own records; each one the app understands is read here:
//! - EconomyCraft (/shop, /sell, /ah, orders): config/economycraft/logs/
//!   transactions-<date>.log (one JSON object per line, kept 7 days) and
//!   data/balances.json + data/stats.json.
//!
//! Player names come from the log lines, or else Minecraft's usercache.json.

use std::collections::HashMap;

use serde::Serialize;
use serde_json::Value;

use crate::players::section;
use crate::ssh;

#[derive(Serialize, Debug, Default, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Trade {
    /// ISO time.
    time: String,
    player: String,
    /// "buy", "sell", "reward", "pay", "auction", "order" or "other".
    kind: String,
    /// Money in (+) or out (-).
    amount: i64,
    balance_after: Option<i64>,
    item: Option<String>,
    /// How many items (from "14x Emerald").
    count: u32,
    /// What the mod wrote ("14x Emerald", "Diamond Axe"…).
    detail: String,
}

#[derive(Serialize, Debug, Default, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Wallet {
    name: String,
    balance: i64,
    earned: i64,
    spent: i64,
}

#[derive(Serialize, Debug, Default, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ItemTotal {
    item: String,
    /// Items bought from / sold to the shop.
    bought: u64,
    sold: u64,
    /// Money spent on it / earned from it.
    spent: i64,
    earned: i64,
}

#[derive(Serialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Economy {
    /// The shop mod found ("EconomyCraft"), or None.
    shop_mod: Option<String>,
    note: Option<String>,
    currency: String,
    /// Newest first.
    trades: Vec<Trade>,
    wallets: Vec<Wallet>,
    items: Vec<ItemTotal>,
    /// All players' money together.
    money_total: i64,
    /// Over the trades shown.
    spent_total: i64,
    earned_total: i64,
    /// How many days of records were read.
    days: u32,
}

async fn data_dir(id: &str) -> Result<String, String> {
    Ok(if id == "minecraft" { "/opt/homelab/minecraft/data".into() } else { format!("{}/data", crate::docker::stack_dir(id).await?) })
}

/// Words in a mod's file name that mean it's about money or shops.
const ECONOMY_WORDS: [&str; 11] = ["econom", "shop", "money", "coin", "currency", "bank", "auction", "market", "numismatic", "essentials", "vault"];

#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct EconomyMod {
    /// Short name from the file ("economycraft", "numismatic").
    id: String,
    /// The jar's file name.
    file: String,
    /// "mods" or "plugins".
    folder: String,
    /// The app reads its trades and balances and has a full price editor (EconomyCraft).
    full: bool,
}

/// "economycraft-neoforge-1.12.0_26.3.jar" -> "economycraft"; "EssentialsX-2.20.1.jar" -> "essentialsx"
fn mod_id(file: &str) -> String {
    let stem = file.trim_end_matches(".jar").to_lowercase();
    stem.split(|c: char| c == '-' || c == '_' || c == '+' || c == ' ').next().unwrap_or(&stem).to_string()
}

fn find_economy_mods(list: &str) -> Vec<EconomyMod> {
    list.lines()
        .filter_map(|l| {
            let (folder, file) = l.trim().split_once('/')?;
            if !file.ends_with(".jar") {
                return None;
            }
            let id = mod_id(file);
            ECONOMY_WORDS.iter().any(|w| id.contains(w)).then(|| EconomyMod { full: id == "economycraft", id, file: file.to_string(), folder: folder.to_string() })
        })
        .collect()
}

/// Shop / economy mods (and Paper plugins) on this server. The Economy tab shows when there's one.
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn economy_mods(id: String) -> Result<Vec<EconomyMod>, String> {
    let q = crate::docker::sh_q(&data_dir(&id).await?);
    let out = ssh::run(format!("cd {q} 2>/dev/null || exit 0; for d in mods plugins; do [ -d $d ] && ls $d | sed \"s#^#$d/#\"; done; true")).await?;
    Ok(find_economy_mods(&out))
}

/// Is any shop / economy mod installed (and switched on)? Decides whether the Economy tab shows.
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn economy_available(id: String) -> Result<bool, String> {
    Ok(!economy_mods(id).await?.is_empty())
}

/// What's going on in the server's shop (last `days` days, up to 7).
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn economy_report(id: String, days: u32) -> Result<Economy, String> {
    let days = days.clamp(1, 7);
    let q = crate::docker::sh_q(&data_dir(&id).await?);
    let out = ssh::run_script(format!(
        "cd {q} 2>/dev/null || exit 0\n\
         if [ -d config/economycraft ] && ls mods 2>/dev/null | grep -qi '^economycraft.*\\.jar$'; then echo @@MOD@@; echo EconomyCraft\n\
         echo @@CONFIG@@; head -c 20000 config/economycraft/config.json\n\
         echo @@BALANCES@@; head -c 500000 config/economycraft/data/balances.json\n\
         echo @@STATS@@; head -c 500000 config/economycraft/data/stats.json\n\
         echo @@LOG@@; ls config/economycraft/logs/transactions-*.log 2>/dev/null | sort | tail -n {days} | xargs -r cat | tail -n 20000\n\
         fi\n\
         echo @@USERS@@; head -c 500000 usercache.json 2>/dev/null\n\
         echo @@END@@\ntrue\n"
    ))
    .await?;
    Ok(parse_economy(&out, days))
}

/// "14x Emerald" -> 14; "Diamond Axe" -> 1
fn count_of(detail: &str) -> u32 {
    detail.split_once("x ").and_then(|(n, _)| n.trim().parse().ok()).filter(|n| *n > 0).unwrap_or(1)
}

fn kind_of(source: &str) -> &'static str {
    let s = source.to_lowercase();
    if s.contains("purchase") || s.contains("buy") {
        "buy"
    } else if s.contains("sale") || s.contains("sell") {
        "sell"
    } else if s.contains("daily") || s.contains("reward") {
        "reward"
    } else if s.contains("pay") || s.contains("transfer") {
        "pay"
    } else if s.contains("auction") || s.contains("ah") {
        "auction"
    } else if s.contains("order") {
        "order"
    } else {
        "other"
    }
}

fn parse_economy(out: &str, days: u32) -> Economy {
    let mut e = Economy { days, currency: "$".into(), ..Default::default() };
    let shop = section(out, "MOD").trim();
    if shop.is_empty() {
        e.note = Some("No shop mod the app knows was found on this server. Supported: EconomyCraft (more can be added).".into());
        return e;
    }
    e.shop_mod = Some(shop.to_string());

    let config: Value = serde_json::from_str(section(out, "CONFIG").trim()).unwrap_or_default();
    if let Some(sym) = config["display"]["currency_symbol"].as_str() {
        e.currency = sym.to_string();
    }

    // uuid -> name: Minecraft's cache first, then names seen in the log (newer).
    let mut names: HashMap<String, String> = HashMap::new();
    let users: Value = serde_json::from_str(section(out, "USERS").trim()).unwrap_or_default();
    for u in users.as_array().into_iter().flatten() {
        if let (Some(id), Some(n)) = (u["uuid"].as_str(), u["name"].as_str()) {
            names.insert(id.to_string(), n.to_string());
        }
    }

    let mut items: HashMap<String, ItemTotal> = HashMap::new();
    for line in section(out, "LOG").lines() {
        let Ok(v) = serde_json::from_str::<Value>(line.trim()) else { continue };
        let uuid = v["player"].as_str().unwrap_or("").to_string();
        let name = v["player_name"].as_str().map(str::to_string).or_else(|| names.get(&uuid).cloned()).unwrap_or_else(|| uuid.chars().take(8).collect());
        if !uuid.is_empty() {
            names.insert(uuid, name.clone());
        }
        let detail = v["detail"].as_str().unwrap_or("").to_string();
        let amount = v["amount"].as_i64().unwrap_or(0);
        let kind = kind_of(v["source"].as_str().unwrap_or(""));
        let item = v["item"].as_str().map(|i| i.trim_start_matches("minecraft:").to_string());
        let count = count_of(&detail);
        if let Some(i) = &item {
            let t = items.entry(i.clone()).or_insert_with(|| ItemTotal { item: i.clone(), ..Default::default() });
            match kind {
                "buy" => {
                    t.bought += u64::from(count);
                    t.spent += -amount;
                }
                "sell" => {
                    t.sold += u64::from(count);
                    t.earned += amount;
                }
                _ => {}
            }
        }
        match kind {
            "buy" => e.spent_total += -amount,
            "sell" => e.earned_total += amount,
            _ => {}
        }
        e.trades.push(Trade {
            time: v["time"].as_str().unwrap_or("").to_string(),
            player: name,
            kind: kind.into(),
            amount,
            balance_after: v["balance_after"].as_i64(),
            item,
            count,
            detail,
        });
    }
    e.trades.reverse();
    e.trades.truncate(1000);

    let balances: Value = serde_json::from_str(section(out, "BALANCES").trim()).unwrap_or_default();
    let stats: Value = serde_json::from_str(section(out, "STATS").trim()).unwrap_or_default();
    for (uuid, bal) in balances.as_object().into_iter().flatten() {
        let balance = bal.as_i64().or_else(|| bal.as_f64().map(|f| f as i64)).unwrap_or(0);
        e.money_total += balance;
        e.wallets.push(Wallet {
            name: names.get(uuid).cloned().unwrap_or_else(|| uuid.chars().take(8).collect()),
            balance,
            earned: stats[uuid]["earned"].as_i64().unwrap_or(0),
            spent: stats[uuid]["spent"].as_i64().unwrap_or(0),
        });
    }
    e.wallets.sort_by(|a, b| b.balance.cmp(&a.balance));

    let mut items: Vec<ItemTotal> = items.into_values().collect();
    items.sort_by(|a, b| (b.spent + b.earned).cmp(&(a.spent + a.earned)));
    items.truncate(50);
    e.items = items;
    e
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_economy_mods() {
        let found = find_economy_mods("mods/economycraft-neoforge-1.12.0_26.3.jar\nmods/Chunky-NeoForge-1.5.66.jar\nmods/numismatic-overhaul-0.2.14.jar\nplugins/EssentialsX-2.20.1.jar\nplugins/Vault.jar\nmods/notes.txt\n");
        let ids: Vec<&str> = found.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, vec!["economycraft", "numismatic", "essentialsx", "vault"]);
        assert!(found[0].full && !found[1].full);
        assert_eq!(found[2].folder, "plugins");
    }

    #[test]
    fn economycraft() {
        let out = r#"@@MOD@@
EconomyCraft
@@CONFIG@@
{"display":{"currency_symbol":"€"}}
@@BALANCES@@
{"aaa":1474,"bbb":543}
@@STATS@@
{"aaa":{"earned":3924,"spent":3450},"bbb":{"earned":434,"spent":891}}
@@LOG@@
{"time":"2026-12-10T22:03:03Z","type":"ADD","player":"bbb","player_name":"Alex","amount":420,"balance_before":1000,"balance_after":1420,"source":"economycraft:shop_sale","detail":"14x Emerald","item":"minecraft:emerald"}
{"time":"2026-12-12T15:07:46Z","type":"REMOVE","player":"aaa","player_name":"Steve","amount":-842,"balance_after":158,"source":"economycraft:shop_purchase","detail":"Diamond Axe","item":"minecraft:diamond_axe"}
{"time":"2026-12-12T15:09:46Z","type":"ADD","player":"ccc","amount":100,"source":"economycraft:daily_reward"}
not json
@@USERS@@
[{"name":"Robin","uuid":"ccc"}]
@@END@@
"#;
        let e = parse_economy(out, 7);
        assert_eq!(e.shop_mod.as_deref(), Some("EconomyCraft"));
        assert_eq!(e.currency, "€");
        assert_eq!(e.trades.len(), 3);
        assert_eq!(e.trades[0].kind, "reward");
        assert_eq!(e.trades[0].player, "Robin");
        assert_eq!(e.trades[1].kind, "buy");
        assert_eq!(e.trades[1].item.as_deref(), Some("diamond_axe"));
        assert_eq!(e.trades[2].count, 14);
        assert_eq!(e.money_total, 1474 + 543);
        assert_eq!(e.wallets[0].name, "Steve");
        assert_eq!(e.wallets[0].earned, 3924);
        assert_eq!(e.spent_total, 842);
        assert_eq!(e.earned_total, 420);
        let em = e.items.iter().find(|i| i.item == "emerald").unwrap();
        assert_eq!((em.sold, em.earned), (14, 420));
        assert!(parse_economy("@@USERS@@\n[]\n@@END@@\n", 7).note.is_some());
    }
}
