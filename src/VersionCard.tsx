import { useEffect, useRef, useState } from "react";
import { api, errorText } from "./api";
import type { Job, Service, VersionInfo } from "./types";

interface Props {
  service: Service;
  busy?: Job;
  onSwitch: (version: string) => void;
}

/** Current version, "update available", update to newest, or pick any version. */
export function VersionCard({ service, busy, onSwitch }: Props) {
  const [info, setInfo] = useState<VersionInfo | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [pick, setPick] = useState("");
  const [confirm, setConfirm] = useState<string | null>(null); // version waiting for the 2nd click
  const prevBusy = useRef(busy);

  async function load() {
    try {
      const i = await api.versionsInfo(service.id);
      setInfo(i);
      setPick((p) => p || i.available.find((v) => !i.current?.startsWith(v)) || "");
      setError(null);
    } catch (e) {
      setError(errorText(e));
    }
  }
  useEffect(() => {
    load();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [service.id]);
  useEffect(() => {
    if (prevBusy.current === "update" && busy !== "update") load();
    prevBusy.current = busy;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [busy]);
  useEffect(() => {
    if (!confirm) return;
    const t = setTimeout(() => setConfirm(null), 6000);
    return () => clearTimeout(t);
  }, [confirm]);

  const working = !!busy;
  const switching = busy === "update";
  const ask = (v: string) => (confirm === v ? (setConfirm(null), onSwitch(v)) : setConfirm(v));

  if (error) {
    return (
      <div className="action-card">
        <h4>Version</h4>
        <p className="fail-text">Couldn't check versions: {error}</p>
        <button className="btn small ghost" onClick={load}>Try again</button>
      </div>
    );
  }
  if (!info) {
    return (
      <div className="action-card">
        <h4>Version</h4>
        <p><span className="spinner" /> Checking versions…</p>
      </div>
    );
  }

  if (info.kind === "rust") {
    return (
      <div className="action-card">
        <h4>Version</h4>
        <p>{info.note}</p>
        <button className={`btn ${confirm === "latest" ? "play" : ""}`} disabled={working} onClick={() => ask("latest")}>
          {switching ? <><span className="spinner" /> Updating…</> : confirm === "latest" ? "Yes, restart & update" : "Update (restart)"}
        </button>
      </div>
    );
  }

  const cur = info.current ?? "unknown";
  const upToDate = !!info.latest && (cur === info.latest || cur.includes(`(${info.latest.replace(/^v/, "")})`) || cur.includes(`(${info.latest})`));
  return (
    <div className="action-card version-card">
      <h4>
        Version
        {info.latest && !upToDate && <span className="badge-update">update available</span>}
      </h4>
      <p className="version-now">
        {info.product} <strong>{cur}</strong>
        {info.latest && !upToDate && <> · newest <strong>{info.latest}</strong></>}
        {upToDate && <span className="subtle"> · up to date ✓</span>}
      </p>

      {info.latest && !upToDate && (
        <button className={`btn ${confirm === info.latest ? "play" : ""}`} disabled={working} onClick={() => ask(info.latest!)}>
          {switching && confirm === null ? <><span className="spinner" /> Switching…</> : confirm === info.latest ? `Yes, update to ${info.latest}` : `Update to ${info.latest}`}
        </button>
      )}

      {info.upgrade && <McUpgrade info={info} working={working} confirm={confirm} ask={ask} switching={switching} />}

      {info.available.length > 0 && (
        <div className="version-pick">
          <select className="select" value={pick} onChange={(e) => setPick(e.target.value)} disabled={working}>
            {info.available.map((v) => (
              <option key={v} value={v}>
                {info.labels?.[v] ?? v}
                {v === info.latest ? " (newest)" : ""}
                {cur === v || cur.startsWith(`${v} `) ? " (current)" : ""}
              </option>
            ))}
          </select>
          <button className={`btn small ${confirm === pick ? "danger" : "ghost"}`} disabled={working || !pick} onClick={() => ask(pick)}>
            {switching ? <><span className="spinner" /> Switching…</> : confirm === pick ? `Yes, switch to ${pick}` : "Switch version"}
          </button>
        </div>
      )}

      <p className="small subtle">
        A backup is made first. Going back to an older version can occasionally break saved data; if it does, restore that backup below.
        {info.note ? ` ${info.note}` : ""}
      </p>
    </div>
  );
}

/** "Minecraft 26.3 is out": a bigger step than a NeoForge update, so it says what happens. */
function McUpgrade({ info, working, confirm, ask, switching }: { info: VersionInfo; working: boolean; confirm: string | null; ask: (v: string) => void; switching: boolean }) {
  const v = info.upgrade!;
  const mc = (info.labels?.[v] ?? "").split("Minecraft ")[1] ?? "";
  return (
    <div className="mc-upgrade">
      <strong>Minecraft {mc} is out</strong>
      <ul className="small">
        <li>A backup is made first. To go back, you restore it.</li>
        <li>Your world is converted the first time it starts.</li>
        <li>Your mods are put aside; the Mods tab gets their {mc} versions in one click (a few may not be ready yet).</li>
        <li>Everyone who joins needs Minecraft {mc} with NeoForge {v}.</li>
      </ul>
      <button className={`btn ${confirm === v ? "danger" : "play"}`} disabled={working} onClick={() => ask(v)}>
        {switching && confirm === null ? <><span className="spinner" /> Upgrading…</> : confirm === v ? `Yes, upgrade to Minecraft ${mc}` : `Upgrade to Minecraft ${mc}`}
      </button>
    </div>
  );
}
