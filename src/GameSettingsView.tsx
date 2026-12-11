import { useEffect, useMemo, useState } from "react";
import { Globe, Shuffle, Trash2 } from "lucide-react";
import { api, errorText } from "./api";
import { ChunkyCard } from "./ChunkyCard";
import type { GameField, GameSettings, Service } from "./types";

interface Props {
  service: Service;
  onRestart: () => void;
  restarting: boolean;
}

const RUST_SIZES = ["1500", "2000", "2500", "3000", "3500", "4000", "4500"];
const randomSeed = () => String(Math.floor(Math.random() * 2_000_000_000));

/** Game settings (players, difficulty, …) and worlds: load an existing one or make a new one. */
export function GameSettingsView({ service, onRestart, restarting }: Props) {
  const game = service.id;
  const [data, setData] = useState<GameSettings | null>(null);
  const [draft, setDraft] = useState<Record<string, string>>({});
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [needsRestart, setNeedsRestart] = useState(false);
  const [busy, setBusy] = useState<string | null>(null);
  const [confirm, setConfirm] = useState<string | null>(null);
  const [nw, setNw] = useState({ name: "", seed: randomSeed(), size: game === "rust" ? "2000" : "medium", difficulty: "expert" });

  async function load() {
    try {
      const d = await api.gameSettings(game);
      setData(d);
      setDraft(Object.fromEntries(d.fields.map((f) => [f.key, f.value])));
      setError(null);
    } catch (e) {
      setError(errorText(e));
    }
  }
  useEffect(() => {
    load();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [game]);
  useEffect(() => {
    if (!confirm) return;
    const t = setTimeout(() => setConfirm(null), 6000);
    return () => clearTimeout(t);
  }, [confirm]);

  const changed = useMemo(() => {
    if (!data) return {};
    return Object.fromEntries(data.fields.filter((f) => draft[f.key] !== f.value).map((f) => [f.key, draft[f.key]]));
  }, [data, draft]);
  const dirty = Object.keys(changed).length > 0;

  async function job(label: string, work: () => Promise<string>, restartAfter = false) {
    setBusy(label);
    setError(null);
    setNotice(null);
    setConfirm(null);
    try {
      setNotice(await work());
      if (restartAfter) setNeedsRestart(true);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(null);
      load();
    }
  }

  if (!data) {
    return <div className="maint">{error ? <div className="logs-error">{error}</div> : <p className="subtle">Loading settings…</p>}</div>;
  }

  const current = data.worlds.find((w) => w.current);
  const isRust = game === "rust";
  const worldWord = isRust ? "map" : "world";

  return (
    <div className="maint game-settings">
      {error && <div className="logs-error">{error}</div>}
      {notice && !error && <div className="notice" onClick={() => setNotice(null)}>✓ {notice}</div>}
      {needsRestart && data.running && (
        <div className="restart-banner">
          <span>Settings saved. Restart {service.name} to apply them.</span>
          <button className="btn play" onClick={() => { onRestart(); setNeedsRestart(false); }} disabled={restarting}>
            {restarting ? <><span className="spinner" /> Restarting…</> : "Restart now"}
          </button>
        </div>
      )}

      {/* ---------------- Current world ---------------- */}
      <section className="current-world">
        <div>
          <span className="subtle small">Current {worldWord}</span>
          <strong>{current ? current.name : "unknown"}</strong>
          {current && <span className="subtle small">{current.detail}</span>}
        </div>
      </section>

      {game === "minecraft" && <ChunkyCard />}

      {/* ---------------- Settings ---------------- */}
      <h3 className="maint-heading">Settings</h3>
      <div className="settings-grid">
        {data.fields.map((f) => (
          <FieldInput key={f.key} f={f} value={draft[f.key] ?? ""} onChange={(v) => setDraft((d) => ({ ...d, [f.key]: v }))} disabled={!!busy} />
        ))}
      </div>
      <div className="settings-actions">
        <button className="btn play" disabled={!dirty || !!busy} onClick={() => job("Saving…", () => api.gameSettingsSave(game, changed), !isRust)}>
          {busy === "Saving…" ? <><span className="spinner" /> Saving…</> : "Save settings"}
        </button>
        {dirty && <button className="btn ghost" onClick={() => setDraft(Object.fromEntries(data.fields.map((f) => [f.key, f.value])))}>Undo changes</button>}
        <span className="subtle small">{isRust ? "Rust picks these up straight away (it restarts if it's running)." : "Applies when the server restarts."}</span>
      </div>

      {/* ---------------- Worlds ---------------- */}
      <h3 className="maint-heading">{isRust ? "Maps" : "Worlds"}</h3>
      <ul className="mod-list">
        {data.worlds.map((w) => {
          const asking = confirm === `load:${w.id}`;
          return (
            <li key={w.id} className={`mod-row ${w.current ? "current" : ""}`}>
              <div className="mod-icon placeholder"><Globe size={16} /></div>
              <div className="mod-name">
                <strong>{w.name}</strong>
                <span className="subtle small">{w.detail}</span>
              </div>
              {w.current ? (
                <span className="chip">loaded</span>
              ) : (
                <div className="world-buttons">
                  <button
                    className={`btn small ${asking ? "play" : "ghost"}`}
                    disabled={!!busy}
                    onClick={() => (asking ? job(`load:${w.id}`, () => api.gameWorldLoad(game, w.id)) : setConfirm(`load:${w.id}`))}
                  >
                    {busy === `load:${w.id}` ? <><span className="spinner" /> Loading…</> : asking ? (data.running ? "Yes, restart with it" : "Yes, load it") : "Load"}
                  </button>
                  <button
                    className={`btn small ${confirm === `del:${w.id}` ? "danger" : "ghost"}`}
                    disabled={!!busy}
                    title="Delete this world for good"
                    onClick={() => (confirm === `del:${w.id}` ? job(`del:${w.id}`, () => api.gameWorldDelete(game, w.id)) : setConfirm(`del:${w.id}`))}
                  >
                    {busy === `del:${w.id}` ? <><span className="spinner" /> Deleting…</> : confirm === `del:${w.id}` ? "Yes, delete it for good" : <><Trash2 size={14} /> Delete</>}
                  </button>
                </div>
              )}
            </li>
          );
        })}
      </ul>

      {/* ---------------- New world ---------------- */}
      <h3 className="maint-heading">New {worldWord}</h3>
      <form
        className="new-world"
        onSubmit={(e) => {
          e.preventDefault();
          if (confirm !== "new") return setConfirm("new");
          job("new", () => api.gameWorldNew(game, isRust ? { ...nw, name: `map${nw.seed}` } : nw));
        }}
      >
        {!isRust && (
          <label>
            <span>Name</span>
            <input className="search" required placeholder="e.g. season2" value={nw.name} pattern="[A-Za-z0-9_\-]{1,32}" title="Letters, numbers, - and _" onChange={(e) => setNw({ ...nw, name: e.target.value })} />
          </label>
        )}
        <label>
          <span>Seed</span>
          <div className="seed-row">
            <input
              className="search"
              placeholder={isRust ? "a number" : "any text or number (empty = random)"}
              value={nw.seed}
              inputMode={isRust ? "numeric" : undefined}
              required={isRust}
              onChange={(e) => setNw({ ...nw, seed: e.target.value })}
            />
            <button type="button" className="btn ghost small" title="Random seed" onClick={() => setNw({ ...nw, seed: randomSeed() })}><Shuffle size={14} /></button>
          </div>
        </label>
        {data.newWorldOptions.includes("size") && (
          <label>
            <span>Size</span>
            <select className="select" value={nw.size} onChange={(e) => setNw({ ...nw, size: e.target.value })}>
              <option value="small">Small</option><option value="medium">Medium</option><option value="large">Large</option>
            </select>
          </label>
        )}
        {data.newWorldOptions.includes("difficulty") && (
          <label>
            <span>Difficulty</span>
            <select className="select" value={nw.difficulty} onChange={(e) => setNw({ ...nw, difficulty: e.target.value })}>
              <option value="classic">Classic</option><option value="expert">Expert</option><option value="master">Master</option><option value="journey">Journey</option>
            </select>
          </label>
        )}
        {data.newWorldOptions.includes("rustsize") && (
          <label>
            <span>Map size</span>
            <select className="select" value={nw.size} onChange={(e) => setNw({ ...nw, size: e.target.value })}>
              {RUST_SIZES.map((s) => <option key={s} value={s}>{s}{s === "2000" ? " (small, less memory)" : s === "3500" ? " (Rust default)" : ""}</option>)}
            </select>
          </label>
        )}
        <div className="new-world-actions">
          <button className={`btn ${confirm === "new" ? "danger" : "play"}`} type="submit" disabled={!!busy}>
            {busy === "new" ? <><span className="spinner" /> Setting up…</> : confirm === "new" ? `Yes, ${data.running ? "restart with" : "switch to"} the new ${worldWord}` : `Create new ${worldWord}`}
          </button>
          <span className="subtle small">
            A backup is made first and the current {worldWord} is kept, so you can load it again any time.
            {game === "minecraft" && " Players need the same mods to join a new world too."}
          </span>
        </div>
      </form>
    </div>
  );
}

function FieldInput({ f, value, onChange, disabled }: { f: GameField; value: string; onChange: (v: string) => void; disabled: boolean }) {
  return (
    <label className="setting">
      <span className="setting-label">{f.label}</span>
      {f.kind === "bool" ? (
        <span className="switch">
          <input type="checkbox" checked={value === "true"} disabled={disabled} onChange={(e) => onChange(e.target.checked ? "true" : "false")} />
          <span className="slider" />
          <span className="switch-label">{value === "true" ? "On" : "Off"}</span>
        </span>
      ) : f.kind === "select" ? (
        <select className="select" value={value} disabled={disabled} onChange={(e) => onChange(e.target.value)}>
          {f.options.map(([k, label]) => <option key={k} value={k}>{label}</option>)}
        </select>
      ) : (
        <input
          className="search"
          type={f.kind === "number" ? "number" : "text"}
          min={f.min ?? undefined}
          max={f.max ?? undefined}
          value={value}
          disabled={disabled}
          onChange={(e) => onChange(e.target.value)}
        />
      )}
      {f.help && <span className="subtle small">{f.help}</span>}
    </label>
  );
}
