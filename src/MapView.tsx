import { useEffect, useRef, useState } from "react";
import { ExternalLink, Map as MapIcon, Maximize2, Minimize2, Minus, Plus, RefreshCw, Scan } from "lucide-react";
import { api, copyText, errorText } from "./api";
import * as modrinth from "./modrinth";
import type { GameMap, LiveMap, Service } from "./types";

/** Map tab: the world's seed and a seed map (Minecraft), the map picture (Rust), world info (Terraria). */
export function MapView({ service }: { service: Service }) {
  const [m, setM] = useState<GameMap | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);

  useEffect(() => {
    setM(null);
    let stop = false;
    let timer: ReturnType<typeof setTimeout>;
    const load = () =>
      api.gameMap(service.id).then((v) => {
        if (stop) return;
        setM(v);
        if (v.drawing) timer = setTimeout(load, 3000); // the server is drawing it: check again
      }).catch((e) => !stop && setError(errorText(e)));
    load();
    return () => {
      stop = true;
      clearTimeout(timer);
    };
  }, [service.id]);

  if (error) return <div className="maint"><div className="logs-error">{error}</div></div>;
  if (!m) return <div className="maint"><p className="subtle"><span className="spinner" /> Looking at the world…</p></div>;

  const facts: [string, string | null][] = [["World", m.world], ["Seed", m.seed], ["Size", m.size], ["Version", m.version]];
  const minecraft = ["minecraft", "paper", "modpack"].includes(service.id) || service.image.includes("itzg/minecraft-server");
  return (
    <div className="maint map-view">
      {minecraft ? <McMaps m={m} service={service} /> : m.image ? (
        <PanZoom src={m.image} alt={`${service.name} map`} />
      ) : (
        <div className="map-placeholder">{m.drawing ? <><span className="spinner" /> Drawing the map…</> : <MapIcon size={40} />}</div>
      )}
      <dl className="map-facts">
        {facts.filter(([, v]) => v).map(([k, v]) => (
          <div key={k}>
            <dt>{k}</dt>
            <dd>
              <code>{v}</code>
              {k === "Seed" && (
                <button className="btn small ghost" onClick={async () => { await copyText(v!); setCopied(true); setTimeout(() => setCopied(false), 1500); }}>
                  {copied ? "Copied ✓" : "Copy"}
                </button>
              )}
            </dd>
          </div>
        ))}
      </dl>
      {m.links.length > 0 && !minecraft && (
        <div className="settings-actions">
          {m.links.map((l, i) => (
            <button key={l.url} className={`btn ${i === 0 ? "play" : "ghost"}`} onClick={() => api.openUrl(l.url)}>
              {l.label} <ExternalLink size={13} />
            </button>
          ))}
        </div>
      )}
      {m.note && <p className="small subtle">{m.note}</p>}
    </div>
  );
}

/** Minecraft: Chunkbase's seed map (opens in its own app window: Chunkbase can't be shown inside a page) or the live map. */
function McMaps({ m, service }: { m: GameMap; service: Service }) {
  const [view, setView] = useState<"seed" | "live">(() => (localStorage.getItem("hm-map-view") === "live" ? "live" : "seed"));
  const [error, setError] = useState<string | null>(null);
  const pick = (v: "seed" | "live") => {
    setView(v);
    localStorage.setItem("hm-map-view", v);
  };
  const open = (url: string) => api.openMapWindow(url).catch((e) => setError(errorText(e)));
  return (
    <>
      <div className="map-switch" role="tablist">
        <button role="tab" aria-selected={view === "seed"} className={`btn small ${view === "seed" ? "play" : "ghost"}`} onClick={() => pick("seed")}>Seed map (Chunkbase)</button>
        <button role="tab" aria-selected={view === "live"} className={`btn small ${view === "live" ? "play" : "ghost"}`} onClick={() => pick("live")}>Live map</button>
      </div>
      {view === "seed" ? (
        <div className="map-placeholder live-map-setup">
          <MapIcon size={40} />
          <strong>Seed map for {m.seed ?? "this world"}</strong>
          <span className="small subtle">
            Biomes, villages, strongholds, temples and more for your world's seed, from Chunkbase. It opens in its own window (Chunkbase doesn't allow being shown inside other pages). Things players built aren't on it, and modded biomes may differ.
          </span>
          {error && <div className="logs-error">{error}</div>}
          {m.links.length > 0 ? (
            <span className="install-row">
              {m.links.map((l, i) => (
                <button key={l.url} className={`btn ${i === 0 ? "play" : "ghost"}`} onClick={() => open(l.url)}>{l.label}</button>
              ))}
            </span>
          ) : (
            <span className="small subtle">The seed couldn't be read yet. Start the server and look again.</span>
          )}
        </div>
      ) : (
        <LiveMapPanel service={service} />
      )}
    </>
  );
}

/** Minecraft: the live map (squaremap) right in the tab, or a button to set it up. */
function LiveMapPanel({ service }: { service: Service }) {
  const [st, setSt] = useState<LiveMap | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [confirm, setConfirm] = useState<string | null>(null);
  const [frameKey, setFrameKey] = useState(0);

  async function load() {
    try {
      setSt(await api.liveMapStatus(service.id));
      setError(null);
    } catch (e) {
      setError(errorText(e));
    }
  }
  useEffect(() => {
    load();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [service.id]);
  // While the server restarts after setting up, look again until the map answers.
  // (Every 8 s while the server runs; every 30 s while it's off, so starting it is still noticed. Not while hidden.)
  const waiting = !!st && st.port !== null && !st.answering;
  const running = !!st?.running;
  useEffect(() => {
    if (!waiting) return;
    const t = setInterval(() => { if (!document.hidden) load(); }, running ? 8000 : 30000);
    return () => clearInterval(t);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [waiting, running]);

  async function run(key: string, work: () => Promise<string>) {
    setBusy(key);
    setError(null);
    setNotice(null);
    setConfirm(null);
    try {
      setNotice(await work());
      await load();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(null);
    }
  }

  /** Installs squaremap for this server's loader and version, then publishes its port. */
  const setup = () =>
    run("setup", async () => {
      const info = await api.mcInfo(service.id);
      if (info.loader === "vanilla") throw "Vanilla Minecraft can't run the map mod. Use a Fabric, Paper or NeoForge server.";
      if (!st?.installed) {
        const v = await modrinth.latestVersion("squaremap", info.loader, info.gameVersion);
        const f = v && modrinth.primaryFile(v);
        if (!f) throw `squaremap isn't available for ${info.loader} ${info.gameVersion} yet.`;
        await api.mcInstallUrl(service.id, f.url, f.filename, f.hashes.sha512);
      }
      return api.liveMapSetup(service.id);
    });

  // Desktop app: the server's LAN address. Web version: the address the page came from.
  const host = typeof window !== "undefined" && window.location.protocol.startsWith("http") && !["localhost", "127.0.0.1", "tauri.localhost"].includes(window.location.hostname) ? window.location.hostname : st?.lanIp;
  const url = st?.port && host ? `http://${host}:${st.port}/` : null;

  return (
    <div className="live-map">
      {error && <div className="logs-error">{error}</div>}
      {notice && !error && <div className="notice" onClick={() => setNotice(null)}>✓ {notice}</div>}
      {!st && !error && <div className="map-placeholder"><span className="spinner" /> Checking the live map…</div>}
      {st && st.port === null && (
        <div className="map-placeholder live-map-setup">
          <MapIcon size={40} />
          <strong>Live map</strong>
          <span className="small subtle">
            See your world from above, like Google Maps, with players' positions live. It uses the free squaremap mod (light on CPU). Setting it up installs it and restarts {service.name} once.
          </span>
          {confirm === "setup" ? (
            <button className="btn play" disabled={!!busy} onClick={setup}>{busy === "setup" ? <><span className="spinner" /> Setting up…</> : `Yes, set it up and restart ${service.name}`}</button>
          ) : (
            <button className="btn play" disabled={!!busy} onClick={() => setConfirm("setup")}>Set up the live map</button>
          )}
        </div>
      )}
      {st && st.port !== null && (
        <>
          {st.answering && url ? (
            <iframe key={frameKey} className="live-map-frame" src={url} title={`${service.name} live map`} />
          ) : (
            <div className="map-placeholder">
              {st.running ? <><span className="spinner" /> Waiting for the map to start… (it starts with the server)</> : `${service.name} is off. Start it to see the map.`}
            </div>
          )}
          <div className="settings-actions">
            <button className="btn ghost small" onClick={() => setFrameKey((k) => k + 1)} disabled={!st.answering}><RefreshCw size={13} /> Refresh</button>
            {url && <button className="btn ghost small" onClick={() => api.openUrl(url)}>Open in browser <ExternalLink size={13} /></button>}
            <button className="btn ghost small" disabled={!!busy || !st.answering} onClick={() => run("spawn", () => api.liveMapRender(service.id, "spawn"))} title="Draws land that's already been generated, 2,000 blocks around spawn">
              {busy === "spawn" ? <span className="spinner" /> : null} Draw around spawn
            </button>
            {confirm === "all" ? (
              <button className="btn small danger" disabled={!!busy} onClick={() => run("all", () => api.liveMapRender(service.id, "all"))}>Yes, draw everything (takes hours)</button>
            ) : (
              <button className="btn ghost small" disabled={!!busy || !st.answering} onClick={() => setConfirm("all")} title="Draws every chunk that exists. Best once Chunky has finished.">Draw the whole world…</button>
            )}
            <button className="btn ghost small" disabled={!!busy || !st.answering} onClick={() => run("cancel", () => api.liveMapRender(service.id, "cancel"))}>Stop drawing</button>
          </div>
          <p className="small subtle">New land is drawn by itself as people explore. Use the buttons to draw land that already existed. Players see the map too at {url ?? `port ${st.port}`}.</p>
        </>
      )}
    </div>
  );
}

/** A picture you can drag around and zoom (wheel, trackpad pinch, double-click, buttons).
 *  Moving it only changes the picture's CSS transform (once per frame), so it stays smooth. */
function PanZoom({ src, alt }: { src: string; alt: string }) {
  const wrap = useRef<HTMLDivElement>(null);
  const box = useRef<HTMLDivElement>(null);
  const img = useRef<HTMLImageElement>(null);
  const nat = useRef({ w: 0, h: 0 });
  const view = useRef({ x: 0, y: 0, z: 1 });
  const frame = useRef(0);
  const drag = useRef<{ px: number; py: number; x: number; y: number } | null>(null);
  const [zoomPct, setZoomPct] = useState(100);
  const [full, setFull] = useState(false);

  const rect = () => box.current?.getBoundingClientRect();
  const fitZoom = () => {
    const b = rect();
    return b && nat.current.w ? Math.min(b.width / nat.current.w, b.height / nat.current.h) : 1;
  };

  /** Free in every direction, but at least half the box stays covered: you can't lose the map. */
  const clamp = (v: { x: number; y: number; z: number }) => {
    const b = rect();
    if (!b || !nat.current.w) return v;
    const w = nat.current.w * v.z, h = nat.current.h * v.z;
    const x = Math.min(b.width / 2, Math.max(b.width / 2 - w, v.x));
    const y = Math.min(b.height / 2, Math.max(b.height / 2 - h, v.y));
    return { ...v, x, y };
  };

  const apply = (v: { x: number; y: number; z: number }) => {
    view.current = clamp(v);
    if (!frame.current) {
      frame.current = requestAnimationFrame(() => {
        frame.current = 0;
        const el = img.current;
        if (!el) return;
        const { x, y, z } = view.current;
        el.style.transform = `translate3d(${x}px, ${y}px, 0) scale(${z})`;
        el.style.imageRendering = z >= 1 ? "pixelated" : "auto";
        setZoomPct(Math.round(z * 100));
      });
    }
  };

  const fit = () => {
    const b = rect();
    if (!b || !nat.current.w) return;
    const z = fitZoom();
    apply({ z, x: (b.width - nat.current.w * z) / 2, y: (b.height - nat.current.h * z) / 2 });
  };

  // Zoom by `f`, keeping the point (mx, my) of the box where it is.
  const zoomAt = (f: number, mx: number, my: number) => {
    const v = view.current;
    const z = Math.min(24, Math.max(fitZoom() * 0.75, v.z * f));
    apply({ z, x: mx - (mx - v.x) * (z / v.z), y: my - (my - v.y) * (z / v.z) });
  };
  const center = () => {
    const b = rect();
    return b ? ([b.width / 2, b.height / 2] as const) : ([0, 0] as const);
  };

  // Wheel / trackpad pinch (needs a non-passive listener to stop the page scrolling).
  useEffect(() => {
    const el = box.current;
    if (!el) return;
    const onWheel = (e: WheelEvent) => {
      e.preventDefault();
      const r = el.getBoundingClientRect();
      zoomAt(Math.exp(-e.deltaY * (e.ctrlKey ? 0.01 : 0.0015)), e.clientX - r.left, e.clientY - r.top);
    };
    el.addEventListener("wheel", onWheel, { passive: false });
    const ro = new ResizeObserver(() => fit());
    ro.observe(el);
    return () => {
      el.removeEventListener("wheel", onWheel);
      ro.disconnect();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  /** Real full screen (the whole screen) where the window allows it, else fill the window. */
  const toggleFull = async () => {
    if (!full) {
      setFull(true);
      try { await wrap.current?.requestFullscreen?.(); } catch { /* filling the window is enough */ }
    } else {
      setFull(false);
      if (document.fullscreenElement) await document.exitFullscreen().catch(() => {});
    }
  };
  const toggleRef = useRef(toggleFull);
  toggleRef.current = toggleFull;
  useEffect(() => {
    const onChange = () => { if (!document.fullscreenElement) setFull(false); };
    const onKey = (e: KeyboardEvent) => {
      const tag = (e.target as HTMLElement)?.tagName;
      if (tag === "INPUT" || tag === "TEXTAREA") return;
      if (e.key === "f" || e.key === "F") { e.preventDefault(); toggleRef.current(); }
      if (e.key === "Escape" && !document.fullscreenElement) setFull((f) => (f ? (e.preventDefault(), false) : f));
    };
    document.addEventListener("fullscreenchange", onChange);
    window.addEventListener("keydown", onKey, true);
    return () => {
      document.removeEventListener("fullscreenchange", onChange);
      window.removeEventListener("keydown", onKey, true);
    };
  }, []);

  return (
    <div ref={wrap} className={`panzoom ${full ? "full" : ""}`}>
      <div
        ref={box}
        className="panzoom-box"
        onPointerDown={(e) => {
          e.currentTarget.setPointerCapture(e.pointerId);
          drag.current = { px: e.clientX, py: e.clientY, x: view.current.x, y: view.current.y };
        }}
        onPointerMove={(e) => {
          const d = drag.current;
          if (d) apply({ ...view.current, x: d.x + e.clientX - d.px, y: d.y + e.clientY - d.py });
        }}
        onPointerUp={() => (drag.current = null)}
        onPointerCancel={() => (drag.current = null)}
        onDoubleClick={(e) => {
          const r = e.currentTarget.getBoundingClientRect();
          zoomAt(2, e.clientX - r.left, e.clientY - r.top);
        }}
      >
        <img
          ref={img}
          src={src}
          alt={alt}
          draggable={false}
          onLoad={(e) => {
            nat.current = { w: e.currentTarget.naturalWidth, h: e.currentTarget.naturalHeight };
            fit();
          }}
        />
      </div>
      <div className="panzoom-tools">
        <button className="btn small ghost icon-btn" title="Zoom in" onClick={() => zoomAt(1.6, ...center())}><Plus size={15} /></button>
        <button className="btn small ghost icon-btn" title="Zoom out" onClick={() => zoomAt(1 / 1.6, ...center())}><Minus size={15} /></button>
        <button className="btn small ghost icon-btn" title="Show the whole map" onClick={fit}><Scan size={15} /></button>
        <button className="btn small" title={full ? "Exit full screen (Esc or F)" : "Full screen (F)"} onClick={toggleFull}>
          {full ? <><Minimize2 size={14} /> Exit full screen</> : <><Maximize2 size={14} /> Full screen</>}
        </button>
        <span className="small subtle">{zoomPct}% · drag to move, scroll to zoom, F for full screen</span>
      </div>
    </div>
  );
}
