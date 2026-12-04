import { useEffect, useState } from "react";
import { api, errorText } from "./api";
import type { JoinNotify, JoinNotifyStatus } from "./types";

/** Alerts page: ping the phone (and/or Discord) when someone joins a game. */
export function JoinNotifyCard() {
  const [st, setSt] = useState<JoinNotifyStatus | null>(null);
  const [cfg, setCfg] = useState<JoinNotify | null>(null);
  const [skipText, setSkipText] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  useEffect(() => {
    api.joinNotifyGet().then((s) => {
      setSt(s);
      setCfg(s.config);
      setSkipText(s.config.skip.join(", "));
    }).catch((e) => setError(errorText(e)));
  }, []);

  if (!st || !cfg) return error ? <div className="logs-error">{error}</div> : null;

  const skip = skipText.split(",").map((s) => s.trim()).filter(Boolean);
  const dirty = JSON.stringify({ ...cfg, skip }) !== JSON.stringify(st.config);
  const noTarget = (!cfg.phone || !st.hasPhone) && (!cfg.discord || !st.hasDiscord);

  async function save(next: JoinNotify) {
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      await api.joinNotifySet(next);
      setSt({ ...st!, config: next });
      setCfg(next);
      setNotice(next.enabled ? "Saved. You'll get a ping within about 2 minutes of someone joining." : "Join notifications are off.");
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  }

  const toggle = (k: "phone" | "discord" | "leaves") => setCfg({ ...cfg, [k]: !cfg[k] });

  return (
    <section className={`nightly page-card ${st.config.enabled ? "on" : ""}`}>
      <div className="nightly-head">
        <strong>When someone joins a game</strong> <span className="subtle">{st.config.enabled ? "on" : "off"}</span>
      </div>
      <div className="nightly-body">
        <p className="small subtle">
          A ping like <em>"Alex joined the Minecraft server · Also online: Sam"</em>. Works for Minecraft, Terraria and Rust. Reconnecting within 10 minutes doesn't ping again.
        </p>
        {error && <div className="logs-error">{error}</div>}
        {notice && !error && <div className="notice" onClick={() => setNotice(null)}>✓ {notice}</div>}

        <div className="join-opts">
          <label className="start-now">
            <input type="checkbox" checked={cfg.phone} onChange={() => toggle("phone")} disabled={busy} />
            To my phone {!st.hasPhone && <span className="small fail-text">(turn on phone alerts above first)</span>}
          </label>
          <label className="start-now">
            <input type="checkbox" checked={cfg.discord} onChange={() => toggle("discord")} disabled={busy} />
            To the Discord channel {!st.hasDiscord && <span className="small subtle">(add a Discord webhook above first)</span>}
          </label>
          <label className="start-now">
            <input type="checkbox" checked={cfg.leaves} onChange={() => toggle("leaves")} disabled={busy} />
            Also when they leave
          </label>
          <label className="setting">
            <span className="setting-label">Don't ping for</span>
            <input className="search" value={skipText} onChange={(e) => setSkipText(e.target.value)} placeholder="Your own player name, e.g. Steve" disabled={busy} />
            <span className="subtle small">Player names, separated by commas.</span>
          </label>
        </div>

        <div className="settings-actions">
          {st.config.enabled ? (
            <>
              <button className="btn play" disabled={busy || !dirty || noTarget} onClick={() => save({ ...cfg, skip, enabled: true })}>
                {busy ? <><span className="spinner" /> Saving…</> : "Save changes"}
              </button>
              <button className="btn ghost" disabled={busy} onClick={() => save({ ...cfg, skip, enabled: false })}>Turn off</button>
            </>
          ) : (
            <button className="btn play" disabled={busy || noTarget} onClick={() => save({ ...cfg, skip, enabled: true })}>
              {busy ? <><span className="spinner" /> Turning on…</> : "Turn on join notifications"}
            </button>
          )}
          {noTarget && <span className="small subtle">Pick somewhere to send them first.</span>}
        </div>
      </div>
    </section>
  );
}
