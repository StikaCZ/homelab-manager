import { useEffect, useMemo, useState } from "react";
import { FileText } from "lucide-react";
import { api, errorText } from "./api";
import type { ConfigFile } from "./types";

/** Mods tab → Mod settings: open any mod's config file, edit it, save (checked and backed up first). */
export function ModConfigEditor({ id, onChanged, only }: { id: string; onChanged?: () => void; /** Show only these mods' files (by name). */ only?: string[] }) {
  const [files, setFiles] = useState<ConfigFile[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const [open, setOpen] = useState<string | null>(null);
  const [text, setText] = useState("");
  const [original, setOriginal] = useState("");
  const [busy, setBusy] = useState(false);
  /** JSON files open as a simple form; "Text" shows the raw file. */
  const [asText, setAsText] = useState(false);

  useEffect(() => {
    api.modConfigList(id).then(setFiles).catch((e) => setError(errorText(e)));
  }, [id]);

  const shown = useMemo(() => {
    const q = query.trim().toLowerCase();
    const mine = (f: ConfigFile) => !only || only.some((o) => f.owner.toLowerCase().startsWith(o.toLowerCase()) || o.toLowerCase().startsWith(f.owner.toLowerCase()));
    return (files ?? []).filter((f) => mine(f) && (!q || f.path.toLowerCase().includes(q)));
  }, [files, query, only]);
  // Open the only file straight away when there's just one (a shop mod with one settings file).
  useEffect(() => {
    if (only && shown.length === 1 && !open) openFile(shown[0].path);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [only?.join(","), shown.length]);
  const parsed = useMemo(() => {
    if (!open?.endsWith(".json")) return null;
    // Very long numbers (Discord ids, seeds) would be rounded by the form, so those files stay as text.
    if (/(^|[^\d.])\d{16,}/.test(text)) return null;
    try {
      const v = JSON.parse(text);
      // Big lists (like a whole price list) stay as text: a form of thousands of boxes is slower than reading.
      const count = (x: unknown): number => (x && typeof x === "object" ? Object.values(x).reduce<number>((t, y) => t + count(y), 0) : 1);
      return v && typeof v === "object" && !Array.isArray(v) && count(v) <= 300 ? (v as Record<string, unknown>) : null;
    } catch {
      return null;
    }
  }, [open, text]);

  async function openFile(path: string) {
    if (open && text !== original && !confirm("Close without saving your changes?")) return;
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      const t = await api.modConfigRead(id, path);
      setOpen(path);
      setText(t);
      setOriginal(t);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  }

  async function save() {
    if (!open) return;
    setBusy(true);
    setError(null);
    try {
      setNotice(await api.modConfigWrite(id, open, text));
      setOriginal(text);
      onChanged?.();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="mod-config">
      {error && <div className="logs-error">{error}</div>}
      {notice && !error && <div className="notice" onClick={() => setNotice(null)}>✓ {notice}</div>}
      {files === null && !error && <p className="subtle small"><span className="spinner" /> Finding config files…</p>}
      {files && (
        <div className="mod-config-body">
          <div className="mod-config-list">
            <input className="search wide" placeholder={`Search ${files.length} config files…`} value={query} onChange={(e) => setQuery(e.target.value)} />
            <ul>
              {shown.map((f) => (
                <li key={f.path}>
                  <button className={`config-file ${open === f.path ? "active" : ""}`} onClick={() => openFile(f.path)} title={f.path}>
                    <FileText size={13} />
                    <span>{f.path.replace(/^config\//, "")}</span>
                  </button>
                </li>
              ))}
              {shown.length === 0 && <li className="subtle small">No config files match.</li>}
            </ul>
          </div>
          <div className="mod-config-edit">
            {open ? (
              <>
                <div className="row-between">
                  <code className="small">{open}</code>
                  <span className="install-row">
                    {text !== original && <button className="btn ghost small" onClick={() => setText(original)}>Undo</button>}
                    <button className="btn play small" disabled={busy || text === original} onClick={save}>{busy ? <span className="spinner" /> : null} Save</button>
                  </span>
                </div>
                {parsed && !asText ? (
                  <JsonForm value={parsed} onChange={(v) => setText(JSON.stringify(v, null, 2) + "\n")} />
                ) : (
                  <textarea className="config-text" spellCheck={false} value={text} onChange={(e) => setText(e.target.value)} />
                )}
                {parsed && <button className="btn ghost small" onClick={() => setAsText(!asText)}>{asText ? "Simple view" : "Text"}</button>}
                <p className="subtle small">Saving checks the file isn't broken (JSON and TOML) and keeps a copy of the old one next to it. Changes work after a restart.</p>
              </>
            ) : (
              <p className="subtle small">Pick a file on the left. Each mod keeps its settings in config/ (some in the world's serverconfig/).</p>
            )}
          </div>
        </div>
      )}
    </div>
  );
}

/** A JSON settings file as a form: groups become sections, on/off become switches. Lists stay as text. */
/** A number box you can clear, and type "-" or "0." into, without it snapping to 0 while you type. */
function NumberBox({ value, onChange }: { value: number; onChange: (n: number) => void }) {
  const [text, setText] = useState(String(value));
  useEffect(() => { if (Number(text) !== value) setText(String(value)); }, [value]); // eslint-disable-line react-hooks/exhaustive-deps
  return (
    <input className="search" inputMode="decimal" value={text}
      onChange={(e) => { const t = e.target.value; setText(t); const n = Number(t); if (t.trim() !== "" && Number.isFinite(n)) onChange(n); }}
      onBlur={() => setText(String(value))} />
  );
}

function JsonForm({ value, onChange }: { value: Record<string, unknown>; onChange: (v: Record<string, unknown>) => void }) {
  const setAt = (path: string[], v: unknown) => {
    const copy = structuredClone(value) as Record<string, unknown>;
    let o = copy;
    for (const p of path.slice(0, -1)) o = o[p] as Record<string, unknown>;
    o[path[path.length - 1]] = v;
    onChange(copy);
  };
  const nice = (k: string) => k.replace(/[_-]/g, " ").replace(/([a-z])([A-Z])/g, "$1 $2");
  const field = (k: string, v: unknown, path: string[]) => (
    <label key={path.join(".")} className="setting">
      <span className="setting-label">{nice(k)}</span>
      {typeof v === "boolean" ? (
        <span className="switch">
          <input type="checkbox" checked={v} onChange={(e) => setAt(path, e.target.checked)} />
          <span className="slider" />
          <span className="switch-label">{v ? "On" : "Off"}</span>
        </span>
      ) : typeof v === "number" ? (
        <NumberBox value={v} onChange={(n) => setAt(path, n)} />
      ) : typeof v === "string" ? (
        <input className="search" value={v} onChange={(e) => setAt(path, e.target.value)} />
      ) : (
        <input className="search mono" value={JSON.stringify(v)} onChange={(e) => { try { setAt(path, JSON.parse(e.target.value)); } catch { /* keep typing */ } }} />
      )}
    </label>
  );
  const flat = Object.entries(value).filter(([, v]) => !(v && typeof v === "object" && !Array.isArray(v)));
  const groups = Object.entries(value).filter(([, v]) => v && typeof v === "object" && !Array.isArray(v));
  return (
    <div className="json-form">
      {flat.length > 0 && <div className="settings-grid">{flat.map(([k, v]) => field(k, v, [k]))}</div>}
      {groups.map(([g, gv]) => (
        <details key={g} className="settings-group" open={groups.length <= 4}>
          <summary><h3 className="maint-heading">{nice(g)}</h3></summary>
          <div className="settings-grid">
            {Object.entries(gv as Record<string, unknown>).map(([k, v]) =>
              v && typeof v === "object" && !Array.isArray(v) ? (
                <div key={k} className="json-subgroup">
                  <span className="tool-group-name">{nice(k)}</span>
                  {Object.entries(v as Record<string, unknown>).map(([k2, v2]) => field(k2, v2, [g, k, k2]))}
                </div>
              ) : field(k, v, [g, k]),
            )}
          </div>
        </details>
      ))}
    </div>
  );
}
