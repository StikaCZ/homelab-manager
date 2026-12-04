import { useEffect, useState } from "react";
import { api, errorText } from "./api";
import { hasJoinInfo, joinDefaults } from "./JoinBox";
import type { Service, StatusConfig, StatusInfo, StatusServer } from "./types";

/** Status page settings: which servers to show players, and turning it on/off. */
export function StatusPageSettings({ services, onOpenUrl, brand }: { services: Service[]; onOpenUrl: (u: string) => void; brand: { name: string; icon: string; color: string } }) {
  const games = services.filter((s) => hasJoinInfo(s.id));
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
          servers: games.map((g) => ({ id: g.id, name: g.name, ...(joinDefaults(g.id) ?? { address: "", how: "" }) })),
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
              <button className="btn small ghost" onClick={async () => { await navigator.clipboard.writeText(info.url).catch(() => {}); setCopied(true); setTimeout(() => setCopied(false), 1500); }}>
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

          <h4 className="nightly-sub">Servers on the page</h4>
          {games.length === 0 && <p className="small subtle">No game servers yet.</p>}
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
