import { useEffect, useMemo, useRef, useState } from "react";
import { Puzzle } from "lucide-react";
import { api, errorText } from "./api";
import { bytes } from "./format";
import * as modrinth from "./modrinth";
import type { McInfo, McMod, Service } from "./types";

interface Props {
  service: Service;
  onRestart: () => void;
  restarting: boolean;
}

interface Meta {
  projectId: string;
  title: string;
  icon: string | null;
}

/** Minecraft mod manager: installed mods + Modrinth search + .jar upload. */
export function ModsView({ service, onRestart, restarting }: Props) {
  const [info, setInfo] = useState<McInfo | null>(null);
  const [mods, setMods] = useState<McMod[] | null>(null);
  const [meta, setMeta] = useState<Record<string, Meta>>({}); // by sha1
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [changed, setChanged] = useState(false); // needs a restart
  const [working, setWorking] = useState<Record<string, string>>({}); // key -> label
  const [confirmRemove, setConfirmRemove] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const [hits, setHits] = useState<modrinth.Hit[] | null>(null);
  const [searchError, setSearchError] = useState<string | null>(null);
  const fileInput = useRef<HTMLInputElement>(null);
  const wasRestarting = useRef(restarting);

  async function load() {
    try {
      const list = await api.mcListMods();
      setMods(list);
      setError(null);
      identify(list);
    } catch (e) {
      setError(errorText(e));
    }
  }

  // Look up names and icons on Modrinth (jars it doesn't know keep their file name).
  async function identify(list: McMod[]) {
    try {
      const found = await modrinth.identify(list.map((m) => m.sha1));
      const ids = [...new Set(Object.values(found).map((v) => v.project_id))];
      const projs = await modrinth.projects(ids);
      const byId = Object.fromEntries(projs.map((p) => [p.id, p]));
      const next: Record<string, Meta> = {};
      for (const [sha1, v] of Object.entries(found)) {
        const p = byId[v.project_id];
        if (p) next[sha1] = { projectId: p.id, title: p.title, icon: p.icon_url };
      }
      setMeta(next);
    } catch {
      /* offline or Modrinth down: file names are fine */
    }
  }

  useEffect(() => {
    api.mcInfo().then(setInfo);
    load();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // After a restart finishes, changes are live.
  useEffect(() => {
    if (wasRestarting.current && !restarting) setChanged(false);
    wasRestarting.current = restarting;
  }, [restarting]);

  // Search Modrinth (debounced). An empty search shows the most popular mods.
  useEffect(() => {
    if (!info) return;
    const t = setTimeout(async () => {
      try {
        const r = await modrinth.search(query.trim(), info.loader, info.gameVersion);
        setHits(r.hits);
        setSearchError(null);
      } catch (e) {
        setSearchError(`Couldn't reach Modrinth: ${errorText(e)}`);
      }
    }, query ? 400 : 0);
    return () => clearTimeout(t);
  }, [query, info]);

  useEffect(() => {
    if (!confirmRemove) return;
    const t = setTimeout(() => setConfirmRemove(null), 4000);
    return () => clearTimeout(t);
  }, [confirmRemove]);

  /** project id -> installed jar (for "Installed" badges and replacing old versions) */
  const installedByProject = useMemo(() => {
    const out: Record<string, McMod> = {};
    for (const m of mods ?? []) {
      const p = meta[m.sha1]?.projectId;
      if (p) out[p] = m;
    }
    return out;
  }, [mods, meta]);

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

  const toggle = (m: McMod) =>
    job(m.file, m.enabled ? "Disabling…" : "Enabling…", () => api.mcSetEnabled(m.file, !m.enabled));

  const remove = (m: McMod) => job(m.file, "Removing…", () => api.mcRemoveMod(m.file));

  /** Install a project's newest compatible version, plus required dependencies that aren't there yet. */
  const install = (hit: modrinth.Hit) =>
    job(hit.project_id, "Installing…", async () => {
      if (!info) return;
      const done: string[] = [];
      const seen = new Set<string>();
      const installOne = async (projectId: string, depth: number): Promise<void> => {
        if (seen.has(projectId) || depth > 3) return;
        seen.add(projectId);
        const v = await modrinth.latestVersion(projectId, info.loader, info.gameVersion);
        if (!v) throw `${projectId === hit.project_id ? hit.title : "A required mod"} has no version for ${info.loader} ${info.gameVersion}.`;
        const f = modrinth.primaryFile(v);
        if (!f) throw `No downloadable file for ${hit.title}.`;
        const old = installedByProject[projectId];
        if (!old || old.file !== f.filename) {
          await api.mcInstallUrl(f.url, f.filename, f.hashes.sha512);
          if (old && old.file !== f.filename) await api.mcRemoveMod(old.file); // replaced an older version
          done.push(f.filename);
        }
        for (const d of v.dependencies) {
          if (d.dependency_type === "required" && d.project_id && !installedByProject[d.project_id]) {
            await installOne(d.project_id, depth + 1);
          }
        }
      };
      await installOne(hit.project_id, 0);
      return done.length === 0
        ? `${hit.title} is already installed and up to date.`
        : `Installed ${done.join(", ")}.`;
    });

  const upload = (file: File) =>
    job("upload", "Uploading…", async () => {
      await api.mcUploadMod(file);
      return `Uploaded ${file.name}.`;
    });

  const enabledCount = mods?.filter((m) => m.enabled).length ?? 0;

  return (
    <div className="maint mods">
      <p className="subtle mods-intro">
        {info ? `Minecraft ${info.gameVersion} · ${info.loader === "neoforge" ? "NeoForge" : info.loader}. ` : ""}
        Changes apply when the server restarts. Players need the same mods in their own game.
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
      {notice && !error && (
        <div className="notice" onClick={() => setNotice(null)}>✓ {notice}</div>
      )}

      <h3 className="maint-heading">
        Installed {mods && <span className="subtle">({enabledCount} on, {mods.length - enabledCount} off)</span>}
      </h3>
      {mods === null && !error && <p className="subtle">Loading…</p>}
      {mods && mods.length === 0 && <p className="subtle">No mods installed.</p>}
      {mods && mods.length > 0 && (
        <ul className="mod-list">
          {mods.map((m) => {
            const md = meta[m.sha1];
            const busy = working[m.file];
            const asking = confirmRemove === m.file;
            return (
              <li key={m.file} className={`mod-row ${m.enabled ? "" : "off"}`}>
                <ModIcon src={md?.icon} />
                <div className="mod-name">
                  <strong>{md?.title ?? prettyName(m.file)}</strong>
                  <span className="mono subtle">{m.file} · {bytes(m.size)}</span>
                </div>
                {busy ? (
                  <span className="subtle"><span className="spinner" /> {busy}</span>
                ) : (
                  <>
                    <label className="switch" title={m.enabled ? "On: loads at next start" : "Off: kept in mods-disabled"}>
                      <input type="checkbox" checked={m.enabled} onChange={() => toggle(m)} />
                      <span className="slider" />
                      <span className="switch-label">{m.enabled ? "On" : "Off"}</span>
                    </label>
                    <button
                      className={`btn small ${asking ? "danger" : "ghost"}`}
                      onClick={() => (asking ? (setConfirmRemove(null), remove(m)) : setConfirmRemove(m.file))}
                      title="Delete this mod from the server"
                    >
                      {asking ? "Really delete?" : "Remove"}
                    </button>
                  </>
                )}
              </li>
            );
          })}
        </ul>
      )}

      <div className="add-head">
        <h3 className="maint-heading">Add mods</h3>
        <button className="btn ghost small" onClick={() => fileInput.current?.click()} disabled={!!working.upload}>
          {working.upload ? <><span className="spinner" /> Uploading…</> : "Upload .jar from this PC"}
        </button>
        <input
          ref={fileInput}
          type="file"
          accept=".jar"
          hidden
          onChange={(e) => {
            const f = e.target.files?.[0];
            if (f) upload(f);
            e.target.value = "";
          }}
        />
      </div>
      <input
        className="search wide"
        placeholder={`Search Modrinth for ${info ? `${info.loader} ${info.gameVersion}` : ""} mods…`}
        value={query}
        onChange={(e) => setQuery(e.target.value)}
      />
      {searchError && <p className="subtle">{searchError}</p>}
      {hits && hits.length === 0 && <p className="subtle">No compatible mods found for "{query}".</p>}
      {hits && hits.length > 0 && (
        <div className="hits">
          {hits.map((h) => {
            const installed = installedByProject[h.project_id];
            const busy = working[h.project_id];
            return (
              <div key={h.project_id} className="hit">
                <ModIcon src={h.icon_url} />
                <div className="hit-body">
                  <div className="hit-title">
                    <strong>{h.title}</strong>
                    <span className="subtle"> by {h.author} · {modrinth.compact(h.downloads)} downloads</span>
                  </div>
                  <p>{h.description}</p>
                </div>
                <button
                  className={`btn small ${installed ? "ghost" : "play"}`}
                  disabled={!!busy || !info}
                  onClick={() => install(h)}
                  title={installed ? "Installed: click to update it to the newest version" : "Install the newest compatible version, plus anything it needs"}
                >
                  {busy ? <><span className="spinner" /> {busy}</> : installed ? "✓ Installed · Update" : "+ Install"}
                </button>
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}

function ModIcon({ src }: { src?: string | null }) {
  return src ? <img className="mod-icon" src={src} alt="" loading="lazy" /> : <div className="mod-icon placeholder"><Puzzle size={16} /></div>;
}

/** "create-1.21.1-6.0.10.jar" -> "create" (best effort for jars Modrinth doesn't know). */
function prettyName(file: string): string {
  return file.replace(/\.jar$/, "").split(/[-_]\d/)[0].replace(/[-_](neoforge|forge|fabric)$/i, "");
}
