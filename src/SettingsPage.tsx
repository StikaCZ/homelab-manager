import { useEffect, useRef, useState } from "react";
import { Film, ImagePlus, X } from "lucide-react";
import { api, errorText, inWeb, LOGGED_OUT } from "./api";
import type { AppSettings, AppUpdateInfo, ServerProbe, WebUpdateInfo } from "./types";
import { BrandMark, COLORS, DEFAULT_NAME, ICONS, ThemePicker, applyColor, applyTheme, colorHex } from "./brand";
import { applyLook, type Corners, type Look, type TextSize, type UiPrefs } from "./ui";
import { LiveBackground } from "./LiveBackground";
import { FONTS } from "./fonts";
import { LIVE, addWallpaper, listWallpapers, removeWallpaper, type WallpaperInfo } from "./wallpapers";

/** Settings page: how to reach the server, and its addresses. */
export function SettingsPage({ onSaved, onRunSetup, onBrand, ui, onUi }: { onSaved: (s: AppSettings) => void; onRunSetup: () => void; onBrand: (b: { name: string; icon: string; color: string; theme: string }) => void; ui: UiPrefs; onUi: (u: UiPrefs) => void }) {
  const [s, setS] = useState<AppSettings | null>(null);
  const [draft, setDraft] = useState({ sshHost: "", lanIp: "", tailscaleIp: "" });
  const [probe, setProbe] = useState<ServerProbe | null>(null);
  const [probeError, setProbeError] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  async function load() {
    const v = await api.settingsGet();
    setS(v);
    setDraft({ sshHost: v.sshHost, lanIp: v.lanIp, tailscaleIp: v.tailscaleIp });
  }
  async function check() {
    setProbeError(null);
    try {
      setProbe(await api.settingsProbe());
    } catch (e) {
      setProbeError(errorText(e));
    }
  }
  useEffect(() => {
    load().then(check);
  }, []);

  if (!s) return <p className="subtle">Loading…</p>;
  const dirty = draft.sshHost !== s.sshHost || draft.lanIp !== s.lanIp || draft.tailscaleIp !== s.tailscaleIp;
  const lanMismatch = probe && !probe.addresses.includes(s.lanIp);
  const tsMismatch = probe && probe.tailscale && s.tailscaleIp && probe.tailscale !== s.tailscaleIp;

  async function save() {
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      await api.settingsSet(draft.sshHost, draft.lanIp, draft.tailscaleIp);
      const v = await api.settingsGet();
      setS(v);
      onSaved(v);
      setNotice("Saved. New servers, join boxes and links now use these.");
      check();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="settings-page">
      {error && <div className="logs-error">{error}</div>}
      {notice && !error && <div className="notice" onClick={() => setNotice(null)}>✓ {notice}</div>}

      <section className="nightly page-card">
        <div className="nightly-head"><strong>Something broke?</strong></div>
        <div className="nightly-body">
          <p className="small">
            The fix-it guide has plain steps for the usual problems: a server that won't start, lag, players who can't join,
            wrong shop prices, a full disk, a failed update, and what to do if the server PC dies.
            {!inWeb && <> A copy is also on this PC at <code>~/HomelabBackups/FIX-IT.md</code> and on the server at <code>/opt/homelab/FIX-IT.md</code>.</>}
          </p>
          <button className="btn ghost small" onClick={() => api.openUrl("https://github.com/StikaCZ/homelab-manager/blob/main/FIX-IT.md").catch(() => undefined)}>
            Open the fix-it guide ↗
          </button>
        </div>
      </section>

      {inWeb ? <WebUpdateCard /> : <AppUpdateCard />}
      <BrandCard initial={{ name: s.name, icon: s.icon, color: s.color, theme: s.theme }} onSaved={(b) => { setS({ ...s, ...b }); onBrand(b); }} />
      <LookCard look={ui.look} onChange={(look) => onUi({ ...ui, look })} />

      <section className="nightly page-card">
        <div className="nightly-head"><strong>{s.localUser ? "This server" : "Server connection"}</strong></div>
        <div className="nightly-body">
          {s.localUser && (
            <p className="small subtle">
              The app runs on this server and manages it directly, as <strong>{s.localUser}</strong>. No SSH, keys or passwords
              involved. The addresses below are what your friends use to join games.
            </p>
          )}
          <div className="settings-grid">
            {!s.localUser && (
              <label className="setting">
                <span className="setting-label">SSH host</span>
                <input className="search" value={draft.sshHost} onChange={(e) => setDraft({ ...draft, sshHost: e.target.value })} />
                <span className="subtle small">The alias from ~/.ssh/config (like <code>debian</code>), or user@address.</span>
              </label>
            )}
            <label className="setting">
              <span className="setting-label">Home-network address</span>
              <input className="search" value={draft.lanIp} onChange={(e) => setDraft({ ...draft, lanIp: e.target.value })} />
              <span className="subtle small">Used in join addresses, links, and new servers.</span>
            </label>
            <label className="setting">
              <span className="setting-label">Tailscale address</span>
              <input className="search" value={draft.tailscaleIp} placeholder="optional" onChange={(e) => setDraft({ ...draft, tailscaleIp: e.target.value })} />
              <span className="subtle small">For joining from outside your home. Leave empty if you don't use Tailscale.</span>
            </label>
          </div>
          <div className="settings-actions">
            <button className="btn play" disabled={!dirty || busy} onClick={save}>{busy ? <><span className="spinner" /> Saving…</> : "Save"}</button>
            {dirty && <button className="btn ghost" onClick={() => setDraft({ sshHost: s.sshHost, lanIp: s.lanIp, tailscaleIp: s.tailscaleIp })}>Undo</button>}
            <button className="btn ghost" onClick={check}>Check the server's addresses</button>
          </div>

          {probeError && <div className="logs-error">Couldn't ask the server: {probeError}</div>}
          {probe && (
            <dl className="ov-facts">
              <dt>Server</dt><dd>{probe.hostname}</dd>
              <dt>Reports</dt><dd>{probe.addresses.join(", ") || "no addresses"}{probe.tailscale ? ` · Tailscale ${probe.tailscale}` : ""}</dd>
            </dl>
          )}
          {lanMismatch && (
            <div className="restart-banner">
              <span>The server doesn't report {s.lanIp} any more. Its address may have changed: put the right one above. Existing servers' links were set when they were added.</span>
            </div>
          )}
          {tsMismatch && (
            <div className="restart-banner"><span>The server's Tailscale address is {probe!.tailscale}, not {s.tailscaleIp}.</span></div>
          )}
        </div>
      </section>

      {!s.localUser && <section className="nightly page-card">
        <div className="nightly-head"><strong>Logging in</strong></div>
        <div className="nightly-body row-between">
          <span className="small">
            {s.useAppKey
              ? "The app uses its own key (~/.ssh/homelab_manager_ed25519): no passwords or unlocking needed."
              : "The app uses your normal SSH setup. If your key has a passphrase, unlock it once after each login (ssh-add)."}
          </span>
          <button className="btn ghost small" onClick={onRunSetup}>Run the setup wizard…</button>
        </div>
      </section>}

      <section className="nightly page-card">
        <div className="nightly-head"><strong>Keep the server's address from changing</strong></div>
        <div className="nightly-body">
          <p className="small">
            Your router hands out addresses and can give the server a different one after a restart, which breaks links and join addresses.
            A <strong>DHCP reservation</strong> stops that. It's a one-time setting in your router:
          </p>
          <ol className="small steps">
            <li>Open your router's page (often <code>http://192.168.0.1</code> or <code>http://192.168.1.1</code>; the address and password are usually on a sticker on the router).</li>
            <li>Find <em>DHCP</em>, <em>LAN</em> or <em>Address reservation</em> (names vary by brand).</li>
            <li>Add a reservation for the device named <strong>{probe?.hostname ?? "your server"}</strong> with address <strong>{s.lanIp}</strong>, and save.</li>
          </ol>
        </div>
      </section>
    </div>
  );
}

/** Web version: update to the newest release in one click (or the command to do it by hand); log out. */
function WebUpdateCard() {
  const [info, setInfo] = useState<WebUpdateInfo | null>(null);
  const [state, setState] = useState<"idle" | "updating" | "error">("idle");
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    api.webUpdateInfo().then(setInfo).catch((e) => setError(errorText(e)));
  }, []);

  async function logout() {
    await fetch("/api/auth/logout", { method: "POST", credentials: "same-origin" }).catch(() => {});
    window.dispatchEvent(new Event(LOGGED_OUT));
  }

  async function update() {
    if (!info) return;
    setState("updating");
    setError(null);
    try {
      await api.webUpdateRun();
      await waitForNewVersion(info.current);
      location.reload();
    } catch (e) {
      setError(errorText(e));
      setState("error");
    }
  }

  const head = info?.newer ? `version ${info.latest} is out` : info ? `version ${info.current} · up to date` : "running in Docker";
  return (
    <section className={`nightly page-card ${info?.newer ? "on" : ""}`}>
      <div className="nightly-head">
        <strong>Homelab Manager</strong> <span className="subtle">{head}</span>
      </div>
      <div className="nightly-body">
        {error && <pre className="logs-error update-log">{error}</pre>}
        {info?.newer && (
          <p className="small subtle">
            You have {info.current}.{" "}
            <button className="link-btn" onClick={() => api.openUrl(info.releaseUrl)}>What's new ↗</button>
          </p>
        )}
        {info && !info.canUpdate && (
          <>
            <p className="small subtle">To update, run this on the computer running the app, in the folder with its <code>compose.yaml</code>:</p>
            <pre className="update-log">docker compose pull && docker compose up -d</pre>
          </>
        )}
        <div className="settings-actions">
          {info?.canUpdate && (
            <button className={`btn ${info.newer ? "play" : "ghost"}`} disabled={state === "updating"} onClick={update}>
              {state === "updating" ? <><span className="spinner" /> Updating… the page comes back by itself</> : info.newer ? `Update to ${info.latest}` : "Update anyway"}
            </button>
          )}
          <button className="btn ghost" onClick={logout}>Log out</button>
        </div>
      </div>
    </section>
  );
}

/** After an update the app restarts: wait until it answers again (up to 5 minutes). */
async function waitForNewVersion(old: string) {
  const start = Date.now();
  let wentAway = false;
  while (Date.now() - start < 5 * 60_000) {
    await new Promise((r) => setTimeout(r, 3000));
    try {
      const r = await fetch("/api/auth", { credentials: "same-origin", cache: "no-store" });
      const v = (await r.json()).version as string | undefined;
      if (v && v !== old) return;
      if (wentAway && r.ok) return; // restarted (same version if nothing newer was published)
    } catch {
      wentAway = true;
    }
  }
  throw "The update is taking long. Reload the page in a minute; if it's still the old version, run docker compose pull && docker compose up -d on the server.";
}

/** Rebuild the app from its project folder and update the launcher's copy. */
function AppUpdateCard() {
  const [info, setInfo] = useState<AppUpdateInfo | null>(null);
  const [state, setState] = useState<"idle" | "building" | "done">("idle");
  const [error, setError] = useState<string | null>(null);
  const [seconds, setSeconds] = useState(0);

  useEffect(() => {
    api.appUpdateInfo().then(setInfo).catch(() => {});
  }, []);
  useEffect(() => {
    if (state !== "building") return;
    const t = setInterval(() => setSeconds((s) => s + 1), 1000);
    return () => clearInterval(t);
  }, [state]);

  if (!info?.canUpdate) return null;

  async function update() {
    setState("building");
    setSeconds(0);
    setError(null);
    try {
      await api.appUpdate();
      setState("done");
      setInfo(await api.appUpdateInfo());
    } catch (e) {
      setError(errorText(e));
      setState("idle");
    }
  }

  const built = info.installedAt ? new Date(info.installedAt * 1000).toLocaleString() : null;
  const mins = `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;

  return (
    <section className={`nightly page-card ${info.newerCode && state !== "done" ? "on" : ""}`}>
      <div className="nightly-head">
        <strong>Homelab Manager</strong>{" "}
        <span className="subtle">
          {state === "done" ? "updated" : info.newerCode ? (built ? "newer version ready to install" : "not in your launcher yet") : "up to date"}
        </span>
      </div>
      <div className="nightly-body">
        <p className="small subtle">
          {built ? <>The launcher's copy was built {built}. </> : null}
          Updating rebuilds the app from <code>{info.project}</code> and replaces the copy in your app launcher.
        </p>
        {error && <pre className="logs-error update-log">{error}</pre>}
        <div className="settings-actions">
          {state === "done" ? (
            <button className="btn play" onClick={() => api.appRestart()}>Restart into the new version</button>
          ) : (
            <button className={`btn ${info.newerCode ? "play" : "ghost"}`} disabled={state === "building"} onClick={update}>
              {state === "building" ? <><span className="spinner" /> Building… {mins}</> : info.newerCode ? "Update the app" : "Rebuild anyway"}
            </button>
          )}
          {state === "building" && <span className="small subtle">Takes a few minutes. You can keep using the app meanwhile.</span>}
          {state === "done" && !info.fromLauncher && <span className="small subtle">The launcher now opens the new version.</span>}
        </div>
      </div>
    </section>
  );
}

/** Your homelab's name, icon and colour (also asked in the welcome tour). */
type Brand = { name: string; icon: string; color: string; theme: string };
function BrandCard({ initial, onSaved }: { initial: Brand; onSaved: (b: Brand) => void }) {
  const [name, setName] = useState(initial.name);
  const [icon, setIcon] = useState(initial.icon || "server");
  const [color, setColor] = useState(initial.color || "blue");
  const [theme, setTheme] = useState(initial.theme || "midnight");
  const [msg, setMsg] = useState<string | null>(null);
  const saved = useRef<Brand>({ name: initial.name, icon: initial.icon || "server", color: initial.color || "blue", theme: initial.theme || "midnight" });

  // Saves by itself a moment after any change (no Save button to forget).
  useEffect(() => {
    const b = { name: name.trim() || DEFAULT_NAME, icon, color, theme };
    const s0 = saved.current;
    if (b.name === (s0.name.trim() || DEFAULT_NAME) && b.icon === s0.icon && b.color === s0.color && b.theme === s0.theme) return;
    const t = setTimeout(async () => {
      try {
        await api.brandSet(b.name, b.icon, b.color, b.theme);
        saved.current = b;
        onSaved(b);
        setMsg("Saved ✓");
      } catch (e) {
        setMsg(errorText(e));
      }
    }, name !== saved.current.name ? 700 : 250);
    return () => clearTimeout(t);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [name, icon, color, theme]);
  useEffect(() => {
    if (!msg?.startsWith("Saved")) return;
    const t = setTimeout(() => setMsg(null), 2000);
    return () => clearTimeout(t);
  }, [msg]);

  return (
    <section className="nightly page-card">
      <div className="nightly-head"><BrandMark icon={icon} color={color} /> <strong>{name.trim() || DEFAULT_NAME}</strong> {msg && <span className="small subtle">{msg}</span>}</div>
      <div className="nightly-body">
        <label className="setting">
          <span className="setting-label">Name</span>
          <input className="search" maxLength={32} value={name} onChange={(e) => setName(e.target.value)} placeholder={DEFAULT_NAME} />
        </label>
        <div className="icon-grid">
          {Object.entries(ICONS).map(([k, Icon]) => (
            <button key={k} className={`icon-pick ${icon === k ? "active" : ""}`} onClick={() => setIcon(k)} title={k} aria-label={k}><Icon size={18} /></button>
          ))}
        </div>
        <div className="color-row">
          {Object.entries(COLORS).map(([k, c]) => (
            <button key={k} className={`color-pick ${color === k ? "active" : ""}`} style={{ background: c }} onClick={() => { setColor(k); applyColor(k); }} title={k} aria-label={k} />
          ))}
          <label className={`color-custom ${color.startsWith("#") ? "active" : ""}`} title="Any colour" style={color.startsWith("#") ? { background: color } : undefined}>
            {!color.startsWith("#") && <span aria-hidden>+</span>}
            <input type="color" aria-label="Pick any colour" value={colorHex(color)} onChange={(e) => { setColor(e.target.value); applyColor(e.target.value); }} />
          </label>
        </div>
        <h4 className="nightly-sub">Design</h4>
        <ThemePicker value={theme} color={color} onPick={(k) => { setTheme(k); applyTheme(k); }} />
        <div className="settings-actions">
          <span className="small subtle">Changes save by themselves.</span>
          <button className="btn ghost" onClick={async () => { await api.welcomeReset(); location.reload(); }}>Show the welcome tour again</button>
        </div>
      </div>
    </section>
  );
}

type Pattern = "none" | "glow" | "aurora" | "grid" | "dots";
const PATTERNS: { key: Pattern; name: string; css: string }[] = [
  { key: "none", name: "Plain", css: "var(--bg-2)" },
  { key: "glow", name: "Glow", css: "radial-gradient(60px 30px at 70% 0, var(--accent), transparent), var(--bg-2)" },
  { key: "aurora", name: "Aurora", css: "radial-gradient(40px 26px at 15% 0, var(--accent), transparent), radial-gradient(40px 26px at 90% 20%, #2ec4b6, transparent), var(--bg-2)" },
  { key: "grid", name: "Grid", css: "linear-gradient(var(--border-strong) 1px, transparent 1px) 0 0 / 8px 8px, linear-gradient(90deg, var(--border-strong) 1px, transparent 1px) 0 0 / 8px 8px, var(--bg-2)" },
  { key: "dots", name: "Dots", css: "radial-gradient(var(--border-strong) 1px, transparent 1.5px) 0 0 / 7px 7px, var(--bg-2)" },
];

/** Settings → Look: background (patterns, wallpapers, live), colour matching, text size, corners, compact. Applies straight away. */
function LookCard({ look, onChange }: { look: Look; onChange: (l: Look) => void }) {
  const [tab, setTab] = useState<"patterns" | "wallpapers" | "live">(look.background === "wallpaper" ? "wallpapers" : look.background === "live" ? "live" : "patterns");
  const [walls, setWalls] = useState<WallpaperInfo[] | null>(null);
  const [adding, setAdding] = useState(false);
  const [wallError, setWallError] = useState<string | null>(null);
  useEffect(() => {
    listWallpapers().then(setWalls).catch((e) => { setWalls([]); setWallError(errorText(e)); });
  }, []);
  const set = (p: Partial<Look>) => {
    const next = { ...look, ...p };
    applyLook(next);
    onChange(next);
  };
  const chips = <T extends string>(value: T, options: [T, string][], pick: (v: T) => void) => (
    <div className="look-options">
      {options.map(([k, label]) => (
        <button key={k} className={`chip-btn ${value === k ? "active" : ""}`} onClick={() => pick(k)}>{label}</button>
      ))}
    </div>
  );
  const isWall = (id: string) => look.background === "wallpaper" && look.wallpaper === id;

  async function add(file: File | undefined) {
    if (!file) return;
    setWallError(null);
    setAdding(true);
    try {
      const w = await addWallpaper(file);
      setWalls((list) => [w, ...(list ?? [])]);
      set({ background: "wallpaper", wallpaper: w.id });
    } catch (e) {
      setWallError(errorText(e));
    } finally {
      setAdding(false);
    }
  }
  async function remove(w: WallpaperInfo) {
    await removeWallpaper(w.id).catch(() => {});
    setWalls((list) => (list ?? []).filter((x) => x.id !== w.id));
    if (isWall(w.id)) set({ background: "none", wallpaper: "" });
  }

  return (
    <section className="nightly page-card">
      <div className="nightly-head"><strong>Look</strong> <span className="subtle">changes show straight away</span></div>
      <div className="nightly-body">
        <h4 className="nightly-sub">Background</h4>
        <div className="look-tabs">
          {chips(tab, [["patterns", "Patterns"], ["wallpapers", "Wallpapers"], ["live", "Live"]], setTab)}
        </div>

        {tab === "patterns" && (
          <div className="look-options">
            {PATTERNS.map((b) => (
              <button key={b.key} className={`look-swatch ${look.background === b.key ? "active" : ""}`} style={{ background: b.css }} title={b.name} aria-label={b.name}
                onClick={() => set({ background: b.key })} />
            ))}
          </div>
        )}

        {tab === "wallpapers" && (
          <>
            <div className="wall-grid">
              <label className={`wall-pick add-wall ${adding ? "busy" : ""}`}>
                <span className="thumb">{adding ? <span className="spinner" /> : <ImagePlus size={24} />}</span>
                {adding ? "Adding…" : "Add wallpaper"}
                <input type="file" accept="image/*,video/*" hidden disabled={adding} onChange={(e) => { add(e.target.files?.[0]); e.target.value = ""; }} />
              </label>
              {(walls ?? []).map((w) => (
                <div key={w.id} className={`wall-pick ${isWall(w.id) ? "active" : ""}`}>
                  <button className="thumb" style={{ backgroundImage: `url("${w.thumb}")` }} onClick={() => set({ background: "wallpaper", wallpaper: w.id })} aria-label={`Use ${w.name}`}>
                    {w.kind === "video" && <span className="live-dot"><Film size={9} /> VIDEO</span>}
                  </button>
                  <span className="wall-name">
                    <span className="ellipsis" title={w.name}>{w.name}</span>
                    <button className="wall-remove" onClick={() => remove(w)} title="Remove this wallpaper" aria-label={`Remove ${w.name}`}><X size={12} /></button>
                  </span>
                </div>
              ))}
            </div>
            {wallError && <p className="small fail-text">{wallError}</p>}
            <p className="small subtle">
              A picture or a video (MP4 or WebM; it plays muted, on a loop). Kept on this {inWeb ? "browser" : "PC"} only.
            </p>
          </>
        )}

        {tab === "live" && (
          <>
            <div className="wall-grid">
              {LIVE.map((l) => (
                <button key={l.id} className={`wall-pick ${look.background === "live" && look.live === l.id ? "active" : ""}`} onClick={() => set({ background: "live", live: l.id })}>
                  <span className="thumb">
                    <LiveBackground kind={l.id} accent={look.matchColor ? l.color : getComputedStyle(document.documentElement).getPropertyValue("--accent").trim()} preview />
                    <span className="live-dot">LIVE</span>
                  </span>
                  {l.name}
                </button>
              ))}
            </div>
            <p className="small subtle">Moving backgrounds use a little CPU. They pause when the window is hidden, and stay still if your system has "reduce motion" on.</p>
          </>
        )}

        {(look.background === "wallpaper" || look.background === "live") && (
          <label className="setting">
            <span className="setting-label">Match the background</span>
            <span className="switch">
              <input type="checkbox" checked={look.matchColor} onChange={() => set({ matchColor: !look.matchColor })} />
              <span className="slider" />
              <span className="switch-label" style={{ width: "auto" }}>{look.matchColor ? "Panels, buttons and highlights take on the background's colour" : "Off: your design's own colours"}</span>
            </span>
          </label>
        )}

        <div className="settings-grid">
          <div className="setting">
            <span className="setting-label">Text size</span>
            {chips<TextSize>(look.textSize, [["small", "Small"], ["normal", "Normal"], ["large", "Large"]], (v) => set({ textSize: v }))}
          </div>
          <div className="setting font-setting">
            <span className="setting-label">Font</span>
            <div className="font-grid">
              {FONTS.map((f) => (
                <button key={f.key} className={`font-pick ${look.font === f.key ? "active" : ""}`} style={{ fontFamily: f.family }} onClick={() => set({ font: f.key })}>
                  <span className="font-sample">Aa</span>
                  {f.name}
                </button>
              ))}
            </div>
          </div>
          <div className="setting">
            <span className="setting-label">Corners</span>
            {chips<Corners>(look.corners, [["sharp", "Sharp"], ["normal", "Normal"], ["round", "Round"]], (v) => set({ corners: v }))}
          </div>
          <label className="setting">
            <span className="setting-label">Compact</span>
            <span className="switch">
              <input type="checkbox" checked={look.compact} onChange={() => set({ compact: !look.compact })} />
              <span className="slider" />
              <span className="switch-label" style={{ width: "auto" }}>{look.compact ? "Smaller cards, more on screen" : "Off"}</span>
            </span>
          </label>
          <label className="setting">
            <span className="setting-label">Motion</span>
            <span className="switch">
              <input type="checkbox" checked={look.motion} onChange={() => set({ motion: !look.motion })} />
              <span className="slider" />
              <span className="switch-label" style={{ width: "auto" }} title="Buttons and cards react to the mouse, sections fade in, frosted top bar, back-to-top button">
                {look.motion ? "On" : "Off"}
              </span>
            </span>
          </label>
          {look.motion && (
            <label className="setting">
              <span className="setting-label">Custom cursor</span>
              <span className="switch">
                <input type="checkbox" checked={look.cursor} onChange={() => set({ cursor: !look.cursor })} />
                <span className="slider" />
                <span className="switch-label" style={{ width: "auto" }}>{look.cursor ? "On" : "Off"}</span>
              </span>
            </label>
          )}
        </div>
      </div>
    </section>
  );
}
