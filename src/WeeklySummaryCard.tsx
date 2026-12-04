import { useEffect, useState } from "react";
import { api, errorText } from "./api";
import type { SummaryConfig, SummaryStatus } from "./types";

const DAYS = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
const pad = (n: number) => String(n).padStart(2, "0");

/** Alerts page: a weekly report (playtime, top players, backups, updates, disk). */
export function WeeklySummaryCard({ homelabName }: { homelabName: string }) {
  const [st, setSt] = useState<SummaryStatus | null>(null);
  const [cfg, setCfg] = useState<SummaryConfig | null>(null);
  const [busy, setBusy] = useState<"save" | "send" | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [sample, setSample] = useState<string | null>(null);

  useEffect(() => {
    api.summaryGet().then((s) => { setSt(s); setCfg({ ...s.config, name: homelabName }); }).catch((e) => setError(errorText(e)));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  if (!st || !cfg) return error ? <div className="logs-error">{error}</div> : null;

  const noTarget = (!cfg.phone || !st.hasPhone) && (!cfg.discord || !st.hasDiscord);
  const dirty = JSON.stringify(cfg) !== JSON.stringify({ ...st.config, name: homelabName }) || st.config.name !== homelabName;

  async function save(next: SummaryConfig) {
    setBusy("save"); setError(null); setNotice(null);
    try {
      await api.summarySet(next);
      setSt({ ...st!, config: next });
      setCfg(next);
      setNotice(next.enabled ? `Saved. The next one arrives ${DAYS[next.day]} at ${pad(next.hour)}:00.` : "Weekly summary is off.");
    } catch (e) { setError(errorText(e)); } finally { setBusy(null); }
  }
  async function sendNow() {
    setBusy("send"); setError(null); setNotice(null);
    try { setSample(await api.summarySendNow(cfg!)); setNotice("Sent. Here's what it said:"); }
    catch (e) { setError(errorText(e)); } finally { setBusy(null); }
  }

  return (
    <section className={`nightly page-card ${st.config.enabled ? "on" : ""}`}>
      <div className="nightly-head"><strong>Weekly summary</strong> <span className="subtle">{st.config.enabled ? `${DAYS[st.config.day]}s at ${pad(st.config.hour)}:00` : "off"}</span></div>
      <div className="nightly-body">
        <p className="small subtle">Once a week: hours played per game, who played most, new players, backups, automatic updates and disk space.</p>
        {error && <div className="logs-error">{error}</div>}
        {notice && !error && <div className="notice" onClick={() => { setNotice(null); setSample(null); }}>✓ {notice}</div>}
        {sample && <pre className="summary-sample">{sample}</pre>}
        <div className="schedule-form">
          <span className="subtle">Every</span>
          <select className="select" value={cfg.day} onChange={(e) => setCfg({ ...cfg, day: Number(e.target.value) })}>
            {DAYS.map((d, i) => <option key={d} value={i}>{d}</option>)}
          </select>
          <span className="subtle">at</span>
          <select className="select" value={cfg.hour} onChange={(e) => setCfg({ ...cfg, hour: Number(e.target.value) })}>
            {Array.from({ length: 24 }, (_, h) => <option key={h} value={h}>{pad(h)}:00</option>)}
          </select>
        </div>
        <div className="join-opts">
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
            <button className="btn play" disabled={!!busy || noTarget} onClick={() => save({ ...cfg, enabled: true })}>{busy === "save" ? <span className="spinner" /> : "Turn on weekly summary"}</button>
          )}
          <button className="btn ghost" disabled={!!busy || noTarget} onClick={sendNow}>{busy === "send" ? <><span className="spinner" /> Sending…</> : "Send one now"}</button>
        </div>
      </div>
    </section>
  );
}
