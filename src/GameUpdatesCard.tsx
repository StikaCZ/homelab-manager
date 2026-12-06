import { useEffect, useState } from "react";
import { api, errorText } from "./api";
import type { GameWatch, GameWatchStatus } from "./types";

/** Alerts page: a message when a game server (or any server) has an update, and on Rust's wipe day. */
export function GameUpdatesCard() {
  const [st, setSt] = useState<GameWatchStatus | null>(null);
  const [cfg, setCfg] = useState<GameWatch | null>(null);
  const [busy, setBusy] = useState<"save" | "check" | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [result, setResult] = useState<string | null>(null);

  useEffect(() => {
    api.gamewatchGet().then((s) => { setSt(s); setCfg(s.config); }).catch((e) => setError(errorText(e)));
  }, []);
  if (!st || !cfg) return error ? <div className="logs-error">{error}</div> : null;

  const noTarget = (!cfg.phone || !st.hasPhone) && (!cfg.discord || !st.hasDiscord);
  const dirty = JSON.stringify(cfg) !== JSON.stringify(st.config);

  async function save(next: GameWatch) {
    setBusy("save"); setError(null); setNotice(null);
    try {
      await api.gamewatchSet(next);
      setSt({ ...st!, config: next });
      setCfg(next);
      setNotice(next.enabled ? "On. It checks every 3 hours and tells you once per update." : "Update notifications are off.");
    } catch (e) { setError(errorText(e)); } finally { setBusy(null); }
  }
  async function check() {
    setBusy("check"); setError(null); setNotice(null); setResult(null);
    try { setResult(await api.gamewatchCheck(cfg!)); }
    catch (e) { setError(errorText(e)); } finally { setBusy(null); }
  }

  return (
    <section className={`nightly page-card ${st.config.enabled ? "on" : ""}`}>
      <div className="nightly-head"><strong>Update notifications</strong> <span className="subtle">{st.config.enabled ? "every 3 hours" : "off"}</span></div>
      <div className="nightly-body">
        <p className="small subtle">
          A message when there's something new: a Rust update on Steam, a new tModLoader or NeoForge version, or a newer
          version of any server (except the ones automatic updates already handle). Each update is mentioned once.
        </p>
        {error && <div className="logs-error">{error}</div>}
        {notice && !error && <div className="notice" onClick={() => setNotice(null)}>✓ {notice}</div>}
        {result && <pre className="summary-sample" onClick={() => setResult(null)}>{result}</pre>}
        <div className="join-opts">
          <label className="start-now"><input type="checkbox" checked={cfg.wipe} onChange={() => setCfg({ ...cfg, wipe: !cfg.wipe })} /> Remind me on Rust's forced-wipe day (first Thursday of the month)</label>
          <label className="start-now"><input type="checkbox" checked={cfg.phone} onChange={() => setCfg({ ...cfg, phone: !cfg.phone })} /> To my phone {!st.hasPhone && <span className="small fail-text">(turn on phone alerts above first)</span>}</label>
          <label className="start-now"><input type="checkbox" checked={cfg.discord} onChange={() => setCfg({ ...cfg, discord: !cfg.discord })} /> To the Discord channel {!st.hasDiscord && <span className="small subtle">(add a Discord webhook above first)</span>}</label>
        </div>
        <div className="settings-actions">
          {st.config.enabled ? (
            <>
              <button className="btn play" disabled={!!busy || !dirty || noTarget} onClick={() => save({ ...cfg, enabled: true })}>{busy === "save" ? <span className="spinner" /> : "Save changes"}</button>
              <button className="btn ghost" disabled={!!busy} onClick={() => save({ ...cfg, enabled: false })}>Turn off</button>
            </>
          ) : (
            <button className="btn play" disabled={!!busy || noTarget} onClick={() => save({ ...cfg, enabled: true })}>{busy === "save" ? <span className="spinner" /> : "Turn on update notifications"}</button>
          )}
          <button className="btn ghost" disabled={!!busy} onClick={check}>{busy === "check" ? <><span className="spinner" /> Checking…</> : "Check now"}</button>
        </div>
      </div>
    </section>
  );
}
