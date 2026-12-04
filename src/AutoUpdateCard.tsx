import { useEffect, useState } from "react";
import { api, errorText } from "./api";
import type { AutoUpdateConfig, AutoUpdateStatus, Service } from "./types";

const pad = (n: number) => String(n).padStart(2, "0");
/** Updating these can break their mods, so they're off unless you tick them. */
const CAREFUL = new Set(["minecraft", "terraria"]);
const RESULT: Record<string, string> = { UPDATED: "Updated", "UP-TO-DATE": "Already up to date", SKIPPED: "Skipped", FAILED: "Failed" };

/** Schedules page: nightly image updates with a backup first, skipping servers with players on. */
export function AutoUpdateCard({ services }: { services: Service[] }) {
  const [st, setSt] = useState<AutoUpdateStatus | null>(null);
  const [cfg, setCfg] = useState<AutoUpdateConfig | null>(null);
  const [busy, setBusy] = useState<"save" | "run" | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const load = () => api.autoupdateGet().then((s) => {
    setSt(s);
    setCfg((c) => c ?? (s.config.enabled ? s.config : { ...s.config, servers: services.map((x) => x.id).filter((id) => !CAREFUL.has(id) && id !== "playit") }));
  }).catch((e) => setError(errorText(e)));
  useEffect(() => { load(); // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  if (!st || !cfg) return error ? <div className="logs-error">{error}</div> : null;

  const nameOf = (id: string) => services.find((s) => s.id === id)?.name ?? id;
  const dirty = JSON.stringify({ ...cfg, servers: [...cfg.servers].sort() }) !== JSON.stringify({ ...st.config, servers: [...st.config.servers].sort() });
  const toggle = (id: string) => setCfg({ ...cfg, servers: cfg.servers.includes(id) ? cfg.servers.filter((x) => x !== id) : [...cfg.servers, id] });

  async function save(next: AutoUpdateConfig) {
    setBusy("save"); setError(null); setNotice(null);
    try {
      await api.autoupdateSet(next);
      setSt({ ...st!, config: next }); setCfg(next);
      setNotice(next.enabled ? `Saved. Checks every night at ${pad(next.hour)}:30.` : "Automatic updates are off.");
    } catch (e) { setError(errorText(e)); } finally { setBusy(null); }
  }
  async function runNow() {
    setBusy("run"); setError(null);
    try { await api.autoupdateRunNow(); setNotice("Checking for updates now. Results appear below in a minute or two."); setTimeout(load, 60000); }
    catch (e) { setError(errorText(e)); } finally { setBusy(null); }
  }

  return (
    <section className={`nightly page-card ${st.config.enabled ? "on" : ""}`}>
      <div className="nightly-head"><strong>Automatic updates</strong> <span className="subtle">{st.config.enabled ? `every night at ${pad(st.config.hour)}:30` : "off"}</span></div>
      <div className="nightly-body">
        <p className="small subtle">
          Each night, checks the ticked servers for a newer version. Only if there is one: makes a backup, then restarts it on the new version.
          Servers with players online are left until the next night. Stopped servers stay stopped.
        </p>
        {error && <div className="logs-error">{error}</div>}
        {notice && !error && <div className="notice" onClick={() => setNotice(null)}>✓ {notice}</div>}
        <div className="au-servers">
          {services.filter((s) => s.id !== "playit").map((s) => (
            <label key={s.id} className="start-now">
              <input type="checkbox" checked={cfg.servers.includes(s.id)} onChange={() => toggle(s.id)} />
              {s.name}
              {CAREFUL.has(s.id) && <span className="small subtle"> (uses mods: an update can break them, so it's best done by hand)</span>}
            </label>
          ))}
        </div>
        <div className="schedule-form">
          <span className="subtle">Check every night at</span>
          <select className="select" value={cfg.hour} onChange={(e) => setCfg({ ...cfg, hour: Number(e.target.value) })}>
            {Array.from({ length: 24 }, (_, h) => <option key={h} value={h}>{pad(h)}:30</option>)}
          </select>
        </div>
        <div className="settings-actions">
          {st.config.enabled ? (
            <>
              <button className="btn play" disabled={!!busy || !dirty} onClick={() => save({ ...cfg, enabled: true })}>{busy === "save" ? <span className="spinner" /> : "Save changes"}</button>
              <button className="btn ghost" disabled={!!busy} onClick={() => save({ ...cfg, enabled: false })}>Turn off</button>
            </>
          ) : (
            <button className="btn play" disabled={!!busy || cfg.servers.length === 0} onClick={() => save({ ...cfg, enabled: true })}>{busy === "save" ? <span className="spinner" /> : "Turn on automatic updates"}</button>
          )}
          {st.config.enabled && <button className="btn ghost" disabled={!!busy || st.running} onClick={runNow}>{st.running ? <><span className="spinner" /> Checking…</> : "Check now"}</button>}
        </div>
        {st.recent.length > 0 && (
          <>
            <h4 className="nightly-sub">Recently</h4>
            <ul className="au-log">
              {st.recent.slice(0, 10).map((r, i) => (
                <li key={i} className={r.result.toLowerCase()}>
                  <span className="subtle small mono">{r.time.slice(5, 16)}</span>
                  <strong>{nameOf(r.id)}</strong>
                  <span className="small">{RESULT[r.result] ?? r.result}{r.detail && <span className="subtle"> · {r.detail}</span>}</span>
                </li>
              ))}
            </ul>
          </>
        )}
      </div>
    </section>
  );
}
