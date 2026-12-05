import { useEffect, useState } from "react";
import { api, errorText, inWeb, LOGGED_OUT } from "./api";
import type { AppSettings, AppUpdateInfo, ServerProbe } from "./types";
import { BrandMark, COLORS, DEFAULT_NAME, ICONS, ThemePicker, applyColor, applyTheme } from "./brand";

/** Settings page: how to reach the server, and its addresses. */
export function SettingsPage({ onSaved, onRunSetup, onBrand }: { onSaved: (s: AppSettings) => void; onRunSetup: () => void; onBrand: (b: { name: string; icon: string; color: string; theme: string }) => void }) {
  const [s, setS] = useState<AppSettings | null>(null);
  const [draft, setDraft] = useState({ sshHost: "", lanIp: "", tailscaleIp: "" });
  const [probe, setProbe] = useState<ServerProbe | null>(null);
  const [probeError, setProbeError] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  async function load() {
    const v = await api.settingsGet();
    setS(v);
    setDraft({ sshHost: v.sshHost, lanIp: v.lanIp, tailscaleIp: v.tailscaleIp });
  }
  async function check() {
    setProbeError(null);
    try {
      setProbe(await api.settingsProbe());
    } catch (e) {
      setProbeError(errorText(e));
    }
  }
  useEffect(() => {
    load().then(check);
  }, []);

  if (!s) return <p className="subtle">Loading…</p>;
  const dirty = draft.sshHost !== s.sshHost || draft.lanIp !== s.lanIp || draft.tailscaleIp !== s.tailscaleIp;
  const lanMismatch = probe && !probe.addresses.includes(s.lanIp);
  const tsMismatch = probe && probe.tailscale && s.tailscaleIp && probe.tailscale !== s.tailscaleIp;

  async function save() {
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      await api.settingsSet(draft.sshHost, draft.lanIp, draft.tailscaleIp);
      const v = await api.settingsGet();
      setS(v);
      onSaved(v);
      setNotice("Saved. New servers, join boxes and links now use these.");
      check();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="settings-page">
      {error && <div className="logs-error">{error}</div>}
      {notice && !error && <div className="notice" onClick={() => setNotice(null)}>✓ {notice}</div>}

      {inWeb ? <WebUpdateCard /> : <AppUpdateCard />}
      <BrandCard initial={{ name: s.name, icon: s.icon, color: s.color, theme: s.theme }} onSaved={(b) => { setS({ ...s, ...b }); onBrand(b); }} />

      <section className="nightly page-card">
        <div className="nightly-head"><strong>Server connection</strong></div>
        <div className="nightly-body">
          <div className="settings-grid">
            <label className="setting">
              <span className="setting-label">SSH host</span>
              <input className="search" value={draft.sshHost} onChange={(e) => setDraft({ ...draft, sshHost: e.target.value })} />
              <span className="subtle small">The alias from ~/.ssh/config (like <code>debian</code>), or user@address.</span>
            </label>
            <label className="setting">
              <span className="setting-label">Home-network address</span>
              <input className="search" value={draft.lanIp} onChange={(e) => setDraft({ ...draft, lanIp: e.target.value })} />
              <span className="subtle small">Used in join addresses, links, and new servers.</span>
            </label>
            <label className="setting">
              <span className="setting-label">Tailscale address</span>
              <input className="search" value={draft.tailscaleIp} placeholder="optional" onChange={(e) => setDraft({ ...draft, tailscaleIp: e.target.value })} />
              <span className="subtle small">For joining from outside your home. Leave empty if you don't use Tailscale.</span>
            </label>
          </div>
          <div className="settings-actions">
            <button className="btn play" disabled={!dirty || busy} onClick={save}>{busy ? <><span className="spinner" /> Saving…</> : "Save"}</button>
            {dirty && <button className="btn ghost" onClick={() => setDraft({ sshHost: s.sshHost, lanIp: s.lanIp, tailscaleIp: s.tailscaleIp })}>Undo</button>}
            <button className="btn ghost" onClick={check}>Check the server's addresses</button>
          </div>

          {probeError && <div className="logs-error">Couldn't ask the server: {probeError}</div>}
          {probe && (
            <dl className="ov-facts">
              <dt>Server</dt><dd>{probe.hostname}</dd>
              <dt>Reports</dt><dd>{probe.addresses.join(", ") || "no addresses"}{probe.tailscale ? ` · Tailscale ${probe.tailscale}` : ""}</dd>
            </dl>
          )}
          {lanMismatch && (
            <div className="restart-banner">
              <span>The server doesn't report {s.lanIp} any more. Its address may have changed: put the right one above. Existing servers' links were set when they were added.</span>
            </div>
          )}
          {tsMismatch && (
            <div className="restart-banner"><span>The server's Tailscale address is {probe!.tailscale}, not {s.tailscaleIp}.</span></div>
          )}
        </div>
      </section>

      <section className="nightly page-card">
        <div className="nightly-head"><strong>Logging in</strong></div>
        <div className="nightly-body row-between">
          <span className="small">
            {s.useAppKey
              ? "The app uses its own key (~/.ssh/homelab_manager_ed25519): no passwords or unlocking needed."
              : "The app uses your normal SSH setup. If your key has a passphrase, unlock it once after each login (ssh-add)."}
          </span>
          <button className="btn ghost small" onClick={onRunSetup}>Run the setup wizard…</button>
        </div>
      </section>

      <section className="nightly page-card">
        <div className="nightly-head"><strong>Keep the server's address from changing</strong></div>
        <div className="nightly-body">
          <p className="small">
            Your router hands out addresses and can give the server a different one after a restart, which breaks links and join addresses.
            A <strong>DHCP reservation</strong> stops that. It's a one-time setting in your router:
          </p>
          <ol className="small steps">
            <li>Open your router's page (often <code>http://192.168.0.1</code> or <code>http://192.168.1.1</code>; the address and password are usually on a sticker on the router).</li>
            <li>Find <em>DHCP</em>, <em>LAN</em> or <em>Address reservation</em> (names vary by brand).</li>
            <li>Add a reservation for the device named <strong>{probe?.hostname ?? "your server"}</strong> with address <strong>{s.lanIp}</strong>, and save.</li>
          </ol>
        </div>
      </section>
    </div>
  );
}

/** Web version: updating is a Docker pull; plus a way to log out. */
function WebUpdateCard() {
  async function logout() {
    await fetch("/api/auth/logout", { method: "POST", credentials: "same-origin" }).catch(() => {});
    window.dispatchEvent(new Event(LOGGED_OUT));
  }
  return (
    <section className="nightly page-card">
      <div className="nightly-head">
        <strong>Web version</strong> <span className="subtle">running in Docker</span>
      </div>
      <div className="nightly-body">
        <p className="small subtle">
          To update, run this on the server, in the folder with the app's <code>compose.yaml</code>:
        </p>
        <pre className="update-log">docker compose pull && docker compose up -d</pre>
        <div className="settings-actions">
          <button className="btn ghost" onClick={logout}>Log out</button>
        </div>
      </div>
    </section>
  );
}

/** Rebuild the app from its project folder and update the launcher's copy. */
function AppUpdateCard() {
  const [info, setInfo] = useState<AppUpdateInfo | null>(null);
  const [state, setState] = useState<"idle" | "building" | "done">("idle");
  const [error, setError] = useState<string | null>(null);
  const [seconds, setSeconds] = useState(0);

  useEffect(() => {
    api.appUpdateInfo().then(setInfo).catch(() => {});
  }, []);
  useEffect(() => {
    if (state !== "building") return;
    const t = setInterval(() => setSeconds((s) => s + 1), 1000);
    return () => clearInterval(t);
  }, [state]);

  if (!info?.canUpdate) return null;

  async function update() {
    setState("building");
    setSeconds(0);
    setError(null);
    try {
      await api.appUpdate();
      setState("done");
      setInfo(await api.appUpdateInfo());
    } catch (e) {
      setError(errorText(e));
      setState("idle");
    }
  }

  const built = info.installedAt ? new Date(info.installedAt * 1000).toLocaleString() : null;
  const mins = `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;

  return (
    <section className={`nightly page-card ${info.newerCode && state !== "done" ? "on" : ""}`}>
      <div className="nightly-head">
        <strong>Homelab Manager</strong>{" "}
        <span className="subtle">
          {state === "done" ? "updated" : info.newerCode ? (built ? "newer version ready to install" : "not in your launcher yet") : "up to date"}
        </span>
      </div>
      <div className="nightly-body">
        <p className="small subtle">
          {built ? <>The launcher's copy was built {built}. </> : null}
          Updating rebuilds the app from <code>{info.project}</code> and replaces the copy in your app launcher.
        </p>
        {error && <pre className="logs-error update-log">{error}</pre>}
        <div className="settings-actions">
          {state === "done" ? (
            <button className="btn play" onClick={() => api.appRestart()}>Restart into the new version</button>
          ) : (
            <button className={`btn ${info.newerCode ? "play" : "ghost"}`} disabled={state === "building"} onClick={update}>
              {state === "building" ? <><span className="spinner" /> Building… {mins}</> : info.newerCode ? "Update the app" : "Rebuild anyway"}
            </button>
          )}
          {state === "building" && <span className="small subtle">Takes a few minutes. You can keep using the app meanwhile.</span>}
          {state === "done" && !info.fromLauncher && <span className="small subtle">The launcher now opens the new version.</span>}
        </div>
      </div>
    </section>
  );
}

/** Your homelab's name, icon and colour (also asked in the welcome tour). */
type Brand = { name: string; icon: string; color: string; theme: string };
function BrandCard({ initial, onSaved }: { initial: Brand; onSaved: (b: Brand) => void }) {
  const [name, setName] = useState(initial.name);
  const [icon, setIcon] = useState(initial.icon || "server");
  const [color, setColor] = useState(initial.color || "blue");
  const [theme, setTheme] = useState(initial.theme || "midnight");
  const [busy, setBusy] = useState(false);
  const [msg, setMsg] = useState<string | null>(null);
  const dirty = name !== initial.name || icon !== initial.icon || color !== initial.color || theme !== initial.theme;

  async function save() {
    setBusy(true);
    setMsg(null);
    try {
      const b = { name: name.trim() || DEFAULT_NAME, icon, color, theme };
      await api.brandSet(b.name, b.icon, b.color, b.theme);
      setName(b.name);
      onSaved(b);
      setMsg("Saved.");
    } catch (e) {
      setMsg(errorText(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <section className="nightly page-card">
      <div className="nightly-head"><BrandMark icon={icon} color={color} /> <strong>{name.trim() || DEFAULT_NAME}</strong></div>
      <div className="nightly-body">
        <label className="setting">
          <span className="setting-label">Name</span>
          <input className="search" maxLength={32} value={name} onChange={(e) => setName(e.target.value)} placeholder={DEFAULT_NAME} />
        </label>
        <div className="icon-grid">
          {Object.entries(ICONS).map(([k, Icon]) => (
            <button key={k} className={`icon-pick ${icon === k ? "active" : ""}`} onClick={() => setIcon(k)} title={k} aria-label={k}><Icon size={18} /></button>
          ))}
        </div>
        <div className="color-row">
          {Object.entries(COLORS).map(([k, c]) => (
            <button key={k} className={`color-pick ${color === k ? "active" : ""}`} style={{ background: c }} onClick={() => { setColor(k); applyColor(k); }} title={k} aria-label={k} />
          ))}
        </div>
        <h4 className="nightly-sub">Design</h4>
        <ThemePicker value={theme} color={color} onPick={(k) => { setTheme(k); applyTheme(k); }} />
        <div className="settings-actions">
          <button className="btn play" disabled={busy || !dirty} onClick={save}>{busy ? <span className="spinner" /> : "Save"}</button>
          <button className="btn ghost" onClick={async () => { await api.welcomeReset(); location.reload(); }}>Show the welcome tour again</button>
          {msg && <span className="small subtle">{msg}</span>}
        </div>
      </div>
    </section>
  );
}
