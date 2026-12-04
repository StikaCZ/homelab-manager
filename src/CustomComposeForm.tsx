import { useState } from "react";
import { FileCode } from "lucide-react";
import { api, errorText } from "./api";

interface Props {
  taken: Set<string>;
  busy: boolean;
  setBusy: (b: boolean) => void;
  onBack: () => void;
  onAdded: (message: string) => void;
}

const EXAMPLE = `services:
  app:
    image: nginx:latest
    ports:
      - "8085:80"
    volumes:
      - ./data:/usr/share/nginx/html
    restart: unless-stopped`;

/** Things in a pasted compose file that give a container power over the whole server. */
function risks(compose: string): string[] {
  const out: string[] = [];
  if (/privileged:\s*true/.test(compose)) out.push("runs privileged (full access to the server)");
  if (/docker\.sock/.test(compose)) out.push("can control Docker, and so every other server");
  if (/network_mode:\s*["']?host/.test(compose)) out.push("uses the server's network directly");
  if (/^\s*-\s*["']?\/:/m.test(compose)) out.push("can see the server's whole disk");
  return out;
}

/** Turn "My Cool App" into "my-cool-app". */
const slug = (s: string) => s.toLowerCase().replace(/[^a-z0-9_-]+/g, "-").replace(/^-+|-+$/g, "").slice(0, 32);

/** "Your own compose file": paste a compose.yaml (and .env) and add it like any catalog server. */
export function CustomComposeForm({ taken, busy, setBusy, onBack, onAdded }: Props) {
  const [name, setName] = useState("");
  const [compose, setCompose] = useState("");
  const [env, setEnv] = useState("");
  const [showEnv, setShowEnv] = useState(false);
  const [start, setStart] = useState(true);
  const [error, setError] = useState<string | null>(null);

  const id = slug(name);
  const warn = risks(compose);
  const nameProblem = !name ? null : !id ? "Use letters or numbers." : taken.has(id) ? `There's already a server called ${id}.` : null;
  const noServices = compose.trim() !== "" && !/^services:\s*$/m.test(compose);

  async function add() {
    setBusy(true);
    setError(null);
    try {
      onAdded(await api.catalogAddCustom(id, compose, env, start));
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <form
      className="add-form"
      onSubmit={(e) => {
        e.preventDefault();
        add();
      }}
    >
      <div className="add-title">
        <div className="panel-icon custom-icon"><FileCode size={22} /></div>
        <div>
          <h2>Your own compose file</h2>
          <span className="subtle small">For anything not in the list. Most projects publish a compose file in their docs or on GitHub.</span>
        </div>
      </div>
      {error && <div className="logs-error">{error}</div>}

      <label className="setting">
        <span className="setting-label">Name</span>
        <input className="search" value={name} onChange={(e) => setName(e.target.value)} placeholder="e.g. photo-frame" disabled={busy} autoFocus />
        <span className={`small ${nameProblem ? "fail-text" : "subtle"}`}>
          {nameProblem ?? (id ? `Goes in /opt/homelab/${id}` : "Lowercase letters, numbers and -.")}
        </span>
      </label>

      <label className="setting">
        <span className="setting-label">compose.yaml</span>
        <textarea
          className="search code-area"
          value={compose}
          onChange={(e) => setCompose(e.target.value)}
          placeholder={EXAMPLE}
          rows={12}
          spellCheck={false}
          disabled={busy}
        />
        <span className={`small ${noServices ? "fail-text" : "subtle"}`}>
          {noServices
            ? 'This needs a "services:" section to be a compose file.'
            : "Relative folders like ./data end up inside the server's folder, so they're backed up too. Its ports are checked before it starts."}
        </span>
      </label>

      {showEnv ? (
        <label className="setting">
          <span className="setting-label">.env <span className="subtle">(optional)</span></span>
          <textarea className="search code-area" value={env} onChange={(e) => setEnv(e.target.value)} placeholder={"PASSWORD=change-me\nTZ=Europe/London"} rows={4} spellCheck={false} disabled={busy} />
          <span className="subtle small">Settings the compose file reads as ${"{NAME}"}. Saved privately next to it.</span>
        </label>
      ) : (
        <button type="button" className="btn ghost small align-start" onClick={() => setShowEnv(true)}>+ Add a .env file</button>
      )}

      {warn.length > 0 && (
        <div className="warn-box">
          <strong>Careful:</strong> this container {warn.join(", ")}. Only add files from projects you trust.
        </div>
      )}

      <label className="start-now">
        <input type="checkbox" checked={start} onChange={(e) => setStart(e.target.checked)} disabled={busy} />
        Start it right away
      </label>

      <div className="dialog-actions">
        <button type="button" className="btn ghost" onClick={onBack} disabled={busy}>Back</button>
        <button type="submit" className="btn play" disabled={busy || !id || !!nameProblem || !compose.trim() || noServices}>
          {busy ? <><span className="spinner" /> Setting up {id}…</> : id ? `Add ${id}` : "Add"}
        </button>
      </div>
    </form>
  );
}
