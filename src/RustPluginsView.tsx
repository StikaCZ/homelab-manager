import { useEffect, useMemo, useState } from "react";
import { Plug } from "lucide-react";
import { api, errorText } from "./api";
import { bytes } from "./format";
import { compact } from "./modrinth";
import type { RustPlugin, Service } from "./types";

interface Props {
  service: Service;
  onOpenUrl: (url: string) => void;
}

/** The fields we use from uMod's search.json */
interface UmodHit {
  name: string;
  title: string;
  description: string;
  author: string;
  downloads: number;
  icon_url: string | null;
  download_url: string;
  latest_release_version: string;
  url: string;
}

/** Rust (Oxide/uMod) plugin manager. Oxide loads plugins by itself: no restart needed. */
export function RustPluginsView({ service, onOpenUrl }: Props) {
  const [plugins, setPlugins] = useState<RustPlugin[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [working, setWorking] = useState<Record<string, string>>({});
  const [confirmRemove, setConfirmRemove] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const [hits, setHits] = useState<UmodHit[] | null>(null);
  const [total, setTotal] = useState(0);
  const [searchError, setSearchError] = useState<string | null>(null);
  const running = service.state === "running";

  async function load() {
    try {
      setPlugins(await api.rustList());
      setError(null);
    } catch (e) {
      setError(errorText(e));
    }
  }
  useEffect(() => {
    load();
  }, []);

  // Search uMod (debounced).
  useEffect(() => {
    const q = query.trim();
    if (q.length < 2) {
      setHits(null);
      return;
    }
    let stale = false; // an older, slower search mustn't replace newer results
    const t = setTimeout(async () => {
      try {
        const res = JSON.parse(await api.rustSearch(q, 1));
        if (stale) return;
        setHits(res.data ?? []);
        setTotal(res.total ?? 0);
        setSearchError(null);
      } catch (e) {
        if (!stale) setSearchError(`Couldn't search uMod: ${errorText(e)}`);
      }
    }, 450);
    return () => { stale = true; clearTimeout(t); };
  }, [query]);

  useEffect(() => {
    if (!confirmRemove) return;
    const t = setTimeout(() => setConfirmRemove(null), 4000);
    return () => clearTimeout(t);
  }, [confirmRemove]);

  const installed = useMemo(() => new Map((plugins ?? []).map((p) => [p.name, p])), [plugins]);

  async function job(key: string, label: string, work: () => Promise<string | void>) {
    setWorking((w) => ({ ...w, [key]: label }));
    setError(null);
    try {
      const msg = await work();
      if (msg) setNotice(msg);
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

  const live = running ? "Oxide loads it right away." : "It loads when the server next starts.";

  return (
    <div className="maint mods">
      <p className="subtle mods-intro">
        Oxide (uMod) plugins. No restart needed: Oxide loads, updates and unloads plugins by itself while the server runs.
        Settings for each plugin are in <code>oxide/config/&lt;Name&gt;.json</code> on the server.
      </p>
      {error && <div className="logs-error">{error}</div>}
      {notice && !error && <div className="notice" onClick={() => setNotice(null)}>✓ {notice}</div>}

      <h3 className="maint-heading">
        Installed {plugins && <span className="subtle">({plugins.filter((p) => p.enabled).length} on, {plugins.filter((p) => !p.enabled).length} off)</span>}
      </h3>
      {plugins === null && !error && <p className="subtle">Loading…</p>}
      {plugins && plugins.length === 0 && <p className="subtle">No plugins yet. Search below to add some.</p>}
      {plugins && plugins.length > 0 && (
        <ul className="mod-list">
          {plugins.map((p) => {
            const busy = working[p.name];
            const asking = confirmRemove === p.name;
            return (
              <li key={p.name} className={`mod-row ${p.enabled ? "" : "off"}`}>
                <div className="mod-name">
                  <strong>{p.name}</strong>
                  <span className="mono subtle">
                    {p.version ? `v${p.version}` : "version unknown"}
                    {p.author ? ` · by ${p.author}` : ""} · {bytes(p.size)}
                  </span>
                </div>
                {busy ? (
                  <span className="subtle"><span className="spinner" /> {busy}</span>
                ) : (
                  <>
                    <label className="switch" title={p.enabled ? "On" : "Off: kept in plugins-disabled"}>
                      <input
                        type="checkbox"
                        checked={p.enabled}
                        onChange={() =>
                          job(p.name, p.enabled ? "Disabling…" : "Enabling…", async () => {
                            await api.rustSetEnabled(p.name, !p.enabled);
                            return p.enabled ? `${p.name} switched off.` : `${p.name} switched on. ${live}`;
                          })
                        }
                      />
                      <span className="slider" />
                      <span className="switch-label">{p.enabled ? "On" : "Off"}</span>
                    </label>
                    <button
                      className={`btn small ${asking ? "danger" : "ghost"}`}
                      onClick={() =>
                        asking
                          ? (setConfirmRemove(null), job(p.name, "Removing…", async () => {
                              await api.rustRemove(p.name);
                              return `${p.name} removed. Its settings file stays in oxide/config.`;
                            }))
                          : setConfirmRemove(p.name)
                      }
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

      <div className="add-head">
        <h3 className="maint-heading">Add plugins</h3>
        <a href="#" className="small" onClick={(e) => { e.preventDefault(); onOpenUrl("https://umod.org/plugins?categories=rust"); }}>
          Browse uMod ↗
        </a>
      </div>
      <input className="search wide" placeholder="Search uMod for Rust plugins (e.g. kits, remover, chat)…" value={query} onChange={(e) => setQuery(e.target.value)} />
      {searchError && <p className="subtle">{searchError}</p>}
      {hits && hits.length === 0 && <p className="subtle">No Rust plugins found for "{query}".</p>}
      {hits && hits.length > 0 && (
        <>
          {total > hits.length && <p className="subtle small">Showing {hits.length} of {total}. Type more to narrow it down.</p>}
          <div className="hits">
            {hits.map((h) => {
              const have = installed.get(h.name);
              const busy = working[h.name];
              const upToDate = have?.version === h.latest_release_version;
              return (
                <div key={h.name} className="hit">
                  {h.icon_url ? <img className="mod-icon" src={h.icon_url} alt="" loading="lazy" /> : <div className="mod-icon placeholder"><Plug size={16} /></div>}
                  <div className="hit-body">
                    <div className="hit-title">
                      <strong>{h.title}</strong>
                      <span className="subtle"> {h.author ? `by ${h.author} · ` : ""}v{h.latest_release_version} · {compact(h.downloads)} downloads · </span>
                      <a href="#" onClick={(e) => { e.preventDefault(); onOpenUrl(h.url); }}>page ↗</a>
                    </div>
                    <p>{h.description}</p>
                  </div>
                  <button
                    className={`btn small ${have ? "ghost" : "play"}`}
                    disabled={!!busy || (have && upToDate)}
                    onClick={() =>
                      job(h.name, have ? "Updating…" : "Installing…", async () => {
                        const name = await api.rustInstall(h.download_url);
                        return `${have ? "Updated" : "Installed"} ${name}. ${live}`;
                      })
                    }
                  >
                    {busy ? <><span className="spinner" /> {busy}</> : !have ? "+ Install" : upToDate ? "✓ Installed" : `Update to v${h.latest_release_version}`}
                  </button>
                </div>
              );
            })}
          </div>
        </>
      )}
    </div>
  );
}
