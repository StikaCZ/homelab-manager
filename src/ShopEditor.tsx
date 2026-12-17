import { useEffect, useMemo, useRef, useState, type UIEvent } from "react";
import { api, errorText } from "./api";
import type { PriceChange, PricePreview, RareInfo, Rarity, RarityTier, SalesStat, ShopCategory, ShopData, ShopItem, ShopRules } from "./types";
import { catName, fromCsv, ItemIcon, itemName, money, PriceInput, toCsv } from "./shopShared";
import { HistoryTab, ItemPanel, RareTab } from "./ShopTools";

const TIERS: Rarity[] = ["common", "uncommon", "rare", "epic", "legendary"];
/** Minecraft-style rarity colours. */
const TIER_COLOR: Record<Rarity, string> = { common: "#9aa0a6", uncommon: "#e3b341", rare: "#39c5cf", epic: "#a371f7", legendary: "#f0883e" };
const tierLabel = (t: Rarity) => t[0].toUpperCase() + t.slice(1);


/** Friendlier names for EconomyCraft's settings; anything else shows its own name. */
const LABELS: Record<string, string> = {
  economy: "Money", starting_balance: "Starting money", max_balance: "Most money a player can have", daily_reward: "Daily reward (/eco daily)", tax_rate: "Tax on auctions and orders (0.15 = 15%, 0 = off)",
  daily_reset: "Daily reset", mode: "Reset by", time: "Reset time (HH:MM)", time_zone: "Time zone (empty = server's)", cooldown_hours: "Cooldown (hours)",
  display: "Display", balance_separator: "Thousands separator", currency_symbol: "Currency symbol", currency_symbol_position: "Symbol position (prefix/suffix)", currency_name: "Currency name", scoreboard_enabled: "Money on the sidebar",
  language: "Language", default_language: "Language", force_language: "Same language for everyone",
  commands: "Commands", standalone: "Short commands (/shop, /sell…)", standalone_admin: "Short admin commands",
  shop: "Server shop", selling: "Selling to the shop", daily_limit: "Daily sell limit per player (0 = no limit)", worth_enabled: "/eco worth",
  autosell: "Autosell", max_items: "Items a player can autosell",
  dynamic_prices: "Dynamic prices", min_multiplier: "Lowest price multiplier", max_multiplier: "Highest price multiplier", min_active_days: "Start after (days)", update_minutes: "Update every (minutes)",
  auction: "Auction house", orders: "Player orders", expiration_hours: "Listings last (hours, 0 = forever)", max_active_per_player: "Most at once per player (0 = no limit)",
  transaction_log: "Transaction log", retention_days: "Keep for (days)", enabled: "On",
};
const label = (k: string) => LABELS[k] ?? k.replace(/_/g, " ");

type Section = "prices" | "rare" | "history" | "rarity" | "rules" | "settings" | "categories";

/** Economy tab → Edit shop: prices, settings and categories, saved to the mod's own files. */
export function ShopEditor({ id }: { id: string }) {
  const [data, setData] = useState<ShopData | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [section, setSection] = useState<Section>("prices");
  const [rarity, setRarity] = useState<Record<string, Rarity>>({});
  const [sales, setSales] = useState<Record<string, SalesStat>>({});
  const [rare, setRare] = useState<RareInfo | null>(null);

  async function load() {
    try {
      const d = await api.shopGet(id);
      setData(d);
      setError(null);
      api.shopRarity(id, d.rules).then(setRarity).catch(() => setRarity({}));
      api.shopSales(id).then(setSales).catch(() => setSales({}));
      api.rareGet().then(setRare).catch(() => setRare(null));
    } catch (e) {
      setError(errorText(e));
    }
  }
  useEffect(() => {
    load();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [id]);

  /** Do something on the server, show its message, reload. True when it worked. */
  async function run(work: () => Promise<string>): Promise<boolean> {
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      setNotice(await work());
      await load();
      return true;
    } catch (e) {
      setError(errorText(e));
      return false;
    } finally {
      setBusy(false);
    }
  }

  if (!data) return error ? <div className="logs-error">{error}</div> : <p className="subtle"><span className="spinner" /> Opening the shop…</p>;

  return (
    <div className="shop-editor">
      <div className="map-switch shop-tabs">
        {(["prices", ...(rare?.groups.length ? ["rare"] : []), "history", "rarity", "rules", "settings", "categories"] as Section[]).map((s) => (
          <button key={s} className={`btn small ${section === s ? "play" : "ghost"}`} onClick={() => setSection(s)}>
            {{ prices: "Prices", rare: "Unlocks & Black Market", history: "History & profiles", rarity: "Rarity", rules: "Price rules", settings: "Settings", categories: "Categories" }[s]}
          </button>
        ))}
      </div>
      <p className="subtle small shop-tip">To use saved changes <strong>without a restart</strong>: in Minecraft, as an op, type <code>/eco admin</code> and click <strong>Reload</strong>. (Or they load at the next restart.) A copy of the old file is kept each time.</p>
      {error && <div className="logs-error">{error}</div>}
      {notice && !error && <div className="notice" onClick={() => setNotice(null)}>✓ {notice}</div>}
      <div style={{ display: section === "prices" ? undefined : "none" }}>
        <Prices
          shopId={id}
          sales={sales}
          rare={rare}
          run={run}
          items={data.items}
          categories={data.categories}
          rules={data.rules}
          rarity={rarity}
          onRarity={(item, tier) => run(() => api.shopRulesSet(id, { ...data.rules, rarity: { ...data.rules.rarity, overrides: { ...data.rules.rarity.overrides, [item]: tier } } }))}
          busy={busy}
          preview={(changes, r) => api.shopPricesPreview(id, changes, r)}
          onSave={(changes) => run(() => api.shopPricesSet(id, changes))}
          onFixed={(fixed) => run(() => api.shopRulesSet(id, { ...data.rules, fixed }))}
        />
      </div>
      {section === "rare" && <RareTab items={data.items} busy={busy} run={run} />}
      {section === "history" && <HistoryTab id={id} busy={busy} run={run} />}
      {section === "rarity" && (
        <RarityTab
          items={data.items}
          rules={data.rules}
          rarity={rarity}
          busy={busy}
          onSaveRules={(r) => run(() => api.shopRulesSet(id, r))}
          adjust={(r) => api.shopRarityAdjust(id, r)}
          onSavePrices={(changes) => run(() => api.shopPricesSet(id, changes))}
          onRebase={() => run(() => api.shopRarityRebase(id))}
        />
      )}
      {section === "rules" && <Rules rules={data.rules} busy={busy} onSave={(r) => run(() => api.shopRulesSet(id, r))} />}
      {section === "settings" && <Settings settings={data.settings} busy={busy} onSave={(s) => run(() => api.shopSettingsSet(id, s))} />}
      {section === "categories" && <Categories categories={data.categories} busy={busy} onSave={(c, icon, enabled) => run(() => api.shopCategorySet(id, c, icon, enabled))}
        onRename={(key, lbl) => run(() => api.shopCategoryRename(id, key, lbl))} onOrder={(keys) => run(() => api.shopCategoriesOrder(id, keys))} />}
    </div>
  );
}

type Edit = { buy: number; sell: number; sellEdited: boolean; category?: string };
type Filter = "all" | "buyable" | "sellable" | "nosell" | "nobuy" | "changed" | "fixed" | "selected";
type Sort = "name" | "buy" | "sell" | "category" | "sold" | "bought";

/** "oak log" finds Dark Oak Log and Oak Log; words can be in any order and match the category too. */
const matches = (i: ShopItem, words: string[]) => {
  const hay = (itemName(i.id) + " " + i.id + " " + catName(i.category)).toLowerCase().replace(/_/g, " ");
  return words.every((w) => hay.includes(w));
};

function Prices({ shopId, items, categories, rules, rarity, onRarity, busy, preview, onSave, onFixed, sales, rare, run }: {
  shopId: string; items: ShopItem[]; categories: ShopCategory[]; rules: ShopRules; rarity: Record<string, Rarity>; onRarity: (item: string, tier: Rarity) => void; busy: boolean;
  preview: (c: PriceChange[], r: ShopRules) => Promise<PricePreview>; onSave: (c: PriceChange[]) => Promise<boolean>; onFixed: (fixed: string[]) => void;
  sales: Record<string, SalesStat>; rare: RareInfo | null; run: (work: () => Promise<string>) => Promise<boolean>;
}) {
  const [query, setQuery] = useState("");
  /** Off (default): only the prices you type change. On: crafted items follow (price rules), shown before saving. */
  const [follow, setFollow] = useState(false);
  const [cat, setCat] = useState("");
  const [tier, setTier] = useState<Rarity | "">("");
  const [filter, setFilter] = useState<Filter>("all");
  const [sort, setSort] = useState<Sort>("name");
  /** The list only draws the rows on screen (plus a few), so scrolling stays smooth with 2,000 items. */
  const [scrollTop, setScrollTop] = useState(0);
  const [viewH, setViewH] = useState(600);
  const [rarityOpen, setRarityOpen] = useState<string | null>(null);
  const [edits, setEdits] = useState<Record<string, Edit>>({});
  /** Price an item had before "For sale" / "Can sell" was switched off, so switching back restores it. */
  const [was, setWas] = useState<Record<string, { buy?: number; sell?: number }>>({});
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [open, setOpen] = useState<string | null>(null);
  const [bulk, setBulk] = useState(10);
  const [bulkWhat, setBulkWhat] = useState<"buy" | "sell" | "both">("buy");
  const [setTo, setSetTo] = useState("");
  const [moveTo, setMoveTo] = useState("");
  const [adding, setAdding] = useState(false);
  const [addId, setAddId] = useState("");
  const [addCat, setAddCat] = useState("");
  const [addBuy, setAddBuy] = useState(10);
  const [addSell, setAddSell] = useState(2);
  const [plan, setPlan] = useState<PricePreview | null>(null);
  const [checking, setChecking] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const [info, setInfo] = useState<string | null>(null);
  // After a save the list reloads: edits that now match the shop simply stop counting as changed.
  useEffect(() => setPlan(null), [items]);
  const scroller = useRef<HTMLDivElement | null>(null);
  const fileRef = useRef<HTMLInputElement | null>(null);
  useEffect(() => { scroller.current?.scrollTo(0, 0); setScrollTop(0); }, [query, cat, tier, filter, sort]);
  useEffect(() => {
    const el = scroller.current;
    if (!el) return;
    const ro = new ResizeObserver(() => setViewH(el.clientHeight || 600));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  const frame = useRef(0);
  const onScroll = (e: UIEvent<HTMLDivElement>) => {
    const top = e.currentTarget.scrollTop;
    cancelAnimationFrame(frame.current);
    frame.current = requestAnimationFrame(() => setScrollTop(top));
  };
  const fixed = new Set(rules.fixed);
  const byId = useMemo(() => new Map(items.map((i) => [i.id, i])), [items]);

  const val = (i: ShopItem): Edit => edits[i.id] ?? { buy: i.buy, sell: i.sell, sellEdited: false };
  const isChanged = (i: ShopItem) => { const e = edits[i.id]; return !!e && (e.buy !== i.buy || e.sell !== i.sell || (!!e.category && e.category !== i.category)); };
  const passes = (i: ShopItem, f: Filter) => {
    const v = val(i);
    switch (f) {
      case "buyable": return v.buy > 0;
      case "sellable": return v.sell > 0;
      case "nosell": return v.sell === 0;
      case "nobuy": return v.buy === 0;
      case "changed": return isChanged(i);
      case "fixed": return fixed.has(i.id);
      case "selected": return selected.has(i.id);
      default: return true;
    }
  };
  const base = useMemo(() => {
    const words = query.trim().toLowerCase().split(/\s+/).filter(Boolean);
    return items.filter((i) => (!cat || (edits[i.id]?.category ?? i.category) === cat || i.category.startsWith(cat + ".")) && (!tier || rarity[i.id] === tier) && (!words.length || matches(i, words)));
  }, [items, query, cat, tier, rarity, edits]);
  const shown = useMemo(() => {
    const list = base.filter((i) => passes(i, filter));
    const st = (i: ShopItem) => sales[i.id] ?? [0, 0, 0, 0];
    const key = (i: ShopItem) => (sort === "buy" ? -val(i).buy : sort === "sell" ? -val(i).sell : sort === "sold" ? -st(i)[1] : sort === "bought" ? -st(i)[3] : 0);
    return [...list].sort((a, b) => (sort === "category" ? a.category.localeCompare(b.category) : 0) || key(a) - key(b) || itemName(a.id).localeCompare(itemName(b.id)));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [base, filter, sort, edits, sales, selected]);
  const counts = useMemo(() => {
    const c = {} as Record<Filter, number>;
    for (const f of ["all", "buyable", "sellable", "nosell", "nobuy", "changed", "fixed", "selected"] as Filter[]) c[f] = base.filter((i) => passes(i, f)).length;
    return c;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [base, edits, rules.fixed, selected]);
  /** Categories with an icon (their own, or the first item in them) for the category bar. */
  const catIcons = useMemo(() => categories.filter((c) => c.items > 0 && !c.name.includes(".") && c.enabled).map((c) => ({
    name: c.name, label: c.label || catName(c.name), items: c.items, icon: c.icon || items.find((i) => i.category === c.name)?.id || "minecraft:barrier",
  })), [categories, items]);
  /** Every category (sub-categories and hidden ones too) for "Add item" and "Move to category". */
  const allCats = useMemo(() => categories.filter((c) => !c.name.startsWith("_")).map((c) => ({ name: c.name, label: (c.label || catName(c.name)) + (c.enabled ? "" : " (hidden)") })), [categories]);
  const changed = Object.entries(edits).filter(([k]) => { const o = byId.get(k); return o && isChanged(o); });

  const put = (i: ShopItem, next: Partial<Edit>) => setEdits((e) => ({ ...e, [i.id]: { ...(e[i.id] ?? { buy: i.buy, sell: i.sell, sellEdited: false }), ...next } }));
  const setBuy = (i: ShopItem, v: number) => put(i, { buy: Math.max(0, Math.round(v) || 0) });
  const setSell = (i: ShopItem, v: number) => put(i, { sell: Math.max(0, Math.round(v) || 0), sellEdited: true });
  const toggleBuy = (i: ShopItem) => {
    const v = val(i);
    if (v.buy > 0) { setWas((w) => ({ ...w, [i.id]: { ...w[i.id], buy: v.buy } })); setBuy(i, 0); }
    else setBuy(i, was[i.id]?.buy || i.buy || Math.max(1, v.sell * 3));
  };
  const toggleSell = (i: ShopItem) => {
    const v = val(i);
    if (v.sell > 0) { setWas((w) => ({ ...w, [i.id]: { ...w[i.id], sell: v.sell } })); setSell(i, 0); }
    else setSell(i, was[i.id]?.sell || i.sell || Math.max(1, Math.floor(v.buy / 4)));
  };
  /** Apply something to many items at once (fixed 🔒 items are skipped). */
  const each = (list: ShopItem[], fn: (v: Edit, i: ShopItem) => Edit) =>
    setEdits((e) => {
      const next = { ...e };
      for (const i of list) {
        if (fixed.has(i.id)) continue;
        next[i.id] = fn(next[i.id] ?? { buy: i.buy, sell: i.sell, sellEdited: false }, i);
      }
      return next;
    });
  const pct = (list: ShopItem[]) => each(list, (v) => {
    const f = 1 + bulk / 100;
    return { ...v, buy: bulkWhat !== "sell" && v.buy > 0 ? Math.max(1, Math.round(v.buy * f)) : v.buy, sell: bulkWhat !== "buy" && v.sell > 0 ? Math.max(0, Math.round(v.sell * f)) : v.sell, sellEdited: v.sellEdited || bulkWhat !== "buy" };
  });
  const sel = items.filter((i) => selected.has(i.id));
  const toggleSel = (id: string) => setSelected((s) => { const n = new Set(s); if (n.has(id)) n.delete(id); else n.add(id); return n; });
  const allShownSelected = shown.length > 0 && shown.every((i) => selected.has(i.id));
  const asChanges = (): PriceChange[] => changed.map(([id, v]) => ({ id, buy: v.buy, sell: v.sell, sellEdited: v.sellEdited, ...(v.category && v.category !== byId.get(id)?.category ? { category: v.category } : {}) }));
  const problems = changed.filter(([, v]) => v.buy > 0 && v.sell >= v.buy).length;

  /** Save, then forget the edits (the list reloads with the saved prices). */
  async function commit(c: PriceChange[]) {
    // Keep "Move to category" changes, even for items the rules also changed.
    const moves = asChanges().filter((x) => x.category);
    const out: PriceChange[] = c.map((x) => ({ ...x, category: moves.find((m) => m.id === x.id)?.category }));
    for (const m of moves) if (!out.some((x) => x.id === m.id)) out.push(m);
    if (await onSave(out)) { setEdits({}); setWas({}); setPlan(null); }
  }

  async function save() {
    setErr(null);
    if (problems) return setErr("Some items would sell for as much as they cost (shown in red). Players could buy and sell them for free money, so fix those first.");
    setChecking(true);
    try {
      // Always checked on the server: crafting from bought ingredients and selling must never make money.
      const mine = asChanges();
      const p = await preview(mine, follow ? { ...rules, enabled: true } : { ...rules, enabled: true, craftedFollow: false, sellFollowsBuy: false });
      const asTyped = p.changes.every((c) => { const m = mine.find((x) => x.id === c.id); return m && m.buy === c.buy && m.sell === c.sell; });
      if (!follow && asTyped) await commit(mine);
      else setPlan(p);
    } catch (e) {
      setErr(errorText(e));
    } finally {
      setChecking(false);
    }
  }

  async function exportCsv() {
    const rows = shown.map((i) => ({ id: i.id, category: edits[i.id]?.category ?? i.category, buy: val(i).buy, sell: val(i).sell }));
    const ok = await api.saveFile(`shop-prices${cat ? "-" + cat : ""}.csv`, new TextEncoder().encode(toCsv(rows)));
    if (ok) setInfo(`Saved ${rows.length} items as a spreadsheet. Edit it in Excel or Google Sheets, then use Import.`);
  }
  async function importCsv(file: File) {
    setErr(null);
    try {
      const rows = fromCsv(await file.text());
      const found = rows.filter((r) => byId.has(r.id));
      const known = found.length, unknown = rows.length - found.length;
      setEdits((e) => {
        const next = { ...e };
        for (const r of found) {
          const i = byId.get(r.id)!;
          const v = next[i.id] ?? { buy: i.buy, sell: i.sell, sellEdited: false };
          next[i.id] = { ...v, buy: r.buy ?? v.buy, sell: r.sell ?? v.sell, sellEdited: v.sellEdited || r.sell !== undefined, ...(r.category ? { category: r.category } : {}) };
        }
        return next;
      });
      setFilter("changed");
      setInfo(`Read ${known} items from the spreadsheet${unknown ? ` (${unknown} aren't in the shop: add them with "Add item")` : ""}. Check them, then save.`);
    } catch (e) {
      setErr(errorText(e));
    }
  }

  if (plan) return <PlanView plan={plan} mine={new Set(changed.map(([id]) => id))} busy={busy} onBack={() => setPlan(null)} onSave={commit} />;

  const FILTERS: [Filter, string][] = [["all", "All"], ["buyable", "For sale"], ["sellable", "Sellable"], ["nosell", "Can't sell"], ["nobuy", "Not for sale"], ["changed", "Changed"], ["fixed", "Fixed 🔒"], ["selected", "Ticked ☑"]];
  const ROW = 46;
  const first = Math.max(0, Math.floor(scrollTop / ROW) - 8);
  const last = Math.min(shown.length, Math.ceil((scrollTop + viewH) / ROW) + 8);
  const openItem = open ? byId.get(open) : undefined;
  const bulkList = shown.filter((i) => !fixed.has(i.id));
  return (
    <div className={`prices-wrap ${openItem ? "with-panel" : ""}`}>
      <div className="prices-main">
      <div className="install-row shop-search">
        <input className="search wide" autoFocus placeholder="Search: diamond, oak log, glass… (any words, any order)" value={query} onChange={(e) => setQuery(e.target.value)} />
        {query && <button className="btn ghost small" onClick={() => setQuery("")}>Clear</button>}
        <select className="select" value={tier} onChange={(e) => setTier(e.target.value as Rarity | "")}>
          <option value="">Any rarity</option>
          {TIERS.map((t) => <option key={t} value={t}>{tierLabel(t)}</option>)}
        </select>
        <select className="select" value={sort} onChange={(e) => setSort(e.target.value as Sort)} title="Sort by">
          <option value="name">Sort: A–Z</option>
          <option value="buy">Sort: dearest to buy</option>
          <option value="sell">Sort: pays most</option>
          <option value="sold">Sort: most sold this week ($)</option>
          <option value="bought">Sort: most bought this week ($)</option>
          <option value="category">Sort: category</option>
        </select>
        <button className="btn ghost small" onClick={exportCsv} title="Save the shown items as a spreadsheet (CSV)">⬇ Export</button>
        <button className="btn ghost small" onClick={() => fileRef.current?.click()} title="Read prices from a spreadsheet (CSV with item, buy, sell)">⬆ Import</button>
        <input ref={fileRef} type="file" accept=".csv,text/csv,text/plain" hidden onChange={(e) => { const f = e.target.files?.[0]; if (f) importCsv(f); e.target.value = ""; }} />
        <button className={`btn small ${adding ? "play" : "ghost"}`} onClick={() => setAdding(!adding)}>+ Add item</button>
      </div>
      {adding && (
        <div className="install-row add-item">
          <input className="search" placeholder="item id, e.g. naturalist:antler" value={addId} onChange={(e) => setAddId(e.target.value)} />
          <select className="select" value={addCat} onChange={(e) => setAddCat(e.target.value)}>
            <option value="">Category…</option>
            {allCats.map((c) => <option key={c.name} value={c.name}>{c.label}</option>)}
          </select>
          <span className="small">buy</span><PriceInput allowZero value={addBuy} onCommit={setAddBuy} />
          <span className="small">sell</span><PriceInput allowZero value={addSell} onCommit={setAddSell} bad={addBuy > 0 && addSell >= addBuy} />
          <button className="btn play small" disabled={busy || !addId.trim() || !addCat || (addBuy > 0 && addSell >= addBuy)}
            onClick={() => run(() => api.shopItemAdd(shopId, addId.trim(), addCat, addBuy, addSell)).then((ok) => { if (ok) { setAddId(""); setAdding(false); } })}>Add to shop</button>
        </div>
      )}
      <div className="cat-bar">
        <button className={`cat-chip ${cat === "" ? "active" : ""}`} onClick={() => setCat("")}>All</button>
        {catIcons.map((c) => (
          <button key={c.name} className={`cat-chip ${cat === c.name ? "active" : ""}`} onClick={() => setCat(cat === c.name ? "" : c.name)} title={`${c.items} items`}>
            <ItemIcon id={c.icon} /> {c.label}
          </button>
        ))}
      </div>
      <div className="chip-filters">
        {FILTERS.map(([f, label]) => (
          <button key={f} className={`btn small ${filter === f ? "play" : "ghost"}`} onClick={() => setFilter(f)} disabled={f !== "all" && counts[f] === 0}>
            {label} <span className="subtle">{counts[f]}</span>
          </button>
        ))}
      </div>
      {selected.size > 0 ? (
        <div className="install-row bulk-row selection-bar">
          <strong className="small">{selected.size} ticked:</strong>
          <span className="small">set</span>
          <select className="select" value={bulkWhat} onChange={(e) => setBulkWhat(e.target.value as "buy" | "sell" | "both")}>
            <option value="buy">buy</option><option value="sell">sell</option><option value="both">buy and sell</option>
          </select>
          <span className="small">to $</span>
          <input className="search price" inputMode="numeric" value={setTo} onChange={(e) => setSetTo(e.target.value.replace(/[^0-9]/g, ""))} />
          <button className="btn ghost small" disabled={setTo === ""} onClick={() => { const n = parseInt(setTo, 10); each(sel, (v) => ({ ...v, buy: bulkWhat !== "sell" ? n : v.buy, sell: bulkWhat !== "buy" ? n : v.sell, sellEdited: v.sellEdited || bulkWhat !== "buy" })); }}>Set</button>
          <span className="small">or by</span>
          <input className="search price" type="number" value={bulk} onChange={(e) => setBulk(Number(e.target.value) || 0)} /><span className="small">%</span>
          <button className="btn ghost small" disabled={bulk === 0} onClick={() => pct(sel)}>Apply</button>
          <button className="btn ghost small" onClick={() => each(sel, (v, i) => ({ ...v, buy: v.buy > 0 ? 0 : (was[i.id]?.buy || i.buy || 1) }))}>For sale on/off</button>
          <button className="btn ghost small" onClick={() => each(sel, (v, i) => ({ ...v, sell: v.sell > 0 ? 0 : (was[i.id]?.sell || i.sell || 1), sellEdited: true }))}>Can sell on/off</button>
          <select className="select" value={moveTo} onChange={(e) => { const c = e.target.value; setMoveTo(""); if (c) each(sel, (v) => ({ ...v, category: c })); }}>
            <option value="">Move to category…</option>
            {allCats.map((c) => <option key={c.name} value={c.name}>{c.label}</option>)}
          </select>
          <button className="btn ghost small" disabled={busy} onClick={() => onFixed([...new Set([...rules.fixed, ...selected])])}>🔒 Fix</button>
          <button className="btn ghost small" onClick={() => setSelected(new Set())}>Untick all</button>
        </div>
      ) : (
        <div className="install-row bulk-row">
          <span className="small">Change</span>
          <select className="select" value={bulkWhat} onChange={(e) => setBulkWhat(e.target.value as "buy" | "sell" | "both")}>
            <option value="buy">buy prices</option>
            <option value="sell">sell prices</option>
            <option value="both">buy and sell prices</option>
          </select>
          <span className="small">of the {bulkList.length} shown items by</span>
          <input className="search price" type="number" value={bulk} onChange={(e) => setBulk(Number(e.target.value) || 0)} />
          <span className="small">%</span>
          <button className="btn ghost small" disabled={bulk === 0 || bulkList.length === 0} onClick={() => pct(bulkList)}>Apply</button>
          <span className="subtle small">(−50 halves, 100 doubles; tick items ☑ to change just those)</span>
        </div>
      )}
      {err && <div className="logs-error">{err}</div>}
      {info && !err && <div className="notice" onClick={() => setInfo(null)}>✓ {info}</div>}
      {changed.length > 0 && (
        <div className="restart-banner">
          <span>{changed.length} item{changed.length > 1 ? "s" : ""} changed{problems ? <> · <strong className="warn-text">{problems} sell for as much as they cost</strong></> : null}.</span>
          <button className="btn ghost small" onClick={() => setFilter("changed")}>Show them</button>
          <button className="btn ghost small" onClick={() => { setEdits({}); setWas({}); }}>Undo all</button>
          <label className="small check" title="Also change things crafted from these items (e.g. diamond gear when diamonds change). You'll see the list before anything is saved.">
            <input type="checkbox" checked={follow} onChange={(e) => setFollow(e.target.checked)} /> also update crafted items
          </label>
          <button className="btn play" disabled={busy || checking} onClick={save}>{busy || checking ? <span className="spinner" /> : null} {follow ? "Check and save" : `Save ${changed.length} item${changed.length > 1 ? "s" : ""}`}</button>
        </div>
      )}
      <div className="price-scroll" ref={scroller} onScroll={onScroll}>
      <table className="eco-table shop-prices">
        <thead>
          <tr>
            <th><input type="checkbox" title="Tick all shown" checked={allShownSelected} onChange={() => setSelected((s) => { const n = new Set(s); if (allShownSelected) shown.forEach((i) => n.delete(i.id)); else shown.forEach((i) => n.add(i.id)); return n; })} /></th>
            <th>Item <span className="subtle small">(click for details)</span></th>
            <th title="What players pay the shop. Switch off = can't be bought.">Buy ⓘ</th>
            <th title="What the shop pays players. Switch off = can't be sold. Must be less than Buy.">Sell ⓘ</th>
            <th title="Sold to the shop / bought from the shop in the last 7 days">This week ⓘ</th>
            <th title="How rare it is. Click to move it to another tier.">Rarity ⓘ</th>
            <th title="Fixed: the price rules never change this item">🔒 ⓘ</th>
          </tr>
        </thead>
        <tbody>
          {first > 0 && <tr style={{ height: first * ROW }} aria-hidden="true"><td colSpan={7} /></tr>}
          {shown.slice(first, last).map((i) => {
            const v = val(i);
            const bad = v.buy > 0 && v.sell >= v.buy;
            const isFixed = fixed.has(i.id);
            const st = sales[i.id];
            const lock = rare?.locked[i.id];
            return (
              <tr key={i.id} className={`${isChanged(i) ? "edited" : ""} ${open === i.id ? "open" : ""}`}>
                <td><input type="checkbox" checked={selected.has(i.id)} onChange={() => toggleSel(i.id)} /></td>
                <td className="eco-item">
                  <ItemIcon id={i.id} />
                  <span>
                    <button className="link-button" onClick={() => setOpen(open === i.id ? null : i.id)}>{itemName(i.id)}</button>
                    <span className="subtle small item-cat"> · {catName(edits[i.id]?.category ?? i.category)}</span>
                    {lock && <span className="small" title={`Locked: ${rare?.groups.find((g) => g.key === lock)?.how}`}> 🔐</span>}
                    {isChanged(i) && <button className="btn ghost tiny" title="Undo this item" onClick={() => setEdits((e) => { const n = { ...e }; delete n[i.id]; return n; })}>↺</button>}
                  </span>
                </td>
                <td>
                  <span className="price-cell">
                    <label className="switch mini" title={v.buy > 0 ? "For sale: click to take it out of the shop" : "Not for sale: click to sell it again"}>
                      <input type="checkbox" checked={v.buy > 0} onChange={() => toggleBuy(i)} />
                      <span className="slider" />
                    </label>
                    {v.buy > 0 ? (
                      <>
                        <PriceInput value={v.buy} bad={bad} onCommit={(n) => setBuy(i, n)} />
                        <button className="btn ghost tiny" title="Half price" onClick={() => setBuy(i, Math.max(1, Math.round(v.buy / 2)))}>½</button>
                        <button className="btn ghost tiny" title="Double" onClick={() => setBuy(i, v.buy * 2)}>×2</button>
                      </>
                    ) : <span className="subtle small">not for sale</span>}
                  </span>
                </td>
                <td>
                  <span className="price-cell">
                    <label className="switch mini" title={v.sell > 0 ? "Players can sell it: click to stop" : "Can't be sold: click to let players sell it"}>
                      <input type="checkbox" checked={v.sell > 0} onChange={() => toggleSell(i)} />
                      <span className="slider" />
                    </label>
                    {v.sell > 0 ? (
                      <>
                        <PriceInput value={v.sell} bad={bad} title={bad ? "Must be less than the buy price" : ""} onCommit={(n) => setSell(i, n)} />
                        <button className="btn ghost tiny" title="Half" onClick={() => setSell(i, Math.max(1, Math.round(v.sell / 2)))}>½</button>
                        <button className="btn ghost tiny" title="Double" onClick={() => setSell(i, v.sell * 2)}>×2</button>
                      </>
                    ) : <span className="subtle small">can't sell</span>}
                  </span>
                </td>
                <td className="small">
                  {st ? <span title={`Sold ${st[0]} (${money(st[1])} paid out) · bought ${st[2]} (${money(st[3])})`}>
                    {st[0] > 0 && <span>↓{st[0].toLocaleString()}</span>} {st[2] > 0 && <span className="subtle">↑{st[2].toLocaleString()}</span>}
                  </span> : <span className="subtle">–</span>}
                </td>
                <td>
                  {rarityOpen === i.id ? (
                    <select autoFocus className="select rarity-select" style={{ color: rarity[i.id] ? TIER_COLOR[rarity[i.id]] : undefined }} value={rarity[i.id] ?? ""} disabled={busy}
                      onBlur={() => setRarityOpen(null)} onChange={(e) => { setRarityOpen(null); onRarity(i.id, e.target.value as Rarity); }}>
                      {TIERS.map((t) => <option key={t} value={t}>{tierLabel(t)}</option>)}
                    </select>
                  ) : (
                    <button className="btn ghost tiny rarity-label" style={{ color: rarity[i.id] ? TIER_COLOR[rarity[i.id]] : undefined }} disabled={busy || !rarity[i.id]}
                      title="Click to change its rarity" onClick={() => setRarityOpen(i.id)}>
                      {rarity[i.id] ? tierLabel(rarity[i.id]) : "…"}
                    </button>
                  )}
                </td>
                <td>
                  <button className={`btn small ${isFixed ? "play" : "ghost"}`} disabled={busy} title={isFixed ? "Fixed: rules never change it. Click to let rules change it." : "Click to fix this price so rules never change it"}
                    onClick={() => onFixed(isFixed ? rules.fixed.filter((f) => f !== i.id) : [...rules.fixed, i.id])}>
                    {isFixed ? "🔒" : "🔓"}
                  </button>
                </td>
              </tr>
            );
          })}
          {last < shown.length && <tr style={{ height: (shown.length - last) * ROW }} aria-hidden="true"><td colSpan={7} /></tr>}
        </tbody>
      </table>
      </div>
      <p className="subtle small">{shown.length.toLocaleString()} item{shown.length === 1 ? "" : "s"} · ↓ sold to the shop, ↑ bought from it, last 7 days</p>
      {shown.length === 0 && <p className="subtle small">No items match. Try fewer words, or "All" categories and filters.</p>}
      </div>
      {openItem && (
        <ItemPanel shopId={shopId} item={openItem} buy={val(openItem).buy} sell={val(openItem).sell} sales={sales[openItem.id]} rarity={rarity[openItem.id] ? tierLabel(rarity[openItem.id]) : undefined}
          rare={rare} busy={busy} run={run} onClose={() => setOpen(null)} onOpen={(oid) => byId.has(oid) && setOpen(oid)}
          onChange={(b, s) => put(openItem, { buy: Math.max(0, Math.round(b)), sell: Math.max(0, Math.round(s)), sellEdited: true })} />
      )}
    </div>
  );
}

/** Every price that would change, and why; save them all or go back. */
function PlanView({ plan, mine, busy, onBack, onSave }: { plan: PricePreview; mine: Set<string>; busy: boolean; onBack: () => void; onSave: (c: PriceChange[]) => void }) {
  const follow = plan.changes.filter((c) => !mine.has(c.id)).length;
  return (
    <div className="price-plan">
      <div className="restart-banner">
        <span>{plan.changes.length === 0 ? "Nothing would change." : `${plan.changes.length} price${plan.changes.length === 1 ? "" : "s"} will change${mine.size ? `: ${plan.changes.length - follow} you set and ${follow} that follow the rules` : ""}.`}</span>
        <button className="btn ghost small" onClick={onBack}>Back</button>
        <button className="btn play" disabled={busy || plan.changes.length === 0} onClick={() => onSave(plan.changes.map((c) => ({ id: c.id, buy: c.buy, sell: c.sell })))}>
          {busy ? <span className="spinner" /> : null} Save all {plan.changes.length}
        </button>
      </div>
      {plan.notes.map((n) => <p key={n} className="subtle small">{n}</p>)}
      <table className="eco-table shop-prices">
        <thead><tr><th>Item</th><th>Buy</th><th>Sell</th><th>Why</th></tr></thead>
        <tbody>
          {plan.changes.slice(0, 500).map((c) => (
            <tr key={c.id} className={mine.has(c.id) ? "edited" : ""}>
              <td className="eco-item"><ItemIcon id={c.id} />{itemName(c.id)}</td>
              <td>{c.oldBuy === c.buy ? `$${c.buy.toLocaleString()}` : <>${c.oldBuy.toLocaleString()} → <strong>{c.buy ? `$${c.buy.toLocaleString()}` : "not for sale"}</strong></>}</td>
              <td>{c.oldSell === c.sell ? `$${c.sell.toLocaleString()}` : <>${c.oldSell.toLocaleString()} → <strong>${c.sell.toLocaleString()}</strong></>}</td>
              <td className="subtle small">{c.why}</td>
            </tr>
          ))}
        </tbody>
      </table>
      {plan.changes.length > 500 && <p className="subtle small">Showing 500 of {plan.changes.length}; saving saves them all.</p>}
    </div>
  );
}

const PRESETS: { name: string; hint: string; tiers: Record<Rarity, [number, number]> }[] = [
  { name: "As they are", hint: "every tier x1", tiers: { common: [1, 1], uncommon: [1, 1], rare: [1, 1], epic: [1, 1], legendary: [1, 1] } },
  { name: "Rarer = pricier", hint: "rare things cost more to buy and pay more to sell", tiers: { common: [1, 1], uncommon: [1.25, 1.1], rare: [1.75, 1.25], epic: [2.5, 1.5], legendary: [4, 2] } },
  { name: "Cheap basics", hint: "building stuff cheaper, rare stuff unchanged", tiers: { common: [0.5, 1], uncommon: [0.75, 1], rare: [1, 1], epic: [1, 1], legendary: [1, 1] } },
  { name: "Hard mode", hint: "everything dearer to buy, sells for less", tiers: { common: [1.5, 0.75], uncommon: [2, 0.75], rare: [3, 0.75], epic: [4, 0.75], legendary: [6, 0.75] } },
];

/** Prices by rarity: each tier's multipliers, then one button sets every price from them. */
function RarityTab({ items, rules, rarity, busy, onSaveRules, adjust, onSavePrices, onRebase }: {
  items: ShopItem[]; rules: ShopRules; rarity: Record<string, Rarity>; busy: boolean;
  onSaveRules: (r: ShopRules) => void; adjust: (r: ShopRules) => Promise<PricePreview>; onSavePrices: (c: PriceChange[]) => void; onRebase: () => void;
}) {
  const [tiers, setTiers] = useState<RarityTier[]>(rules.rarity.tiers);
  const [plan, setPlan] = useState<PricePreview | null>(null);
  const [checking, setChecking] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  useEffect(() => { setTiers(rules.rarity.tiers); setPlan(null); }, [rules]);
  const draft: ShopRules = { ...rules, rarity: { ...rules.rarity, tiers } };
  const dirty = JSON.stringify(tiers) !== JSON.stringify(rules.rarity.tiers);
  const byTier = useMemo(() => {
    const m: Record<string, ShopItem[]> = {};
    for (const i of items) (m[rarity[i.id] ?? "common"] ??= []).push(i);
    return m;
  }, [items, rarity]);
  const setT = (name: Rarity, patch: Partial<RarityTier>) => setTiers((ts) => ts.map((t) => (t.name === name ? { ...t, ...patch } : t)));
  const num = (v: string) => Math.max(0, Math.min(100, Number(v) || 0));

  async function preview() {
    setErr(null);
    setChecking(true);
    try {
      setPlan(await adjust(draft));
    } catch (e) {
      setErr(errorText(e));
    } finally {
      setChecking(false);
    }
  }

  if (plan) return <PlanView plan={plan} mine={new Set()} busy={busy} onBack={() => setPlan(null)} onSave={(c) => { if (dirty) onSaveRules(draft); onSavePrices(c); }} />;

  return (
    <>
      <p className="subtle small">
        Every item has a rarity, worked out from what it is and what it's made of (diamond gear is rare because diamonds are). Set how each tier is priced, then
        <strong> Adjust prices</strong> sets every price from the <em>starting point</em> times its tier's numbers. You see every change before anything is saved, and fixed (🔒) items are never touched.
      </p>
      <div className="install-row">
        <span className="small">Presets:</span>
        {PRESETS.map((p) => (
          <button key={p.name} className="btn ghost small" title={p.hint} onClick={() => setTiers((ts) => ts.map((t) => ({ ...t, buy: p.tiers[t.name][0], sell: p.tiers[t.name][1] })))}>{p.name}</button>
        ))}
      </div>
      <table className="eco-table rarity-table">
        <thead><tr><th>Rarity</th><th>Items</th><th title="Buy price = starting buy price x this">Buy price × ⓘ</th><th title="Sell price = starting sell price x this">Sell price × ⓘ</th><th>Can buy</th><th>Can sell</th></tr></thead>
        <tbody>
          {tiers.map((t) => {
            const list = byTier[t.name] ?? [];
            return (
              <tr key={t.name}>
                <td><span className="rarity-badge" style={{ color: TIER_COLOR[t.name], borderColor: TIER_COLOR[t.name] }}>{tierLabel(t.name)}</span></td>
                <td className="eco-item small">
                  {list.slice(0, 5).map((i) => <ItemIcon key={i.id} id={i.id} />)}
                  <span className="subtle">{list.length}</span>
                </td>
                <td className="rarity-mult">
                  <input type="range" min={0} max={5} step={0.05} value={Math.min(5, t.buy)} onChange={(e) => setT(t.name, { buy: num(e.target.value) })} />
                  <input className="search price" type="number" min={0} max={100} step={0.05} value={t.buy} onChange={(e) => setT(t.name, { buy: num(e.target.value) })} />
                </td>
                <td className="rarity-mult">
                  <input type="range" min={0} max={5} step={0.05} value={Math.min(5, t.sell)} onChange={(e) => setT(t.name, { sell: num(e.target.value) })} />
                  <input className="search price" type="number" min={0} max={100} step={0.05} value={t.sell} onChange={(e) => setT(t.name, { sell: num(e.target.value) })} />
                </td>
                <td><label className="switch"><input type="checkbox" checked={t.buyable} onChange={(e) => setT(t.name, { buyable: e.target.checked })} /><span className="slider" /></label></td>
                <td><label className="switch"><input type="checkbox" checked={t.sellable} onChange={(e) => setT(t.name, { sellable: e.target.checked })} /><span className="slider" /></label></td>
              </tr>
            );
          })}
        </tbody>
      </table>
      {err && <div className="logs-error">{err}</div>}
      <div className="settings-actions">
        <button className="btn play" disabled={busy || checking} onClick={preview}>{checking ? <span className="spinner" /> : null} Adjust prices by rarity…</button>
        <button className="btn ghost" disabled={!dirty || busy} onClick={() => onSaveRules(draft)}>Save tier settings</button>
        {dirty && <button className="btn ghost" onClick={() => setTiers(rules.rarity.tiers)}>Undo</button>}
      </div>
      <details className="settings-group">
        <summary><h3 className="maint-heading">Starting point</h3><span className="subtle small">what the multipliers are applied to</span></summary>
        <p className="subtle small">
          Adjusting always starts from the same saved prices, so pressing it twice doesn't double anything. It's saved the first time you adjust. If you've changed prices by hand since and want those to be the new starting point, use this.
          To move one item to another tier, use the Rarity column under Prices.
        </p>
        <button className="btn ghost small" disabled={busy} onClick={() => confirm("Use the shop's current prices as the new starting point for rarity adjusting?") && onRebase()}>Use current prices as the starting point</button>
      </details>
    </>
  );
}

/** Price rules: how prices follow each other when you change one. */
function Rules({ rules, busy, onSave }: { rules: ShopRules; busy: boolean; onSave: (r: ShopRules) => void }) {
  const [draft, setDraft] = useState(rules);
  useEffect(() => setDraft(rules), [rules]);
  const dirty = JSON.stringify(draft) !== JSON.stringify(rules);
  const toggle = (k: "enabled" | "sellFollowsBuy" | "craftedFollow" | "niceNumbers", text: string, hint: string) => (
    <label className="setting">
      <span className="setting-label">{text} <span className="subtle">({hint})</span></span>
      <span className="switch">
        <input type="checkbox" checked={draft[k]} onChange={(e) => setDraft({ ...draft, [k]: e.target.checked })} />
        <span className="slider" />
        <span className="switch-label">{draft[k] ? "On" : "Off"}</span>
      </span>
    </label>
  );
  return (
    <>
      <p className="subtle small">Change one price and the rest follow. Before anything is saved you see every price that would change and why. Buying always costs more than selling, and buying ingredients to craft and sell never makes money: that's checked whatever the settings.</p>
      <div className="settings-grid">
        {toggle("enabled", "Use price rules", "off = only the prices you type change")}
        {toggle("craftedFollow", "Crafted items follow their ingredients", "diamonds +20% → diamond gear +20%")}
        {toggle("sellFollowsBuy", "Sell price follows buy price", "when you change a buy price and leave the sell price")}
        <label className="setting">
          <span className="setting-label">Sell price is <span className="subtle">(% of the buy price)</span></span>
          <span className="install-row">
            <input className="search price" type="number" min={0} max={90} value={draft.sellPercent} disabled={!draft.sellFollowsBuy}
              onChange={(e) => setDraft({ ...draft, sellPercent: Math.max(0, Math.min(90, Number(e.target.value) || 0)) })} />
            <span className="small">%</span>
          </span>
        </label>
        {toggle("niceNumbers", "Round to nice numbers", "$1,250 rather than $1,237")}
      </div>
      <h4 className="nightly-sub">Fixed prices ({draft.fixed.length})</h4>
      <p className="subtle small">The rules never change these. Fix more with the 🔓 button next to any item under Prices.</p>
      <div className="chip-row">
        {draft.fixed.length === 0 && <span className="subtle small">None yet.</span>}
        {draft.fixed.map((f) => (
          <span key={f} className="chip">
            <ItemIcon id={f} />
            {itemName(f)}
            <button className="btn ghost small" title="Let rules change it" onClick={() => setDraft({ ...draft, fixed: draft.fixed.filter((x) => x !== f) })}>✕</button>
          </span>
        ))}
      </div>
      <div className="settings-actions">
        <button className="btn play" disabled={!dirty || busy} onClick={() => onSave(draft)}>{busy ? <span className="spinner" /> : null} Save rules</button>
        {dirty && <button className="btn ghost" onClick={() => setDraft(rules)}>Undo changes</button>}
      </div>
    </>
  );
}

/** The mod's settings as a form: groups become sections, on/off become switches. */
function Settings({ settings, busy, onSave }: { settings: Record<string, unknown>; busy: boolean; onSave: (s: Record<string, unknown>) => void }) {
  const [draft, setDraft] = useState(settings);
  useEffect(() => setDraft(settings), [settings]);
  const dirty = JSON.stringify(draft) !== JSON.stringify(settings);
  const setAt = (path: string[], v: unknown) =>
    setDraft((d) => {
      const copy = structuredClone(d) as Record<string, unknown>;
      let o = copy;
      for (const p of path.slice(0, -1)) o = o[p] as Record<string, unknown>;
      o[path[path.length - 1]] = v;
      return copy;
    });

  const field = (k: string, v: unknown, path: string[], text?: string) => (
    <label key={path.join(".")} className="setting">
      <span className="setting-label">{text ?? label(k)}</span>
      {typeof v === "boolean" ? (
        <span className="switch">
          <input type="checkbox" checked={v} onChange={(e) => setAt(path, e.target.checked)} />
          <span className="slider" />
          <span className="switch-label">{v ? "On" : "Off"}</span>
        </span>
      ) : typeof v === "number" ? (
        <input className="search" type="number" min={0} step="any" value={v} onChange={(e) => setAt(path, Number(e.target.value) || 0)} />
      ) : (
        <input className="search" value={String(v ?? "")} maxLength={100} onChange={(e) => setAt(path, e.target.value)} />
      )}
    </label>
  );

  // The settings people actually change, in one place; everything else is under "All settings".
  /** Tax as a switch plus a percentage (the mod stores 0.15 for 15%; 0 = no tax). */
  const [lastTax, setLastTax] = useState(0.15);
  const taxField = (rate: number) => (
    <label key="economy.tax_rate" className="setting">
      <span className="setting-label">Tax on auctions and orders <span className="subtle">(taken from each sale; off = players keep it all)</span></span>
      <span className="install-row">
        <span className="switch">
          <input type="checkbox" checked={rate > 0} onChange={(e) => {
            if (e.target.checked) setAt(["economy", "tax_rate"], lastTax > 0 ? lastTax : 0.15);
            else { setLastTax(rate); setAt(["economy", "tax_rate"], 0); }
          }} />
          <span className="slider" />
          <span className="switch-label">{rate > 0 ? "On" : "Off"}</span>
        </span>
        {rate > 0 && (
          <>
            <input className="search price" type="number" min={1} max={100} step={1} value={Math.round(rate * 100)}
              onChange={(e) => setAt(["economy", "tax_rate"], Math.max(0, Math.min(100, Number(e.target.value) || 0)) / 100)} />
            <span className="small">%</span>
          </>
        )}
      </span>
    </label>
  );

  const MAIN: [string, string][] = [
    ["economy", "starting_balance"], ["economy", "daily_reward"], ["economy", "tax_rate"], ["selling", "daily_limit"],
    ["shop", "enabled"], ["selling", "enabled"], ["auction", "enabled"], ["orders", "enabled"], ["dynamic_prices", "enabled"],
  ];
  const MAIN_LABEL: Record<string, string> = { "shop.enabled": "Server shop (/shop)", "selling.enabled": "Selling to the shop", "auction.enabled": "Auction house", "orders.enabled": "Player orders", "dynamic_prices.enabled": "Dynamic prices" };
  const get = (g: string, k: string) => (draft[g] as Record<string, unknown> | undefined)?.[k];
  return (
    <>
      <div className="settings-grid main-settings">
        {MAIN.filter(([g, k]) => get(g, k) !== undefined).map(([g, k]) =>
          g === "economy" && k === "tax_rate" ? taxField(Number(get(g, k)) || 0) : field(k, get(g, k), [g, k], MAIN_LABEL[`${g}.${k}`]),
        )}
      </div>
      <details className="settings-group">
        <summary><h3 className="maint-heading">All settings</h3><span className="subtle small">display, daily reset, autosell, limits…</span></summary>
      {Object.entries(draft).map(([group, g]) =>
        g && typeof g === "object" ? (
          <details key={group} className="settings-group" open>
            <summary><h3 className="maint-heading">{label(group)}</h3></summary>
            <div className="settings-grid">{Object.entries(g as Record<string, unknown>).map(([k, v]) => (typeof v === "object" && v !== null ? null : field(k, v, [group, k])))}</div>
          </details>
        ) : field(group, g, [group]),
      )}
      </details>
      <div className="settings-actions">
        <button className="btn play" disabled={!dirty || busy} onClick={() => onSave(draft)}>{busy ? <span className="spinner" /> : null} Save settings</button>
        {dirty && <button className="btn ghost" onClick={() => setDraft(settings)}>Undo changes</button>}
      </div>
    </>
  );
}

/** One simple row per category: arrows to move it, its picture, its name, and a switch to show or hide it. Everything saves straight away. */
function Categories({ categories, busy, onSave, onRename, onOrder }: {
  categories: ShopCategory[]; busy: boolean; onSave: (name: string, icon: string | null, enabled: boolean) => void;
  onRename: (key: string, label: string) => void; onOrder: (keys: string[]) => void;
}) {
  const [editIcon, setEditIcon] = useState<string | null>(null);
  const [iconText, setIconText] = useState("");
  const top = categories.filter((c) => !c.name.includes("."));
  const subs = (k: string) => categories.filter((c) => c.name.startsWith(k + ".")).map((c) => c.name);
  const move = (i: number, d: number) => {
    const keys = top.map((c) => c.name);
    [keys[i], keys[i + d]] = [keys[i + d], keys[i]];
    onOrder(keys.flatMap((k) => [k, ...subs(k)]));
  };
  const iconOf = (c: ShopCategory) => (c.icon ? (c.icon.includes(":") ? c.icon : "minecraft:" + c.icon) : "minecraft:barrier");
  const saveIcon = (c: ShopCategory) => {
    const t = iconText.trim().toLowerCase();
    setEditIcon(null);
    if (t && t !== (c.icon ?? "").replace(/^minecraft:/, "")) onSave(c.name, t, c.enabled);
  };
  return (
    <>
      <p className="subtle small">Click a name or picture to change it. Changes save straight away.</p>
      <div className="cat-list">
        {top.map((c, i) => (
          <div key={c.name} className={`cat-row ${c.enabled ? "" : "off"}`}>
            <span className="cat-arrows">
              <button className="btn ghost tiny" disabled={busy || i === 0} onClick={() => move(i, -1)} title="Move up">↑</button>
              <button className="btn ghost tiny" disabled={busy || i === top.length - 1} onClick={() => move(i, 1)} title="Move down">↓</button>
            </span>
            {editIcon === c.name ? (
              <input className="search icon-input" autoFocus placeholder="item, e.g. diamond" value={iconText}
                onChange={(e) => setIconText(e.target.value)} onBlur={() => saveIcon(c)}
                onKeyDown={(e) => { if (e.key === "Enter") saveIcon(c); if (e.key === "Escape") setEditIcon(null); }} />
            ) : (
              <button className="link-button" title="Change the picture" disabled={busy}
                onClick={() => { setEditIcon(c.name); setIconText((c.icon ?? "").replace(/^minecraft:/, "")); }}>
                <ItemIcon id={iconOf(c)} />
              </button>
            )}
            <input key={c.label ?? ""} className="search cat-name" defaultValue={c.label || catName(c.name)} disabled={busy} title="Name players see in /shop"
              onBlur={(e) => { const v = e.target.value.trim(); if (v !== (c.label || catName(c.name)) && !(v === "" && !c.label)) onRename(c.name, v); }}
              onKeyDown={(e) => { if (e.key === "Enter") e.currentTarget.blur(); }} />
            <span className="subtle small">{c.items} items</span>
            <label className="switch" title={c.enabled ? "Shown in /shop" : "Hidden from /shop"}>
              <input type="checkbox" checked={c.enabled} disabled={busy} onChange={(e) => onSave(c.name, c.icon ?? null, e.target.checked)} />
              <span className="slider" />
            </label>
          </div>
        ))}
      </div>
    </>
  );
}
