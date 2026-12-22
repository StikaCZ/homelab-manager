import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { CalendarClock, Download, Keyboard, Link2, Monitor, Play, RotateCw, Settings2, Square, Trash2, Upload } from "lucide-react";
import { api } from "./api";
import type { BssConfig, BssStatus, RevSettings } from "./types";

type Tab = "screen" | "apps" | "settings" | "desktop";

const REV = "com.revolutionmacro.RevolutionMacro";
/** While the screen tab is open it refreshes this often (and right after each click or key). */
const LIVE_EVERY = 1500;

const fmt = (n: number) => n.toLocaleString();

function Switch({ checked, onChange, label, disabled }: { checked: boolean; onChange: (v: boolean) => void; label: ReactNode; disabled?: boolean }) {
  return (
    <label className="switch bss-switch">
      <input type="checkbox" checked={checked} disabled={disabled} onChange={(e) => onChange(e.target.checked)} />
      <span className="slider" />
      <span>{label}</span>
    </label>
  );
}

/** The Bee Swarm page: Roblox + a macro app on the server's virtual desktop. */
export function BeeSwarmPage() {
  const [st, setSt] = useState<BssStatus | null>(null);
  const [tab, setTab] = useState<Tab>("screen");
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const refresh = useCallback(() => api.bssStatus().then(setSt).catch((e) => setError(String(e))), []);
  useEffect(() => {
    refresh();
    const t = setInterval(refresh, 30_000);
    return () => clearInterval(t);
  }, [refresh]);

  const run = async (label: string, f: () => Promise<unknown>, done?: string) => {
    setBusy(label);
    setError(null);
    setNotice(null);
    try {
      await f();
      if (done) setNotice(done);
    } catch (e) {
      setError(String(e));
    }
    setBusy(null);
    refresh();
  };

  if (!st) return <p className="subtle">Checking the Bee Swarm desktop…</p>;
  if (!st.installed) {
    return (
      <p className="subtle">
        This server doesn't have the Bee Swarm virtual desktop set up (the <code>bss-desktop</code> service). Once it's there, you can run and set up your macro from this page.
      </p>
    );
  }

  const running = st.roblox && st.macroApp;
  const working = running && st.logAgeSecs !== null && st.logAgeSecs < 120;
  const isRev = (st.config?.activeMacro ?? REV) === REV;
  const activeName = st.apps?.find((a) => a.id === st.config?.activeMacro)?.name ?? st.config?.activeMacro ?? "—";

  return (
    <div className="bss-page">
      <section className="jf-strip bss-strip">
        <div className="jf-head">
          <span className={`bss-state ${working ? "on" : running ? "idle" : "off"}`}>
            <span className="dot" /> {busy ?? (!st.desktop ? "Screen is off" : working ? "Macroing" : running ? "Open, not macroing" : st.roblox || st.macroApp ? "Partly open" : "Closed")}
          </span>
          <span className="subtle small">Macro: <strong>{activeName}</strong></span>
          {st.honey !== null && <span className="subtle small">🍯 {fmt(st.honey)}{st.session ? ` · +${fmt(st.session)} this run` : ""}</span>}
          <span className="push-right" />
          {!running ? (
            <button className="btn small play" disabled={!!busy} onClick={() => run("Opening…", () => api.bssAction("start"))}>
              <Play size={14} /> Open
            </button>
          ) : (
            <>
              <button className="btn small ghost" disabled={!!busy} onClick={() => run("Restarting…", () => api.bssAction("restart"))}>
                <RotateCw size={14} /> Restart
              </button>
              <button className="btn small ghost" disabled={!!busy} onClick={() => confirm("Close Roblox and the macro on the server? Macroing stops until you open them again.") && run("Closing…", () => api.bssAction("stop"))}>
                <Square size={14} /> Close
              </button>
            </>
          )}
        </div>
        {st.last && <p className="subtle small bss-last">{st.last}</p>}
      </section>

      {notice && <div className="notice" onClick={() => setNotice(null)}>✓ {notice}</div>}
      {error && <p className="small bss-error">{error}</p>}

      <nav className="tabs bss-tabs" role="tablist">
        {([["screen", <Monitor size={14} />, "Screen"], ["apps", <Download size={14} />, "Macro apps"], ["settings", <Settings2 size={14} />, "Macro settings"], ["desktop", <CalendarClock size={14} />, "Desktop & schedule"]] as [Tab, ReactNode, string][]).map(([k, icon, label]) => (
          <button key={k} role="tab" className={`tab${tab === k ? " active" : ""}`} aria-selected={tab === k} onClick={() => setTab(k)}>
            {icon} {label}
          </button>
        ))}
      </nav>

      {tab === "screen" && <ScreenControl desktop={st.desktop} />}
      {tab === "apps" && <MacroApps st={st} busy={!!busy} run={run} />}
      {tab === "settings" &&
        (isRev ? (
          <RevolutionSettings busy={!!busy} run={run} />
        ) : (
          <p className="subtle">Simple settings are only available for Revolution Macro. Set up <strong>{activeName}</strong> on the Screen tab, in its own window.</p>
        ))}
      {tab === "desktop" && st.config && <DesktopSchedule config={st.config} busy={!!busy} run={run} />}
    </div>
  );
}

type Run = (label: string, f: () => Promise<unknown>, done?: string) => Promise<void>;

/* ------------------------------------------------------------------ screen */

const SPECIAL_KEYS: Record<string, string> = {
  Enter: "Return", Backspace: "BackSpace", Tab: "Tab", Escape: "Escape", Delete: "Delete", Home: "Home", End: "End",
  PageUp: "Prior", PageDown: "Next", ArrowUp: "Up", ArrowDown: "Down", ArrowLeft: "Left", ArrowRight: "Right", " ": "space",
};

function ScreenControl({ desktop }: { desktop: boolean }) {
  const [shot, setShot] = useState<string | null>(null);
  const [live, setLive] = useState(true);
  const [mode, setMode] = useState<"click" | "right" | "double">("click");
  const [text, setText] = useState("");
  const [err, setErr] = useState<string | null>(null);
  const img = useRef<HTMLImageElement>(null);
  const grabbing = useRef(false);

  const grab = useCallback(async () => {
    if (grabbing.current) return;
    grabbing.current = true;
    try {
      setShot(await api.bssScreenshot(45));
    } catch (e) {
      setErr(String(e));
    }
    grabbing.current = false;
  }, []);

  useEffect(() => {
    if (!desktop) return;
    grab();
    if (!live) return;
    const t = setInterval(grab, LIVE_EVERY);
    return () => clearInterval(t);
  }, [desktop, live, grab]);

  const send = async (input: Parameters<typeof api.bssInput>[0]) => {
    setErr(null);
    try {
      await api.bssInput(input);
    } catch (e) {
      setErr(String(e));
    }
    setTimeout(grab, 250);
  };

  /** Page coordinates -> virtual screen pixels. */
  const at = (e: React.MouseEvent) => {
    const el = img.current!;
    const r = el.getBoundingClientRect();
    return { x: Math.round(((e.clientX - r.left) / r.width) * el.naturalWidth), y: Math.round(((e.clientY - r.top) / r.height) * el.naturalHeight) };
  };

  const onKey = (e: React.KeyboardEvent) => {
    if (e.key === "Shift" || e.key === "Control" || e.key === "Alt" || e.key === "Meta") return;
    e.preventDefault();
    const mods = [e.ctrlKey && "ctrl", e.altKey && "alt"].filter(Boolean) as string[];
    const special = SPECIAL_KEYS[e.key] ?? (/^F\d{1,2}$/.test(e.key) ? e.key : null);
    if (mods.length) {
      const k = special ?? (e.key.length === 1 ? e.key.toLowerCase() : null);
      if (k) send({ kind: "key", key: [...mods, k].join("+") });
    } else if (special && e.key !== " ") send({ kind: "key", key: special });
    else if (e.key.length === 1) send({ kind: "text", text: e.key });
  };

  if (!desktop) return <p className="subtle">The virtual screen isn't running. Press <strong>Open</strong> above to start it.</p>;

  return (
    <div className="bss-screen-wrap">
      <div className="bss-toolbar">
        <span className="subtle small">Clicks do:</span>
        {(["click", "double", "right"] as const).map((m) => (
          <button key={m} className={`btn small ghost${mode === m ? " active" : ""}`} onClick={() => setMode(m)}>
            {m === "click" ? "Left click" : m === "double" ? "Double-click" : "Right click"}
          </button>
        ))}
        <span className="push-right" />
        <span className="subtle small">Macro keys:</span>
        <button className="btn small ghost" onClick={() => send({ kind: "key", key: "F1" })} title="Revolution: Start">F1 Start</button>
        <button className="btn small ghost" onClick={() => send({ kind: "key", key: "F2" })} title="Revolution: Pause">F2 Pause</button>
        <button className="btn small ghost" onClick={() => send({ kind: "key", key: "F3" })} title="Revolution: Stop">F3 Stop</button>
        <Switch checked={live} onChange={setLive} label="Live" />
      </div>

      {shot ? (
        <img
          ref={img}
          className="bss-screen bss-live"
          src={shot}
          alt="The server's Bee Swarm screen. Click to click there; type to type."
          tabIndex={0}
          draggable={false}
          onClick={(e) => send({ kind: mode, ...at(e) })}
          onContextMenu={(e) => {
            e.preventDefault();
            send({ kind: "right", ...at(e) });
          }}
          onWheel={(e) => send({ kind: "scroll", ...at(e), dir: e.deltaY < 0 ? "up" : "down", amount: 2 })}
          onKeyDown={onKey}
        />
      ) : (
        <p className="subtle small">Loading the screen…</p>
      )}

      <form
        className="bss-type"
        onSubmit={(e) => {
          e.preventDefault();
          if (text) send({ kind: "text", text }).then(() => setText(""));
        }}
      >
        <Keyboard size={15} />
        <input className="search" placeholder="Type text into the selected box (or click the screen and just type)" value={text} onChange={(e) => setText(e.target.value)} maxLength={500} />
        <button className="btn small" type="submit" disabled={!text}>Send</button>
        <button className="btn small ghost" type="button" onClick={() => send({ kind: "key", key: "Return" })}>Enter</button>
      </form>
      {err && <p className="small bss-error">{err}</p>}
      <p className="subtle small">
        A picture of the server's screen, refreshed about every 1.5 s. Clicks, scrolling and typing go to the server. For smooth play, use the Bee Swarm viewer app on your PC.
      </p>
    </div>
  );
}

/* ------------------------------------------------------------------ macro apps */

function MacroApps({ st, busy, run }: { st: BssStatus; busy: boolean; run: Run }) {
  const [url, setUrl] = useState("");
  const file = useRef<HTMLInputElement>(null);
  const apps = st.apps ?? [];
  const activeId = st.config?.activeMacro;

  return (
    <div className="bss-section">
      <p className="subtle small">
        Macro apps are Flatpaks on the server's virtual desktop. One runs at a time, next to Roblox. Install them from a <code>.flatpak</code> file or a download link (for example a GitHub release).
      </p>
      <ul className="bss-apps">
        {apps.map((a) => (
          <li key={a.id} className={a.id === activeId ? "current" : ""}>
            <div>
              <strong>{a.name}</strong> {a.version && <span className="subtle small">{a.version}</span>}
              <div className="subtle small">{a.id}</div>
            </div>
            {a.id === activeId ? (
              <span className="bss-in-use">In use</span>
            ) : (
              <button className="btn small" disabled={busy} onClick={() => run("Switching…", () => api.bssSetActive(a.id), `${a.name} is now the macro that runs.`)}>
                Use this one
              </button>
            )}
            <button
              className="btn small ghost"
              disabled={busy || apps.length < 2}
              title={apps.length < 2 ? "Install another macro first" : `Remove ${a.name}`}
              onClick={() => confirm(`Remove ${a.name} from the server? Its settings stay, so reinstalling picks them up again.`) && run("Removing…", () => api.bssRemove(a.id), `${a.name} removed.`)}
            >
              <Trash2 size={14} />
            </button>
          </li>
        ))}
        {apps.length === 0 && <li className="subtle">No macro apps installed yet.</li>}
      </ul>

      <h3 className="bss-h">Add a macro app</h3>
      <div className="bss-add">
        <input
          ref={file}
          type="file"
          accept=".flatpak"
          hidden
          onChange={(e) => {
            const f = e.target.files?.[0];
            e.target.value = "";
            if (f) run(`Installing ${f.name}…`, () => api.bssInstallFile(f), `${f.name} installed. Pick "Use this one" to run it.`);
          }}
        />
        <button className="btn" disabled={busy} onClick={() => file.current?.click()}>
          <Upload size={15} /> Choose a .flatpak file
        </button>
        <span className="subtle small">or</span>
        <form
          className="bss-url"
          onSubmit={(e) => {
            e.preventDefault();
            const u = url.trim();
            if (u) run("Downloading and installing…", () => api.bssInstallUrl(u).then(() => setUrl("")), "Installed. Pick \"Use this one\" to run it.");
          }}
        >
          <Link2 size={15} />
          <input className="search" placeholder="https://…/SomeMacro.flatpak" value={url} onChange={(e) => setUrl(e.target.value)} />
          <button className="btn" type="submit" disabled={busy || !url.trim()}>Install</button>
        </form>
      </div>
      <p className="subtle small">Only install macros from their official site or GitHub: a macro app can control everything on the virtual desktop.</p>
    </div>
  );
}

/* ------------------------------------------------------------------ Revolution settings */

const FIELD_NAMES: Record<string, string> = {
  pinetree: "Pine Tree", blueflower: "Blue Flower", bamboo: "Bamboo", stump: "Stump", mountain: "Mountain Top", rose: "Rose", pepper: "Pepper Patch",
  coconut: "Coconut", strawberry: "Strawberry", pumpkin: "Pumpkin", cactus: "Cactus", pineapple: "Pineapple", spider: "Spider", mushroom: "Mushroom",
  clover: "Clover", sunflower: "Sunflower", dandelion: "Dandelion",
};

const GROUPS: { title: string; keys: [string, string][] }[] = [
  { title: "Quests", keys: [["quest.blackBear", "Black Bear"], ["quest.buckoBee", "Bucko Bee"], ["quest.polarBear", "Polar Bear"], ["quest.brownBear", "Brown Bear"], ["quest.rileyBee", "Riley Bee"]] },
  {
    title: "Dispensers",
    keys: [["dispensers.wealthClock", "Wealth Clock"], ["dispensers.glue", "Glue"], ["dispensers.blueberry", "Blueberry"], ["dispensers.strawberry", "Strawberry"], ["dispensers.coconut", "Coconut"], ["dispensers.treat", "Treat"], ["dispensers.honey", "Honey"], ["dispensers.royalJelly", "Royal Jelly"], ["dispensers.antPass", "Ant Pass"], ["dispensers.roboPass", "Robo Pass"]],
  },
  { title: "Beesmas", keys: [["beesmas.stockings", "Stockings"], ["beesmas.honeyWreath", "Honey Wreath"], ["beesmas.beesmasFeast", "Beesmas Feast"], ["beesmas.gingerbreadHouse", "Gingerbread House"], ["beesmas.snowMachine", "Snow Machine"], ["beesmas.candles", "Candles"], ["beesmas.samovar", "Samovar"], ["beesmas.lidArt", "Lid Art"]] },
  { title: "Boosts & planters", keys: [["boost.blueBooster", "Blue Field Booster"], ["boost.redBooster", "Red Field Booster"], ["boost.mountainBooster", "Mountain Top Booster"], ["planters.auto", "Auto planters"]] },
  { title: "Discord pings", keys: [["discord.disconnectEnabled", "Disconnected"], ["discord.reconnectErrorEnabled", "Couldn't reconnect"], ["discord.unexpectedDeathEnabled", "Unexpected death"], ["discord.planterMissingEnabled", "Planter missing"]] },
];

function RevolutionSettings({ busy, run }: { busy: boolean; run: Run }) {
  const [orig, setOrig] = useState<RevSettings | null>(null);
  const [d, setD] = useState<RevSettings | null>(null);
  const [err, setErr] = useState<string | null>(null);

  const load = useCallback(() => api.bssRevGet().then((v) => { setOrig(v); setD(JSON.parse(JSON.stringify(v))); }).catch((e) => setErr(String(e))), []);
  useEffect(() => { load(); }, [load]);

  if (err) return <p className="small bss-error">{err}</p>;
  if (!d || !orig) return <p className="subtle">Reading the macro's settings…</p>;

  const setV = (k: string, v: boolean | number) => setD({ ...d, values: { ...d.values, [k]: v } });
  const changedValues = Object.fromEntries(Object.entries(d.values).filter(([k, v]) => orig.values[k] !== v));
  const fieldChanged = d.field !== orig.field || d.pattern !== orig.pattern || d.minutes !== orig.minutes || d.backpack !== orig.backpack;
  const hookChanged = d.webhookUrl !== orig.webhookUrl;
  const dirty = Object.keys(changedValues).length > 0 || fieldChanged || hookChanged;

  const save = () =>
    run(
      "Saving…",
      async () => {
        const r = await api.bssRevSet({
          ...(Object.keys(changedValues).length ? { values: changedValues } : {}),
          ...(hookChanged ? { webhookUrl: d.webhookUrl } : {}),
          ...(fieldChanged ? { field: d.field, pattern: d.pattern, minutes: d.minutes, backpack: d.backpack } : {}),
        });
        await load();
        return r;
      },
      "Saved. If the macro was open it was reopened: press Start (F1) to carry on macroing, or turn on \"Press Start automatically\".",
    );

  const num = (k: string, label: string, min: number, max: number, hint: string) => (
    <label className="setting">
      <span className="setting-label">{label}</span>
      <input className="search" type="number" min={min} max={max} value={Number(d.values[k] ?? 0)} onChange={(e) => setV(k, Math.max(min, Math.min(max, Math.round(Number(e.target.value) || 0))))} />
      <span className="subtle small">{hint}</span>
    </label>
  );

  return (
    <div className="bss-section">
      <h3 className="bss-h">Gathering</h3>
      <div className="settings-grid">
        <label className="setting">
          <span className="setting-label">Field</span>
          <select className="select" value={d.field} onChange={(e) => setD({ ...d, field: e.target.value })}>
            {d.fields.map((f) => <option key={f} value={f}>{FIELD_NAMES[f] ?? f}</option>)}
          </select>
        </label>
        <label className="setting">
          <span className="setting-label">Pattern</span>
          <select className="select" value={d.pattern} onChange={(e) => setD({ ...d, pattern: e.target.value })}>
            {d.patterns.map((p) => <option key={p} value={p}>{p}</option>)}
          </select>
          <span className="subtle small">AI Gather needs the screen at 1366×768 or bigger.</span>
        </label>
        <label className="setting">
          <span className="setting-label">Gather time (minutes)</span>
          <input className="search" type="number" min={1} max={60} value={d.minutes} onChange={(e) => setD({ ...d, minutes: Math.max(1, Math.min(60, Math.round(Number(e.target.value) || 1))) })} />
        </label>
        <label className="setting">
          <span className="setting-label">Go home at backpack %</span>
          <input className="search" type="number" min={50} max={100} value={d.backpack} onChange={(e) => setD({ ...d, backpack: Math.max(50, Math.min(100, Math.round(Number(e.target.value) || 95))) })} />
        </label>
      </div>

      {GROUPS.map((g) => (
        <div key={g.title}>
          <h3 className="bss-h">{g.title}</h3>
          {g.title === "Discord pings" && (
            <div className="settings-grid">
              <label className="setting bss-wide">
                <span className="setting-label">Discord webhook</span>
                <input className="search" placeholder="https://discord.com/api/webhooks/…" value={d.webhookUrl} onChange={(e) => setD({ ...d, webhookUrl: e.target.value })} />
                <span className="subtle small">Hourly reports and the pings below go to this channel. Keep the link private.</span>
              </label>
              <div className="setting">
                <span className="setting-label">Reports</span>
                <Switch checked={!!d.values["discord.enabled"]} onChange={(v) => setV("discord.enabled", v)} label="Send to Discord" />
              </div>
            </div>
          )}
          <div className="bss-switches">
            {g.keys.map(([k, label]) => <Switch key={k} checked={!!d.values[k]} onChange={(v) => setV(k, v)} label={label} />)}
          </div>
        </div>
      ))}

      <h3 className="bss-h">Other</h3>
      <div className="settings-grid">
        {num("player.moveSpeed", "Movement speed", 0, 60, "Your unbuffed speed from the in-game stats.")}
        {num("join.preferredHiveSlot", "Hive slot", 1, 6, "1 is closest to the red cannon.")}
        {num("join.reconnectAfterHours", "Rejoin every (hours)", 0, 48, "0 = never. 12 keeps servers from getting laggy.")}
      </div>

      <div className="settings-actions">
        <button className="btn play" disabled={busy || !dirty} onClick={save}>Save macro settings</button>
        <button className="btn ghost" disabled={busy || !dirty} onClick={() => setD(JSON.parse(JSON.stringify(orig)))}>Undo changes</button>
        <span className="subtle small">Saving closes and reopens the macro (it can't change settings while it's open). A backup is kept.</span>
      </div>
    </div>
  );
}

/* ------------------------------------------------------------------ desktop & schedule */

function DesktopSchedule({ config, busy, run }: { config: BssConfig; busy: boolean; run: Run }) {
  const [d, setD] = useState<BssConfig>(config);
  useEffect(() => setD(config), [config]);
  const dirty = JSON.stringify(d) !== JSON.stringify(config);
  const daily = !!(d.runFrom || d.runUntil);

  return (
    <div className="bss-section">
      <h3 className="bss-h">Virtual desktop</h3>
      <div className="settings-grid">
        <label className="setting">
          <span className="setting-label">Screen size</span>
          <select className="select" value={d.resolution} onChange={(e) => setD({ ...d, resolution: e.target.value as BssConfig["resolution"] })}>
            <option value="1366x768">1366 × 768 (lightest)</option>
            <option value="1600x900">1600 × 900</option>
            <option value="1920x1080">1920 × 1080 (sharpest, heaviest)</option>
          </select>
          <span className="subtle small">Changing it reopens Roblox and the macro.</span>
        </label>
      </div>
      <div className="bss-switches">
        <Switch checked={d.autostart} onChange={(v) => setD({ ...d, autostart: v })} label="Open Roblox and the macro after the server restarts" />
        <Switch checked={d.resume ?? true} onChange={(v) => setD({ ...d, resume: v })} label="If the macro was running when the server went down, start it again" />
        <Switch checked={d.autoMacro} onChange={(v) => setD({ ...d, autoMacro: v })} label="Press Start automatically whenever the macro opens" />
      </div>

      <h3 className="bss-h">Schedule</h3>
      <div className="settings-grid">
        <label className="setting">
          <span className="setting-label">Fresh restart every (hours)</span>
          <input className="search" type="number" min={0} max={168} value={d.restartHours} onChange={(e) => setD({ ...d, restartHours: Math.max(0, Math.min(168, Math.round(Number(e.target.value) || 0))) })} />
          <span className="subtle small">0 = off. Closes and reopens everything, which clears Roblox's slow memory build-up.</span>
        </label>
        <div className="setting">
          <span className="setting-label">Only run at certain times</span>
          <Switch checked={daily} onChange={(v) => setD({ ...d, runFrom: v ? "08:00" : "", runUntil: v ? "23:00" : "" })} label={daily ? "On" : "Off (runs all day)"} />
        </div>
        {daily && (
          <>
            <label className="setting">
              <span className="setting-label">Open at</span>
              <input className="search" type="time" value={d.runFrom} onChange={(e) => setD({ ...d, runFrom: e.target.value })} />
            </label>
            <label className="setting">
              <span className="setting-label">Close at</span>
              <input className="search" type="time" value={d.runUntil} onChange={(e) => setD({ ...d, runUntil: e.target.value })} />
              <span className="subtle small">Server time. Turn on "Press Start automatically" so it macros when it opens.</span>
            </label>
          </>
        )}
      </div>

      <div className="settings-actions">
        <button className="btn play" disabled={busy || !dirty} onClick={() => run("Saving…", () => api.bssConfigSet(d), "Desktop and schedule saved.")}>Save</button>
        <button className="btn ghost" disabled={busy || !dirty} onClick={() => setD(config)}>Undo changes</button>
      </div>
    </div>
  );
}
