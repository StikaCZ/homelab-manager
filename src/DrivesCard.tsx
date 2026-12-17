import { useEffect, useState } from "react";
import { ArrowRightLeft, HardDrive } from "lucide-react";
import { api, errorText } from "./api";
import { bytes } from "./format";
import type { Drive, DrivesReport } from "./types";

const VERDICT = { good: "Healthy", watch: "Keep an eye on it", bad: "Failing" };
const STAGE: Record<string, string> = {
  copying: "Copying (the server keeps running)…",
  stopping: "Stopping the server to copy the last changes…",
  switching: "Switching to the new disk…",
  starting: "Starting the server from the new disk…",
};

/** Disk page: health of every drive, and moving Minecraft onto an SSD. */
export function DrivesCard() {
  const [r, setR] = useState<DrivesReport | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [erase, setErase] = useState<string | null>(null);
  const [typed, setTyped] = useState("");
  const [loading, setLoading] = useState(false);

  async function load() {
    setLoading(true);
    try {
      setR(await api.drivesReport());
      setError(null);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setLoading(false);
    }
  }
  useEffect(() => {
    load();
  }, []);
  // Follow a move while it runs.
  const moving = !!r?.moving?.active;
  useEffect(() => {
    if (!moving) return;
    // The full report is heavy (disk sizes, health checks): one at a time, every 15 s.
    let inFlight = false;
    const t = setInterval(async () => {
      if (document.hidden || inFlight) return;
      inFlight = true;
      try { await load(); } finally { inFlight = false; }
    }, 15000);
    return () => clearInterval(t);
  }, [moving]);

  async function run(key: string, work: () => Promise<string>) {
    setBusy(key);
    setError(null);
    setNotice(null);
    try {
      setNotice(await work());
      setErase(null);
      setTyped("");
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(null);
      load();
    }
  }

  const mcOnOwnDisk = !!r?.minecraftOn && !!r.drives.find((d) => d.name === r.minecraftOn && !d.system);
  const spare = (r?.drives ?? []).filter((d) => !d.system && (!d.inUse || d.prepared));

  return (
    <section className="nightly page-card">
      <div className="nightly-head">
        <strong><HardDrive size={14} /> Drives</strong>
        <button className="btn ghost small" disabled={loading || !!busy} onClick={load}>{loading ? <span className="spinner" /> : "Check again"}</button>
      </div>
      <div className="nightly-body">
        {error && <div className="logs-error">{error}</div>}
        {notice && !error && <div className="notice" onClick={() => setNotice(null)}>✓ {notice}</div>}
        {!r && !error && <p className="subtle small"><span className="spinner" /> Reading drive health… (the first time it sets up a small checker, which takes a minute)</p>}
        {r?.note && <p className="subtle small">{r.note}</p>}
        {r?.drives.map((d) => <DriveRow key={d.name} d={d} minecraft={r.minecraftOn === d.name} />)}

        {r && (
          <>
            <h4 className="nightly-sub"><ArrowRightLeft size={14} /> Move Minecraft to a faster disk</h4>
            {r.moving && (r.moving.active || r.moving.stage === "failed") ? (
              <p className={r.moving.stage === "failed" ? "logs-error" : "small"}>
                {r.moving.active && <span className="spinner" />} {r.moving.stage === "failed" ? `The move failed: ${r.moving.note}` : STAGE[r.moving.stage] ?? r.moving.note}
              </p>
            ) : mcOnOwnDisk ? (
              <>
                <p className="small">✓ Minecraft runs from <strong>{r.minecraftOn}</strong> ({bytes(r.minecraftSize)}).</p>
                {r.oldCopy && (
                  <div className="row-between">
                    <span className="small">The old copy is still on the hard drive. Once the server has run fine for a few days, you can delete it.</span>
                    {erase === "old" ? (
                      <button className="btn small danger" disabled={!!busy} onClick={() => run("old", api.mcMoveCleanup)}>Yes, delete the old copy</button>
                    ) : (
                      <button className="btn small ghost" disabled={!!busy} onClick={() => setErase("old")}>{busy === "old" ? <span className="spinner" /> : "Delete old copy…"}</button>
                    )}
                  </div>
                )}
              </>
            ) : spare.length === 0 ? (
              <p className="subtle small">
                Put a second disk (an SSD) in the server and it shows up here. The Minecraft folder is {bytes(r.minecraftSize)}, so even a small 120 GB SSD is plenty. Debian stays on the old disk.
              </p>
            ) : (
              spare.map((d) => (
                <div key={d.name} className="drive-row">
                  <div className="drive-title">
                    <strong>{d.name}</strong> <span className="subtle">{d.model} · {bytes(d.size)}</span>
                    {d.prepared && <span className="badge good">Ready</span>}
                  </div>
                  {!d.prepared ? (
                    erase === d.name ? (
                      <div className="install-row">
                        <span className="small">This <strong>erases everything</strong> on {d.name}. Type <strong>{d.name}</strong> to confirm:</span>
                        <input className="search" value={typed} onChange={(e) => setTyped(e.target.value)} placeholder={d.name} autoFocus />
                        <button className="btn small danger" disabled={typed.trim() !== d.name || !!busy} onClick={() => run(d.name, () => api.drivePrepare(d.name, typed.trim()))}>
                          {busy === d.name ? <><span className="spinner" /> Formatting…</> : "Erase and set up"}
                        </button>
                        <button className="btn small ghost" onClick={() => { setErase(null); setTyped(""); }}>Cancel</button>
                      </div>
                    ) : (
                      <div className="row-between">
                        <span className="small">Step 1: set it up for the server (erases it).</span>
                        <button className="btn small" disabled={!!busy || d.inUse} onClick={() => { setErase(d.name); setTyped(""); }}>Set up {d.name}…</button>
                      </div>
                    )
                  ) : (
                    <div className="row-between">
                      <span className="small">
                        Step 2: copy Minecraft ({bytes(r.minecraftSize)}) onto it. Players can keep playing while it copies; then the server stops for about a minute to switch. The old copy is kept until you delete it.
                      </span>
                      {erase === `move:${d.name}` ? (
                        <button className="btn small play" disabled={!!busy} onClick={() => run(`move:${d.name}`, () => api.mcMoveTo(d.name))}>Yes, move it</button>
                      ) : (
                        <button className="btn small" disabled={!!busy || d.size < r.minecraftSize * 1.2} onClick={() => setErase(`move:${d.name}`)}>
                          {busy === `move:${d.name}` ? <span className="spinner" /> : "Move Minecraft here…"}
                        </button>
                      )}
                    </div>
                  )}
                </div>
              ))
            )}
            {r.moving?.stage === "done" && !r.moving.active && !mcOnOwnDisk && <p className="subtle small">{r.moving.note}</p>}
          </>
        )}
      </div>
    </section>
  );
}

function DriveRow({ d, minecraft }: { d: Drive; minecraft: boolean }) {
  const h = d.health;
  const years = h?.hours ? h.hours / 8766 : null;
  return (
    <div className="drive-row">
      <div className="drive-title">
        <strong>{d.name}</strong>
        <span className="subtle">{d.model || "Unknown"} · {bytes(d.size)} · {d.ssd ? "SSD" : "hard drive"}</span>
        {d.system && <span className="badge">Debian</span>}
        {minecraft && <span className="badge">Minecraft</span>}
        {h ? <span className={`badge ${h.verdict}`}>{VERDICT[h.verdict]}</span> : <span className="badge">No health info</span>}
      </div>
      {h && (
        <span className="subtle small">
          {[
            years !== null && `on for ${years >= 1 ? `${years.toFixed(1)} years` : `${h.hours} hours`}`,
            h.temperature !== null && `${h.temperature}°C`,
            h.lifeLeft !== null && `${h.lifeLeft}% life left`,
            h.reallocated !== null && `${h.reallocated} replaced spots`,
            h.pending !== null && `${h.pending} unreadable`,
          ].filter(Boolean).join(" · ")}
        </span>
      )}
      {h && h.notes.length > 0 && (
        <ul className="drive-notes small">
          {h.notes.map((n) => <li key={n}>{n}</li>)}
        </ul>
      )}
    </div>
  );
}
