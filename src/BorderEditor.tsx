import { useEffect, useMemo, useRef, useState } from "react";
import { Square } from "lucide-react";
import { api, errorText } from "./api";
import type { WorldBorder } from "./types";

const SIZES = [1000, 2000, 5000, 10000, 20000, 50000];
const MAX = 59_999_968;
const VIEW = 400; // SVG units

/** World tab (Minecraft): see and draw the world border, with players and Chunky's area for reference. */
export function BorderEditor({ id }: { id: string }) {
  const [b, setB] = useState<WorldBorder | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [x, setX] = useState(0);
  const [z, setZ] = useState(0);
  const [size, setSize] = useState(5000);
  const [seconds, setSeconds] = useState(0);
  const [confirmOff, setConfirmOff] = useState(false);
  /** Where the drawing is centred (fixed while you drag). */
  const [vc, setVc] = useState({ x: 0, z: 0 });
  const [dragging, setDragging] = useState(false);
  const lastSpan = useRef(10000);
  const svg = useRef<SVGSVGElement>(null);
  const drag = useRef<{ mode: "move" | "resize"; sx: number; sz: number; x: number; z: number; size: number } | null>(null);

  async function load() {
    try {
      const next = await api.mcBorder(id);
      setB(next);
      if (next.available) {
        setX(Math.round(next.centerX));
        setZ(Math.round(next.centerZ));
        setVc(next.off && next.chunky ? { x: next.chunky[0], z: next.chunky[1] } : { x: next.centerX, z: next.centerZ });
        // No border yet: start the drawing from Chunky's area, or 5,000 blocks.
        setSize(next.off ? (next.chunky ? Math.round(next.chunky[2] * 2) : 5000) : Math.round(next.size));
        if (next.off && next.chunky) {
          setX(Math.round(next.chunky[0]));
          setZ(Math.round(next.chunky[1]));
        }
      }
      setError(null);
    } catch (e) {
      setError(errorText(e));
    }
  }
  useEffect(() => {
    load();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [id]);

  // How many blocks the drawing shows: everything of interest, with room around it.
  const span = useMemo(() => {
    if (!b) return 10000;
    if (dragging) return lastSpan.current;
    let far = 500;
    const reach = (px: number, pz: number) => (far = Math.max(far, Math.abs(px - vc.x), Math.abs(pz - vc.z)));
    reach(x - size / 2, z - size / 2);
    reach(x + size / 2, z + size / 2);
    reach(0, 0);
    b.players.forEach((p) => reach(p.x, p.z));
    if (b.chunky) reach(b.chunky[0] + b.chunky[2], b.chunky[1] + b.chunky[2]);
    if (!b.off) reach(b.centerX + b.size / 2, b.centerZ + b.size / 2);
    lastSpan.current = Math.min(far * 2.4, MAX);
    return lastSpan.current;
  }, [b, size, x, z, vc, dragging]);
  const scale = VIEW / span; // SVG units per block
  // World -> SVG, centred on the border being drawn (north is up, like in game).
  const sx = (wx: number) => VIEW / 2 + (wx - vc.x) * scale;
  const sz = (wz: number) => VIEW / 2 + (wz - vc.z) * scale;

  function point(e: React.PointerEvent) {
    const r = svg.current!.getBoundingClientRect();
    return { px: ((e.clientX - r.left) / r.width) * VIEW, pz: ((e.clientY - r.top) / r.height) * VIEW };
  }
  function down(mode: "move" | "resize", e: React.PointerEvent) {
    e.preventDefault();
    (e.target as Element).setPointerCapture(e.pointerId);
    const { px, pz } = point(e);
    drag.current = { mode, sx: px, sz: pz, x, z, size };
    setDragging(true);
  }
  function move(e: React.PointerEvent) {
    const d = drag.current;
    if (!d) return;
    const { px, pz } = point(e);
    const dx = (px - d.sx) / scale;
    const dz = (pz - d.sz) / scale;
    if (d.mode === "move") {
      setX(Math.round(d.x + dx));
      setZ(Math.round(d.z + dz));
    } else {
      setSize(Math.max(16, Math.round((d.size + Math.max(dx, dz) * 2) / 16) * 16));
    }
  }
  const up = () => {
    drag.current = null;
    setDragging(false);
  };

  async function apply(off = false) {
    setBusy(true);
    setError(null);
    setNotice(null);
    setConfirmOff(false);
    try {
      setNotice(await api.mcBorderSet(id, x, z, off ? 0 : size, off ? 0 : seconds));
      await load();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  }

  const half = (size / 2) * scale;
  const changed = b && (b.off || Math.round(b.size) !== size || Math.round(b.centerX) !== x || Math.round(b.centerZ) !== z);

  return (
    <details className="settings-group" open>
      <summary><h3 className="maint-heading"><Square size={15} /> World border</h3><span className="subtle small">drag to draw it, changes instantly</span></summary>
      {error && <div className="logs-error">{error}</div>}
      {notice && !error && <div className="notice" onClick={() => setNotice(null)}>✓ {notice}</div>}
      {!b && !error && <p className="subtle small"><span className="spinner" /> Asking the server…</p>}
      {b && !b.available && <p className="subtle small">{b.note}</p>}
      {b?.available && (
        <div className="border-editor">
          <svg ref={svg} className="border-map" viewBox={`0 0 ${VIEW} ${VIEW}`} onPointerMove={move} onPointerUp={up} onPointerLeave={up}>
            <defs>
              <pattern id="bgrid" width="20" height="20" patternUnits="userSpaceOnUse"><path d="M 20 0 L 0 0 0 20" className="bgrid-line" /></pattern>
            </defs>
            <rect width={VIEW} height={VIEW} fill="url(#bgrid)" />
            {/* Spawn / 0,0 */}
            <line x1={sx(0) - 6} y1={sz(0)} x2={sx(0) + 6} y2={sz(0)} className="b-origin" />
            <line x1={sx(0)} y1={sz(0) - 6} x2={sx(0)} y2={sz(0) + 6} className="b-origin" />
            <text x={sx(0) + 8} y={sz(0) - 6} className="b-label">0, 0</text>
            {/* Chunky's area */}
            {b.chunky && (b.chunky[3] === "circle"
              ? <circle cx={sx(b.chunky[0])} cy={sz(b.chunky[1])} r={b.chunky[2] * scale} className="b-chunky" />
              : <rect x={sx(b.chunky[0] - b.chunky[2])} y={sz(b.chunky[1] - b.chunky[2])} width={b.chunky[2] * 2 * scale} height={b.chunky[2] * 2 * scale} className="b-chunky" />)}
            {/* The border now (if it's been moved in the drawing) */}
            {!b.off && changed && <rect x={sx(b.centerX - b.size / 2)} y={sz(b.centerZ - b.size / 2)} width={b.size * scale} height={b.size * scale} className="b-current" />}
            {/* The border being drawn */}
            <rect x={sx(x) - half} y={sz(z) - half} width={half * 2} height={half * 2} className="b-new" onPointerDown={(e) => down("move", e)} />
            <rect x={sx(x) + half - 6} y={sz(z) + half - 6} width={12} height={12} className="b-handle" onPointerDown={(e) => down("resize", e)} />
            {/* Players */}
            {b.players.map((p) => (
              <g key={p.name}>
                <circle cx={sx(p.x)} cy={sz(p.z)} r={4} className="b-player" />
                <text x={sx(p.x) + 6} y={sz(p.z) + 4} className="b-label">{p.name}</text>
              </g>
            ))}
            <text x={6} y={VIEW - 8} className="b-label subtle">↑ north · {Math.round(span).toLocaleString()} blocks across</text>
          </svg>

          <div className="border-side">
            <p className="small">
              {b.off ? "There's no world border now (the world goes on for 30 million blocks)." : <>Now: <strong>{Math.round(b.size).toLocaleString()}</strong> blocks wide around <strong>{Math.round(b.centerX)}, {Math.round(b.centerZ)}</strong>.</>}
            </p>
            <div className="border-inputs">
              <label>Centre X<input className="search" type="number" value={x} onChange={(e) => setX(Number(e.target.value) || 0)} /></label>
              <label>Centre Z<input className="search" type="number" value={z} onChange={(e) => setZ(Number(e.target.value) || 0)} /></label>
              <label>Width (blocks)<input className="search" type="number" min={16} value={size} onChange={(e) => setSize(Math.max(16, Number(e.target.value) || 16))} /></label>
            </div>
            <div className="admin-buttons">
              {SIZES.map((s) => <button key={s} className={`btn ghost small ${size === s ? "active" : ""}`} onClick={() => setSize(s)}>{s.toLocaleString()}</button>)}
            </div>
            <div className="admin-buttons">
              <button className="btn ghost small" onClick={() => { setX(0); setZ(0); setVc({ x: 0, z: 0 }); }}>Centre on 0, 0</button>
              {b.chunky && <button className="btn ghost small" onClick={() => { setX(Math.round(b.chunky![0])); setZ(Math.round(b.chunky![1])); setSize(Math.round(b.chunky![2] * 2)); }}>Match Chunky's area</button>}
              {b.players.map((p) => <button key={p.name} className="btn ghost small" onClick={() => { setX(Math.round(p.x)); setZ(Math.round(p.z)); }}>Centre on {p.name}</button>)}
            </div>
            <label className="small">
              Move it slowly
              <select className="select" value={seconds} onChange={(e) => setSeconds(Number(e.target.value))}>
                <option value={0}>No, straight away</option>
                <option value={60}>Over 1 minute</option>
                <option value={600}>Over 10 minutes</option>
                <option value={3600}>Over 1 hour</option>
              </select>
            </label>
            <div className="admin-buttons">
              <button className="btn play" disabled={busy || !changed} onClick={() => apply()}>{busy ? <span className="spinner" /> : null} Set world border</button>
              {!b.off && (confirmOff
                ? <button className="btn danger small" disabled={busy} onClick={() => apply(true)}>Yes, remove it</button>
                : <button className="btn ghost small" disabled={busy} onClick={() => setConfirmOff(true)}>Remove border</button>)}
              <button className="btn ghost small" disabled={busy} onClick={load}>Refresh</button>
            </div>
            <p className="subtle small">
              Players outside the border take damage until they walk back in. Tip: set it to the size Chunky generated, so nobody wanders into new land that lags the server.
            </p>
          </div>
        </div>
      )}
    </details>
  );
}
