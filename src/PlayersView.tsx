import { useCallback, useEffect, useMemo, useState } from "react";
import { TriangleAlert, User } from "lucide-react";
import { api, errorText } from "./api";
import { duration } from "./format";
import type { Player, PlayerEvent, PlayersSnapshot, Service } from "./types";
import { PlayerHistory } from "./PlayerHistory";
import { BlockedIpsProvider, BlockedIpsSection, BlockIpButton } from "./BlockedIps";

const POLL_MS = 10000;

/** One admin button. `ask` = it needs a bit of text first (shown as a small input). */
interface Tool {
  t: string;
  label: string;
  hint?: string;
  ask?: string;
  danger?: boolean;
}
interface GameTools {
  /** Per-player actions, in groups. */
  player: [string, Tool[]][];
  /** Server-wide actions, in groups. */
  server: [string, Tool[]][];
  difficulty?: boolean;
  console: string;
}

/** Admin tools per game. Every value is checked again on the server side. */
const TOOLS: Record<string, GameTools> = {
  rust: {
    player: [
      ["Rights", [{ t: "admin", label: "Make admin", hint: "Full admin (owner) rights" }, { t: "unadmin", label: "Remove admin" }, { t: "moderator", label: "Make moderator", hint: "Can kick and ban" }, { t: "unmoderator", label: "Remove moderator" }]],
      ["Help", [{ t: "give", label: "Give item…", ask: "item and amount, e.g. wood 1000" }, { t: "tp_to", label: "Teleport to player…", ask: "other player's name" }]],
    ],
    server: [
      ["Time & weather", [{ t: "day", label: "Day" }, { t: "night", label: "Night" }, { t: "clear_weather", label: "Clear weather" }, { t: "rain", label: "Storm" }, { t: "fog_off", label: "No fog" }]],
      ["Events", [{ t: "airdrop", label: "Airdrop", hint: "Sends a cargo plane with a supply drop" }, { t: "heli", label: "Patrol helicopter" }]],
      ["Server", [{ t: "save", label: "Save world" }, { t: "players", label: "Player list", hint: "Shows the server's status reply" }]],
    ],
    console: "e.g. status, find kick, env.time 9",
  },
  minecraft: {
    player: [
      ["Game mode", [{ t: "survival", label: "Survival" }, { t: "creative", label: "Creative" }, { t: "adventure", label: "Adventure" }, { t: "spectator", label: "Spectator" }]],
      ["Help", [{ t: "heal", label: "Heal" }, { t: "feed", label: "Feed" }, { t: "night_vision", label: "Night vision (10 min)" }, { t: "clear_effects", label: "Clear effects" }, { t: "xp", label: "+10 XP levels" }, { t: "give", label: "Give item…", ask: "item and amount, e.g. diamond 5" }]],
      ["Teleport", [{ t: "tp_to", label: "Send to player…", ask: "other player's name" }, { t: "tp_here", label: "Bring player here…", ask: "player to bring" }, { t: "tp_xyz", label: "Send to coordinates…", ask: "X Y Z, e.g. 100 70 -200" }]],
      ["Rights & fun", [{ t: "op", label: "Make operator", hint: "Can use all commands" }, { t: "deop", label: "Remove operator" }, { t: "smite", label: "Lightning ⚡", hint: "Strikes them with lightning (it hurts)", danger: true }]],
    ],
    server: [
      ["Time", [{ t: "day", label: "Morning" }, { t: "noon", label: "Noon" }, { t: "night", label: "Evening" }, { t: "midnight", label: "Midnight" }]],
      ["Weather", [{ t: "clear_weather", label: "Clear" }, { t: "rain", label: "Rain" }, { t: "thunder", label: "Thunderstorm" }]],
      ["Less lag", [{ t: "clear_items", label: "Remove dropped items", hint: "Deletes every item lying on the ground (in loaded areas)" }, { t: "clear_xp_orbs", label: "Remove XP orbs" }, { t: "tps", label: "Check lag (TPS)" }]],
      ["Server", [{ t: "save", label: "Save world" }, { t: "reload", label: "Reload data packs" }, { t: "whitelist_on", label: "Whitelist on", hint: "Only listed players can join" }, { t: "whitelist_off", label: "Whitelist off", hint: "Anyone can join" }]],
    ],
    difficulty: true,
    console: "e.g. list, tp Steve 0 80 0, give Steve diamond 5",
  },
  terraria: {
    player: [],
    server: [
      ["Time", [{ t: "dawn", label: "Dawn" }, { t: "noon", label: "Noon" }, { t: "dusk", label: "Dusk" }, { t: "midnight", label: "Midnight" }]],
      ["Server", [{ t: "save", label: "Save world" }, { t: "settle", label: "Settle water", hint: "Settles all liquids" }]],
    ],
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
  /** The player whose Manage panel is open. */
  const [managing, setManaging] = useState<string | null>(null);
  /** A tool waiting for its bit of text: key "tool:playerId". */
  const [asked, setAsked] = useState<{ key: string; text: string } | null>(null);

  // Minecraft with a shop mod: everyone's balance (once a minute is plenty).
  const [money, setMoney] = useState<{ currency: string; by: Record<string, number> } | null>(null);
  useEffect(() => {
    if (game !== "minecraft") return;
    let stopped = false;
    const get = () =>
      !document.hidden &&
      api.economyReport(game, 1).then((e) => {
        if (!stopped && e.shopMod) setMoney({ currency: e.currency, by: Object.fromEntries(e.wallets.map((w) => [w.name, w.balance])) });
      }).catch(() => {});
    get();
    const t = setInterval(get, 60_000);
    return () => {
      stopped = true;
      clearInterval(t);
    };
  }, [game]);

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
    let inFlight = false;
    // Terraria's check types into its console, so it's done less often (keeps its log readable).
    const every = game === "terraria" ? 45000 : POLL_MS;
    const t = setInterval(async () => {
      if (document.hidden || inFlight) return;
      inFlight = true;
      try { await load(); } finally { inFlight = false; }
    }, every);
    return () => clearInterval(t);
  }, [load, game]);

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
      if (t === "console" || t === "players" || t === "tps") setConsoleReply(reply);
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
                          money && money.by[p.name] != null && `💰 ${money.currency}${money.by[p.name].toLocaleString()}`,
                          p.connectedSecs != null && `on for ${duration(p.connectedSecs)}`,
                          p.ping != null && `ping ${p.ping} ms`,
                          p.address,
                          p.violation != null && (sus ? `anti-hack level ${p.violation.toFixed(1)}` : "anti-hack clean"),
                        ].filter(Boolean).join(" · ") || " "}
                      </span>
                    </div>
                    {busy?.endsWith(`:${p.id}`) && <span className="subtle"><span className="spinner" /></span>}
                    <button className={`btn small ${managing === p.id ? "play" : "ghost"}`} onClick={() => { setManaging(managing === p.id ? null : p.id); setAsked(null); }}>
                      {managing === p.id ? "Close" : "Manage"}
                    </button>
                    {managing === p.id && (
                      <div className="manage-panel">
                        {(TOOLS[game]?.player ?? []).map(([group, tools]) => (
                          <div key={group} className="tool-group">
                            <span className="tool-group-name">{group}</span>
                            <div className="admin-buttons">
                              {tools.map((x) => (
                                <button key={x.t} className={`btn small ${x.danger ? "ghost danger-text" : "ghost"}`} title={x.hint ?? x.label} disabled={!!busy}
                                  onClick={() => (x.ask ? setAsked({ key: `${x.t}:${p.id}`, text: "" }) : tool(x.t, p.id, p.name))}>
                                  {x.label}
                                </button>
                              ))}
                            </div>
                            {tools.filter((x) => x.ask && asked?.key === `${x.t}:${p.id}`).map((x) => (
                              <form key={x.t} className="install-row" onSubmit={(e) => { e.preventDefault(); if (asked?.text.trim()) { tool(x.t, p.id, p.name, asked.text.trim()); setAsked(null); } }}>
                                <input className="search" autoFocus placeholder={x.ask} maxLength={80} value={asked?.text ?? ""} onChange={(e) => setAsked({ key: `${x.t}:${p.id}`, text: e.target.value })} />
                                <button className="btn play small" type="submit" disabled={!asked?.text.trim() || !!busy}>{x.label.replace("…", "")}</button>
                                <button className="btn ghost small" type="button" onClick={() => setAsked(null)}>Cancel</button>
                              </form>
                            ))}
                          </div>
                        ))}
                        <div className="tool-group">
                          <span className="tool-group-name">Moderation</span>
                          <div className="admin-buttons">
                            {can("kick") && <button className="btn ghost small" disabled={!!busy} onClick={() => setAsking({ action: "kick", id: p.id, name: p.name })}>Kick</button>}
                            {can("ban") && <button className="btn ghost small danger-text" disabled={!!busy} onClick={() => setAsking({ action: "ban", id: p.id, name: p.name })}>Ban</button>}
                            <BlockIpButton ip={p.address} note={`${p.name} (${service.name})`} />
                          </div>
                        </div>
                      </div>
                    )}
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
              {TOOLS[game].server.map(([group, tools]) => (
                <div key={group} className="tool-group">
                  <span className="tool-group-name">{group}</span>
                  <div className="admin-buttons">
                    {tools.map((x) => (
                      <button key={x.t} className="btn ghost small" title={x.hint ?? x.label} disabled={!!busy} onClick={() => tool(x.t)}>
                        {busy === `${x.t}:` ? <span className="spinner" /> : x.label}
                      </button>
                    ))}
                  </div>
                </div>
              ))}
              <div className="admin-buttons">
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
          <details className="settings-group" open>
            <summary><h3 className="maint-heading">Players &amp; hours played</h3></summary>
            <PlayerHistory game={game} onOpenUrl={onOpenUrl} />
          </details>

          {/* ---- Cheat warnings ---- */}
          <details className="settings-group" open={warnings.length > 0}>
          <summary><h3 className="maint-heading">
            Warnings <span className={`subtle ${warnings.length ? "fail-text" : ""}`}>({warnings.length})</span>
          </h3></summary>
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
          </details>

          {/* ---- Activity & chat ---- */}
          <details className="settings-group" open>
          <summary className="add-head">
            <h3 className="maint-heading">Activity &amp; chat</h3>
            <div className="chips">
              {(["all", "people", "chat", "warn"] as Filter[]).map((f) => (
                <button key={f} className={`chip-btn ${filter === f ? "active" : ""}`} onClick={() => setFilter(f)}>
                  {{ all: "All", people: "Joins & leaves", chat: "Chat", warn: "Warnings" }[f]}
                </button>
              ))}
            </div>
          </summary>
          <input className="search wide" placeholder="Search by player or text…" value={search} onChange={(e) => setSearch(e.target.value)} />
          {shown.length === 0 ? (
            <p className="subtle">Nothing here yet. History covers the time since the server last started.</p>
          ) : (
            <ul className="events">{shown.slice(0, 300).map((e, i) => <EventRow key={i} e={e} />)}</ul>
          )}
          </details>

          {/* ---- Bans ---- */}
          {(snap.bans.length > 0 || can("unban")) && (
            <details className="settings-group">
              <summary><h3 className="maint-heading">Banned <span className="subtle">({snap.bans.length})</span></h3></summary>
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
            </details>
          )}

          {/* ---- Whitelist (Minecraft) ---- */}
          {snap.whitelist && (
            <details className="settings-group">
              <summary><h3 className="maint-heading">Whitelist <span className="subtle">({snap.whitelist.length}): only these players can join</span></h3></summary>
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
            </details>
          )}
        </>
      )}
      {snap && <BlockedIpsSection />}
    </div>
    </BlockedIpsProvider>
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
