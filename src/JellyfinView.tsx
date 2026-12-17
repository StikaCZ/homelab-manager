import { useCallback, useEffect, useState } from "react";
import { api, errorText } from "./api";
import { addresses } from "./appSettings";
import type { JellyfinStatus } from "./types";

const ACCENTS: { name: string; color: string }[] = [
  { name: "Sky", color: "#66c0f4" },
  { name: "Violet", color: "#a78bfa" },
  { name: "Mint", color: "#34d399" },
  { name: "Ember", color: "#f97316" },
  { name: "Rose", color: "#f43f5e" },
];

/** A tidy dark theme for Jellyfin's web app, with one accent colour. */
export function themeCss(accent: string): string {
  return `/* homelab-manager-theme: made by Homelab Manager. Remove it from the Customise tab. */
:root { --hm-accent: ${accent}; }
.backgroundContainer, .dialog, .formDialogContent, .mainDrawer, .skinHeader.semiTransparent { background: linear-gradient(180deg, #10151c 0%, #161d27 100%) !important; }
.skinHeader { background: rgba(16, 21, 28, 0.85) !important; backdrop-filter: blur(10px); }
.cardBox, .cardImageContainer, .cardContent-button, .itemDetailImage { border-radius: 10px !important; overflow: hidden; }
.card:hover .cardBox { transform: translateY(-3px); box-shadow: 0 10px 24px rgba(0, 0, 0, 0.45); transition: transform 0.15s ease, box-shadow 0.15s ease; }
.cardText-first { font-weight: 600; }
.sectionTitle, .sectionTitle-cards { font-weight: 700; letter-spacing: 0.01em; }
.button-submit, .emby-button.raised.button-submit, .btnPlay.detailButton { background: var(--hm-accent) !important; color: #0b0f14 !important; border-radius: 8px !important; }
.emby-tab-button-active, .emby-tab-button-active .emby-button-foreground { color: var(--hm-accent) !important; }
.emby-tab-button-active { border-bottom: 2px solid var(--hm-accent) !important; }
.itemProgressBarForeground, .playedIndicator, .countIndicator { background: var(--hm-accent) !important; }
.emby-checkbox:checked + span + .checkboxOutline, .emby-select-withcolor:focus, .emby-input:focus { border-color: var(--hm-accent) !important; }
a:not(.cardImageContainer):not(.button-link) { color: var(--hm-accent); }
.detailPagePrimaryContainer { background: transparent !important; }
.layout-desktop .itemBackdrop { opacity: 0.6; }
`;
}

const PLUGINS: { name: string; what: string }[] = [
  { name: "Intro Skipper", what: "Adds a Skip Intro / Skip Credits button for TV shows." },
  { name: "Fanart", what: "Better artwork: logos, clear art and banners from fanart.tv." },
  { name: "TMDb Box Sets", what: "Groups films into collections automatically (e.g. all Harry Potter films)." },
  { name: "Playback Reporting", what: "Stats on what's been watched, when and by whom." },
];

const DEFAULT_LIBS = [
  { name: "Films", kind: "movies", path: "/media", note: "your films folder" },
  { name: "Movies", kind: "movies", path: "/downloads/movies", note: "finished downloads" },
  { name: "Shows", kind: "tvshows", path: "/downloads/shows", note: "finished downloads" },
];

/** Jellyfin's Customise tab: theme, plugins, GPU transcoding, libraries. */
export function JellyfinView() {
  const [st, setSt] = useState<JellyfinStatus | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [key, setKey] = useState("");
  const [accent, setAccent] = useState(ACCENTS[0].color);
  const [plugins, setPlugins] = useState<string[]>(PLUGINS.map((p) => p.name));
  const [libs, setLibs] = useState<string[]>(DEFAULT_LIBS.map((l) => l.path));
  const [language, setLanguage] = useState("en");

  const load = useCallback(async () => {
    try {
      setSt(await api.jfStatus());
      setError(null);
    } catch (e) {
      setError(errorText(e));
    }
  }, []);
  useEffect(() => {
    load();
  }, [load]);

  async function run(label: string, work: () => Promise<string | void>) {
    setBusy(label);
    setError(null);
    setNotice(null);
    try {
      const msg = await work();
      if (msg) setNotice(msg);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(null);
      load();
    }
  }

  const needsKey = !st || st.needsKey;
  const installed = new Set((st?.plugins ?? []).map((p) => p.name));
  const existingPaths = new Set((st?.libraries ?? []).flatMap((l) => l.paths));

  return (
    <div className="maint jf">
      {error && <div className="logs-error">{error}</div>}
      {notice && !error && <div className="notice" onClick={() => setNotice(null)}>✓ {notice}</div>}

      {/* ---------------- API key ---------------- */}
      {(needsKey || error?.includes("API key")) && (
        <section className="jf-card">
          <h4>1 · Connect to Jellyfin</h4>
          <p className="small">
            In Jellyfin ({addresses().lanIp ? <code>http://{addresses().lanIp}:8096</code> : "your server's address, port 8096"}): <strong>Dashboard → API Keys → +</strong>, name it <em>Homelab Manager</em>,
            then paste the key here. It's kept only on this PC.
          </p>
          <div className="install-row">
            <input className="search wide" placeholder="Paste the API key" value={key} onChange={(e) => setKey(e.target.value)} />
            <button className="btn play" disabled={!key.trim() || !!busy} onClick={() => run("key", async () => { await api.jfSetKey(key); setKey(""); return "Connected to Jellyfin."; })}>
              {busy === "key" ? <span className="spinner" /> : "Connect"}
            </button>
          </div>
        </section>
      )}

      {st && !st.needsKey && (
        <>
          <p className="subtle small">
            Connected to <strong>{st.server?.name}</strong> (Jellyfin {st.server?.version}). Each change makes a Jellyfin backup first.
          </p>

          {/* ---------------- Theme ---------------- */}
          <section className="jf-card">
            <h4>Look &amp; theme {st.theme === "homelab" && <span className="chip">on</span>}</h4>
            <p className="small subtle">A clean dark theme with rounded posters and your accent colour, for Jellyfin in the browser and the desktop app.</p>
            <div className="accent-row">
              {ACCENTS.map((a) => (
                <button key={a.color} className={`accent ${accent === a.color ? "picked" : ""}`} style={{ background: a.color }} title={a.name} onClick={() => setAccent(a.color)} />
              ))}
            </div>
            <div className="install-row">
              <button className="btn play" disabled={!!busy} onClick={() => run("theme", () => api.jfApply("theme", { css: themeCss(accent) }))}>
                {busy === "theme" ? <><span className="spinner" /> Applying…</> : st.theme === "homelab" ? "Update theme" : "Apply theme"}
              </button>
              {st.theme && (
                <button className="btn ghost" disabled={!!busy} onClick={() => run("theme", () => api.jfApply("theme", { css: "" }))}>Remove theme</button>
              )}
              {st.theme === "custom" && <span className="small fail-text">You already have your own Custom CSS; applying replaces it.</span>}
            </div>
          </section>

          {/* ---------------- Plugins ---------------- */}
          <section className="jf-card">
            <h4>Plugins</h4>
            <ul className="alert-checks">
              {PLUGINS.map((p) => (
                <li key={p.name}>
                  <label>
                    <input
                      type="checkbox"
                      checked={installed.has(p.name) || plugins.includes(p.name)}
                      disabled={installed.has(p.name) || !!busy}
                      onChange={() => setPlugins(plugins.includes(p.name) ? plugins.filter((x) => x !== p.name) : [...plugins, p.name])}
                    />
                    <strong>{p.name}</strong> <span className="subtle">· {p.what}</span>
                    {installed.has(p.name) && <span className="chip">installed</span>}
                  </label>
                </li>
              ))}
            </ul>
            <button
              className="btn play"
              disabled={!!busy || plugins.filter((p) => !installed.has(p)).length === 0}
              onClick={() => run("plugins", () => api.jfApply("plugins", { plugins: plugins.filter((p) => !installed.has(p)) }))}
            >
              {busy === "plugins" ? <><span className="spinner" /> Installing…</> : "Install selected"}
            </button>
            <span className="small subtle"> Jellyfin restarts once to load them.</span>
          </section>

          {/* ---------------- GPU ---------------- */}
          <section className="jf-card">
            <h4>Faster playback (GPU) {st.gpu !== "none" && <span className="chip">{st.gpu}</span>}</h4>
            <p className="small subtle">
              When a phone or TV can't play a file directly, Jellyfin converts it on the fly. An Intel graphics chip can do that with far less CPU. The app first
              checks the graphics chip works inside Jellyfin, and uses the older Intel driver that older chips need if required.
            </p>
            <button className="btn play" disabled={!!busy} onClick={() => run("gpu", () => api.jfApply("gpu", {}))}>
              {busy === "gpu" ? <><span className="spinner" /> Testing the GPU…</> : st.gpu === "none" ? "Test & turn on" : "Test again & update"}
            </button>
          </section>

          {/* ---------------- Libraries ---------------- */}
          <section className="jf-card">
            <h4>Libraries</h4>
            {st.libraries && st.libraries.length > 0 && (
              <p className="small">Already in Jellyfin: {st.libraries.map((l) => `${l.name} (${l.paths.join(", ") || "no folder"})`).join(" · ")}</p>
            )}
            <ul className="alert-checks">
              {DEFAULT_LIBS.map((l) => {
                const has = existingPaths.has(l.path);
                return (
                  <li key={l.path}>
                    <label>
                      <input type="checkbox" checked={has || libs.includes(l.path)} disabled={has || !!busy}
                        onChange={() => setLibs(libs.includes(l.path) ? libs.filter((x) => x !== l.path) : [...libs, l.path])} />
                      <strong>{l.name}</strong> <span className="subtle">· <code>{l.path}</code> · {l.note}</span>
                      {has && <span className="chip">exists</span>}
                    </label>
                  </li>
                );
              })}
            </ul>
            <div className="install-row">
              <label className="small">Metadata language{" "}
                <select className="select tiny" value={language} onChange={(e) => setLanguage(e.target.value)}>
                  <option value="en">English</option><option value="cs">Čeština</option><option value="de">Deutsch</option>
                  <option value="es">Español</option><option value="fr">Français</option><option value="pl">Polski</option>
                </select>
              </label>
              <button
                className="btn play"
                disabled={!!busy || DEFAULT_LIBS.every((l) => existingPaths.has(l.path) || !libs.includes(l.path))}
                onClick={() => run("libraries", () => api.jfApply("libraries", {
                  libraries: DEFAULT_LIBS.filter((l) => libs.includes(l.path) && !existingPaths.has(l.path)).map(({ name, kind, path }) => ({ name, kind, path })),
                  language,
                }))}
              >
                {busy === "libraries" ? <><span className="spinner" /> Adding…</> : "Add selected libraries"}
              </button>
            </div>
            <p className="small subtle">With real-time monitoring, new files appear in Jellyfin by themselves. The home screen shows libraries in the order you add them; drag them around in Jellyfin under your user's Home settings.</p>
          </section>
        </>
      )}
    </div>
  );
}
