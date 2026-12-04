import { useEffect, useRef, useState, type ReactNode } from "react";
import { api, errorText } from "./api";
import { bytes } from "./format";
import type { Backup, Job, Service } from "./types";
import { VersionCard } from "./VersionCard";

interface Props {
  service: Service;
  busy?: Job;
  onSwitchVersion: (version: string) => void;
  onBackup: () => void;
  onRestore: (file: string) => void;
}

/** Update + backup controls and the list of existing backups. */
export function BackupsView({ service, busy, onSwitchVersion, onBackup, onRestore }: Props) {
  const [backups, setBackups] = useState<Backup[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  /** "update" | "backup" | "restore:<file>" while waiting for the second click */
  const [confirm, setConfirm] = useState<string | null>(null);
  const prevBusy = useRef(busy);

  async function load() {
    try {
      setBackups(await api.listBackups(service.id));
      setError(null);
    } catch (e) {
      setError(errorText(e));
    }
  }

  // Load on open, and again whenever a backup finishes.
  useEffect(() => {
    load();
  }, [service.id]);
  useEffect(() => {
    const prev = prevBusy.current;
    if ((prev === "backup" || prev === "restore" || prev === "update") && busy !== prev) load();
    prevBusy.current = busy;
  }, [busy]);

  // Confirmations expire (restores get longer: there's more to read).
  useEffect(() => {
    if (!confirm) return;
    const t = setTimeout(() => setConfirm(null), confirm.startsWith("restore:") ? 8000 : 4000);
    return () => clearTimeout(t);
  }, [confirm]);

  const working = !!busy;
  const isUp = service.state === "running";

  return (
    <div className="maint">
      <div className="maint-actions">
        <VersionCard service={service} busy={busy} onSwitch={onSwitchVersion} />
        <ActionCard
          title="Backup now"
          text={`${isUp ? "Stops the service for a moment so the files are consistent, saves its data, then starts it again." : "Saves the service's data."} The 7 newest backups are kept.`}
          button={
            busy === "backup" ? <><span className="spinner" /> Backing up…</> :
            confirm === "backup" ? (isUp ? "Yes, stop briefly & back up" : "Yes, back up") : "Backup now"
          }
          primary={confirm === "backup"}
          disabled={working}
          onClick={() => {
            if (confirm === "backup") { setConfirm(null); onBackup(); }
            else setConfirm("backup");
          }}
        />
      </div>

      <h3 className="maint-heading">Backups</h3>
      {error && <div className="logs-error">Couldn't list backups: {error}</div>}
      {backups === null && !error && <p className="subtle">Loading…</p>}
      {backups && backups.length === 0 && (
        <p className="subtle">No backups yet. They're saved on the server in <code>/opt/homelab/backups/{service.id}/</code>.</p>
      )}
      {backups && backups.length > 0 && (
        <>
          <table className="backups">
            <thead>
              <tr><th>When</th><th>Size</th><th>File</th><th /></tr>
            </thead>
            <tbody>
              {backups.map((b) => {
                const safety = b.file.includes("-before-restore-");
                const asking = confirm === `restore:${b.file}`;
                return (
                  <tr key={b.file} className={asking ? "asking" : ""}>
                    <td>
                      {when(b.created)}
                      {safety && <span className="chip safety" title="Made automatically just before a restore. Restore it to undo that restore.">safety copy</span>}
                    </td>
                    <td className="num">{bytes(b.size)}</td>
                    <td className="mono">{b.file}</td>
                    <td className="row-action">
                      <button
                        className={`btn small ${asking ? "danger" : "ghost"}`}
                        disabled={working}
                        onClick={() => {
                          if (asking) { setConfirm(null); onRestore(b.file); }
                          else setConfirm(`restore:${b.file}`);
                        }}
                      >
                        {asking ? "Yes, replace data" : "↺ Restore"}
                      </button>
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
          {confirm?.startsWith("restore:") && (
            <div className="restore-warning" role="alert">
              <strong>Restore {service.name} from this backup?</strong> Its current data is replaced with the backup's.
              Anything changed since then is lost{service.state === "running" ? ", and the service stops for a moment" : ""}.
              A safety copy of the current data is made first, so you can undo this. Click <em>Yes, replace data</em> to go ahead.
            </div>
          )}
          {busy === "restore" && (
            <div className="restore-progress"><span className="spinner" /> Restoring: making a safety copy, then unpacking the backup…</div>
          )}
          <p className="subtle small">
            Stored on the server in <code>/opt/homelab/backups/{service.id}/</code>. The 7 newest backups are kept, plus the latest safety copy.
          </p>
        </>
      )}
    </div>
  );
}

function ActionCard(props: {
  title: string;
  text: string;
  button: ReactNode;
  primary: boolean;
  disabled: boolean;
  onClick: () => void;
}) {
  return (
    <div className="action-card">
      <h4>{props.title}</h4>
      <p>{props.text}</p>
      <button className={`btn ${props.primary ? "play" : ""}`} disabled={props.disabled} onClick={props.onClick}>
        {props.button}
      </button>
    </div>
  );
}

function when(secs: number): string {
  const d = new Date(secs * 1000);
  const ago = (Date.now() - d.getTime()) / 1000;
  const rel =
    ago < 90 ? "just now" :
    ago < 3600 ? `${Math.round(ago / 60)} min ago` :
    ago < 86400 ? `${Math.round(ago / 3600)} h ago` :
    Math.round(ago / 86400) === 1 ? "1 day ago" : `${Math.round(ago / 86400)} days ago`;
  return `${d.toLocaleString([], { day: "2-digit", month: "short", hour: "2-digit", minute: "2-digit" })} · ${rel}`;
}
