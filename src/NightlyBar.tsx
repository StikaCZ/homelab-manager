import { useCallback, useEffect, useState } from "react";
import { api, errorText } from "./api";
import { addresses } from "./appSettings";
import type { NightlyStatus, Service } from "./types";

const pad = (h: number) => `${String(h).padStart(2, "0")}:00`;

/** Library strip: nightly automatic backups, on/off, time, last run. */
export function NightlyBar({ services, connected, alwaysOpen = false }: { services: Service[] | null; connected: boolean; alwaysOpen?: boolean }) {
  const [status, setStatus] = useState<NightlyStatus | null>(null);
  const [open, setOpen] = useState(alwaysOpen);
  const [hour, setHour] = useState(4);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [confirmRun, setConfirmRun] = useState(false);

  const load = useCallback(async () => {
    try {
      const s = await api.nightlyStatus();
      setStatus(s);
      if (s.hour !== null) setHour(s.hour);
      setError(null);
    } catch (e) {
      setError(errorText(e));
    }
  }, []);

  // Check on connect, every minute, and every 5 s while a run is going.
  useEffect(() => {
    if (!connected) return;
    load();
    const t = setInterval(load, status?.running ? 5000 : 60000);
    return () => clearInterval(t);
  }, [connected, load, status?.running]);

  useEffect(() => {
    if (!confirmRun) return;
    const t = setTimeout(() => setConfirmRun(false), 4000);
    return () => clearTimeout(t);
  }, [confirmRun]);

  async function act(label: string, work: () => Promise<void>) {
    setBusy(label);
    setError(null);
    try {
      await work();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(null);
      load();
    }
  }

  if (!status) return null;

  const nameOf = (id: string) => services?.find((s) => s.id === id)?.name ?? id;
  const failed = status.results.filter((r) => !r.ok).length;
  const summary = status.running
    ? "running now…"
    : !status.enabled
      ? "off"
      : `on · every night at ${pad(status.hour ?? 4)}`;
  const last = status.lastRun
    ? `last run ${status.lastRun.slice(5, 16)} · ${failed ? `${failed} failed` : `${status.results.length} OK`}`
    : "no runs yet";

  return (
    <div className={`nightly ${status.enabled ? "on" : ""} ${failed ? "has-fail" : ""} ${alwaysOpen ? "page-card" : ""}`}>
      <button className="nightly-head" onClick={() => !alwaysOpen && setOpen((o) => !o)} aria-expanded={open}>
        <span>
          <strong>Nightly backups</strong> <span className="subtle">{summary}</span>
          {status.enabled && <span className={`subtle ${failed ? "fail-text" : ""}`}> · {last}</span>}
        </span>
        {status.running && <span className="spinner" />}
        {!alwaysOpen && <span className="nightly-chevron">{open ? "▴" : "▾"}</span>}
      </button>

      {open && (
        <div className="nightly-body">
          {!status.available && (
            <div className="logs-error">
              cron isn't installed on the server. Install it once with: <code>ssh -t {addresses().sshHost || "you@server"} sudo apt install cron</code> (Fedora: <code>sudo dnf install cronie</code>, Arch: <code>sudo pacman -S cronie</code>)
            </div>
          )}
          {error && <div className="logs-error">{error}</div>}

          <div className="nightly-controls">
            <label className="switch">
              <input
                type="checkbox"
                checked={status.enabled}
                disabled={!!busy || !status.available}
                onChange={() => act(status.enabled ? "Turning off…" : "Turning on…", () => api.nightlySet(!status.enabled, hour))}
              />
              <span className="slider" />
              <span className="switch-label" style={{ width: "auto" }}>{status.enabled ? "On" : "Off"}</span>
            </label>
            <label className="subtle">
              Every night at{" "}
              <select
                className="select"
                value={hour}
                disabled={!!busy}
                onChange={(e) => {
                  const h = Number(e.target.value);
                  setHour(h);
                  if (status.enabled) act("Saving…", () => api.nightlySet(true, h));
                }}
              >
                {Array.from({ length: 24 }, (_, h) => (
                  <option key={h} value={h}>{pad(h)}</option>
                ))}
              </select>
            </label>
            <button
              className={`btn small ${confirmRun ? "play" : "ghost"}`}
              disabled={!!busy || status.running || !status.enabled}
              onClick={() => {
                if (confirmRun) {
                  setConfirmRun(false);
                  act("Starting…", () => api.nightlyRunNow());
                } else setConfirmRun(true);
              }}
              title={status.enabled ? "Back up everything now" : "Turn nightly backups on first"}
            >
              {confirmRun ? "Yes, back up everything now" : "Run now"}
            </button>
            {busy && <span className="subtle"><span className="spinner" /> {busy}</span>}
          </div>
          <p className="subtle small">
            Backs up every service, one after another. Each one stops for a moment while its data is saved, so pick a time when nobody's playing.
            The 7 newest backups per service are kept and show up in each service's Backups &amp; updates tab, ready to restore.
          </p>

          {status.lastRun && (
            <>
              <h4 className="nightly-sub">Last run · {status.lastRun}</h4>
              <ul className="nightly-results">
                {status.results.map((r) => (
                  <li key={r.id} className={r.ok ? "ok" : "fail"}>
                    <span className="badge">{r.ok ? "✓" : "✕"}</span>
                    <strong>{nameOf(r.id)}</strong>
                    <span className="mono subtle">{r.detail}</span>
                  </li>
                ))}
              </ul>
            </>
          )}
        </div>
      )}
    </div>
  );
}
