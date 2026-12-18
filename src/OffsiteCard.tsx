import { useCallback, useEffect, useState } from "react";
import { api, errorText } from "./api";
import { bytes } from "./format";
import type { OffsiteStatus } from "./types";

/** How often the app copies by itself while it's open. */
export const OFFSITE_EVERY_SECS = 6 * 3600;

function ago(secs: number): string {
  const d = Math.floor(Date.now() / 1000) - secs;
  if (d < 90) return "just now";
  if (d < 3600) return `${Math.round(d / 60)} min ago`;
  if (d < 86400) return `${Math.round(d / 3600)} h ago`;
  return `${Math.round(d / 86400)} days ago`;
}

/** Backups page: second copy of all backups on this PC. */
export function OffsiteCard({ copying, onCopy }: { copying: boolean; onCopy: () => Promise<void> }) {
  const [status, setStatus] = useState<OffsiteStatus | null>(null);
  const [dest, setDest] = useState("");
  const [editing, setEditing] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    try {
      const s = await api.offsiteStatus();
      setStatus(s);
      setDest(s.dest);
    } catch (e) {
      setError(errorText(e));
    }
  }, []);
  useEffect(() => {
    load();
  }, [load, copying]);

  if (!status) return null;
  const last = status.lastCopy;
  const stale = !last || Math.floor(Date.now() / 1000) - last.time > 2 * OFFSITE_EVERY_SECS;

  async function save(enabled: boolean, newDest: string) {
    setError(null);
    try {
      await api.offsiteSet(enabled, newDest);
      setEditing(false);
      load();
    } catch (e) {
      setError(errorText(e));
    }
  }

  return (
    <div className={`nightly page-card offsite ${last?.ok && !stale ? "on" : ""} ${last && !last.ok ? "has-fail" : ""}`}>
      <div className="nightly-head">
        <span>
          <strong>Copy on this PC</strong>{" "}
          <span className="subtle">
            {copying ? "copying now…" : last ? (last.ok ? `last copied ${ago(last.time)}` : `last copy failed ${ago(last.time)}`) : "not copied yet"}
          </span>
        </span>
        {copying && <span className="spinner" />}
      </div>
      <div className="nightly-body">
        {error && <div className="logs-error">{error}</div>}
        {last && !last.ok && last.error && <div className="logs-error">{last.error}</div>}
        <p className="small subtle">
          All backups live on the server's own disk, so a second copy here protects you if that disk ever fails. This PC keeps the newest 3
          backups of each server; older ones are removed after each copy so they don't fill your disk.
        </p>

        <div className="nightly-controls">
          <button className="btn play" disabled={copying} onClick={() => onCopy().then(load)}>
            {copying ? <><span className="spinner" /> Copying…</> : "Copy now"}
          </button>
          <label className="switch">
            <input type="checkbox" checked={status.enabled} onChange={() => save(!status.enabled, status.dest)} />
            <span className="slider" />
            <span className="switch-label" style={{ width: "auto" }}>Automatically every 6 hours while this app is open</span>
          </label>
        </div>

        <dl className="ov-facts">
          <dt>Folder</dt>
          <dd>
            {editing ? (
              <span className="install-row" style={{ width: "100%" }}>
                <input className="search wide" value={dest} onChange={(e) => setDest(e.target.value)} />
                <button className="btn small play" onClick={() => save(status.enabled, dest)}>Save</button>
                <button className="btn small ghost" onClick={() => { setEditing(false); setDest(status.dest); }}>Cancel</button>
              </span>
            ) : (
              <>
                <code>{status.dest}</code>
                <button className="btn small ghost" onClick={() => setEditing(true)}>Change</button>
              </>
            )}
          </dd>
          <dt>Stored</dt>
          <dd>{status.storedFiles} backups · {bytes(status.storedBytes)}</dd>
          {last?.ok && (
            <>
              <dt>Last copy</dt>
              <dd>
                {last.files === 0 ? "nothing new" : `${last.files} new · ${bytes(last.bytes)}`}
                {last.pruned ? ` · ${last.pruned} old removed` : ""}
              </dd>
            </>
          )}
        </dl>
      </div>
    </div>
  );
}
