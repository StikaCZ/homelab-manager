import { useEffect, useState } from "react";
import { FolderInput } from "lucide-react";
import { api, errorText } from "./api";
import type { AdoptCandidate } from "./types";

interface Props {
  busy: boolean;
  setBusy: (b: boolean) => void;
  onBack: () => void;
  onAdded: (message: string) => void;
}

/** "Servers you already have": add Docker Compose servers where they are, by folder. */
export function AdoptForm({ busy, setBusy, onBack, onAdded }: Props) {
  const [list, setList] = useState<AdoptCandidate[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [adding, setAdding] = useState<string | null>(null);
  const [dir, setDir] = useState("");
  const [start, setStart] = useState(true);

  const scan = () => {
    setList(null);
    setError(null);
    api.adoptScan().then(setList).catch((e) => setError(errorText(e)));
  };
  useEffect(scan, []);

  async function run(key: string, call: () => Promise<string>) {
    setBusy(true);
    setAdding(key);
    setError(null);
    try {
      onAdded(await call());
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
      setAdding(null);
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
            Servers you run with Docker Compose show up in the app by themselves, wherever their folder is. Their files
            stay where they are; nothing is moved.
          </span>
        </div>
      </div>
      {error && <div className="logs-error">{error}</div>}

      <form
        className="adopt-manual"
        onSubmit={(e) => {
          e.preventDefault();
          if (dir.trim()) run("manual", () => api.adoptAdd(dir, start));
        }}
      >
        <label className="small">
          <strong>Add a folder</strong>
          <span className="subtle"> · the folder that has the compose file in it (run <code>pwd</code> there to see it)</span>
        </label>
        <div className="adopt-manual-row">
          <input
            value={dir}
            onChange={(e) => setDir(e.target.value)}
            placeholder="/home/you/pihole"
            spellCheck={false}
            autoCapitalize="off"
            autoCorrect="off"
            disabled={busy}
          />
          <button className="btn play small" disabled={busy || !dir.trim()}>
            {adding === "manual" ? <><span className="spinner" /> Adding…</> : "Add"}
          </button>
        </div>
        <label className="check small">
          <input type="checkbox" checked={start} onChange={(e) => setStart(e.target.checked)} disabled={busy} /> Start it too
        </label>
      </form>

      <h4 className="adopt-sub">Found on the server, not running yet</h4>
      {!list && !error && <p className="subtle"><span className="spinner" /> Looking for compose folders…</p>}
      {list && list.length === 0 && <p className="subtle small">Nothing found. Every compose folder in the usual places is already in the app; type a folder above for anything else.</p>}

      {ready.map((c) => (
        <div key={c.dir} className="adopt-row">
          <div className="adopt-info">
            <strong>{c.project}</strong>
            <span className="subtle small">{c.dir}/{c.file}</span>
          </div>
          <button className="btn play small" disabled={busy} onClick={() => run(c.project, () => api.adoptRun(c.project))}>
            {adding === c.project ? <><span className="spinner" /> Adding…</> : "Add"}
          </button>
        </div>
      ))}

      {blocked.map((c) => (
        <div key={c.dir} className="adopt-row blocked">
          <div className="adopt-info">
            <strong>{c.project}</strong>
            <span className="subtle small">{c.dir}</span>
            <span className="small fail-text">Can't be added: {c.problems.join(", and ")}.</span>
          </div>
        </div>
      ))}

      <div className="dialog-actions">
        <button type="button" className="btn ghost" onClick={onBack} disabled={busy}>Back</button>
        <button type="button" className="btn ghost" onClick={scan} disabled={busy || !list}>Look again</button>
      </div>
    </div>
  );
}
