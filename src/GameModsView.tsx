import { useEffect, useState } from "react";
import { ExternalLink, Trash2 } from "lucide-react";
import { api, errorText } from "./api";
import { compact } from "./modrinth";
import type { GameModHit, GameMods, Service } from "./types";

interface Props {
  service: Service;
  onRestart: () => void;
  restarting: boolean;
}

const SOURCE: Record<string, string> = { thunderstore: "Thunderstore", workshop: "Steam Workshop", contentdb: "ContentDB" };

/** Mods tab for Valheim (Thunderstore), Don't Starve Together and Project Zomboid (Steam Workshop) and Luanti (ContentDB). */
export function GameModsView({ service, onRestart, restarting }: Props) {
  const [g, setG] = useState<GameMods | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [link, setLink] = useState("");
  const [query, setQuery] = useState("");
  const [hits, setHits] = useState<GameModHit[] | null>(null);
  const [changed, setChanged] = useState(false);
  const [confirm, setConfirm] = useState<string | null>(null);

  async function load() {
    try {
      setG(await api.gameModsList(service.id));
      setError(null);
    } catch (e) {
      setError(errorText(e));
    }
  }
  useEffect(() => {
    load();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [service.id]);

  // Search (ContentDB only), a moment after typing stops.
  useEffect(() => {
    if (!g?.canSearch) return;
    let stale = false; // an older, slower search mustn't replace newer results
    const t = setTimeout(async () => {
      try {
        const r = await api.gameModsSearch(service.id, query);
        if (!stale) setHits(r);
      } catch (e) {
        if (!stale) setError(errorText(e));
      }
    }, query ? 400 : 0);
    return () => { stale = true; clearTimeout(t); };
  }, [query, g?.canSearch, service.id]);

  async function run(key: string, work: () => Promise<string>) {
    setBusy(key);
    setError(null);
    setNotice(null);
    setConfirm(null);
    try {
      setNotice(await work());
      setChanged(true);
      await load();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(null);
    }
  }

  const add = (reference: string) => run(`add:${reference}`, async () => {
    const msg = await api.gameModsAdd(service.id, reference.trim());
    setLink("");
    return msg;
  });

  if (!g) return <div className="maint mods">{error ? <div className="logs-error">{error}</div> : <p className="subtle">Loading mods…</p>}</div>;

  const installed = new Set(g.mods.map((m) => m.url ?? m.id));

  return (
    <div className="maint mods">
      <p className="subtle mods-intro">Mods from {SOURCE[g.source] ?? g.source}. Changes apply when the server restarts.</p>
      {g.notes.map((n) => <p key={n} className="small subtle">{n}</p>)}
      {error && <div className="logs-error">{error}</div>}
      {notice && !error && <div className="notice" onClick={() => setNotice(null)}>✓ {notice}</div>}

      {changed && (
        <div className="restart-banner">
          <span>Mods changed. Restart {service.name} to apply.</span>
          <button className="btn play" onClick={onRestart} disabled={restarting}>
            {restarting ? <><span className="spinner" /> Restarting…</> : "Restart now"}
          </button>
        </div>
      )}

      <h3 className="maint-heading">Installed <span className="subtle">({g.mods.length})</span></h3>
      {g.mods.length === 0 ? (
        <p className="subtle">No mods yet. Add one below.</p>
      ) : (
        <ul className="mod-list">
          {g.mods.map((m) => (
            <li key={m.id} className="mod-row">
              <div className="mod-name">
                <strong>{m.name}</strong>
                <span className="subtle small">{m.version ?? m.id}</span>
              </div>
              <span className="install-row">
                {m.url && <button className="btn ghost small" onClick={() => api.openUrl(m.url!)} title="Open its page"><ExternalLink size={13} /></button>}
                {confirm === m.id ? (
                  <button className="btn small danger" disabled={!!busy} onClick={() => run(`rm:${m.id}`, () => api.gameModsRemove(service.id, m.id))}>Yes, remove</button>
                ) : (
                  <button className="btn ghost small" disabled={!!busy} onClick={() => setConfirm(m.id)} title="Remove">
                    {busy === `rm:${m.id}` ? <span className="spinner" /> : <Trash2 size={13} />}
                  </button>
                )}
              </span>
            </li>
          ))}
        </ul>
      )}

      <div className="add-head">
        <h3 className="maint-heading">Add mods</h3>
        <button className="btn ghost small" onClick={() => api.openUrl(g.browseUrl)}>Browse {SOURCE[g.source] ?? "mods"} <ExternalLink size={13} /></button>
      </div>
      <p className="small subtle">{g.pasteHint}</p>
      <div className="install-row">
        <input className="search wide" value={link} onChange={(e) => setLink(e.target.value)} placeholder="Paste a link here" onKeyDown={(e) => e.key === "Enter" && link.trim() && add(link)} />
        <button className="btn play" disabled={!link.trim() || !!busy} onClick={() => add(link)}>
          {busy?.startsWith("add:") && !hits?.some((h) => busy === `add:${h.reference}`) ? <><span className="spinner" /> Adding…</> : "Add"}
        </button>
      </div>

      {g.canSearch && (
        <>
          <input className="search wide" value={query} onChange={(e) => setQuery(e.target.value)} placeholder={`Search ${SOURCE[g.source]}…`} />
          <div className="hits">
            {(hits ?? []).map((h) => {
              const have = installed.has(`https://content.luanti.org/packages/${h.reference}/`);
              return (
                <div key={h.reference} className="hit">
                  {h.icon ? <img className="mod-icon" src={h.icon} alt="" loading="lazy" /> : <div className="mod-icon placeholder" />}
                  <div className="hit-body">
                    <div className="hit-title">
                      <strong>{h.title}</strong>
                      <span className="subtle"> by {h.author}{h.downloads !== null ? ` · ${compact(h.downloads)} downloads` : ""}</span>
                    </div>
                    <p>{h.description}</p>
                  </div>
                  <button className={`btn small ${have ? "ghost" : "play"}`} disabled={!!busy} onClick={() => add(h.reference)}>
                    {busy === `add:${h.reference}` ? <><span className="spinner" /> Adding…</> : have ? "✓ Installed · Update" : "+ Install"}
                  </button>
                </div>
              );
            })}
            {hits && hits.length === 0 && <p className="subtle">Nothing found{query ? ` for "${query}"` : ""}.</p>}
          </div>
        </>
      )}
    </div>
  );
}
