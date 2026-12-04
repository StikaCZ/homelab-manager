import { useEffect, useRef, useState } from "react";
import { Puzzle } from "lucide-react";
import { api, errorText } from "./api";
import { bytes } from "./format";
import { compact } from "./modrinth";
import type { Service, TmodMod, WorkshopItem } from "./types";

interface Props {
  service: Service;
  onRestart: () => void;
  restarting: boolean;
  onOpenUrl: (url: string) => void;
}

const WORKSHOP = "https://steamcommunity.com/sharedfiles/filedetails/?id=";
const BROWSE = "https://steamcommunity.com/app/1281930/workshop/";

/** Terraria (tModLoader) mod manager: Steam Workshop mods + enabled.json. */
export function TmodView({ service, onRestart, restarting, onOpenUrl }: Props) {
  const [mods, setMods] = useState<TmodMod[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [changed, setChanged] = useState(false);
  const [working, setWorking] = useState<Record<string, string>>({});
  const [confirmRemove, setConfirmRemove] = useState<string | null>(null);
  const [link, setLink] = useState("");
  const [info, setInfo] = useState<Record<string, WorkshopItem>>({});
  const [query, setQuery] = useState("");
  const [hits, setHits] = useState<WorkshopItem[] | null>(null);
  const [searchError, setSearchError] = useState<string | null>(null);
  const [searching, setSearching] = useState(false);
  const wasRestarting = useRef(restarting);

  async function load() {
    try {
      const list = await api.tmList();
      setMods(list);
      setError(null);
      // Pictures and real names from the Workshop; the list works without them.
      const missing = list.map((m) => m.workshopId).filter((id): id is string => !!id && !info[id]);
      if (missing.length) {
        api.tmWorkshopInfo(missing)
          .then((items) => setInfo((old) => ({ ...old, ...Object.fromEntries(items.map((i) => [i.id, i])) })))
          .catch(() => {});
      }
    } catch (e) {
      setError(errorText(e));
    }
  }

  useEffect(() => {
    load();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // Search the Workshop as you type (empty box = popular this week).
  useEffect(() => {
    let stale = false;
    setSearching(true);
    const t = setTimeout(async () => {
      try {
        const r = await api.tmSearch(query);
        if (!stale) { setHits(r); setSearchError(null); }
      } catch (e) {
        if (!stale) setSearchError(errorText(e));
      } finally {
        if (!stale) setSearching(false);
      }
    }, query ? 450 : 0);
    return () => { stale = true; clearTimeout(t); };
  }, [query]);

  useEffect(() => {
    if (wasRestarting.current && !restarting) setChanged(false);
    wasRestarting.current = restarting;
  }, [restarting]);

  useEffect(() => {
    if (!confirmRemove) return;
    const t = setTimeout(() => setConfirmRemove(null), 4000);
    return () => clearTimeout(t);
  }, [confirmRemove]);

  async function job(key: string, label: string, work: () => Promise<string | void>) {
    setWorking((w) => ({ ...w, [key]: label }));
    setError(null);
    try {
      const msg = await work();
      if (msg) setNotice(msg);
      setChanged(true);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setWorking((w) => {
        const n = { ...w };
        delete n[key];
        return n;
      });
      await load();
    }
  }

  const toggle = (m: TmodMod) =>
    job(m.name, m.enabled ? "Disabling…" : "Enabling…", () => api.tmSetEnabled(m.name, !m.enabled));

  const remove = (m: TmodMod) =>
    m.workshopId
      ? job(m.name, "Removing…", () => api.tmRemove(m.workshopId!))
      : job(m.name, "Disabling…", () => api.tmSetEnabled(m.name, false));

  const install = () =>
    job("install", "Downloading from Steam…", async () => {
      const name = await api.tmInstall(link);
      setLink("");
      return `Installed and switched on ${name}.`;
    });

  const installHit = (h: WorkshopItem) =>
    job(h.id, "Downloading…", async () => {
      const names = await api.tmInstall(h.id);
      return `Installed and switched on ${names}.`;
    });

  const updateAll = () =>
    job("update", "Checking Steam for updates…", async () => {
      await api.tmUpdateAll();
      return "All mods are up to date with the Steam Workshop.";
    });

  const installedIds = new Set((mods ?? []).map((m) => m.workshopId).filter(Boolean));
  const on = mods?.filter((m) => m.enabled).length ?? 0;
  const total = mods?.reduce((t, m) => t + m.size, 0) ?? 0;

  return (
    <div className="maint mods">
      <p className="subtle mods-intro">
        tModLoader · Steam Workshop mods. Changes apply when the server restarts. Players get the mods automatically when they join.
      </p>

      {changed && (
        <div className="restart-banner">
          <span>Mods changed. Restart {service.name} to apply.</span>
          <button className="btn play" onClick={onRestart} disabled={restarting}>
            {restarting ? <><span className="spinner" /> Restarting…</> : "Restart now"}
          </button>
        </div>
      )}
      {error && <div className="logs-error">{error}</div>}
      {notice && !error && <div className="notice" onClick={() => setNotice(null)}>✓ {notice}</div>}

      <div className="add-head">
        <h3 className="maint-heading">
          Installed {mods && <span className="subtle">({on} on, {mods.length - on} off · {bytes(total)})</span>}
        </h3>
        <button className="btn ghost small" onClick={updateAll} disabled={!!working.update || !mods?.length}>
          {working.update ? <><span className="spinner" /> {working.update}</> : "Update all mods"}
        </button>
      </div>
      {mods === null && !error && <p className="subtle">Loading…</p>}
      {mods && mods.length === 0 && <p className="subtle">No mods installed.</p>}
      {mods && mods.length > 0 && (
        <ul className="mod-list">
          {mods.map((m) => {
            const busy = working[m.name];
            const asking = confirmRemove === m.name;
            return (
              <li key={m.name} className={`mod-row ${m.enabled ? "" : "off"}`}>
                <ModIcon src={m.workshopId ? info[m.workshopId]?.image : null} />
                <div className="mod-name">
                  <strong>{(m.workshopId && info[m.workshopId]?.title) || spaced(m.name)}</strong>
                  <span className="mono subtle">
                    {m.workshopId ? (
                      <a href="#" onClick={(e) => { e.preventDefault(); onOpenUrl(WORKSHOP + m.workshopId); }}>
                        Workshop {m.workshopId}
                      </a>
                    ) : (
                      <span className="warn-text">enabled but not downloaded</span>
                    )}
                    {m.size > 0 && ` · ${bytes(m.size)}`}
                  </span>
                </div>
                {busy ? (
                  <span className="subtle"><span className="spinner" /> {busy}</span>
                ) : (
                  <>
                    <label className="switch" title={m.enabled ? "On: loads at next start" : "Off: stays downloaded"}>
                      <input type="checkbox" checked={m.enabled} onChange={() => toggle(m)} />
                      <span className="slider" />
                      <span className="switch-label">{m.enabled ? "On" : "Off"}</span>
                    </label>
                    <button
                      className={`btn small ${asking ? "danger" : "ghost"}`}
                      onClick={() => (asking ? (setConfirmRemove(null), remove(m)) : setConfirmRemove(m.name))}
                      title={m.workshopId ? "Switch off and delete the download" : "Remove from the enabled list"}
                    >
                      {asking ? "Really remove?" : "Remove"}
                    </button>
                  </>
                )}
              </li>
            );
          })}
        </ul>
      )}

      <h3 className="maint-heading">Add a mod</h3>
      <input
        className="search wide"
        placeholder="Search the Steam Workshop, e.g. calamity, magic storage, thorium…"
        value={query}
        onChange={(e) => setQuery(e.target.value)}
      />
      <p className="subtle small">
        {query ? (searching ? <><span className="spinner" /> Searching…</> : null) : "Popular this week."}{" "}
        Mods it needs (like Calamity for Infernum) are installed with it.
      </p>
      {searchError && <p className="subtle">Couldn't search the Workshop: {searchError}</p>}
      {hits && hits.length === 0 && !searching && <p className="subtle">Nothing found for "{query}".</p>}
      {hits && hits.length > 0 && (
        <div className="hits">
          {hits.map((h) => {
            const installed = installedIds.has(h.id);
            const busy = working[h.id];
            return (
              <div key={h.id} className="hit">
                <ModIcon src={h.image} />
                <div className="hit-body">
                  <div className="hit-title">
                    <a href="#" onClick={(e) => { e.preventDefault(); onOpenUrl(WORKSHOP + h.id); }}><strong>{h.title}</strong></a>
                    <span className="subtle"> · {compact(h.subscriptions)} subscribers{h.size > 0 ? ` · ${bytes(h.size)}` : ""}</span>
                  </div>
                  {h.description && <p>{h.description}</p>}
                </div>
                <button
                  className={`btn small ${installed ? "ghost" : "play"}`}
                  disabled={!!busy || installed}
                  onClick={() => installHit(h)}
                >
                  {busy ? <><span className="spinner" /> {busy}</> : installed ? "Installed" : "+ Install"}
                </button>
              </div>
            );
          })}
        </div>
      )}

      <details className="paste-link">
        <summary className="subtle small">Have a link instead?</summary>
        <p className="subtle small">
          Paste a link from the{" "}
          <a href="#" onClick={(e) => { e.preventDefault(); onOpenUrl(BROWSE); }}>tModLoader Steam Workshop ↗</a>, or just the ID.
        </p>
        <form
          className="install-row"
          onSubmit={(e) => {
            e.preventDefault();
            if (link.trim()) install();
          }}
        >
          <input
            className="search wide"
            placeholder="https://steamcommunity.com/sharedfiles/filedetails/?id=…  or just the ID"
            value={link}
            onChange={(e) => setLink(e.target.value)}
            disabled={!!working.install}
          />
          <button className="btn play" type="submit" disabled={!!working.install || !link.trim()}>
            {working.install ? <><span className="spinner" /> {working.install}</> : "+ Install"}
          </button>
        </form>
      </details>
    </div>
  );
}

/** "CalamityModMusic" -> "Calamity Mod Music" */
function spaced(name: string): string {
  return name.replace(/([a-z])([A-Z])/g, "$1 $2").replace(/_/g, " ");
}

function ModIcon({ src }: { src?: string | null }) {
  return src ? <img className="mod-icon" src={src} alt="" loading="lazy" /> : <div className="mod-icon placeholder"><Puzzle size={16} /></div>;
}
