import { useCallback, useEffect, useState } from "react";
import { api, errorText, copyText } from "./api";
import { addresses } from "./appSettings";
import type { AlertChecks, AlertsStatus } from "./types";

const CHECK_LABELS: { key: keyof AlertChecks; label: string }[] = [
  { key: "crash", label: "A server crashes, runs out of memory or keeps restarting (and when it recovers)" },
  { key: "backup", label: "A nightly backup fails" },
  { key: "disk", label: "The disk is nearly full" },
  { key: "mem", label: "Memory is nearly full" },
  { key: "cheat", label: "Anti-cheat warnings in a game server's log" },
];

/** Library strip: 24/7 phone/desktop alerts via ntfy. */
export function AlertsBar({ connected, onOpenUrl, alwaysOpen = false }: { connected: boolean; onOpenUrl: (u: string) => void; alwaysOpen?: boolean }) {
  const [status, setStatus] = useState<AlertsStatus | null>(null);
  const [open, setOpen] = useState(alwaysOpen);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);
  const [hook, setHook] = useState<string | null>(null); // draft webhook while editing

  const load = useCallback(async () => {
    try {
      setStatus(await api.alertsStatus());
      setError(null);
    } catch (e) {
      setError(errorText(e));
    }
  }, []);
  useEffect(() => {
    if (connected) load();
  }, [connected, load]);

  async function act(label: string, work: () => Promise<void>, done?: string) {
    setBusy(label);
    setError(null);
    setNotice(null);
    try {
      await work();
      if (done) setNotice(done);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(null);
      load();
    }
  }

  if (!status) return null;
  const save = (patch: Partial<Pick<AlertsStatus, "enabled" | "checks" | "diskPct" | "memPct" | "discordWebhook" | "announce">>) => {
    const next = { ...status, ...patch };
    setStatus(next); // instant feedback
    return act("Saving…", () => api.alertsSet(next.enabled, next.checks, next.diskPct, next.memPct, next.discordWebhook, next.announce));
  };
  const topic = status.url?.split("/").pop() ?? "";

  return (
    <div className={`nightly alerts ${status.enabled ? "on" : ""} ${alwaysOpen ? "page-card" : ""}`}>
      <button className="nightly-head" onClick={() => !alwaysOpen && setOpen((o) => !o)} aria-expanded={open}>
        <span>
          <strong>Alerts</strong>{" "}
          <span className="subtle">{status.enabled ? "on · pushed to your phone and desktop via ntfy, checked every 5 minutes" : "off"}</span>
        </span>
        {busy && <span className="spinner" />}
        {!alwaysOpen && <span className="nightly-chevron">{open ? "▴" : "▾"}</span>}
      </button>

      {open && (
        <div className="nightly-body">
          {!status.available && (
            <div className="logs-error">cron isn't installed on the server. Install it once with: <code>ssh -t {addresses().sshHost || "you@server"} sudo apt install cron</code> (Fedora: <code>sudo dnf install cronie</code>, Arch: <code>sudo pacman -S cronie</code>)</div>
          )}
          {error && <div className="logs-error">{error}</div>}
          {notice && !error && <div className="notice" onClick={() => setNotice(null)}>✓ {notice}</div>}

          <div className="nightly-controls">
            <label className="switch">
              <input
                type="checkbox"
                checked={status.enabled}
                disabled={!!busy || !status.available}
                onChange={() =>
                  act(status.enabled ? "Turning off…" : "Turning on…", () =>
                    api.alertsSet(!status.enabled, status.checks, status.diskPct, status.memPct, status.discordWebhook, status.announce),
                  )
                }
              />
              <span className="slider" />
              <span className="switch-label" style={{ width: "auto" }}>{status.enabled ? "On" : "Off"}</span>
            </label>
            <button
              className="btn small ghost"
              disabled={!!busy || !status.enabled}
              onClick={() => act("Sending…", () => api.alertsTest(), "Test alert sent. It should appear on your subscribed devices within a few seconds.")}
            >
              Send test alert
            </button>
          </div>

          {status.enabled && status.url && (
            <div className="subscribe">
              <strong>Get the alerts:</strong>
              <ol>
                <li>
                  Install the <strong>ntfy</strong> app (Android: Play Store or F-Droid · iPhone: App Store), or use{" "}
                  <a href="#" onClick={(e) => { e.preventDefault(); onOpenUrl(status.url!); }}>the web page ↗</a> on your PC.
                </li>
                <li>
                  Tap <em>+</em> / <em>Subscribe to topic</em> and enter this topic:
                  <div className="topic-row">
                    <code className="topic">{topic}</code>
                    <button
                      className="btn small ghost"
                      onClick={async () => {
                        await copyText(topic).catch(() => {});
                        setCopied(true);
                        setTimeout(() => setCopied(false), 1500);
                      }}
                    >
                      {copied ? "Copied ✓" : "Copy"}
                    </button>
                  </div>
                </li>
                <li>Click <em>Send test alert</em> above to check it works.</li>
              </ol>
              <p className="small subtle">
                The topic is secret and random: anyone who knows it can read your alerts, so don't share it. Alert text (server and player names)
                goes through the public ntfy.sh service.
              </p>
            </div>
          )}

          <h4 className="nightly-sub">Discord (optional)</h4>
          <p className="small subtle">
            Also post alerts to a Discord channel. In Discord: channel settings → Integrations → Webhooks → New Webhook → Copy Webhook URL.
          </p>
          <div className="install-row">
            <input
              className="search wide"
              placeholder="https://discord.com/api/webhooks/…"
              value={hook ?? status.discordWebhook}
              onChange={(e) => setHook(e.target.value)}
              disabled={!!busy}
            />
            {hook !== null && hook !== status.discordWebhook && (
              <button className="btn small play" disabled={!!busy} onClick={() => save({ discordWebhook: hook.trim() }).then(() => setHook(null))}>
                Save
              </button>
            )}
          </div>
          <label className="start-now small">
            <input
              type="checkbox"
              checked={status.announce}
              disabled={!!busy || !status.discordWebhook}
              onChange={() => save({ announce: !status.announce })}
            />
            Post to Discord when a game server goes online or offline
          </label>

          <h4 className="nightly-sub">Alert me when…</h4>
          <ul className="alert-checks">
            {CHECK_LABELS.map(({ key, label }) => (
              <li key={key}>
                <label>
                  <input type="checkbox" checked={status.checks[key]} disabled={!!busy} onChange={() => save({ checks: { ...status.checks, [key]: !status.checks[key] } })} />
                  {label}
                  {key === "disk" && (
                    <> (over{" "}
                      <select className="select tiny" value={status.diskPct} disabled={!!busy} onChange={(e) => save({ diskPct: Number(e.target.value) })}>
                        {[75, 80, 85, 90, 95].map((v) => <option key={v} value={v}>{v}%</option>)}
                      </select>)
                    </>
                  )}
                  {key === "mem" && (
                    <> (over{" "}
                      <select className="select tiny" value={status.memPct} disabled={!!busy} onChange={(e) => save({ memPct: Number(e.target.value) })}>
                        {[85, 90, 95, 98].map((v) => <option key={v} value={v}>{v}%</option>)}
                      </select>)
                    </>
                  )}
                </label>
              </li>
            ))}
          </ul>
          <p className="small subtle">Each problem is sent once, not every 5 minutes. Alerts keep working when your PC or this app is off.</p>
        </div>
      )}
    </div>
  );
}
