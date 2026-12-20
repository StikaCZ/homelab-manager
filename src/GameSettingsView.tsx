import { useEffect, useMemo, useState } from "react";
import { Globe, Shuffle, Trash2 } from "lucide-react";
import { api, errorText } from "./api";
import { ChunkyCard } from "./ChunkyCard";
import { BorderEditor } from "./BorderEditor";
import type { GameField, GameRules, GameSettings, Service } from "./types";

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
  const [nw, setNw] = useState({ name: "", seed: randomSeed(), size: game === "rust" ? "2000" : "medium", difficulty: "expert", evil: "random" });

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
  const live = data.appliesLive ?? isRust;
  const groups = groupFields(data.fields);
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
      {data.hasWorlds !== false && <section className="current-world">
        <div>
          <span className="subtle small">Current {worldWord}</span>
          <strong>{current ? current.name : "unknown"}</strong>
          {current && <span className="subtle small">{current.detail}</span>}
        </div>
      </section>}

      {game === "minecraft" && <ChunkyCard />}

      {/* ---------------- Settings, in groups ---------------- */}
      {groups.map(([name, fields], i) => (
        <details key={name} className="settings-group" open={i === 0 || fields.some((f) => draft[f.key] !== f.value)}>
          <summary><h3 className="maint-heading">{i === 0 ? "Settings" : name}</h3>{i > 0 && <span className="subtle small">{fields.length} settings</span>}</summary>
          <div className="settings-grid">
            {fields.map((f) => (
              <FieldInput key={f.key} f={f} value={draft[f.key] ?? ""} changed={draft[f.key] !== f.value} onChange={(v) => setDraft((d) => ({ ...d, [f.key]: v }))} disabled={!!busy} />
            ))}
          </div>
        </details>
      ))}
      <div className="settings-actions">
        <button className="btn play" disabled={!dirty || !!busy} onClick={() => job("Saving…", () => api.gameSettingsSave(game, changed), !live)}>
          {busy === "Saving…" ? <><span className="spinner" /> Saving…</> : "Save settings"}
        </button>
        {dirty && <button className="btn ghost" onClick={() => setDraft(Object.fromEntries(data.fields.map((f) => [f.key, f.value])))}>Undo changes</button>}
        <span className="subtle small">{live ? "Applies straight away (the server restarts by itself if it's running)." : "Applies when the server restarts."}</span>
      </div>

      {data.gameRules && <BorderEditor id={game} />}
      {data.gameRules && <GameRulesSection id={game} />}

      {data.hasWorlds !== false && <>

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
            <span>Name <span className="subtle small">(optional)</span></span>
            <input className="search" placeholder="leave empty to pick one for you" value={nw.name} maxLength={40} onChange={(e) => setNw({ ...nw, name: e.target.value })} />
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
        {data.newWorldOptions.includes("evil") && (
          <label>
            <span>World evil</span>
            <select className="select" value={nw.evil} onChange={(e) => setNw({ ...nw, evil: e.target.value })}>
              <option value="random">Random</option><option value="corruption">Corruption</option><option value="crimson">Crimson</option>
            </select>
          </label>
        )}
        {data.newWorldOptions.includes("evil") && nw.evil !== "random" && (
          <p className="subtle small" style={{ gridColumn: "1 / -1", margin: 0 }}>
            Picking the evil takes longer: the server makes the world itself{game === "terraria" ? " after loading every mod (about 5–10 minutes)" : " (a minute or two)"}. Keep this page open.
          </p>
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
            The current {worldWord} is kept, so you can load it again any time. Takes a few seconds (plus the restart).
            {game === "minecraft" && " Players need the same mods to join a new world too."}
          </span>
        </div>
      </form>
      </>}
    </div>
  );
}

/** Fields by their group, in the order the groups first appear. */
function groupFields(fields: GameField[]): [string, GameField[]][] {
  const out: [string, GameField[]][] = [];
  for (const f of fields) {
    const g = f.group ?? "Basics";
    const hit = out.find(([name]) => name === g);
    if (hit) hit[1].push(f);
    else out.push([g, [f]]);
  }
  return out;
}

function FieldInput({ f, value, onChange, disabled, changed }: { f: GameField; value: string; onChange: (v: string) => void; disabled: boolean; changed?: boolean }) {
  // Small ranges get a slider as well as the number box.
  const slider = f.kind === "number" && f.min !== null && f.max !== null && f.max - f.min <= 1000;
  return (
    <label className={`setting ${changed ? "changed" : ""}`}>
      <span className="setting-label">{f.label}{changed && <span className="chip small">changed</span>}</span>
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
      ) : slider ? (
        <span className="setting-slider">
          <input type="range" min={f.min!} max={f.max!} value={Number(value) || 0} disabled={disabled} onChange={(e) => onChange(e.target.value)} />
          <input className="search" type="number" min={f.min!} max={f.max!} value={value} disabled={disabled} onChange={(e) => onChange(e.target.value)} />
        </span>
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

/** Minecraft game rules: each change is sent to the running server straight away. */
function GameRulesSection({ id }: { id: string }) {
  const [r, setR] = useState<GameRules | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [draft, setDraft] = useState<Record<string, string>>({});
  const [query, setQuery] = useState("");

  async function load() {
    try {
      const next = await api.gameRules(id);
      setR(next);
      setDraft(Object.fromEntries(next.rules.map((x) => [x.key, x.value])));
      setError(null);
    } catch (e) {
      setError(errorText(e));
    }
  }
  useEffect(() => {
    load();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [id]);

  async function set(key: string, value: string) {
    setDraft((d) => ({ ...d, [key]: value }));
    setBusy(key);
    setError(null);
    try {
      setNotice(await api.gameRuleSet(id, key, value));
      setR((cur) => cur && { ...cur, rules: cur.rules.map((x) => (x.key === key ? { ...x, value } : x)) });
    } catch (e) {
      setError(errorText(e));
      setDraft((d) => ({ ...d, [key]: r?.rules.find((x) => x.key === key)?.value ?? value }));
    } finally {
      setBusy(null);
    }
  }

  const q = query.trim().toLowerCase();
  const shown = (r?.rules ?? []).filter((x) => !q || x.label.toLowerCase().includes(q) || x.help.toLowerCase().includes(q));
  const groups: [string, typeof shown][] = [];
  for (const x of shown) {
    const hit = groups.find(([g]) => g === x.group);
    if (hit) hit[1].push(x);
    else groups.push([x.group, [x]]);
  }

  return (
    <details className="settings-group" open>
      <summary><h3 className="maint-heading">Game rules</h3><span className="subtle small">change instantly, no restart</span></summary>
      {error && <div className="logs-error">{error}</div>}
      {notice && !error && <div className="notice" onClick={() => setNotice(null)}>✓ {notice}</div>}
      {!r && !error && <p className="subtle small"><span className="spinner" /> Asking the server…</p>}
      {r && !r.available && <p className="subtle small">{r.note}</p>}
      {r?.available && (
        <>
          <input className="search wide" placeholder="Search game rules… (e.g. sleep, tick, inventory)" value={query} onChange={(e) => setQuery(e.target.value)} />
          {groups.map(([g, rules]) => (
            <div key={g}>
              <h4 className="nightly-sub">{g}</h4>
              <div className="settings-grid">
                {rules.map((x) => (
                  <label key={x.key} className="setting">
                    <span className="setting-label">{x.label}{busy === x.key && <span className="spinner" />}</span>
                    {x.kind === "bool" ? (
                      <span className="switch">
                        <input type="checkbox" checked={draft[x.key] === "true"} disabled={!!busy} onChange={(e) => set(x.key, e.target.checked ? "true" : "false")} />
                        <span className="slider" />
                        <span className="switch-label">{draft[x.key] === "true" ? "On" : "Off"}</span>
                      </span>
                    ) : (
                      <span className="setting-slider">
                        <input type="range" min={x.min ?? 0} max={x.max ?? 100} value={Number(draft[x.key]) || 0} disabled={!!busy}
                          onChange={(e) => setDraft((d) => ({ ...d, [x.key]: e.target.value }))}
                          onMouseUp={(e) => set(x.key, (e.target as HTMLInputElement).value)}
                          onKeyUp={(e) => set(x.key, (e.target as HTMLInputElement).value)}
                          onTouchEnd={(e) => set(x.key, (e.target as HTMLInputElement).value)} />
                        <input className="search" type="number" min={x.min ?? undefined} max={x.max ?? undefined} value={draft[x.key] ?? ""} disabled={!!busy}
                          onChange={(e) => setDraft((d) => ({ ...d, [x.key]: e.target.value }))}
                          onBlur={(e) => e.target.value !== x.value && set(x.key, e.target.value)}
                          onKeyDown={(e) => e.key === "Enter" && (e.target as HTMLInputElement).blur()} />
                      </span>
                    )}
                    {x.help && <span className="subtle small">{x.help}</span>}
                  </label>
                ))}
              </div>
            </div>
          ))}
          {shown.length === 0 && <p className="subtle small">No game rules match "{query}".</p>}
        </>
      )}
    </details>
  );
}
