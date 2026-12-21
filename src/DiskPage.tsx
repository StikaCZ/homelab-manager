import { useEffect, useState } from "react";
import { api, cached, errorText, remember } from "./api";
import { bytes } from "./format";
import { DrivesCard } from "./DrivesCard";
import type { DiskReport } from "./types";

/** Disk page: what uses space on the server, and safe clean-ups. */
export function DiskPage() {
  // The last result shows straight away; a fresh measurement runs behind it.
  const [r, setR] = useState<DiskReport | null>(() => cached<DiskReport>("homelab.diskReport"));
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [confirm, setConfirm] = useState<string | null>(null);
  const [typed, setTyped] = useState("");
  const [loading, setLoading] = useState(false);
  const [seconds, setSeconds] = useState(0);

  async function load() {
    setLoading(true);
    setSeconds(0);
    try {
      // The server limits itself to ~45 s; never leave the page spinning past a minute.
      const late = new Promise<never>((_, no) => setTimeout(() => no("The server took too long to answer. Check it's online, then try again."), 60_000));
      const fresh = await Promise.race([api.diskReport(), late]);
      setR(fresh);
      remember("homelab.diskReport", fresh);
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
  useEffect(() => {
    if (!loading) return;
    const t = setInterval(() => setSeconds((s) => s + 1), 1000);
    return () => clearInterval(t);
  }, [loading]);

  async function clean(what: string) {
    setBusy(what);
    setError(null);
    setNotice(null);
    setConfirm(null);
    setTyped("");
    try {
      setNotice(await api.diskClean(what));
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(null);
      load();
    }
  }

  if (!r) {
    if (error && !loading) return <div><div className="logs-error">{error}</div><button className="btn small ghost" onClick={load}>Try again</button></div>;
    return <p className="subtle"><span className="spinner" /> Measuring folders on the server… {seconds > 2 && `${seconds}s`} {seconds > 15 && "(big folders take longer; it gives up on any folder after 20 s)"}</p>;
  }
  const pct = r.total ? (r.used / r.total) * 100 : 0;
  const backupsTotal = r.backups.reduce((t, [, b]) => t + b, 0);
  const trashTotal = r.trash.reduce((t, [, b]) => t + b, 0);
  const twoClick = (key: string, label: string, run: () => void) =>
    confirm === key ? (
      <button className="btn small danger" disabled={!!busy} onClick={run}>Yes, {label.toLowerCase()}</button>
    ) : (
      <button className="btn small ghost" disabled={!!busy} onClick={() => setConfirm(key)}>{busy === key ? <span className="spinner" /> : label}</button>
    );

  return (
    <div>
      {error && <div className="logs-error">{error}</div>}
      {notice && !error && <div className="notice" onClick={() => setNotice(null)}>✓ {notice}</div>}
      {r.partial && <p className="small subtle">Some folders were too big to measure in time, so the totals below may be lower than the real size.</p>}

      <section className="disk-summary">
        <div className="tile-value">{bytes(r.used)} <span className="subtle">of {bytes(r.total)} used</span></div>
        <div className="meter big"><div className="meter-fill" style={{ width: `${pct}%`, background: pct > 85 ? "var(--danger)" : undefined }} /></div>
        <button className="btn ghost small" onClick={load} disabled={!!busy || loading}>{loading ? <><span className="spinner" /> Updating…</> : "Measure again"}</button>
      </section>

      <DrivesCard />

      <section className="nightly page-card">
        <div className="nightly-head"><strong>Docker images</strong> <span className="subtle">{bytes(r.imagesTotal)}</span></div>
        <div className="nightly-body row-between">
          <span className="small">
            {r.imagesReclaimable > 0
              ? <>About <strong>{bytes(r.imagesReclaimable)}</strong> is old versions and downloads no server uses any more. Safe to remove; they download again if ever needed.</>
              : "Nothing to clean: every image is in use."}
          </span>
          {r.imagesReclaimable > 0 && twoClick("images", "Remove unused images", () => clean("images"))}
        </div>
      </section>

      <section className="nightly page-card">
        <div className="nightly-head"><strong>Trash</strong> <span className="subtle">{bytes(trashTotal)}</span></div>
        <div className="nightly-body">
          {r.trash.length === 0 ? (
            <p className="small subtle">Empty. Servers you remove go here first, so they can be put back.</p>
          ) : (
            <>
              <ul className="disk-list">{r.trash.map(([n, b]) => <li key={n}><code>{n}</code><span>{bytes(b)}</span></li>)}</ul>
              <div className="row-between">
                <span className="small subtle">Removed servers. Emptying deletes them for good.</span>
                {twoClick("trash", "Empty trash", () => clean("trash"))}
              </div>
            </>
          )}
        </div>
      </section>

      <section className="nightly page-card">
        <div className="nightly-head"><strong>Backups</strong> <span className="subtle">{bytes(backupsTotal)}</span></div>
        <div className="nightly-body">
          <ul className="disk-list">
            {[...r.backups].sort((a, b) => b[1] - a[1]).map(([n, b]) => {
              const count = (r.backupCounts ?? []).find(([c]) => c === n)?.[1] ?? 0;
              return (
                <li key={n}>
                  <span>{n} <span className="subtle small">· {count} backup{count === 1 ? "" : "s"}</span></span>
                  <span className="install-row">
                    {bytes(b)}
                    {count > 1 && twoClick(`backups:${n}`, "Keep newest only", () => clean(`backups:${n}`))}
                  </span>
                </li>
              );
            })}
          </ul>
          <p className="small subtle">The 7 newest per server are kept; older ones are removed automatically. "Keep newest only" deletes all of that server's backups except the newest one, for good.</p>
        </div>
      </section>

      <section className="nightly page-card">
        <div className="nightly-head"><strong>Leftovers from the move to Docker</strong> <span className="subtle">{bytes(r.leftovers.reduce((t, l) => t + l.size, 0))}</span></div>
        <div className="nightly-body">
          {r.leftovers.length === 0 ? (
            <p className="small subtle">All cleaned up.</p>
          ) : (
            <ul className="mod-list">
              {r.leftovers.map((l) => (
                <li key={l.path} className="mod-row">
                  <div className="mod-name">
                    <strong><code>{l.path}</code> · {bytes(l.size)}</strong>
                    <span className="subtle small">{l.what}</span>
                  </div>
                  {confirm === l.path ? (
                    <span className="install-row">
                      <input className="search" placeholder={`type: ${l.path.split("/").pop()}`} value={typed} onChange={(e) => setTyped(e.target.value)} autoFocus />
                      <button className="btn small danger" disabled={typed !== l.path.split("/").pop() || !!busy} onClick={() => clean(l.path)}>Delete</button>
                      <button className="btn small ghost" onClick={() => { setConfirm(null); setTyped(""); }}>Cancel</button>
                    </span>
                  ) : (
                    <button className="btn small ghost" disabled={!!busy} onClick={() => { setConfirm(l.path); setTyped(""); }}>
                      {busy === l.path ? <span className="spinner" /> : "Delete…"}
                    </button>
                  )}
                </li>
              ))}
            </ul>
          )}
          <p className="small subtle">Only delete these once everything has run fine for a while. Deleting is permanent.</p>
        </div>
      </section>
    </div>
  );
}
