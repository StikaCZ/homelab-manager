import { useEffect, useState } from "react";
import { Pause, Play, Telescope, X } from "lucide-react";
import { api, errorText } from "./api";
import type { ChunkyStart, ChunkyStatus, ChunkyTask, DhStart, DhStatus } from "./types";

const WORLDS: Record<string, string> = {
  "minecraft:overworld": "Overworld",
  "minecraft:the_nether": "Nether",
  "minecraft:the_end": "End",
};
const SIZES = [1000, 2000, 3000, 5000, 8000, 10000, 15000, 20000, 30000];
/** Distant Horizons only makes the far-away view, so it can go much further. */
const DH_SIZES = [5000, 10000, 20000, 30000, 50000];
/** Measured on a real server: about 4.7 KB of disk per generated chunk. */
const KB_PER_CHUNK = 4.7;
const worldName = (w: string) => WORLDS[w] ?? w.replace(/^minecraft:/, "");

/** Chunky (World tab, Minecraft): generate the world ahead of time so exploring doesn't lag. */
export function ChunkyCard() {
  const [st, setSt] = useState<ChunkyStatus | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [confirm, setConfirm] = useState<string | null>(null);
  const [job, setJob] = useState<ChunkyStart>({ world: "overworld", shape: "square", radius: 3000, center: "spawn" });
  const [custom, setCustom] = useState(false);
  const [customSize, setCustomSize] = useState(false);

  async function load() {
    try {
      const s = await api.chunkyStatus();
      setSt(s);
      setError(null);
    } catch (e) {
      setError(errorText(e));
    }
  }
  useEffect(() => {
    load();
  }, []);
  // Refresh while it's working.
  const working = (st?.tasks.some((t) => t.state === "running") || st?.dh?.running) ?? false;
  useEffect(() => {
    if (!working) return;
    // Each check asks the Minecraft server several things, so not too often, and not while hidden.
    const t = setInterval(() => !document.hidden && load(), 10000);
    return () => clearInterval(t);
  }, [working]);
  useEffect(() => {
    if (!confirm) return;
    const t = setTimeout(() => setConfirm(null), 6000);
    return () => clearTimeout(t);
  }, [confirm]);

  async function run(label: string, work: () => Promise<string | void>) {
    setBusy(label);
    setError(null);
    setNotice(null);
    setConfirm(null);
    try {
      const msg = await work();
      if (msg) setNotice(msg);
      await load();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(null);
    }
  }

  if (!st) {
    return (
      <>
        <h3 className="maint-heading">Pre-generate the world (Chunky)</h3>
        {error ? <div className="logs-error">{error}</div> : <p className="subtle small"><span className="spinner" /> Checking Chunky…</p>}
      </>
    );
  }

  const active = st.tasks.filter((t) => t.state !== "done");
  const blocked = !st.online || !st.installed || !!busy;

  return (
    <>
      <h3 className="maint-heading">Pre-generate the world (Chunky)</h3>
      <p className="subtle small chunky-intro">
        Builds the land around spawn ahead of time, so exploring and flying don't lag and the map fills in. It runs in the background and takes a while for big areas.
      </p>
      {error && <div className="logs-error">{error}</div>}
      {notice && !error && <div className="notice" onClick={() => setNotice(null)}>✓ {notice}</div>}

      {!st.installed ? (
        <p className="subtle small">Chunky isn't installed. Add it in the <strong>Mods</strong> tab (search "Chunky"), then restart the server.</p>
      ) : (
        <>
          {st.note && <p className="subtle small">{st.note}</p>}

          {active.length > 0 && (
            <ul className="mod-list chunky-tasks">
              {active.map((t) => (
                <TaskRow key={t.world} t={t} busy={busy} disabled={blocked} confirm={confirm} players={st.players} auto={st.autoPause}
                  onPause={() => run("pause", () => api.chunkyAction("pause"))}
                  onContinue={() => run("continue", () => api.chunkyAction("continue"))}
                  onCancel={() => (confirm === `cancel:${t.world}` ? run("cancel", () => api.chunkyAction("cancel")) : setConfirm(`cancel:${t.world}`))}
                />
              ))}
            </ul>
          )}
          {st.tasks.filter((t) => t.state === "done").map((t) => (
            <p key={t.world} className="subtle small">✓ {worldName(t.world)}: finished ({t.chunks.toLocaleString()} chunks{t.radius ? `, ${t.radius.toLocaleString()} blocks out` : ""}).</p>
          ))}

          <label className="setting-row chunky-auto">
            <span className="switch">
              <input type="checkbox" checked={st.autoPause} disabled={!!busy} onChange={() => run("auto", () => api.chunkyAuto(!st.autoPause))} />
              <span className="slider" />
              <span className="switch-label" style={{ width: "auto" }}>Pause while people are playing, carry on when the server is empty</span>
            </span>
          </label>
          {st.oldAuto && !st.autoPause && <p className="subtle small">An older pause-while-playing job is set up on the server. Turning this on replaces it.</p>}

          <form
            className="new-world chunky-new"
            onSubmit={(e) => {
              e.preventDefault();
              const replacing = active.some((t) => t.world === `minecraft:${job.world}`);
              if (replacing && confirm !== "start") return setConfirm("start");
              run("start", () => api.chunkyStart(custom ? { ...job, center: "custom", x: job.x ?? 0, z: job.z ?? 0 } : { ...job, center: "spawn" }));
            }}
          >
            <label>
              <span>World</span>
              <select className="select" value={job.world} onChange={(e) => setJob({ ...job, world: e.target.value as ChunkyStart["world"] })}>
                <option value="overworld">Overworld</option><option value="the_nether">Nether</option><option value="the_end">End</option>
              </select>
            </label>
            <label>
              <span>How far out</span>
              <select
                className="select"
                value={customSize ? "custom" : job.radius}
                onChange={(e) => (e.target.value === "custom" ? setCustomSize(true) : (setCustomSize(false), setJob({ ...job, radius: Number(e.target.value) })))}
              >
                {SIZES.map((r) => <option key={r} value={r}>{r.toLocaleString()} blocks{hint(r)}</option>)}
                <option value="custom">Your own size…</option>
              </select>
            </label>
            {customSize && (
              <label>
                <span>Blocks from the centre</span>
                <input className="search" type="number" min={100} max={100000} step={100} required value={job.radius} onChange={(e) => setJob({ ...job, radius: Number(e.target.value) })} />
              </label>
            )}
            <label>
              <span>Shape</span>
              <select className="select" value={job.shape} onChange={(e) => setJob({ ...job, shape: e.target.value as ChunkyStart["shape"] })}>
                <option value="square">Square</option><option value="circle">Circle (a bit quicker)</option>
              </select>
            </label>
            <label>
              <span>Centre</span>
              <select className="select" value={custom ? "custom" : "spawn"} onChange={(e) => setCustom(e.target.value === "custom")}>
                <option value="spawn">World spawn</option><option value="custom">Somewhere else…</option>
              </select>
            </label>
            {custom && (
              <>
                <label>
                  <span>X</span>
                  <input className="search" type="number" required value={job.x ?? ""} onChange={(e) => setJob({ ...job, x: e.target.value === "" ? undefined : Number(e.target.value) })} />
                </label>
                <label>
                  <span>Z</span>
                  <input className="search" type="number" required value={job.z ?? ""} onChange={(e) => setJob({ ...job, z: e.target.value === "" ? undefined : Number(e.target.value) })} />
                </label>
              </>
            )}
            <div className="new-world-actions">
              <button className={`btn ${confirm === "start" ? "danger" : "play"}`} type="submit" disabled={blocked}>
                {busy === "start" ? <><span className="spinner" /> Starting…</> : confirm === "start" ? "Yes, start over" : <><Play size={14} /> Start generating</>}
              </button>
              <span className="subtle small">
                About {estimate(job).toLocaleString()} chunks, roughly {diskSize(estimate(job))} of disk. Uses a lot of CPU while it runs{st.autoPause ? ", but pauses when someone joins" : ""}.
              </span>
            </div>
          </form>
        </>
      )}

      {st.dh && <DhSection dh={st.dh} st={st} busy={busy} run={run} />}
    </>
  );
}

/** Distant Horizons: make the far-away view for a big area, after Chunky is done. */
function DhSection({ dh, st, busy, run }: { dh: DhStatus; st: ChunkyStatus; busy: string | null; run: (label: string, work: () => Promise<string | void>) => Promise<void> }) {
  const [job, setJob] = useState<DhStart>({ world: "overworld", radius: 20000, center: st.tasks.length ? "chunky" : "spawn" });
  const [customSize, setCustomSize] = useState(false);
  const [customCenter, setCustomCenter] = useState(false);
  const chunkyBusy = st.tasks.some((t) => t.state !== "done");
  const state = dh.running
    ? "Working"
    : dh.wanted
      ? chunkyBusy ? "Waiting for Chunky to finish" : st.players > 0 ? "Waiting for everyone to leave" : st.autoPause ? "Starting within a minute" : "Stopped"
      : dh.finished ? "Finished" : null;
  return (
    <>
      <h3 className="maint-heading"><Telescope size={15} /> Far view (Distant Horizons)</h3>
      <p className="subtle small chunky-intro">
        Builds the far-away view players with Distant Horizons see, much further than Chunky can go. It only makes the view, not real land, so it's quick and small.
        {st.autoPause ? " It waits until Chunky is done and stops while people are playing." : " Turn on \"Pause while people are playing\" above so it waits for Chunky and for empty servers."}
      </p>
      {state && dh.world && (
        <ul className="mod-list chunky-tasks">
          <li className="mod-row chunky-task">
            <div className="mod-name">
              <strong>{worldName(dh.world)}{dh.radius ? ` · ${dh.radius.toLocaleString()} blocks out` : ""} · {state}</strong>
              {dh.percent != null && <div className="meter big"><div className="meter-fill" style={{ width: `${Math.min(dh.percent, 100)}%` }} /></div>}
              <span className="subtle small">
                {[dh.percent != null && `${dh.percent.toFixed(1)}%`, dh.eta && dh.running && `about ${dh.eta} left`, dh.rate != null && `${Math.round(dh.rate)} chunks/s`].filter(Boolean).join(" · ") || "Progress shows once it's working."}
              </span>
            </div>
            {dh.wanted && (
              <div className="chunky-buttons">
                <button className="btn small ghost" disabled={!!busy} onClick={() => run("dhstop", () => api.dhStop())}>
                  {busy === "dhstop" ? <span className="spinner" /> : <X size={14} />} Stop
                </button>
              </div>
            )}
          </li>
        </ul>
      )}
      <form
        className="new-world chunky-new"
        onSubmit={(e) => {
          e.preventDefault();
          run("dhstart", () => api.dhStart(customCenter ? { ...job, center: "custom", x: job.x ?? 0, z: job.z ?? 0 } : job));
        }}
      >
        <label>
          <span>World</span>
          <select className="select" value={job.world} onChange={(e) => setJob({ ...job, world: e.target.value as DhStart["world"] })}>
            <option value="overworld">Overworld</option><option value="the_nether">Nether</option><option value="the_end">End</option>
          </select>
        </label>
        <label>
          <span>How far out</span>
          <select className="select" value={customSize ? "custom" : job.radius} onChange={(e) => (e.target.value === "custom" ? setCustomSize(true) : (setCustomSize(false), setJob({ ...job, radius: Number(e.target.value) })))}>
            {DH_SIZES.map((r) => <option key={r} value={r}>{r.toLocaleString()} blocks</option>)}
            <option value="custom">Your own size…</option>
          </select>
        </label>
        {customSize && (
          <label>
            <span>Blocks from the centre</span>
            <input className="search" type="number" min={512} max={100000} step={500} required value={job.radius} onChange={(e) => setJob({ ...job, radius: Number(e.target.value) })} />
          </label>
        )}
        <label>
          <span>Centre</span>
          <select className="select" value={customCenter ? "custom" : job.center} onChange={(e) => (e.target.value === "custom" ? setCustomCenter(true) : (setCustomCenter(false), setJob({ ...job, center: e.target.value as DhStart["center"] })))}>
            <option value="spawn">World spawn</option>
            {st.tasks.length > 0 && <option value="chunky">Same as Chunky</option>}
            <option value="custom">Somewhere else…</option>
          </select>
        </label>
        {customCenter && (
          <>
            <label><span>X</span><input className="search" type="number" required value={job.x ?? ""} onChange={(e) => setJob({ ...job, x: e.target.value === "" ? undefined : Number(e.target.value) })} /></label>
            <label><span>Z</span><input className="search" type="number" required value={job.z ?? ""} onChange={(e) => setJob({ ...job, z: e.target.value === "" ? undefined : Number(e.target.value) })} /></label>
          </>
        )}
        <div className="new-world-actions">
          <button className="btn play" type="submit" disabled={!st.online || !!busy}>
            {busy === "dhstart" ? <><span className="spinner" /> Starting…</> : <><Telescope size={14} /> {dh.wanted ? "Start over with these" : "Build far view"}</>}
          </button>
          <span className="subtle small">Players see this far if their Distant Horizons render distance is set high enough.</span>
        </div>
      </form>
    </>
  );
}

function TaskRow(p: {
  t: ChunkyTask;
  busy: string | null;
  disabled: boolean;
  confirm: string | null;
  players: number;
  auto: boolean;
  onPause: () => void;
  onContinue: () => void;
  onCancel: () => void;
}) {
  const { t } = p;
  const running = t.state === "running";
  const asking = p.confirm === `cancel:${t.world}`;
  const detail = running
    ? [`${t.percent.toFixed(1)}%`, `${t.chunks.toLocaleString()} chunks`, t.eta && `about ${eta(t.eta)} left`, t.rate != null && `${t.rate} chunks/s`].filter(Boolean).join(" · ")
    : `Paused at about ${t.percent.toFixed(0)}% (${t.chunks.toLocaleString()} chunks)${p.auto && p.players > 0 ? " · carries on when everyone leaves" : ""}`;
  return (
    <li className="mod-row chunky-task">
      <div className="mod-name">
        <strong>{worldName(t.world)}{t.radius ? ` · ${t.radius.toLocaleString()} blocks out` : ""}{t.shape ? ` · ${t.shape}` : ""}</strong>
        <div className="meter big"><div className="meter-fill" style={{ width: `${Math.min(t.percent, 100)}%` }} /></div>
        <span className="subtle small">{detail}</span>
      </div>
      <div className="chunky-buttons">
        {running ? (
          <button className="btn small ghost" disabled={p.disabled} onClick={p.onPause} title="Pause and save progress">
            {p.busy === "pause" ? <span className="spinner" /> : <Pause size={14} />} Pause
          </button>
        ) : (
          <button className="btn small play" disabled={p.disabled} onClick={p.onContinue}>
            {p.busy === "continue" ? <span className="spinner" /> : <Play size={14} />} Continue
          </button>
        )}
        <button className={`btn small ${asking ? "danger" : "ghost"}`} disabled={p.disabled} onClick={p.onCancel} title="Stop and forget this job (generated land stays)">
          {p.busy === "cancel" ? <span className="spinner" /> : <X size={14} />} {asking ? "Yes, cancel" : "Cancel"}
        </button>
      </div>
    </li>
  );
}

/** "1:55:36" → "1 h 55 min"; "12:05" → "12 min". */
function eta(s: string): string {
  const parts = s.split(":").map(Number);
  if (parts.some(Number.isNaN)) return s;
  const [h, m] = parts.length === 3 ? [parts[0], parts[1]] : [0, parts[0]];
  if (h >= 24) return `${Math.floor(h / 24)} d ${h % 24} h`;
  if (h > 0) return `${h} h ${m} min`;
  return m > 0 ? `${m} min` : "under a minute";
}

function estimate(j: ChunkyStart): number {
  const r = j.radius / 16;
  return Math.round(j.shape === "circle" ? Math.PI * r * r : (2 * r + 1) ** 2);
}

function diskSize(chunks: number): string {
  const gb = (chunks * KB_PER_CHUNK) / 1024 / 1024;
  return gb < 1 ? `${Math.max(1, Math.round(gb * 1024))} MB` : `${gb < 10 ? gb.toFixed(1) : Math.round(gb)} GB`;
}

function hint(r: number): string {
  if (r === 1000) return " (quick)";
  if (r === 3000) return " (good start)";
  if (r >= 15000) return " (days, lots of disk)";
  if (r >= 8000) return " (takes many hours)";
  return "";
}
