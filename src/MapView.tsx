import { useEffect, useState } from "react";
import { ExternalLink, Map as MapIcon } from "lucide-react";
import { api, copyText, errorText } from "./api";
import type { GameMap, Service } from "./types";

/** Map tab: the world's seed and a seed map (Minecraft), the map picture (Rust), world info (Terraria). */
export function MapView({ service }: { service: Service }) {
  const [m, setM] = useState<GameMap | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);
  const [big, setBig] = useState(false);

  useEffect(() => {
    setM(null);
    let stop = false;
    let timer: ReturnType<typeof setTimeout>;
    const load = () =>
      api.gameMap(service.id).then((v) => {
        if (stop) return;
        setM(v);
        if (v.drawing) timer = setTimeout(load, 3000); // the server is drawing it: check again
      }).catch((e) => !stop && setError(errorText(e)));
    load();
    return () => {
      stop = true;
      clearTimeout(timer);
    };
  }, [service.id]);

  if (error) return <div className="maint"><div className="logs-error">{error}</div></div>;
  if (!m) return <div className="maint"><p className="subtle"><span className="spinner" /> Looking at the world…</p></div>;

  const facts: [string, string | null][] = [["World", m.world], ["Seed", m.seed], ["Size", m.size], ["Version", m.version]];
  return (
    <div className="maint map-view">
      {m.image ? (
        <button className="map-picture" onClick={() => (m.image!.startsWith("data:") ? setBig(true) : api.openUrl(m.image!))} title="Show it big">
          <img src={m.image} alt={`${service.name} map`} />
        </button>
      ) : (
        <div className="map-placeholder">{m.drawing ? <><span className="spinner" /> Drawing the map…</> : <MapIcon size={40} />}</div>
      )}
      {big && m.image && (
        <div className="map-big" onClick={() => setBig(false)} role="dialog" aria-label="Map">
          <img src={m.image} alt={`${service.name} map`} />
          <span className="small">Click anywhere to close. Scroll sideways to look around.</span>
        </div>
      )}
      <dl className="map-facts">
        {facts.filter(([, v]) => v).map(([k, v]) => (
          <div key={k}>
            <dt>{k}</dt>
            <dd>
              <code>{v}</code>
              {k === "Seed" && (
                <button className="btn small ghost" onClick={async () => { await copyText(v!); setCopied(true); setTimeout(() => setCopied(false), 1500); }}>
                  {copied ? "Copied ✓" : "Copy"}
                </button>
              )}
            </dd>
          </div>
        ))}
      </dl>
      {m.links.length > 0 && (
        <div className="settings-actions">
          {m.links.map((l, i) => (
            <button key={l.url} className={`btn ${i === 0 ? "play" : "ghost"}`} onClick={() => api.openUrl(l.url)}>
              {l.label} <ExternalLink size={13} />
            </button>
          ))}
        </div>
      )}
      {m.note && <p className="small subtle">{m.note}</p>}
    </div>
  );
}
