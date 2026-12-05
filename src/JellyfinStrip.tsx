import { useEffect, useState } from "react";
import { Clapperboard, ExternalLink, Pause, Play } from "lucide-react";
import { api } from "./api";
import type { JfDashboard } from "./types";

interface Props {
  /** Changes when the server list refreshes; used to re-check every couple of minutes. */
  tick: number;
  /** Missing in the web version (no drag-and-drop upload there). */
  onAdd?: () => void;
  onConnect: () => void;
}

const EVERY = 2 * 60 * 1000;

function ago(iso: string | null): string {
  if (!iso) return "";
  const s = (Date.now() - new Date(iso).getTime()) / 1000;
  if (s < 3600) return `${Math.max(1, Math.round(s / 60))} min ago`;
  if (s < 86400) return `${Math.round(s / 3600)} h ago`;
  const d = Math.round(s / 86400);
  return d === 1 ? "yesterday" : d < 30 ? `${d} days ago` : new Date(iso).toLocaleDateString();
}

/** Servers page: what's new in Jellyfin, who's watching, and a quick "add" button. */
export function JellyfinStrip({ tick, onAdd, onConnect }: Props) {
  const [d, setD] = useState<JfDashboard | null>(null);
  const [checkedAt, setCheckedAt] = useState(0);
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    if (Date.now() - checkedAt < EVERY) return;
    setCheckedAt(Date.now());
    api.jfDashboard().then((v) => { setD(v); setFailed(false); }).catch(() => setFailed(true));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [tick]);

  if (failed || !d) return null;
  if (d.needsKey) {
    return (
      <section className="jf-strip compact">
        <Clapperboard size={16} />
        <span><strong>Jellyfin</strong> <span className="subtle small">Connect it to see what's new and who's watching here.</span></span>
        <button className="btn small push-right" onClick={onConnect}>Connect</button>
      </section>
    );
  }

  const open = (path: string) => api.openUrl(`${d.base}${path}`);
  const c = d.counts;
  return (
    <section className="jf-strip">
      <div className="jf-head">
        <strong>Jellyfin</strong>
        {c && <span className="subtle small">{c.movies} films · {c.shows} shows · {c.episodes} episodes</span>}
        {onAdd && <button className="btn small play push-right" onClick={onAdd}><Clapperboard size={14} /> Add films &amp; shows</button>}
        <button className="btn small ghost" onClick={() => open("/web/")}><ExternalLink size={14} /> Open</button>
      </div>

      {(d.watching ?? []).length > 0 && (
        <ul className="jf-watching">
          {d.watching!.map((w, i) => (
            <li key={i}>
              {w.paused ? <Pause size={13} /> : <Play size={13} />}
              <span><strong>{w.user}</strong> {w.paused ? "paused" : "is watching"} <strong>{w.title}</strong>{w.device && <span className="subtle"> on {w.device}</span>}</span>
              {w.percent !== null && <span className="jf-progress"><span style={{ width: `${w.percent}%` }} /></span>}
            </li>
          ))}
        </ul>
      )}

      {(d.recent ?? []).length === 0 ? (
        <p className="subtle small">Nothing in Jellyfin yet. Add some films or shows to see them here.</p>
      ) : (
        <div className="jf-recent">
          {d.recent!.map((r) => (
            <button key={r.id} className="jf-tile" onClick={() => open(`/web/#/details?id=${r.id}`)} title={`Open ${r.title} in Jellyfin`}>
              <Poster src={`${d.base}/Items/${r.id}/Images/Primary?fillHeight=270&quality=85`} title={r.title} />
              <span className="jf-title">{r.title}</span>
              <span className="subtle small">
                {r.kind === "show" ? (r.newEpisodes > 1 ? `${r.newEpisodes} new episodes` : r.detail) : r.detail}
              </span>
              <span className="subtle small">{ago(r.added)}</span>
            </button>
          ))}
        </div>
      )}
    </section>
  );
}

function Poster({ src, title }: { src: string; title: string }) {
  const [broken, setBroken] = useState(false);
  return broken ? (
    <div className="jf-poster empty">{title.slice(0, 1)}</div>
  ) : (
    <img className="jf-poster" src={src} alt="" loading="lazy" onError={() => setBroken(true)} />
  );
}
