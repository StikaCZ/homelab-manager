import { useCallback, useEffect, useMemo, useState } from "react";
import { api, errorText } from "./api";
import type { PlayerHistory as History, PlayerStats } from "./types";
import { BlockIpButton } from "./BlockedIps";

/** "2026-12-03T19:00:00" (UTC) -> Date */
const utc = (t: string) => new Date(t + "Z");

function playtime(secs: number): string {
  const h = Math.floor(secs / 3600);
  const m = Math.round((secs % 3600) / 60);
  if (h >= 24) return `${Math.floor(h / 24)}d ${h % 24}h`;
  if (h > 0) return `${h}h ${m}m`;
  return `${m}m`;
}

function when(t: string): string {
  const d = utc(t);
  const today = d.toDateString() === new Date().toDateString();
  return today
    ? `today ${d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })}`
    : d.toLocaleString([], { day: "2-digit", month: "short", hour: "2-digit", minute: "2-digit" });
}

/** Players tab section: per-player history (IPs, sessions, total playtime). */
export function PlayerHistory({ game, onOpenUrl }: { game: string; onOpenUrl: (u: string) => void }) {
  const [h, setH] = useState<History | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [open, setOpen] = useState<string | null>(null);
  const [q, setQ] = useState("");
  const [sort, setSort] = useState<"recent" | "playtime">("recent");

  const load = useCallback(async () => {
    try {
      setH(await api.playersHistory(game));
      setError(null);
    } catch (e) {
      setError(errorText(e));
    }
  }, [game]);
  useEffect(() => {
    load();
    const t = setInterval(() => !document.hidden && load(), 60000);
    return () => clearInterval(t);
  }, [load]);

  const shown = useMemo(() => {
    const s = q.trim().toLowerCase();
    const list = (h?.players ?? []).filter((p) => !s || p.name.toLowerCase().includes(s) || p.ips.some((ip) => ip.includes(s)));
    return sort === "playtime" ? [...list].sort((a, b) => b.totalSecs - a.totalSecs) : list;
  }, [h, q, sort]);

  async function enable() {
    setBusy(true);
    setError(null);
    try {
      await api.playersTrackingEnable();
      await load();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <section className="history">
      <div className="add-head">
        <h3 className="maint-heading">Player history</h3>
        {h?.tracking && (
          <div className="chips">
            <button className={`chip-btn ${sort === "recent" ? "active" : ""}`} onClick={() => setSort("recent")}>Recent</button>
            <button className={`chip-btn ${sort === "playtime" ? "active" : ""}`} onClick={() => setSort("playtime")}>Most played</button>
          </div>
        )}
      </div>
      {error && <div className="logs-error">{error}</div>}
      {h === null && !error && <p className="subtle">Loading…</p>}

      {h && !h.tracking && (
        <div className="track-offer">
          <p>
            Keep a history of who plays: when they join and leave, how long they play, and the IP address they connect from. A small recorder on the
            server checks the game logs every 2 minutes. It covers all your game servers, and starts with everything since each one last started.
          </p>
          <button className="btn play" disabled={busy} onClick={enable}>
            {busy ? <><span className="spinner" /> Setting up…</> : "Start recording player history"}
          </button>
        </div>
      )}

      {h?.tracking && (
        <>
          <input className="search wide" placeholder="Search by name or IP…" value={q} onChange={(e) => setQ(e.target.value)} />
          {shown.length === 0 ? (
            <p className="subtle">{q ? "No players match." : "Nobody has joined yet since recording started."}</p>
          ) : (
            <table className="backups history-table">
              <thead>
                <tr><th>Player</th><th>Last IP</th><th>Played</th><th>Sessions</th><th>Last seen</th><th>First seen</th></tr>
              </thead>
              <tbody>
                {shown.map((p) => {
                  const key = p.steamId ?? p.name;
                  const isOpen = open === key;
                  return (
                    <PlayerRows key={key} p={p} isOpen={isOpen} onToggle={() => setOpen(isOpen ? null : key)} onOpenUrl={onOpenUrl} />
                  );
                })}
              </tbody>
            </table>
          )}
          <p className="small subtle">
            IP addresses are personal information about your players: keep them to yourself. They're stored only on your server
            (<code>/opt/homelab/players</code>). Times are in your local time.
          </p>
        </>
      )}
    </section>
  );
}

function PlayerRows({ p, isOpen, onToggle, onOpenUrl }: { p: PlayerStats; isOpen: boolean; onToggle: () => void; onOpenUrl: (u: string) => void }) {
  return (
    <>
      <tr className={`clickable ${isOpen ? "open" : ""}`} onClick={onToggle}>
        <td>
          <span className={`online-dot ${p.online ? "on" : ""}`} title={p.online ? "Online now" : "Offline"} />
          <strong>{p.name}</strong>
          {p.steamId && (
            <a href="#" className="small" onClick={(e) => { e.preventDefault(); e.stopPropagation(); onOpenUrl(`https://steamcommunity.com/profiles/${p.steamId}`); }}> Steam ↗</a>
          )}
        </td>
        <td className="mono">
          {p.ips[0] ?? "unknown"}{p.ips.length > 1 && <span className="subtle"> +{p.ips.length - 1}</span>}{" "}
          <BlockIpButton ip={p.ips[0]} note={p.name} />
        </td>
        <td className="num">{playtime(p.totalSecs)}</td>
        <td className="num">{p.sessions}</td>
        <td>{p.online ? <span className="ok-text">online now</span> : when(p.lastSeen)}</td>
        <td>{when(p.firstSeen)}</td>
      </tr>
      {isOpen && (
        <tr className="sessions-row">
          <td colSpan={6}>
            {p.ips.length > 1 && <p className="small">All IPs used: <span className="mono">{p.ips.join(", ")}</span></p>}
            <table className="sessions">
              <thead><tr><th>Joined</th><th>Left</th><th>Played</th><th>From IP</th></tr></thead>
              <tbody>
                {p.recent.map((s, i) => (
                  <tr key={i}>
                    <td>{when(s.start)}</td>
                    <td>{s.end ? when(s.end) : <span className="ok-text">still playing</span>}</td>
                    <td className="num">{playtime(s.secs)}</td>
                    <td className="mono">{s.ip || "unknown"} <BlockIpButton ip={s.ip} note={p.name} /></td>
                  </tr>
                ))}
              </tbody>
            </table>
            {p.sessions > p.recent.length && <p className="small subtle">Showing the latest {p.recent.length} of {p.sessions} sessions.</p>}
          </td>
        </tr>
      )}
    </>
  );
}
