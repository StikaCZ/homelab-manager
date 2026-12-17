import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { Gauge, Package, Puzzle } from "lucide-react";
import { api, errorText } from "./api";
import { bytes } from "./format";
import * as modrinth from "./modrinth";
import { buildModpack, packBytes, type Modpack, type PackKind } from "./modpack";
import { addresses } from "./appSettings";
import { joinLanPort } from "./JoinBox";
import { ModConfigEditor } from "./ModConfigEditor";
import type { McInfo, McMod, OldMods, Service } from "./types";

interface Props {
  service: Service;
  onRestart: () => void;
  restarting: boolean;
}

interface Meta {
  projectId: string;
  slug: string;
  title: string;
  icon: string | null;
  /** Projects this installed version says it doesn't work with. */
  incompatible: string[];
}

/** Pairs that broke a real server, though Modrinth doesn't list them. By slug. */
const KNOWN_CLASHES: { a: string; b: string; why: string; version?: RegExp }[] = [
  { a: "justenoughbreeding", b: "naturalist", why: "they crash the server together when it starts" },
  { a: "tectonic", b: "terralith", version: /beta|alpha/i, why: "Tectonic betas don't work with Terralith (use a normal Tectonic release)" },
];

/** A warning before installing something that may break the server. */
interface Clash {
  hit: modrinth.Hit;
  reasons: string[];
}

const LOADER_NAME: Record<string, string> = { neoforge: "NeoForge", forge: "Forge", fabric: "Fabric", quilt: "Quilt", paper: "Paper", vanilla: "Vanilla" };

/** Mod manager for any Minecraft server (mods, or plugins on Paper): installed + Modrinth search + .jar upload. */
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
  const [total, setTotal] = useState(0);
  const [category, setCategory] = useState("");
  const [sort, setSort] = useState<modrinth.Sort | "">("");
  const [loadingMore, setLoadingMore] = useState(false);
  const [oldMods, setOldMods] = useState<OldMods[]>([]);
  const [searchError, setSearchError] = useState<string | null>(null);
  const fileInput = useRef<HTMLInputElement>(null);
  const [pack, setPack] = useState<Modpack | null>(null);
  const [clash, setClash] = useState<Clash | null>(null);
  const [packName, setPackName] = useState(() => localStorage.getItem("hm-modpack-name") ?? "");
  const [packSettings, setPackSettings] = useState(() => localStorage.getItem("hm-modpack-settings") !== "off");
  const [packServers, setPackServers] = useState(() => localStorage.getItem("hm-modpack-servers") !== "off");
  const wasRestarting = useRef(restarting);

  async function load() {
    try {
      const list = await api.mcListMods(service.id);
      setMods(list);
      setError(null);
      identify(list);
      api.mcOldMods(service.id).then(setOldMods).catch(() => setOldMods([]));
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
        if (p) next[sha1] = { projectId: p.id, slug: p.slug, title: p.title, icon: p.icon_url, incompatible: v.dependencies.filter((d) => d.dependency_type === "incompatible" && d.project_id).map((d) => d.project_id!) };
      }
      setMeta(next);
    } catch {
      /* offline or Modrinth down: file names are fine */
    }
  }

  useEffect(() => {
    api.mcInfo(service.id).then(setInfo).catch((e) => setError(errorText(e)));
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
    let stale = false; // an older, slower search mustn't replace newer results
    const t = setTimeout(async () => {
      try {
        const r = await modrinth.search(query.trim(), info.loader, info.gameVersion, { category, sort: sort || undefined });
        if (stale) return;
        setHits(r.hits);
        setTotal(r.total_hits);
        setSearchError(null);
      } catch (e) {
        if (!stale) setSearchError(`Couldn't reach Modrinth: ${errorText(e)}`);
      }
    }, query ? 400 : 0);
    return () => { stale = true; clearTimeout(t); };
  }, [query, info, category, sort]);

  /** A .mrpack players import in the Modrinth App or Prism Launcher to get a matching game.
   *  Step 1 works out what's in it and shows the list; step 2 saves it under your name. */
  async function makeModpack(kind: PackKind) {
    if (!info || !mods) return;
    setWorking((w) => ({ ...w, modpack: kind }));
    setError(null);
    setNotice(null);
    try {
      setPack(await buildModpack(mods, info, kind));
    } catch (e) {
      setError(`Couldn't make the modpack: ${errorText(e)}`);
    } finally {
      setWorking((w) => {
        const n = { ...w };
        delete n.modpack;
        return n;
      });
    }
  }

  /** Addresses that go into the players' Multiplayer list: the internet one (playit.gg) and the home one. */
  const joinServers = useMemo(() => {
    const label = packName.trim() || service.name;
    const out: { name: string; ip: string }[] = [];
    const pub = localStorage.getItem("homelab.publicAddress." + service.id);
    if (pub) out.push({ name: label, ip: pub });
    const port = joinLanPort(service.id) ?? Number(service.ports.find((p) => p.endsWith("/tcp"))?.split("/")[0]);
    const { lanIp } = addresses();
    if (lanIp && port) out.push({ name: pub ? `${label} (home network)` : label, ip: port === 25565 ? lanIp : `${lanIp}:${port}` });
    return out;
  }, [packName, service]);

  async function savePack() {
    if (!pack) return;
    const name = packName.trim() || `Minecraft ${pack.gameVersion}`;
    localStorage.setItem("hm-modpack-name", name);
    localStorage.setItem("hm-modpack-settings", packSettings ? "on" : "off");
    localStorage.setItem("hm-modpack-servers", packServers ? "on" : "off");
    try {
      const { bytes, fileName } = packBytes(pack, pack.kind === "optimized" && !/optimi[sz]ed/i.test(name) ? `${name} Optimized` : name, {
        settings: packSettings,
        servers: packServers ? joinServers : [],
      });
      if (!(await api.saveFile(fileName, bytes))) return;
      setNotice(`Saved ${fileName}. Players open it in the Modrinth App (+ → Import from file) or Prism Launcher (Add Instance → Import), then join.`);
      setPack(null);
    } catch (e) {
      setError(`Couldn't save the modpack: ${errorText(e)}`);
    }
  }

  async function loadMore() {
    if (!info || !hits) return;
    setLoadingMore(true);
    try {
      const r = await modrinth.search(query.trim(), info.loader, info.gameVersion, { category, sort: sort || undefined, offset: hits.length });
      const have = new Set(hits.map((h) => h.project_id));
      setHits([...hits, ...r.hits.filter((h) => !have.has(h.project_id))]);
      setTotal(r.total_hits);
    } catch (e) {
      setSearchError(`Couldn't reach Modrinth: ${errorText(e)}`);
    } finally {
      setLoadingMore(false);
    }
  }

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
    job(m.file, m.enabled ? "Disabling…" : "Enabling…", () => api.mcSetEnabled(service.id, m.file, !m.enabled));

  const remove = (m: McMod) => job(m.file, "Removing…", () => api.mcRemoveMod(service.id, m.file));

  /** Reasons a mod may not get on with what's installed (empty = looks fine). */
  async function clashesWith(hit: modrinth.Hit): Promise<string[]> {
    if (!info) return [];
    const v = await modrinth.latestVersion(hit.project_id, info.loader, info.gameVersion);
    if (!v) return [];
    const on = (mods ?? []).filter((m) => m.enabled && meta[m.sha1]);
    const reasons: string[] = [];
    for (const m of on) {
      const x = meta[m.sha1];
      if (x.projectId === hit.project_id) continue;
      if (v.dependencies.some((d) => d.dependency_type === "incompatible" && d.project_id === x.projectId)) reasons.push(`${hit.title} says it doesn't work with ${x.title}.`);
      else if (x.incompatible.includes(hit.project_id)) reasons.push(`${x.title} says it doesn't work with ${hit.title}.`);
      for (const k of KNOWN_CLASHES) {
        const pair = (k.a === hit.slug && k.b === x.slug) || (k.b === hit.slug && k.a === x.slug);
        const newIsA = k.a === hit.slug;
        const versionOk = !k.version || (newIsA ? k.version.test(v.version_number) : k.version.test(m.file));
        if (pair && versionOk) reasons.push(`${hit.title} and ${x.title}: ${k.why}.`);
      }
    }
    return [...new Set(reasons)];
  }

  /** Checks for clashes first; `anyway` installs after the warning. */
  async function install(hit: modrinth.Hit, anyway = false) {
    setClash(null);
    if (!anyway) {
      const reasons = await clashesWith(hit).catch(() => []);
      if (reasons.length) {
        setClash({ hit, reasons });
        return;
      }
    }
    return installNow(hit);
  }

  /** Install a project's newest compatible version, plus required dependencies that aren't there yet. */
  const installNow = (hit: modrinth.Hit) =>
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
          await api.mcInstallUrl(service.id, f.url, f.filename, f.hashes.sha512);
          if (old && old.file !== f.filename) await api.mcRemoveMod(service.id, old.file); // replaced an older version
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

  /** After a Minecraft upgrade: install the new versions of the mods that were put aside. */
  const reinstallOld = (group: OldMods) =>
    job(`old:${group.gameVersion}`, "Getting new versions…", async () => {
      if (!info) return;
      const found = await modrinth.identify(group.mods.map((m) => m.sha1));
      const ids = [...new Set(Object.values(found).map((v) => v.project_id))];
      const projs = await modrinth.projects(ids);
      const ok: string[] = [];
      const missing: string[] = [];
      for (const p of projs) {
        if (installedByProject[p.id]) {
          ok.push(p.title);
          continue;
        }
        const v = await modrinth.latestVersion(p.id, info.loader, info.gameVersion);
        const f = v ? modrinth.primaryFile(v) : undefined;
        if (!v || !f) {
          missing.push(p.title);
          continue;
        }
        await api.mcInstallUrl(service.id, f.url, f.filename, f.hashes.sha512);
        ok.push(p.title);
        for (const d of v.dependencies) {
          if (d.dependency_type !== "required" || !d.project_id || installedByProject[d.project_id] || ids.includes(d.project_id)) continue;
          const dv = await modrinth.latestVersion(d.project_id, info.loader, info.gameVersion);
          const df = dv ? modrinth.primaryFile(dv) : undefined;
          if (df) await api.mcInstallUrl(service.id, df.url, df.filename, df.hashes.sha512);
        }
      }
      const unknown = group.mods.length - Object.keys(found).length;
      let msg = `Installed ${ok.length} mod${ok.length === 1 ? "" : "s"} for Minecraft ${info.gameVersion}.`;
      if (missing.length) msg += ` Not ready for ${info.gameVersion} yet: ${missing.join(", ")}.`;
      if (unknown) msg += ` ${unknown} file${unknown === 1 ? "" : "s"} Modrinth doesn't know (upload their new version yourself).`;
      return msg;
    });

  const upload = (file: File) =>
    job("upload", "Uploading…", async () => {
      await api.mcUploadMod(service.id, file);
      return `Uploaded ${file.name}.`;
    });

  const enabledCount = mods?.filter((m) => m.enabled).length ?? 0;

  const plugins = info?.folder === "plugins";
  const word = plugins ? "plugins" : "mods";
  const Word = plugins ? "Plugins" : "Mods";

  if (info?.loader === "vanilla") {
    return (
      <div className="maint mods">
        <p className="subtle mods-intro">Minecraft {info.gameVersion} · Vanilla.</p>
        <p>
          Vanilla Minecraft can't load mods or plugins. To use them, add a <strong>Minecraft (Fabric)</strong> server (light mods, players need Fabric) or a{" "}
          <strong>Minecraft (Paper)</strong> server (plugins, players join with normal Minecraft) from <strong>Add server</strong>.
        </p>
      </div>
    );
  }

  return (
    <div className="maint mods">
      <p className="subtle mods-intro">
        {info ? `Minecraft ${info.gameVersion} · ${LOADER_NAME[info.loader] ?? info.loader}. ` : ""}
        Changes apply when the server restarts.{" "}
        {plugins ? "Plugins only run on the server: players join with normal Minecraft." : "Players need the same mods in their own game (the modpack button makes that easy on NeoForge)."}
      </p>
      {info?.loader === "neoforge" && <div className="modpack-row">
        <span className="small"><strong>Modpack for players:</strong></span>
        <button className="btn small" disabled={!info?.neoforge || !mods || !!working.modpack} onClick={() => makeModpack("normal")} title="Just the mods needed to join">
          {working.modpack === "normal" ? <><span className="spinner" /> Checking mods…</> : <><Package size={14} /> Normal</>}
        </button>
        <button className="btn small" disabled={!info?.neoforge || !mods || !!working.modpack} onClick={() => makeModpack("optimized")} title="The mods needed to join, plus Fabulously Optimized's speed-ups that work on NeoForge: Sodium, Iris shaders, Entity Culling, ImmediatelyFast, Dynamic FPS and more">
          {working.modpack === "optimized" ? <><span className="spinner" /> Checking mods…</> : <><Gauge size={14} /> Optimized</>}
        </button>
        <span className="subtle small">One file that sets up the right Minecraft, NeoForge and mods. Optimized adds Sodium, Iris shaders and other FPS boosts. Make a new one after changing mods.</span>
      </div>}
      {pack && (
        <div className="modpack-preview">
          <div className="modpack-head">
            <strong>{pack.kind === "optimized" ? "Optimized" : "Normal"} modpack · {pack.entries.length} mods</strong>
            <span className="subtle small">Minecraft {pack.gameVersion} · NeoForge {pack.neoforge}</span>
          </div>
          {(["join", "optional", "speed"] as const).map((k) => {
            const list = pack.entries.filter((e) => e.kind === k);
            if (!list.length) return null;
            return (
              <div key={k} className="modpack-group">
                <span className="small subtle">{k === "join" ? "Needed to join" : k === "optional" ? "Optional (players can untick it)" : "For speed (from Fabulously Optimized)"}</span>
                <ul>
                  {list.map((e) => (
                    <li key={e.file || e.title} title={e.file}>
                      {e.icon ? <img src={e.icon} alt="" loading="lazy" /> : <span className="mod-dot" />}
                      {e.title}
                    </li>
                  ))}
                </ul>
              </div>
            );
          })}
          {pack.unknown.length > 0 && (
            <p className="small subtle">Not on Modrinth, so not in the pack (players add these by hand): {pack.unknown.join(", ")}</p>
          )}
          <div className="modpack-extras">
            <label className="small check">
              <input type="checkbox" checked={packSettings} onChange={(e) => setPackSettings(e.target.checked)} />
              <span>
                <strong>Good starting settings</strong>: render distance {pack.kind === "optimized" ? 12 : 10}, 120 FPS cap, fewer particles, smoother biome edges, no auto-jump, and no first-time tutorial or warning screens. Players can still change anything.
              </span>
            </label>
            <label className="small check">
              <input type="checkbox" checked={packServers} disabled={joinServers.length === 0} onChange={(e) => setPackServers(e.target.checked)} />
              <span>
                <strong>Add the server to the Multiplayer list</strong>
                {joinServers.length ? <>: {joinServers.map((j) => <code key={j.ip}>{j.ip}</code>).reduce<ReactNode[]>((a, c, i) => (i ? [...a, " and ", c] : [c]), [])}. Players just click it.</> : " (no address known yet: set your server address in Settings, or turn on internet access in Overview)."}
              </span>
            </label>
          </div>
          <div className="modpack-save">
            <label className="small">
              Name in the launcher
              <input className="search" placeholder={`Minecraft ${pack.gameVersion}`} value={packName} maxLength={40} onChange={(e) => setPackName(e.target.value)} />
            </label>
            <button className="btn play small" onClick={savePack}>Save modpack</button>
            <button className="btn ghost small" onClick={() => setPack(null)}>Close</button>
          </div>
        </div>
      )}

      {changed && (
        <div className="restart-banner">
          <span>{Word} changed. Restart {service.name} to apply.</span>
          <button className="btn play" onClick={onRestart} disabled={restarting}>
            {restarting ? <><span className="spinner" /> Restarting…</> : "Restart now"}
          </button>
        </div>
      )}
      {error && <div className="logs-error">{error}</div>}
      {notice && !error && (
        <div className="notice" onClick={() => setNotice(null)}>✓ {notice}</div>
      )}

      {oldMods.map((g) => (
        <div key={g.gameVersion} className="mc-upgrade">
          <strong>{g.mods.length} mod{g.mods.length === 1 ? "" : "s"} from Minecraft {g.gameVersion} were put aside</strong>
          <span className="small subtle">They don't work on Minecraft {info?.gameVersion}. Get their new versions from Modrinth in one go; the old files stay until you delete them.</span>
          <div className="row-gap">
            <button className="btn play small" disabled={!!working[`old:${g.gameVersion}`] || !info} onClick={() => reinstallOld(g)}>
              {working[`old:${g.gameVersion}`] ? <><span className="spinner" /> Getting new versions…</> : `Get ${info?.gameVersion ?? "new"} versions`}
            </button>
            <button
              className={`btn small ${confirmRemove === `old:${g.gameVersion}` ? "danger" : "ghost"}`}
              onClick={() =>
                confirmRemove === `old:${g.gameVersion}`
                  ? (setConfirmRemove(null), job(`old:${g.gameVersion}`, "Deleting…", () => api.mcOldModsRemove(service.id, g.gameVersion)))
                  : setConfirmRemove(`old:${g.gameVersion}`)
              }
            >
              {confirmRemove === `old:${g.gameVersion}` ? "Really delete the old files?" : "Delete old files"}
            </button>
          </div>
        </div>
      ))}

      <h3 className="maint-heading">
        Installed {mods && <span className="subtle">({enabledCount} on, {mods.length - enabledCount} off)</span>}
      </h3>
      {mods === null && !error && <p className="subtle">Loading…</p>}
      {mods && mods.length === 0 && <p className="subtle">No {word} installed yet. Search below to add some.</p>}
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

      <details className="settings-group">
        <summary><h3 className="maint-heading">Mod settings</h3><span className="subtle small">edit any mod's config file</span></summary>
        <ModConfigEditor id={service.id} onChanged={() => setChanged(true)} />
      </details>

      <div className="add-head">
        <h3 className="maint-heading">Add {word}</h3>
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
        placeholder={`Search Modrinth for ${info ? `${LOADER_NAME[info.loader] ?? info.loader} ${info.gameVersion}` : ""} ${word}…`}
        value={query}
        onChange={(e) => setQuery(e.target.value)}
      />
      <div className="mod-filters">
        <button className={`chip-btn ${category === "" ? "active" : ""}`} onClick={() => setCategory("")}>All</button>
        {modrinth.CATEGORIES.map(([id, label]) => (
          <button key={id} className={`chip-btn ${category === id ? "active" : ""}`} onClick={() => setCategory(category === id ? "" : id)}>
            {label}
          </button>
        ))}
        <select className="select small" value={sort} onChange={(e) => setSort(e.target.value as modrinth.Sort | "")} title="Sort">
          <option value="">{query ? "Best match" : "Most downloaded"}</option>
          <option value="downloads">Most downloaded</option>
          <option value="follows">Most followed</option>
          <option value="updated">Recently updated</option>
          <option value="newest">Newest</option>
        </select>
      </div>
      {hits && total > 0 && <p className="small subtle">{total.toLocaleString()} {word} work on your server{category ? " in this category" : ""}.</p>}
      {searchError && <p className="subtle">{searchError}</p>}
      {hits && hits.length === 0 && <p className="subtle">No compatible mods found{query ? ` for "${query}"` : ""}.</p>}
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
                  {clash?.hit.project_id === h.project_id && (
                    <div className="finding clash">
                      <strong>⚠ This may break the server</strong>
                      <ul className="small">
                        {clash.reasons.map((r) => <li key={r}>{r}</li>)}
                      </ul>
                      <span className="install-row">
                        <button className="btn small ghost" onClick={() => setClash(null)}>Don't install</button>
                        <button className="btn small danger" onClick={() => install(h, true)}>Install anyway</button>
                      </span>
                    </div>
                  )}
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
      {hits && hits.length < total && (
        <button className="btn ghost load-more" onClick={loadMore} disabled={loadingMore}>
          {loadingMore ? <><span className="spinner" /> Loading…</> : `Show more (${hits.length} of ${total.toLocaleString()})`}
        </button>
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
