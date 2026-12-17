import { useEffect, useState } from "react";
import { Download, Power, RefreshCw } from "lucide-react";
import { api, copyText, errorText } from "./api";
import type { SystemUpdates } from "./types";

function CopyCmd({ cmd }: { cmd: string }) {
  const [copied, setCopied] = useState(false);
  return (
    <div className="copy-cmd">
      <code>{cmd}</code>
      <button className="btn small ghost" onClick={async () => { await copyText(cmd).catch(() => {}); setCopied(true); setTimeout(() => setCopied(false), 1500); }}>
        {copied ? "Copied ✓" : "Copy"}
      </button>
    </div>
  );
}

const when = (t: number) => new Date(t * 1000).toLocaleString();

/** PC & updates: Debian updates and restarting the server PC. */
export function SystemPage() {
  const [u, setU] = useState<SystemUpdates | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [minutes, setMinutes] = useState(1);

  async function load(refresh: boolean) {
    setBusy(refresh ? "check" : null);
    try {
      setU(await api.systemUpdatesGet(refresh));
      setError(null);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(null);
    }
  }
  useEffect(() => {
    load(true);
  }, []);
  // While updates install, follow along every few seconds.
  useEffect(() => {
    if (!u?.running) return;
    let inFlight = false;
    const t = setInterval(async () => {
      if (document.hidden || inFlight) return;
      inFlight = true;
      try { await load(false); } finally { inFlight = false; }
    }, 4000);
    return () => clearInterval(t);
  }, [u?.running]);

  async function act(kind: string, work: () => Promise<string>) {
    setBusy(kind);
    setError(null);
    try {
      setNotice(await work());
      await load(false);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(null);
    }
  }

  if (!u) return error ? <div className="logs-error">{error}</div> : <p className="subtle"><span className="spinner" /> Checking the server for updates…</p>;

  if (!u.ready) {
    return (
      <section className="health-box">
        <h3 className="maint-heading"><Download size={15} /> One-time setup</h3>
        <p className="small">
          Installing Debian updates and restarting the PC need administrator (root) rights, which the app doesn't have. Run this once in a terminal on your
          computer; it asks for your server password. It installs a small helper owned by root that can only check, install updates and restart, and lets the
          app run that helper (nothing else) without a password.
        </p>
        <CopyCmd cmd={u.setupCommand} />
        <div className="settings-actions"><button className="btn play" onClick={() => load(true)}>I ran it, check again</button></div>
      </section>
    );
  }

  const security = u.packages.filter((p) => p.security).length;
  return (
    <>
      {error && <div className="logs-error">{error}</div>}
      {notice && !error && <div className="notice" onClick={() => setNotice(null)}>✓ {notice}</div>}
      {u.outdated && (
        <div className="restart-banner">
          <span>A newer helper comes with this version of the app. Run the setup again:</span>
          <CopyCmd cmd={u.setupCommand} />
        </div>
      )}
      <section className="health-box">
        <div className="row-between">
          <h3 className="maint-heading"><Download size={15} /> Debian updates</h3>
          <button className="btn ghost small" disabled={!!busy || u.running} onClick={() => load(true)}>
            {busy === "check" ? <span className="spinner" /> : <RefreshCw size={13} />} Check now
          </button>
        </div>
        <p className="subtle small">{u.os} · kernel {u.kernel}{u.lastTime ? ` · last update ${when(u.lastTime)} (${u.lastOk ? "worked" : "had a problem"})` : ""}</p>
        {u.warning && <p className="small warn-text">{u.warning}</p>}
        {u.running ? (
          <p className="small"><span className="spinner" /> Installing updates… If Docker is updated, every app restarts once; that's normal.</p>
        ) : u.packages.length === 0 ? (
          <p className="small">✓ Everything is up to date.</p>
        ) : (
          <>
            <p className="small">
              <strong>{u.packages.length} update{u.packages.length === 1 ? "" : "s"} waiting</strong>
              {security > 0 && <>, <span className="warn-text">{security} for security</span></>}.
              {u.packages.some((p) => p.name.startsWith("docker") || p.name === "containerd.io") && " Docker is one of them, so every app restarts once while it installs."}
            </p>
            <table className="eco-table">
              <thead><tr><th>Package</th><th>Now</th><th>New</th><th></th></tr></thead>
              <tbody>
                {u.packages.map((p) => (
                  <tr key={p.name}>
                    <td><code>{p.name}</code></td>
                    <td className="subtle small">{p.from}</td>
                    <td className="small">{p.to}</td>
                    <td>{p.security && <span className="chip">security</span>}</td>
                  </tr>
                ))}
              </tbody>
            </table>
            <div className="settings-actions">
              <button className="btn play" disabled={!!busy} onClick={() => act("install", api.systemUpdatesInstall)}>
                {busy === "install" ? <span className="spinner" /> : <Download size={14} />} Install {u.packages.length} update{u.packages.length === 1 ? "" : "s"}
              </button>
            </div>
          </>
        )}
        {u.log.length > 0 && (
          <details className="settings-group" open={u.running}>
            <summary><span className="small">Install log</span></summary>
            <pre className="log-box small">{u.log.filter((l) => !l.startsWith("@@")).join("\n")}</pre>
          </details>
        )}
      </section>

      <section className="health-box">
        <h3 className="maint-heading"><Power size={15} /> Restart the PC</h3>
        {u.rebootRequired ? (
          <p className="small warn-text">Some updates (like a new kernel) only take effect after the PC restarts.</p>
        ) : (
          <p className="subtle small">Not needed right now.</p>
        )}
        <p className="subtle small">Minecraft is saved first and players get a chat warning. Every app starts again by itself when the PC is back (about 2 minutes).</p>
        <div className="install-row">
          <label className="small">
            Restart in{" "}
            <select className="select" value={minutes} onChange={(e) => setMinutes(Number(e.target.value))}>
              {[0, 1, 5, 10, 15, 30, 60].map((m) => <option key={m} value={m}>{m === 0 ? "now" : `${m} minute${m === 1 ? "" : "s"}`}</option>)}
            </select>
          </label>
          <button className="btn danger small" disabled={!!busy || u.running}
            onClick={() => confirm(`Restart the server PC ${minutes === 0 ? "now" : `in ${minutes} minute(s)`}? Everything on it goes offline for a couple of minutes.`) && act("reboot", () => api.systemReboot(minutes))}>
            {busy === "reboot" ? <span className="spinner" /> : <Power size={13} />} Restart PC
          </button>
          <button className="btn ghost small" disabled={!!busy} onClick={() => act("cancel", api.systemRebootCancel)}>Cancel a planned restart</button>
        </div>
      </section>
    </>
  );
}
