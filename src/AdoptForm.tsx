import { useEffect, useState } from "react";
import { FolderInput } from "lucide-react";
import { api, copyText, errorText } from "./api";
import type { AdoptCandidate } from "./types";

interface Props {
  busy: boolean;
  setBusy: (b: boolean) => void;
  onBack: () => void;
  onAdded: (message: string) => void;
}

/** "Servers you already have": find compose stacks outside /opt/homelab and move them in. */
export function AdoptForm({ busy, setBusy, onBack, onAdded }: Props) {
  const [list, setList] = useState<AdoptCandidate[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [moving, setMoving] = useState<string | null>(null);

  const scan = () => {
    setList(null);
    setError(null);
    api.adoptScan().then(setList).catch((e) => setError(errorText(e)));
  };
  useEffect(scan, []);

  async function move(c: AdoptCandidate) {
    setBusy(true);
    setMoving(c.project);
    setError(null);
    try {
      onAdded(await api.adoptRun(c.project));
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
      setMoving(null);
    }
  }

  const ready = (list ?? []).filter((c) => c.problems.length === 0);
  const blocked = (list ?? []).filter((c) => c.problems.length > 0);

  return (
    <div className="add-form">
      <div className="add-title">
        <div className="panel-icon custom-icon"><FolderInput size={22} /></div>
        <div>
          <h2>Servers you already have</h2>
          <span className="subtle small">
            Servers started with Docker Compose somewhere else (for example by Dockge or Portainer). Moving one into
            /opt/homelab keeps its data and settings; it's stopped for a few seconds while it moves.
          </span>
        </div>
      </div>
      {error && <div className="logs-error">{error}</div>}
      {!list && !error && <p className="subtle"><span className="spinner" /> Looking for servers…</p>}
      {list && list.length === 0 && <p className="subtle">Nothing found: every Docker Compose server on this machine is already in the app.</p>}

      {ready.map((c) => (
        <div key={c.dir} className="adopt-row">
          <div className="adopt-info">
            <strong>{c.project}</strong>
            <span className="subtle small">
              {c.dir} · {c.running > 0 ? `running (${c.containers.length} container${c.containers.length === 1 ? "" : "s"})` : "stopped"}
            </span>
          </div>
          {c.needsSudo ? (
            <SudoCommand cmd={c.sudoCommand ?? ""} />
          ) : (
            <button className="btn play small" disabled={busy} onClick={() => move(c)}>
              {moving === c.project ? <><span className="spinner" /> Moving…</> : "Move into the app"}
            </button>
          )}
        </div>
      ))}

      {blocked.length > 0 && (
        <>
          <h4 className="adopt-sub">Can't be moved automatically</h4>
          {blocked.map((c) => (
            <div key={c.dir} className="adopt-row blocked">
              <div className="adopt-info">
                <strong>{c.project}</strong>
                <span className="subtle small">{c.dir}</span>
                <span className="small fail-text">Because {c.problems.join(", and ")}.</span>
              </div>
            </div>
          ))}
          <p className="subtle small">You can still add these by pasting their compose file under "Your own compose file".</p>
        </>
      )}

      <div className="dialog-actions">
        <button type="button" className="btn ghost" onClick={onBack} disabled={busy}>Back</button>
        <button type="button" className="btn ghost" onClick={scan} disabled={busy || !list}>Look again</button>
      </div>
    </div>
  );
}

/** Folders owned by root need sudo, which the app never uses: show the command instead. */
function SudoCommand({ cmd }: { cmd: string }) {
  const [copied, setCopied] = useState(false);
  return (
    <div className="adopt-sudo">
      <span className="small subtle">Its folder belongs to root, so run this once on the server (asks for your password), then press Look again:</span>
      <div className="copy-cmd">
        <code>{cmd}</code>
        <button
          className="btn small ghost"
          onClick={async () => {
            await copyText(cmd);
            setCopied(true);
            setTimeout(() => setCopied(false), 1500);
          }}
        >
          {copied ? "Copied ✓" : "Copy"}
        </button>
      </div>
    </div>
  );
}
