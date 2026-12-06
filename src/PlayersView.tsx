import { useCallback, useEffect, useMemo, useState } from "react";
import { TriangleAlert, User } from "lucide-react";
import { api, errorText } from "./api";
import { duration } from "./format";
import type { Player, PlayerEvent, PlayersSnapshot, Service } from "./types";
import { PlayerHistory } from "./PlayerHistory";
import { BlockedIpsProvider, BlockedIpsSection, BlockIpButton } from "./BlockedIps";

const POLL_MS = 10000;

/** Admin tools per game: [tool, button label, what it does]. Checked again on the server side. */
const TOOLS: Record<string, { player: [string, string, string][]; server: [string, string, string][]; difficulty?: boolean; console: string }> = {
  rust: {
    player: [["admin", "Make admin", "Full admin (owner) rights"], ["unadmin", "Remove admin", ""], ["moderator", "Make moderator", "Can kick and ban"], ["unmoderator", "Remove moderator", ""]],
    server: [["save", "Save world", ""], ["day", "Make it day", ""], ["night", "Make it night", ""], ["clear_weather", "Clear weather", ""]],
    console: "e.g. status, find kick, env.time 9",
  },
  minecraft: {
    player: [["op", "Make operator", "Can use all commands"], ["deop", "Remove operator", ""], ["creative", "Creative", ""], ["survival", "Survival", ""], ["spectator", "Spectator", ""], ["heal", "Heal", ""]],
    server: [["save", "Save world", ""], ["day", "Make it day", ""], ["night", "Make it night", ""], ["clear_weather", "Clear weather", ""], ["rain", "Make it rain", ""], ["whitelist_on", "Whitelist on", "Only listed players can join"], ["whitelist_off", "Whitelist off", "Anyone can join"]],
    difficulty: true,
    console: "e.g. list, tp Steve 0 80 0, give Steve diamond 5",
  },
  terraria: {
    player: [],
    server: [["save", "Save world", ""], ["dawn", "Dawn", ""], ["noon", "Noon", ""], ["dusk", "Dusk", ""], ["midnight", "Midnight", ""], ["settle", "Settle water", "Settles all liquids"]],
    console: "e.g. playing, time, motd",
  },
};
type Filter = "all" | "people" | "chat" | "warn";

const KIND: Record<PlayerEvent["kind"], { icon: string; label: string }> = {
  join: { icon: "→", label: "joined" },
  leave: { icon: "←", label: "left" },
  chat: { icon: "💬", label: "chat" },
  warn: { icon: "⚠", label: "warning" },
  kick: { icon: "⛔", label: "kicked" },
  ban: { icon: "🚫", label: "banned" },
};

/** Who's online, kick/ban/whitelist, activity & chat history, cheat warnings. */
export function PlayersView({ service, onOpenUrl }: { service: Service; onOpenUrl: (u: string) => void }) {
  const game = service.id;
  const [snap, setSnap] = useState<PlayersSnapshot | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [asking, setAsking] = useState<{ action: string; id: string; name: string } | null>(null);
  const [reason, setReason] = useState("");
  const [filter, setFilter] = useState<Filter>("all");
  const [search, setSearch] = useState("");
  const [wlName, setWlName] = useState("");
  const [message, setMessage] = useState("");
  const [command, setCommand] = useState("");
  const [consoleReply, setConsoleReply] = useState<string | null>(null);

  const load = useCallback(async () => {
    try {
      setSnap(await api.playersSnapshot(game));
      setError(null);
    } catch (e) {
      setError(errorText(e));
    }
  }, [game]);

  useEffect(() => {
    load();
    const t = setInterval(() => !document.hidden && load(), POLL_MS);
    return () => clearInterval(t);
  }, [load]);

  async function act(action: string, id: string, name: string, why = "") {
    setBusy(`${action}:${id}`);
    setAsking(null);
    setReason("");
    setError(null);
    try {
      setNotice(await api.playersAction(game, action, id, name, why));
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(null);
      load();
    }
  }

  async function tool(t: string, id = "", name = "", text = "") {
    setBusy(`${t}:${id}`);
    setError(null);
    setNotice(null);
    try {
      const reply = await api.playersTool(game, t, id, name, text);
      if (t === "console") setConsoleReply(reply);
      else setNotice(reply);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(null);
    }
  }

  const can = (a: string) => snap?.actions.includes(a) ?? false;
  const warnings = useMemo(() => snap?.events.filter((e) => e.kind === "warn" || e.kind === "kick" || e.kind === "ban") ?? [], [snap]);
  const shown = useMemo(() => {
    const q = search.trim().toLowerCase();
    return (snap?.events ?? []).filter((e) => {
      if (filter === "people" && e.kind !== "join" && e.kind !== "leave") return false;
      if (filter === "chat" && e.kind !== "chat") return false;
      if (filter === "warn" && !["warn", "kick", "ban"].includes(e.kind)) return false;
      return !q || e.player.toLowerCase().includes(q) || e.text.toLowerCase().includes(q);
    });
  }, [snap, filter, search]);

  const profile = (p: Player) =>
    game === "rust" && /^\d{17}$/.test(p.id) ? () => onOpenUrl(`https://steamcommunity.com/profiles/${p.id}`) : undefined;

  return (
    <BlockedIpsProvider>
    <div className="maint players">
      {snap?.notes.map((n) => <div key={n} className="restart-banner"><span>{n}</span></div>)}
      {error && <div className="logs-error">{error}</div>}
      {notice && !error && <div className="notice" onClick={() => setNotice(null)}>✓ {notice}</div>}
      {snap === null && !error && <p className="subtle">Loading players…</p>}

      {snap && (
        <>
          {/* ---- Online now ---- */}
          <h3 className="maint-heading">Online now <span className="subtle">({snap.online.length})</span></h3>
          {snap.online.length === 0 ? (
            <p className="subtle">Nobody's online.</p>
          ) : (
            <ul className="mod-list">
              {snap.online.map((p) => {
                const open = profile(p);
                const sus = (p.violation ?? 0) > 0;
                return (
                  <li key={p.id} className={`mod-row ${sus ? "suspicious" : ""}`}>
                    <div className={`mod-icon placeholder ${sus ? "sus" : ""}`}>{sus ? <TriangleAlert size={16} /> : <User size={16} />}</div>
                    <div className="mod-name">
                      <strong>
                        {open ? <a href="#" onClick={(e) => { e.preventDefault(); open(); }}>{p.name}</a> : p.name}
                      </strong>
                      <span className="subtle small">
                        {[
                          p.connectedSecs != null && `on for ${duration(p.connectedSecs)}`,
                          p.ping != null && `ping ${p.ping} ms`,
                          p.address,
                          p.violation != null && (sus ? `anti-hack level ${p.violation.toFixed(1)}` : "anti-hack clean"),
                        ].filter(Boolean).join(" · ") || " "}
                      </span>
                    </div>
                    <BlockIpButton ip={p.address} note={`${p.name} (${service.name})`} />
                    <PlayerTools tools={TOOLS[game]?.player ?? []} p={p} busy={busy} onTool={(t) => tool(t, p.id, p.name)} />
                    <PlayerActions p={p} can={can} busy={busy} onAsk={(action) => setAsking({ action, id: p.id, name: p.name })} />
                  </li>
                );
              })}
            </ul>
          )}

          {asking && (
            <form
              className="ask-reason"
              onSubmit={(e) => {
                e.preventDefault();
                act(asking.action, asking.id, asking.name, reason);
              }}
            >
              <strong>{asking.action === "ban" ? "Ban" : "Kick"} {asking.name}?</strong>
              <input className="search" autoFocus placeholder="Reason (optional, shown to them)" value={reason} onChange={(e) => setReason(e.target.value)} />
              <button className="btn danger small" type="submit">{asking.action === "ban" ? "Ban" : "Kick"}</button>
              <button className="btn ghost small" type="button" onClick={() => setAsking(null)}>Cancel</button>
            </form>
          )}

          {/* ---- Admin tools ---- */}
          {TOOLS[game] && (
            <section className="admin-tools">
              <h3 className="maint-heading">Admin tools</h3>
              <form className="install-row" onSubmit={(e) => { e.preventDefault(); if (message.trim()) { tool("say", "", "", message); setMessage(""); } }}>
                <input className="search wide" placeholder="Message to everyone on the server…" maxLength={200} value={message} onChange={(e) => setMessage(e.target.value)} />
                <button className="btn play" type="submit" disabled={!message.trim() || !!busy}>Send</button>
              </form>
              <div className="admin-buttons">
                {TOOLS[game].server.map(([t, label, hint]) => (
                  <button key={t} className="btn ghost small" title={hint || label} disabled={!!busy} onClick={() => tool(t)}>
                    {busy === `${t}:` ? <span className="spinner" /> : label}
                  </button>
                ))}
                {TOOLS[game].difficulty && (
                  <select className="search small-select" value="" disabled={!!busy} onChange={(e) => e.target.value && tool("difficulty", "", "", e.target.value)} aria-label="Difficulty">
                    <option value="">Difficulty…</option>
                    {["peaceful", "easy", "normal", "hard"].map((d) => <option key={d} value={d}>{d[0].toUpperCase() + d.slice(1)}</option>)}
                  </select>
                )}
              </div>
              <form className="install-row" onSubmit={(e) => { e.preventDefault(); if (command.trim()) tool("console", "", "", command); }}>
                <input className="search wide mono" placeholder={`Any server command (${TOOLS[game].console})`} maxLength={200} value={command} onChange={(e) => setCommand(e.target.value)} />
                <button className="btn" type="submit" disabled={!command.trim() || !!busy}>{busy === "console:" ? <span className="spinner" /> : "Run"}</button>
              </form>
              {consoleReply !== null && <pre className="console-reply" onClick={() => setConsoleReply(null)} title="Click to hide">{consoleReply}</pre>}
            </section>
          )}

          {/* ---- History: IPs, sessions, playtime ---- */}
          <PlayerHistory game={game} onOpenUrl={onOpenUrl} />

          {/* ---- Cheat warnings ---- */}
          <h3 className="maint-heading">
            Warnings <span className={`subtle ${warnings.length ? "fail-text" : ""}`}>({warnings.length})</span>
          </h3>
          {warnings.length === 0 ? (
            <p className="subtle">No warnings since the server started.</p>
          ) : (
            <ul className="events compact">
              {warnings.slice(0, 8).map((e, i) => <EventRow key={i} e={e} />)}
              {warnings.length > 8 && (
                <li className="subtle small">
                  …and {warnings.length - 8} more. <a href="#" onClick={(ev) => { ev.preventDefault(); setFilter("warn"); }}>Show all</a>
                </li>
              )}
            </ul>
          )}

          {/* ---- Activity & chat ---- */}
          <div className="add-head">
            <h3 className="maint-heading">Activity &amp; chat</h3>
            <div className="chips">
              {(["all", "people", "chat", "warn"] as Filter[]).map((f) => (
                <button key={f} className={`chip-btn ${filter === f ? "active" : ""}`} onClick={() => setFilter(f)}>
                  {{ all: "All", people: "Joins & leaves", chat: "Chat", warn: "Warnings" }[f]}
                </button>
              ))}
            </div>
          </div>
          <input className="search wide" placeholder="Search by player or text…" value={search} onChange={(e) => setSearch(e.target.value)} />
          {shown.length === 0 ? (
            <p className="subtle">Nothing here yet. History covers the time since the server last started.</p>
          ) : (
            <ul className="events">{shown.slice(0, 300).map((e, i) => <EventRow key={i} e={e} />)}</ul>
          )}

          {/* ---- Bans ---- */}
          {(snap.bans.length > 0 || can("unban")) && (
            <>
              <h3 className="maint-heading">Banned <span className="subtle">({snap.bans.length})</span></h3>
              {snap.bans.length === 0 ? (
                <p className="subtle">Nobody's banned.</p>
              ) : (
                <ul className="mod-list">
                  {snap.bans.map((b) => (
                    <li key={b.id} className="mod-row off">
                      <div className="mod-name">
                        <strong>{b.name}</strong>
                        <span className="subtle small">{b.reason ?? "no reason recorded"}{b.id !== b.name ? ` · ${b.id}` : ""}</span>
                      </div>
                      {can("unban") && (
                        <button className="btn ghost small" disabled={!!busy} onClick={() => act("unban", b.id, b.name)}>
                          {busy === `unban:${b.id}` ? <span className="spinner" /> : "Unban"}
                        </button>
                      )}
                    </li>
                  ))}
                </ul>
              )}
            </>
          )}

          {/* ---- Whitelist (Minecraft) ---- */}
          {snap.whitelist && (
            <>
              <h3 className="maint-heading">Whitelist <span className="subtle">({snap.whitelist.length}): only these players can join</span></h3>
              <div className="wl">
                {snap.whitelist.map((n) => (
                  <span key={n} className="wl-name">
                    {n}
                    {can("whitelist_remove") && (
                      <button title={`Remove ${n}`} disabled={!!busy} onClick={() => act("whitelist_remove", n, n)}>×</button>
                    )}
                  </span>
                ))}
              </div>
              {can("whitelist_add") && (
                <form
                  className="install-row"
                  onSubmit={(e) => {
                    e.preventDefault();
                    if (wlName.trim()) {
                      act("whitelist_add", wlName.trim(), wlName.trim());
                      setWlName("");
                    }
                  }}
                >
                  <input className="search wide" placeholder="Minecraft username to allow…" value={wlName} onChange={(e) => setWlName(e.target.value)} />
                  <button className="btn play" type="submit" disabled={!wlName.trim() || !!busy}>+ Add</button>
                </form>
              )}
            </>
          )}
        </>
      )}
      {snap && <BlockedIpsSection />}
    </div>
    </BlockedIpsProvider>
  );
}

/** Per-player admin tools (make admin, game mode…) in a small menu. */
function PlayerTools({ tools, p, busy, onTool }: { tools: [string, string, string][]; p: Player; busy: string | null; onTool: (t: string) => void }) {
  if (!tools.length) return null;
  return (
    <select className="search small-select" value="" disabled={!!busy} onChange={(e) => e.target.value && onTool(e.target.value)} aria-label={`Admin tools for ${p.name}`}>
      <option value="">Admin…</option>
      {tools.map(([t, label, hint]) => <option key={t} value={t} title={hint}>{label}</option>)}
    </select>
  );
}

function PlayerActions({ p, can, busy, onAsk }: { p: Player; can: (a: string) => boolean; busy: string | null; onAsk: (a: string) => void }) {
  if (busy?.endsWith(`:${p.id}`)) return <span className="subtle"><span className="spinner" /> Working…</span>;
  return (
    <>
      {can("kick") && <button className="btn ghost small" disabled={!!busy} onClick={() => onAsk("kick")}>Kick</button>}
      {can("ban") && <button className="btn ghost small danger-text" disabled={!!busy} onClick={() => onAsk("ban")}>Ban</button>}
    </>
  );
}

function EventRow({ e }: { e: PlayerEvent }) {
  const k = KIND[e.kind];
  const d = new Date(e.time.replace(/(\.\d{3})\d+/, "$1"));
  const today = d.toDateString() === new Date().toDateString();
  const when = isNaN(d.getTime())
    ? ""
    : today
      ? d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })
      : d.toLocaleString([], { day: "2-digit", month: "short", hour: "2-digit", minute: "2-digit" });
  return (
    <li className={`event ev-${e.kind}`}>
      <span className="ev-time">{when}</span>
      <span className="ev-icon" title={k.label}>{k.icon}</span>
      <span className="ev-text">
        {e.player && <strong>{e.player}</strong>}{" "}
        {e.kind === "chat" ? e.text : e.kind === "join" || e.kind === "leave" ? k.label : e.text}
      </span>
    </li>
  );
}
