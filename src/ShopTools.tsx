import { useEffect, useMemo, useState } from "react";
import { api, errorText } from "./api";
import type { HistoryEntry, ItemInfo, PriceProfile, RareInfo, SalesStat, ShopItem } from "./types";
import { catName, ItemIcon, itemName, money, PriceInput } from "./shopShared";

const ago = (t: number) => {
  const s = Math.max(0, Date.now() / 1000 - t);
  if (s < 3600) return `${Math.round(s / 60)} min ago`;
  if (s < 86400) return `${Math.round(s / 3600)} h ago`;
  return new Date(t * 1000).toLocaleDateString() + " " + new Date(t * 1000).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
};

/** History & profiles: every saved copy of the prices (restore any), and named price sets to switch between. */
export function HistoryTab({ id, busy, run }: { id: string; busy: boolean; run: (work: () => Promise<string>) => Promise<unknown> }) {
  const [history, setHistory] = useState<HistoryEntry[] | null>(null);
  const [profiles, setProfiles] = useState<PriceProfile[] | null>(null);
  const [name, setName] = useState("");
  const [err, setErr] = useState<string | null>(null);
  const load = () => {
    api.shopHistory(id).then(setHistory).catch((e) => setErr(errorText(e)));
    api.shopProfiles(id).then(setProfiles).catch((e) => setErr(errorText(e)));
  };
  useEffect(load, [id]);
  const act = async (work: () => Promise<string>) => { await run(work); load(); };

  return (
    <>
      {err && <div className="logs-error">{err}</div>}
      <section className="health-box">
        <h3 className="maint-heading">Price profiles</h3>
        <p className="subtle small">Save the whole price list under a name, then switch between them, e.g. "Normal" and "Event weekend". Switching keeps a copy of the current prices in History.</p>
        <div className="install-row">
          <input className="search" placeholder="Name, e.g. Normal" value={name} maxLength={40} onChange={(e) => setName(e.target.value)} />
          <button className="btn play small" disabled={busy || !name.trim()} onClick={() => act(() => api.shopProfileSave(id, name.trim())).then(() => setName(""))}>Save current prices as profile</button>
        </div>
        {profiles?.length === 0 && <p className="subtle small">No profiles yet.</p>}
        <ul className="plain-list">
          {profiles?.map((p) => (
            <li key={p.name} className="row-between">
              <span><strong>{p.name}</strong> <span className="subtle small">saved {ago(p.time)}</span></span>
              <span className="install-row">
                <button className="btn small" disabled={busy} onClick={() => confirm(`Switch the shop to "${p.name}"? Current prices are kept in History.`) && act(() => api.shopProfileApply(id, p.name))}>Use this</button>
                <button className="btn ghost small" disabled={busy} onClick={() => confirm(`Delete the profile "${p.name}"? This can't be undone (the shop itself isn't changed).`) && act(() => api.shopProfileDelete(id, p.name))}>Delete</button>
              </span>
            </li>
          ))}
        </ul>
      </section>
      <section className="health-box">
        <h3 className="maint-heading">History</h3>
        <p className="subtle small">A copy is kept every time prices change, by you, the app or a script. Restoring puts that copy back (the current prices are copied first, so you can undo it).</p>
        {!history && <p className="subtle small"><span className="spinner" /> Loading…</p>}
        <ul className="plain-list">
          {history?.slice(0, 60).map((h) => (
            <li key={h.file} className="row-between">
              <span>{h.label} <span className="subtle small">· {ago(h.time)}</span></span>
              <button className="btn ghost small" disabled={busy} onClick={() => confirm(`Put the prices back to how they were ${ago(h.time)} (${h.label})?`) && act(() => api.shopHistoryRestore(id, h.file))}>Restore</button>
            </li>
          ))}
        </ul>
      </section>
    </>
  );
}

/** Rare & Black Market: which items need unlocking, and which can show up in the Black Market. */
export function RareTab({ items, busy, run }: { items: ShopItem[]; busy: boolean; run: (work: () => Promise<string>) => Promise<unknown> }) {
  const [info, setInfo] = useState<RareInfo | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const [group, setGroup] = useState("");
  const load = () => api.rareGet().then((i) => { setInfo(i); setGroup((g) => g || i.groups.find((x) => !x.each)?.key || ""); }).catch((e) => setErr(errorText(e)));
  useEffect(() => { load(); }, []);
  const act = async (work: () => Promise<string>) => { await run(work); await load(); };
  const found = useMemo(() => {
    const words = query.trim().toLowerCase().split(/\s+/).filter(Boolean);
    if (!words.length) return [];
    return items.filter((i) => words.every((w) => itemName(i.id).toLowerCase().includes(w) || i.id.includes(w))).slice(0, 12);
  }, [items, query]);

  if (!info) return err ? <div className="logs-error">{err}</div> : <p className="subtle"><span className="spinner" /> Loading…</p>;
  if (!info.groups.length) return <p className="subtle">The rare shop isn't set up on this server.</p>;
  const excluded = new Set(info.blackMarketExclude);
  return (
    <>
      {err && <div className="logs-error">{err}</div>}
      <p className="subtle small">
        Locked items cost normal price in /shop only after a player unlocks them; before that, buying gets refunded and they can use the Black Market (higher price, limited daily stock).
        Changes here work within a minute, no restart.
      </p>
      <section className="health-box">
        <h3 className="maint-heading">Lock an item</h3>
        <div className="install-row">
          <input className="search wide" placeholder="Find an item… (e.g. trident, golden apple)" value={query} onChange={(e) => setQuery(e.target.value)} />
          <select className="select" value={group} onChange={(e) => setGroup(e.target.value)}>
            {info.groups.filter((g) => !g.each).map((g) => <option key={g.key} value={g.key}>{g.name}: {g.how}</option>)}
          </select>
        </div>
        <ul className="plain-list">
          {found.map((i) => (
            <li key={i.id} className="row-between">
              <span className="eco-item"><ItemIcon id={i.id} />{itemName(i.id)} <span className="subtle small">· {i.buy ? money(i.buy) : "not for sale"}</span></span>
              {info.locked[i.id]
                ? <span className="subtle small">locked ({info.groups.find((g) => g.key === info.locked[i.id])?.name})</span>
                : <button className="btn small" disabled={busy || !group || !i.buy} title={i.buy ? "" : "Give it a buy price first"} onClick={() => act(() => api.rareItemSet(i.id, group))}>Lock behind this unlock</button>}
            </li>
          ))}
        </ul>
      </section>
      {info.groups.map((g) => {
        const list = Object.entries(info.locked).filter(([, k]) => k === g.key).map(([id]) => id);
        return (
          <details key={g.key} className="settings-group" open={list.length > 0 && list.length <= 12}>
            <summary><h3 className="maint-heading">{g.name}</h3><span className="subtle small">{list.length} items · {g.how}</span></summary>
            <ul className="plain-list">
              {list.map((id) => (
                <li key={id} className="row-between">
                  <span className="eco-item"><ItemIcon id={id} />{itemName(id)}</span>
                  <span className="install-row">
                    <label className="small check" title="Can this item appear in the daily Black Market stock?">
                      <input type="checkbox" checked={!excluded.has(id)} disabled={busy} onChange={(e) => act(() => api.rareBlackMarketSet(id, e.target.checked))} /> in Black Market
                    </label>
                    {!g.each && <button className="btn ghost small" disabled={busy} onClick={() => act(() => api.rareItemSet(id, null))}>Unlock for everyone</button>}
                  </span>
                </li>
              ))}
            </ul>
          </details>
        );
      })}
    </>
  );
}

/** One item, in detail: prices with presets, a suggested price, last week's trading, recipe, lock and Black Market. */
export function ItemPanel({ shopId, item, buy, sell, sales, rarity, rare, onChange, onClose, onOpen, run, busy }: {
  shopId: string; item: ShopItem; buy: number; sell: number; sales?: SalesStat; rarity?: string; rare: RareInfo | null;
  onChange: (buy: number, sell: number) => void; onClose: () => void; onOpen: (id: string) => void;
  run: (work: () => Promise<string>) => Promise<unknown>; busy: boolean;
}) {
  const [info, setInfo] = useState<ItemInfo | null>(null);
  const [err, setErr] = useState<string | null>(null);
  useEffect(() => {
    setInfo(null);
    setErr(null);
    api.shopItemInfo(shopId, item.id).then(setInfo).catch((e) => setErr(errorText(e)));
  }, [shopId, item.id]);
  const bad = buy > 0 && sell >= buy;
  const presets: [string, number][] = [["Cheap", 0.5], ["Normal", 1], ["Expensive", 2]];
  const lockedBy = rare?.locked[item.id];
  const inBm = !rare?.blackMarketExclude.includes(item.id);
  return (
    <aside className="item-panel">
      <div className="row-between">
        <h3 className="maint-heading eco-item"><ItemIcon id={item.id} /> {itemName(item.id)}</h3>
        <button className="btn ghost small" onClick={onClose}>✕</button>
      </div>
      <p className="subtle small">{catName(item.category)}{rarity ? ` · ${rarity}` : ""} · <code>{item.id}</code></p>

      <div className="panel-prices">
        <label className="setting">
          <span className="setting-label">Buy price <span className="subtle">(0 = not for sale)</span></span>
          <span className="install-row"><PriceInput allowZero value={buy} bad={bad} onCommit={(n) => onChange(n, sell)} />
            <input type="range" min={0} max={Math.max(100, (item.buy || 1) * 3)} value={buy} onChange={(e) => onChange(Number(e.target.value), sell)} /></span>
        </label>
        <label className="setting">
          <span className="setting-label">Sell price <span className="subtle">(0 = can't sell)</span></span>
          <span className="install-row"><PriceInput allowZero value={sell} bad={bad} onCommit={(n) => onChange(buy, n)} />
            <input type="range" min={0} max={Math.max(50, (item.sell || 1) * 3, Math.floor((item.buy || 0) / 2))} value={sell} onChange={(e) => onChange(buy, Number(e.target.value))} /></span>
        </label>
        {bad && <p className="warn-text small">It sells for as much as it costs: players could buy and sell it for free money.</p>}
        <div className="install-row">
          <span className="small">Presets (from the saved price):</span>
          {presets.map(([label, f]) => (
            <button key={label} className="btn ghost small" disabled={!item.buy && !item.sell}
              onClick={() => onChange(item.buy ? Math.max(1, Math.round(item.buy * f)) : 0, item.sell ? Math.max(1, Math.round(item.sell * f)) : 0)}>{label}</button>
          ))}
        </div>
      </div>

      <h4 className="nightly-sub">Last 7 days</h4>
      {sales ? (
        <p className="small">Sold to the shop: <strong>{sales[0].toLocaleString()}</strong> ({money(sales[1])} paid out) · Bought: <strong>{sales[2].toLocaleString()}</strong> ({money(sales[3])} taken in)</p>
      ) : <p className="subtle small">Nobody traded it with the shop.</p>}

      <h4 className="nightly-sub">Worth</h4>
      {err && <div className="logs-error">{err}</div>}
      {!info && !err && <p className="subtle small"><span className="spinner" /> Working it out…</p>}
      {info && (
        <>
          {info.madeFrom.length > 0 ? (
            <>
              <p className="small">Made from: {info.madeFrom.map((m, k) => (
                <button key={k} className="btn ghost tiny eco-item" onClick={() => onOpen(m.id)}><ItemIcon id={m.id} />{m.count}× {itemName(m.id)}</button>
              ))}{info.madeFrom[0].per > 1 && <span className="subtle small"> (makes {info.madeFrom[0].per})</span>}</p>
              <p className="small">Its parts cost <strong>{money(info.materialBuy ?? 0)}</strong> to buy and sell for <strong>{money(info.materialSell ?? 0)}</strong>.</p>
              {info.suggestedBuy !== null && (
                <button className="btn small" onClick={() => onChange(info.suggestedBuy ?? buy, Math.min(info.suggestedSell ?? sell, Math.floor((info.suggestedBuy ?? buy) / 2)))}>
                  Use suggested: buy {money(info.suggestedBuy)} / sell {money(Math.min(info.suggestedSell ?? 0, Math.floor(info.suggestedBuy / 2)))}
                </button>
              )}
            </>
          ) : <p className="subtle small">Not crafted from anything (mined, found or dropped).</p>}
          {info.usedIn.length > 0 && (
            <p className="small">Used in: {info.usedIn.slice(0, 14).map((u) => (
              <button key={u} className="btn ghost tiny eco-item" onClick={() => onOpen(u)}><ItemIcon id={u} />{itemName(u)}</button>
            ))}{info.usedIn.length > 14 && <span className="subtle small"> +{info.usedIn.length - 14} more</span>}</p>
          )}
        </>
      )}

      {rare && rare.groups.length > 0 && (
        <>
          <h4 className="nightly-sub">Unlock & Black Market</h4>
          <div className="install-row">
            <select className="select" value={lockedBy ?? ""} disabled={busy || rare.groups.find((g) => g.key === lockedBy)?.each}
              onChange={(e) => run(() => api.rareItemSet(item.id, e.target.value || null))}>
              <option value="">Not locked: everyone pays normal price</option>
              {rare.groups.filter((g) => !g.each).map((g) => <option key={g.key} value={g.key}>Locked: {g.how}</option>)}
            </select>
            {lockedBy && (
              <label className="small check">
                <input type="checkbox" checked={inBm} disabled={busy} onChange={(e) => run(() => api.rareBlackMarketSet(item.id, e.target.checked))} /> can appear in the Black Market
              </label>
            )}
          </div>
        </>
      )}
      <p className="subtle small">Price changes here go into the list; press Save at the top to keep them.</p>
    </aside>
  );
}
