import { useEffect, useState } from "react";
import { api, errorText, copyText } from "./api";
import { hasJoinInfo, joinDefaults } from "./JoinBox";
import type { Service, StatusConfig, StatusInfo, StatusServer } from "./types";

/** Status page settings: which servers to show players, and turning it on/off. */
export function StatusPageSettings({ services, onOpenUrl, brand }: { services: Service[]; onOpenUrl: (u: string) => void; brand: { name: string; icon: string; color: string } }) {
  // Game servers by default; any other server (Jellyfin, a website…) can be listed too.
  const joinable = services.filter((s) => hasJoinInfo(s.id));
  const games = [...joinable, ...services.filter((s) => !hasJoinInfo(s.id) && s.id !== "status")];
  const [info, setInfo] = useState<StatusInfo | null>(null);
  const [cfg, setCfg] = useState<StatusConfig | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);

  useEffect(() => {
    api.statusGet().then((i) => {
      setInfo(i);
      setCfg(
        i.config ?? {
          title: brand.name || "Our game servers",
          showNames: false,
          servers: joinable.map((g) => ({ id: g.id, name: g.name, ...(joinDefaults(g.id) ?? { address: "", how: "" }) })),
        },
      );
    }).catch((e) => setError(errorText(e)));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  if (!cfg || !info) return error ? <div className="logs-error">{error}</div> : <p className="subtle">Loading…</p>;

  const listed = new Set(cfg.servers.map((s) => s.id));
  const toggle = (id: string) => {
    if (listed.has(id)) setCfg({ ...cfg, servers: cfg.servers.filter((s) => s.id !== id) });
    else {
      const g = games.find((x) => x.id === id)!;
      setCfg({ ...cfg, servers: [...cfg.servers, { id, name: g.name, ...(joinDefaults(id) ?? { address: "", how: "" }) }] });
    }
  };
  const chips = (value: string, options: [string, string][], pick: (v: string) => void) => (
    <div className="look-options">
      {options.map(([k, label]) => (
        <button key={k} className={`chip-btn ${value === k ? "active" : ""}`} onClick={() => pick(k)}>{label}</button>
      ))}
    </div>
  );
  const patch = (id: string, p: Partial<StatusServer>) => setCfg({ ...cfg, servers: cfg.servers.map((s) => (s.id === id ? { ...s, ...p } : s)) });

  async function save(enabled: boolean) {
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      setNotice(await api.statusSave(enabled, { ...cfg!, icon: brand.icon, color: brand.color }));
      setInfo(await api.statusGet());
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div>
      {error && <div className="logs-error">{error}</div>}
      {notice && !error && <div className="notice" onClick={() => setNotice(null)}>✓ {notice}</div>}

      <section className={`nightly page-card ${info.enabled ? "on" : ""}`}>
        <div className="nightly-head">
          <strong>Status page</strong> <span className="subtle">{info.enabled ? "live" : "off"}</span>
        </div>
        <div className="nightly-body">
          <p className="small subtle">
            A simple web page for your players: which servers are online, how many are playing, and how to join. Updates every 2 minutes. Player
            counts need <em>player history</em> switched on (Players tab).
          </p>
          {info.enabled && (
            <div className="copy-cmd">
              <code>{info.url}</code>
              <button className="btn small ghost" onClick={async () => { await copyText(info.url).catch(() => {}); setCopied(true); setTimeout(() => setCopied(false), 1500); }}>
                {copied ? "Copied ✓" : "Copy link"}
              </button>
              <button className="btn small ghost" onClick={() => onOpenUrl(info.url)}>Open ↗</button>
            </div>
          )}
          <p className="small subtle">
            The link works at home. For friends elsewhere, share it over Tailscale, or add a playit.gg tunnel for port 8099.
          </p>

          <div className="settings-grid">
            <label className="setting">
              <span className="setting-label">Page title <span className="subtle">(your homelab's icon and colour are used too)</span></span>
              <input className="search" value={cfg.title} onChange={(e) => setCfg({ ...cfg, title: e.target.value })} />
            </label>
            <label className="setting">
              <span className="setting-label">Show who's playing</span>
              <span className="switch">
                <input type="checkbox" checked={cfg.showNames} onChange={() => setCfg({ ...cfg, showNames: !cfg.showNames })} />
                <span className="slider" />
                <span className="switch-label" style={{ width: "auto" }}>{cfg.showNames ? "Names" : "Only the count"}</span>
              </span>
            </label>
          </div>

          <h4 className="nightly-sub">Minecraft</h4>
          <div className="settings-grid">
            {([
              ["showMap", false, "Map", "The world map from the live map (squaremap), with spawn and deaths on it."],
              ["showDeaths", false, "Recent deaths", "Who died, how and where (names and places are hidden unless you show names). Click one to see the spot on the map."],
              ["livePlayers", false, "Where players are now", "Shows online players on the map. Off by default: anyone with the link could find their bases."],
            ] as const).map(([key, def, label, hint]) => {
              const on = cfg[key] ?? def;
              return (
                <label key={key} className="setting">
                  <span className="setting-label">{label} <span className="subtle">({hint})</span></span>
                  <span className="switch">
                    <input type="checkbox" checked={on} onChange={() => setCfg({ ...cfg, [key]: !on })} />
                    <span className="slider" />
                    <span className="switch-label">{on ? "On" : "Off"}</span>
                  </span>
                </label>
              );
            })}
          </div>

          <h4 className="nightly-sub">Look</h4>
          <div className="settings-grid">
            <div className="setting">
              <span className="setting-label">Colours</span>
              {chips(cfg.theme ?? "dark", [["dark", "Dark"], ["light", "Light"], ["midnight", "Midnight"], ["auto", "Match their device"]], (v) => setCfg({ ...cfg, theme: v }))}
            </div>
            <div className="setting">
              <span className="setting-label">Background <span className="subtle">(in your accent colour)</span></span>
              {chips(cfg.background ?? "glow", [["glow", "Glow"], ["gradient", "Gradient"], ["stripes", "Stripes"], ["plain", "Plain"]], (v) => setCfg({ ...cfg, background: v }))}
            </div>
            <div className="setting">
              <span className="setting-label">Layout</span>
              {chips(cfg.layout ?? "list", [["list", "List"], ["grid", "Grid"]], (v) => setCfg({ ...cfg, layout: v }))}
            </div>
            <label className="setting">
              <span className="setting-label">Message at the top <span className="subtle">(optional)</span></span>
              <input className="search" maxLength={200} value={cfg.message ?? ""} placeholder="e.g. New Terraria world on Friday!" onChange={(e) => setCfg({ ...cfg, message: e.target.value })} />
            </label>
          </div>

          <h4 className="nightly-sub">Servers on the page</h4>
          {games.length === 0 && <p className="small subtle">No servers yet.</p>}
          <ul className="status-servers">
            {games.map((g) => {
              const s = cfg.servers.find((x) => x.id === g.id);
              return (
                <li key={g.id} className={s ? "" : "off"}>
                  <label className="start-now">
                    <input type="checkbox" checked={!!s} onChange={() => toggle(g.id)} />
                    <strong>{g.name}</strong>
                  </label>
                  {s && (
                    <div className="status-fields">
                      <input className="search" value={s.name} onChange={(e) => patch(g.id, { name: e.target.value })} placeholder="Name on the page" />
                      <input className="search" value={s.address} onChange={(e) => patch(g.id, { address: e.target.value })} placeholder="Join address" />
                      <input className="search wide" value={s.how} onChange={(e) => patch(g.id, { how: e.target.value })} placeholder="How to join" />
                    </div>
                  )}
                </li>
              );
            })}
          </ul>

          <div className="settings-actions">
            <button className="btn play" disabled={busy} onClick={() => save(true)}>
              {busy ? <><span className="spinner" /> Saving…</> : info.enabled ? "Save changes" : "Turn on the status page"}
            </button>
            {info.enabled && <button className="btn ghost" disabled={busy} onClick={() => save(false)}>Turn off</button>}
          </div>
        </div>
      </section>
    </div>
  );
}
