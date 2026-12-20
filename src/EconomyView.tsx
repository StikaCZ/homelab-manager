import { useEffect, useMemo, useState } from "react";
import { ArrowDownLeft, ArrowUpRight, Coins, Gift } from "lucide-react";
import { api, errorText } from "./api";
import { ShopEditor } from "./ShopEditor";
import { ModConfigEditor } from "./ModConfigEditor";
import type { Economy, EconomyMod, PlaytimePay, ServerExtras, Service, Trade } from "./types";

const POLL_MS = 20_000;
type Filter = "all" | "buy" | "sell" | "other";

const KIND: Record<Trade["kind"], string> = { buy: "bought", sell: "sold", reward: "daily reward", pay: "paid", auction: "auction", order: "order", other: "" };

/** "diamond_axe" -> "Diamond Axe" */
const itemName = (i: string) => i.replace(/^[a-z0-9_]+:/, "").split("_").map((w) => w[0]?.toUpperCase() + w.slice(1)).join(" ");

/** The item's inventory picture from the Minecraft Wiki (vanilla items; others fall back to a box). */
const itemIcon = (i: string) => `https://minecraft.wiki/w/Special:FilePath/Invicon_${itemName(i).replace(/ /g, "_")}.png`;
/** A player's face. */
const face = (name: string) => `https://mc-heads.net/avatar/${encodeURIComponent(name)}/32`;

function ItemIcon({ item }: { item: string }) {
  const [bad, setBad] = useState(false);
  if (bad || !/^(minecraft:)?[a-z0-9_]+$/.test(item)) return <span className="eco-icon eco-icon-box" aria-hidden>▢</span>;
  return <img className="eco-icon" src={itemIcon(item)} alt="" loading="lazy" onError={() => setBad(true)} />;
}

/** Economy tab (Minecraft): live buys and sells from the shop mod, richest players, most-traded items. */
export function EconomyView({ service }: { service: Service }) {
  const [e, setE] = useState<Economy | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [days, setDays] = useState(1);
  const [filter, setFilter] = useState<Filter>("all");
  const [query, setQuery] = useState("");
  const [player, setPlayer] = useState<string | null>(null);
  const [editing, setEditing] = useState(false);
  const [mods, setMods] = useState<EconomyMod[]>([]);
  useEffect(() => {
    api.economyMods(service.id).then(setMods).catch(() => setMods([]));
  }, [service.id]);
  const others = mods.filter((m) => !m.full);

  useEffect(() => {
    let stopped = false;
    const load = async () => {
      if (document.hidden) return;
      try {
        const next = await api.economyReport(service.id, days);
        if (!stopped) {
          setE(next);
          setError(null);
        }
      } catch (err) {
        if (!stopped) setError(errorText(err));
      }
    };
    load();
    const t = setInterval(load, POLL_MS);
    return () => {
      stopped = true;
      clearInterval(t);
    };
  }, [service.id, days]);

  const money = (n: number) => `${n < 0 ? "-" : ""}${e?.currency ?? "$"}${Math.abs(n).toLocaleString()}`;
  const shown = useMemo(() => {
    const q = query.trim().toLowerCase();
    return (e?.trades ?? []).filter((t) => {
      if (player && t.player !== player) return false;
      if (filter === "buy" && t.kind !== "buy") return false;
      if (filter === "sell" && t.kind !== "sell") return false;
      if (filter === "other" && (t.kind === "buy" || t.kind === "sell")) return false;
      return !q || t.player.toLowerCase().includes(q) || (t.item ?? "").includes(q.replace(/ /g, "_")) || t.detail.toLowerCase().includes(q);
    });
  }, [e, filter, query, player]);

  if (!e) return <div className="maint">{error ? <div className="logs-error">{error}</div> : <p className="subtle"><span className="spinner" /> Reading the shop…</p>}</div>;
  // A shop / economy mod the app can't read trades from: edit its settings.
  if (!e.shopMod) {
    return (
      <div className="maint economy">
        {others.length === 0 ? <p className="subtle">{e.note}</p> : others.map((m) => <OtherEconomyMod key={m.file} id={service.id} mod={m} />)}
      </div>
    );
  }

  return (
    <div className="maint economy">
      {error && <div className="logs-error">{error}</div>}
      <div className="eco-head">
        <span className="subtle small">From {e.shopMod}. Updates every 20 seconds.</span>
        <button className={`btn small ${editing ? "play" : "ghost"}`} onClick={() => setEditing(!editing)}>{editing ? "Done editing" : "Edit shop"}</button>
        <select className="select" value={days} onChange={(ev) => setDays(Number(ev.target.value))}>
          <option value={1}>Today</option>
          <option value={3}>Last 3 days</option>
          <option value={7}>Last 7 days</option>
        </select>
      </div>

      {editing && <ShopEditor id={service.id} />}
      {editing && others.map((m) => <OtherEconomyMod key={m.file} id={service.id} mod={m} />)}
      {!editing && service.id === "minecraft" && <PlaytimeCard />}
      {!editing && service.id === "minecraft" && <ExtrasCard />}

      <div className="eco-tiles">
        <div className="eco-tile"><span className="subtle small">Money in the server</span><strong>{money(e.moneyTotal)}</strong></div>
        <div className="eco-tile"><span className="subtle small">Spent in the shop</span><strong className="eco-out">{money(e.spentTotal)}</strong></div>
        <div className="eco-tile"><span className="subtle small">Earned selling</span><strong className="eco-in">{money(e.earnedTotal)}</strong></div>
        <div className="eco-tile"><span className="subtle small">Trades</span><strong>{e.trades.length.toLocaleString()}</strong></div>
      </div>

      <h3 className="maint-heading">Players' money <span className="subtle">(click one to see their trades)</span></h3>
      <div className="eco-players">
        {e.wallets.map((w, i) => (
          <button key={w.name} className={`eco-player ${player === w.name ? "active" : ""}`} onClick={() => setPlayer(player === w.name ? null : w.name)}>
            <img className="eco-face" src={face(w.name)} alt="" loading="lazy" />
            <span className="eco-player-text">
              <span className="eco-player-name">{i === 0 ? "🥇 " : i === 1 ? "🥈 " : i === 2 ? "🥉 " : ""}{w.name}</span>
              <strong className="eco-balance">{money(w.balance)}</strong>
              <span className="subtle small"><span className="eco-in">+{money(w.earned)}</span> earned · <span className="eco-out">{money(w.spent)}</span> spent</span>
            </span>
          </button>
        ))}
        {e.wallets.length === 0 && <p className="subtle small">Nobody has any money yet.</p>}
      </div>

      <div className="eco-columns">
        <section>
          <h3 className="maint-heading">Most traded items</h3>
          <table className="eco-table">
            <thead><tr><th>Item</th><th>Bought</th><th>Sold</th><th>Money</th></tr></thead>
            <tbody>
              {e.items.slice(0, 15).map((it) => (
                <tr key={it.item} className="clickable" onClick={() => setQuery(itemName(it.item))} title="Show its trades">
                  <td className="eco-item"><ItemIcon item={it.item} />{itemName(it.item)}</td>
                  <td>{it.bought ? it.bought.toLocaleString() : ""}</td>
                  <td>{it.sold ? it.sold.toLocaleString() : ""}</td>
                  <td>{it.spent ? <span className="eco-out">{money(-it.spent)}</span> : null}{it.spent && it.earned ? " / " : ""}{it.earned ? <span className="eco-in">+{money(it.earned)}</span> : null}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </section>
      </div>

      <div className="add-head">
        <h3 className="maint-heading">Trades</h3>
        <div className="chips">
          {(["all", "buy", "sell", "other"] as Filter[]).map((f) => (
            <button key={f} className={`chip-btn ${filter === f ? "active" : ""}`} onClick={() => setFilter(f)}>
              {{ all: "All", buy: "Bought", sell: "Sold", other: "Other" }[f]}
            </button>
          ))}
        </div>
      </div>
      <div className="install-row">
        <input className="search wide" placeholder="Search by player or item…" value={query} onChange={(ev) => setQuery(ev.target.value)} />
        {player && <button className="btn ghost small" onClick={() => setPlayer(null)}>Showing {player} only ✕</button>}
      </div>
      {shown.length === 0 ? (
        <p className="subtle">No trades{query ? ` matching "${query}"` : ""} yet.</p>
      ) : (
        <ul className="events">
          {shown.slice(0, 300).map((t, i) => <TradeRow key={i} t={t} money={money} />)}
        </ul>
      )}
    </div>
  );
}

function TradeRow({ t, money }: { t: Trade; money: (n: number) => string }) {
  const d = new Date(t.time.replace(/(\.\d{3})\d+/, "$1"));
  const today = d.toDateString() === new Date().toDateString();
  const when = isNaN(d.getTime()) ? "" : today ? d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" }) : d.toLocaleString([], { day: "2-digit", month: "short", hour: "2-digit", minute: "2-digit" });
  const icon = t.kind === "buy" ? <ArrowDownLeft size={14} /> : t.kind === "sell" ? <ArrowUpRight size={14} /> : t.kind === "reward" ? <Gift size={14} /> : <Coins size={14} />;
  const what = t.item ? `${t.count > 1 ? `${t.count}× ` : ""}${itemName(t.item)}` : t.detail;
  return (
    <li className={`event trade-${t.kind}`}>
      <span className="ev-time">{when}</span>
      <span className="ev-icon" title={KIND[t.kind]}>{icon}</span>
      <span className="ev-text eco-trade">
        <img className="eco-face small" src={face(t.player)} alt="" loading="lazy" />
        <strong>{t.player}</strong> {KIND[t.kind]} {t.item && <ItemIcon item={t.item} />}{what}{" "}
        <span className={t.amount < 0 ? "eco-out" : "eco-in"}>{t.amount < 0 ? money(t.amount) : `+${money(t.amount)}`}</span>
        {t.balanceAfter !== null && <span className="subtle small"> · now {money(t.balanceAfter)}</span>}
      </span>
    </li>
  );
}

/** "2026-12-12T17:30:01+0000 Paid $25 to …" -> "17:30 Paid $25 to …" */
const shortTime = (line: string) => {
  const t = line.indexOf("T");
  return t > 0 ? line.slice(t + 1, t + 6) + line.slice(line.indexOf(" ")) : line;
};

/** Prices for paid teleports and the Black Market, with sliders. */
function ExtrasCard() {
  const [cfg, setCfg] = useState<ServerExtras | null>(null);
  const [saved, setSaved] = useState<ServerExtras | null>(null);
  const [busy, setBusy] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const load = () => api.extrasGet().then((e) => { setCfg(e); setSaved(e); }).catch((e) => setError(errorText(e)));
  useEffect(() => { load(); }, []);
  async function save() {
    if (!cfg) return;
    setBusy(true);
    setError(null);
    try {
      setNotice(await api.extrasSet(cfg));
      await load();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  }
  if (!cfg) return null;
  const changed = JSON.stringify(cfg) !== JSON.stringify(saved);
  const row = (label: string, hint: string, value: number, min: number, max: number, step: number, show: string, set: (v: number) => void) => (
    <div className="extras-row">
      <span className="setting-label">{label} <span className="subtle">({hint})</span></span>
      <input type="range" min={min} max={max} step={step} value={Math.min(max, value)} onChange={(e) => set(Number(e.target.value))} />
      <input className="search price" type="number" min={min} step={step} value={value} onChange={(e) => set(Math.max(min, Number(e.target.value) || 0))} />
      <strong className="extras-value">{show}</strong>
    </div>
  );
  return (
    <section className="health-box">
      <div className="row-between">
        <h3 className="maint-heading"><Coins size={15} /> Teleports and Black Market</h3>
        {changed && (
          <span className="install-row">
            <button className="btn ghost small" onClick={() => setCfg(saved)}>Undo</button>
            <button className="btn play small" disabled={busy} onClick={save}>{busy ? <span className="spinner" /> : null} Save</button>
          </span>
        )}
      </div>
      {error && <div className="logs-error">{error}</div>}
      {notice && !error && <div className="notice" onClick={() => setNotice(null)}>✓ {notice}</div>}
      {row("Teleport to a player", "/trigger tpa", cfg.tpCost, 0, 20000, 100, cfg.tpCost ? `$${cfg.tpCost.toLocaleString()}` : "Free", (v) => setCfg({ ...cfg, tpCost: Math.round(v) }))}
      {row("Bring a player to you", "/trigger tphere", cfg.hereCost, 0, 20000, 100, cfg.hereCost ? `$${cfg.hereCost.toLocaleString()}` : "Free", (v) => setCfg({ ...cfg, hereCost: Math.round(v) }))}
      {row("Teleport home", "/trigger home: bed or respawn anchor", cfg.homeCost ?? 500, 0, 20000, 100, (cfg.homeCost ?? 500) ? `$${(cfg.homeCost ?? 500).toLocaleString()}` : "Free", (v) => setCfg({ ...cfg, homeCost: Math.round(v) }))}
      {row("Black Market prices", "times the normal price", cfg.blackMarketMultiplier, 1, 10, 0.25, `${cfg.blackMarketMultiplier}x`, (v) => setCfg({ ...cfg, blackMarketMultiplier: Math.min(20, Math.round(v * 100) / 100) }))}
      {row("Black Market items", "how many items in each stock", cfg.blackMarketSlots, 1, 30, 1, `${cfg.blackMarketSlots} items`, (v) => setCfg({ ...cfg, blackMarketSlots: Math.min(30, Math.round(v)) }))}
      {row("Black Market new stock", "how often it refreshes", BM_HOURS.indexOf(cfg.blackMarketHours ?? 24), 0, BM_HOURS.length - 1, 1, (cfg.blackMarketHours ?? 24) === 24 ? "Every day" : `Every ${cfg.blackMarketHours}h`, (v) => setCfg({ ...cfg, blackMarketHours: BM_HOURS[Math.round(v)] ?? 24 }))}
      <p className="subtle small">Teleports are only paid when the other player accepts. Shop item prices are under Edit shop (Prices, Rarity, Price rules).</p>
    </section>
  );
}

/** Black Market restock choices: divide a day evenly so stock always changes at UTC midnight too. */
const BM_HOURS = [1, 2, 3, 4, 6, 8, 12, 24];

/** Playtime pay: money every few minutes for players who aren't standing AFK. */
function PlaytimeCard() {
  const [cfg, setCfg] = useState<PlaytimePay | null>(null);
  const [saved, setSaved] = useState<PlaytimePay | null>(null);
  const [recent, setRecent] = useState<string[]>([]);
  const [busy, setBusy] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const load = () =>
    api.playtimeGet().then((s) => {
      setCfg(s.config);
      setSaved(s.config);
      setRecent(s.recent);
    }).catch((e) => setError(errorText(e)));
  useEffect(() => {
    load();
  }, []);

  async function save(next: PlaytimePay) {
    setBusy(true);
    setError(null);
    try {
      setNotice(await api.playtimeSet(next));
      await load();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  }

  if (!cfg) return null;
  const changed = JSON.stringify(cfg) !== JSON.stringify(saved);
  const perHour = Math.round((cfg.amount * 60) / cfg.minutes);
  return (
    <section className="health-box playtime">
      <div className="row-between">
        <h3 className="maint-heading"><Coins size={15} /> Playtime pay</h3>
        <label className="switch">
          <input type="checkbox" checked={cfg.enabled} disabled={busy} onChange={(e) => save({ ...cfg, enabled: e.target.checked })} />
          <span className="slider" />
          <span className="switch-label">{cfg.enabled ? "On" : "Off"}</span>
        </label>
      </div>
      {error && <div className="logs-error">{error}</div>}
      {notice && !error && <div className="notice" onClick={() => setNotice(null)}>✓ {notice}</div>}
      <div className="install-row">
        <label className="small">
          Give{" "}
          <input className="search" type="number" min={1} max={10000} value={cfg.amount} style={{ width: 90 }}
            onChange={(e) => setCfg({ ...cfg, amount: Math.max(1, Number(e.target.value) || 1) })} />
        </label>
        <label className="small">
          every{" "}
          <select className="select" value={cfg.minutes} onChange={(e) => setCfg({ ...cfg, minutes: Number(e.target.value) })}>
            {[5, 10, 12, 15, 20, 30, 60].map((m) => <option key={m} value={m}>{m} minutes</option>)}
          </select>
        </label>
        <label className="small check">
          <input type="checkbox" checked={cfg.tips} onChange={(e) => setCfg({ ...cfg, tips: e.target.checked })} /> Hourly chat tips (paid jobs, orders, auction)
        </label>
        {changed && <button className="btn play small" disabled={busy} onClick={() => save(cfg)}>{busy ? <span className="spinner" /> : null} Save</button>}
      </div>
      <p className="subtle small">
        About <strong>${perHour.toLocaleString()} an hour</strong> per active player. Only players who've looked around since the last payout get paid, so standing AFK or sitting in an AFK pool earns nothing.
      </p>
      {recent.length > 0 && (
        <details>
          <summary className="small subtle">Recent payouts</summary>
          <ul className="drive-notes small">{recent.map((r) => <li key={r}>{shortTime(r)}</li>)}</ul>
        </details>
      )}
    </section>
  );
}

/** Any other shop / economy mod or plugin: its own settings files, as a simple form where possible. */
function OtherEconomyMod({ id, mod }: { id: string; mod: EconomyMod }) {
  return (
    <section className="health-box">
      <h3 className="maint-heading"><Coins size={15} /> {mod.id} <span className="subtle small">({mod.folder === "plugins" ? "plugin" : "mod"}: {mod.file})</span></h3>
      <p className="subtle small">The app can't read this one's trades, but you can change its settings here. Changes work after a restart.</p>
      <ModConfigEditor id={id} only={[mod.id]} />
    </section>
  );
}
