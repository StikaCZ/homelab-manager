import { useEffect, useState } from "react";
import { api, errorText } from "./api";
import { FileCode, FolderInput } from "lucide-react";
import { AdoptForm } from "./AdoptForm";
import { CustomComposeForm } from "./CustomComposeForm";
import { bytes } from "./format";
import { ART, ArtImage, DEFAULT_ART } from "./ServiceCard";
import type { CatalogTemplate, Service, Stats } from "./types";

interface Props {
  services: Service[];
  stats: Stats | null;
  onClose: () => void;
  onAdded: (message: string) => void;
}

/** Catalog of ready-made servers; pick one, answer a few questions, done. */
export function AddServerDialog({ services, stats, onClose, onAdded }: Props) {
  const [catalog, setCatalog] = useState<CatalogTemplate[] | null>(null);
  const [filter, setFilter] = useState<"all" | "game" | "app">("all");
  const [query, setQuery] = useState("");
  const [picked, setPicked] = useState<CatalogTemplate | null>(null);
  const [values, setValues] = useState<Record<string, string>>({});
  const [start, setStart] = useState(true);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [custom, setCustom] = useState(false);
  const [adopt, setAdopt] = useState(false);

  // The server's processor: games built only for Intel/AMD can't run on ARM (e.g. a Raspberry Pi).
  const [arch, setArch] = useState("");
  useEffect(() => {
    api.catalogList().then(setCatalog).catch((e) => setError(errorText(e)));
    api.checkConnection().then((c) => setArch(c.arch ?? "")).catch(() => {});
  }, []);
  const arm = /^(aarch64|arm)/.test(arch);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && !busy && (picked ? setPicked(null) : custom ? setCustom(false) : adopt ? setAdopt(false) : onClose());
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [busy, picked, custom, adopt, onClose]);

  const installed = new Set(services.map((s) => s.id));
  const free = stats ? stats.host.memTotal - stats.host.memUsed : null;

  function pick(t: CatalogTemplate) {
    setPicked(t);
    setValues(Object.fromEntries(t.inputs.map((i) => [i.key, i.default])));
    setStart(t.memoryGb < 3 || free === null || free / 1024 ** 3 > t.memoryGb + 0.5);
    setError(null);
  }

  async function add() {
    if (!picked) return;
    setBusy(true);
    setError(null);
    try {
      onAdded(await api.catalogAdd(picked.id, values, start));
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  }

  const q = query.trim().toLowerCase();
  const shown = (catalog ?? []).filter(
    (t) => (filter === "all" || t.category === filter) && (!q || t.name.toLowerCase().includes(q) || t.description.toLowerCase().includes(q)),
  );

  return (
    <div className="logs-backdrop center" onMouseDown={(e) => e.target === e.currentTarget && !busy && onClose()}>
      <section className="dialog add-dialog" role="dialog" aria-label="Add a server">
        <header className="add-head-row">
          {picked || custom || adopt ? (
            <button className="btn ghost small" onClick={() => { setPicked(null); setCustom(false); setAdopt(false); }} disabled={busy}>← All servers</button>
          ) : (
            <h2>Add a server</h2>
          )}
          <button className="btn ghost close" onClick={onClose} disabled={busy} aria-label="Close">✕</button>
        </header>
        {error && <div className="logs-error">{error}</div>}

        {custom && (
          <CustomComposeForm taken={installed} busy={busy} setBusy={setBusy} onBack={() => setCustom(false)} onAdded={onAdded} />
        )}

        {adopt && <AdoptForm busy={busy} setBusy={setBusy} onBack={() => setAdopt(false)} onAdded={onAdded} />}

        {!picked && !custom && !adopt && (
          <>
            <p className="subtle">Pick one: it's set up for you with sensible settings, and gets backups, logs, updates and alerts like the others.</p>
            {arm && <p className="small subtle">Your server has an ARM processor ({arch}). Most apps run on it; a few game servers only exist for Intel/AMD and are greyed out.</p>}
            <div className="catalog-tools">
            <input className="search" autoFocus placeholder="Search (e.g. ads, music, minecraft, files)…" value={query} onChange={(e) => setQuery(e.target.value)} />
            <div className="chips">
              {(["all", "game", "app"] as const).map((f) => (
                <button key={f} className={`chip-btn ${filter === f ? "active" : ""}`} onClick={() => setFilter(f)}>
                  {{ all: "All", game: "Games", app: "Apps" }[f]}
                </button>
              ))}
            </div>
            </div>
            {catalog && shown.length === 0 && <p className="subtle">Nothing matches "{query}".</p>}
            {!catalog && !error && <p className="subtle">Loading…</p>}
            <div className="catalog">
              {shown.map((t) => {
                const art = ART[t.id] ?? DEFAULT_ART;
                const have = installed.has(t.id);
                const noArm = arm && !!t.x86Only;
                return (
                  <button key={t.id} className={`catalog-item ${have || noArm ? "have" : ""}`} onClick={() => !have && !noArm && pick(t)} disabled={have || noArm}
                    title={noArm ? `Needs an Intel/AMD (x86) server; yours is ARM (${arch}).` : undefined}>
                    <div className={`catalog-art ${art.banner ? "has-banner" : ""}`} style={{ background: `linear-gradient(135deg, ${art.from}, ${art.to})` }}>
                      {art.banner ? <ArtImage src={art.banner} fallback={art.icon} className="art-banner" /> : <ArtImage src={art.logo} fallback={art.icon} className="catalog-logo" />}
                    </div>
                    <div className="catalog-body">
                      <strong>{t.name}</strong>
                      <span className="subtle small">{t.description}</span>
                      <span className="catalog-meta">
                        {have ? "✓ Already added" : noArm ? "Needs an Intel/AMD server" : `~${t.memoryGb < 1 ? `${Math.round(t.memoryGb * 1024)} MB` : `${t.memoryGb} GB`} memory`}
                      </span>
                    </div>
                  </button>
                );
              })}
              {filter !== "game" && (
                <button className="catalog-item custom" onClick={() => setCustom(true)}>
                  <div className="catalog-art custom-art"><FileCode size={34} /></div>
                  <div className="catalog-body">
                    <strong>Your own compose file</strong>
                    <span className="subtle small">Something not in the list? Paste its compose file and it's managed like the rest.</span>
                    <span className="catalog-meta">Paste and go</span>
                  </div>
                </button>
              )}
              {filter === "all" && !q && (
                <button className="catalog-item custom" onClick={() => setAdopt(true)}>
                  <div className="catalog-art custom-art"><FolderInput size={34} /></div>
                  <div className="catalog-body">
                    <strong>Servers you already have</strong>
                    <span className="subtle small">Run with Docker Compose from your own folders (Dockge, Portainer, your home)? Add them by folder; they stay where they are.</span>
                    <span className="catalog-meta">Add by folder</span>
                  </div>
                </button>
              )}
            </div>
          </>
        )}

        {picked && (
          <form
            className="add-form"
            onSubmit={(e) => {
              e.preventDefault();
              add();
            }}
          >
            <div className="add-title">
              <ArtImage src={(ART[picked.id] ?? DEFAULT_ART).logo} fallback={(ART[picked.id] ?? DEFAULT_ART).icon} className="panel-icon" />
              <div>
                <h2>{picked.name}</h2>
                <span className="subtle small">{picked.description}</span>
              </div>
            </div>

            {picked.inputs.length === 0 && <p className="subtle">Nothing to fill in: it's ready to go.</p>}
            {picked.inputs.map((i) => (
              <label key={i.key} className="setting">
                <span className="setting-label">{i.label}{i.optional ? <span className="subtle"> (optional)</span> : ""}</span>
                <input
                  className="search"
                  type={i.kind === "password" ? "password" : i.kind === "number" ? "number" : "text"}
                  value={values[i.key] ?? ""}
                  required={!i.optional && i.kind === "password"}
                  min={i.kind === "number" ? 1 : undefined}
                  max={i.kind === "number" ? 100 : undefined}
                  onChange={(e) => setValues({ ...values, [i.key]: e.target.value })}
                  disabled={busy}
                />
                {i.help && <span className="subtle small">{i.help}</span>}
              </label>
            ))}

            <div className="add-facts">
              <span>Ports: {picked.ports.map((p) => `${p.port}/${p.proto}`).join(", ") || "none needed"}</span>
              <span>
                Memory: ~{picked.memoryGb} GB{free !== null && ` · ${bytes(free)} free now`}
                {free !== null && free / 1024 ** 3 < picked.memoryGb && <strong className="fail-text"> · not enough free memory to run it alongside what's running now</strong>}
              </span>
            </div>

            <label className="start-now">
              <input type="checkbox" checked={start} onChange={(e) => setStart(e.target.checked)} disabled={busy} />
              Start it right away
            </label>

            <div className="dialog-actions">
              <button type="button" className="btn ghost" onClick={() => setPicked(null)} disabled={busy}>Back</button>
              <button type="submit" className="btn play" disabled={busy}>
                {busy ? <><span className="spinner" /> Setting up {picked.name}…</> : `Add ${picked.name}`}
              </button>
            </div>
            <p className="small subtle">{picked.connect}</p>
          </form>
        )}
      </section>
    </div>
  );
}
