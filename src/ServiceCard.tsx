import { useEffect, useState, type MouseEvent } from "react";
import { ChevronRight, ExternalLink, Play, Square } from "lucide-react";
import { bytes, pct } from "./format";
import type { Action, Job, Service } from "./types";

const STEAM = "https://cdn.cloudflare.steamstatic.com/steam/apps";
const ICONS = "https://cdn.jsdelivr.net/gh/homarr-labs/dashboard-icons/png";

export interface Art {
  /** Emoji fallback when offline. */
  icon: string;
  from: string;
  to: string;
  /** Wide picture that fills the card (Steam banner). */
  banner?: string;
  /** Logo shown on the coloured background (when there's no banner) and in the panel header. */
  logo?: string;
}

/** Pictures for known services; anything else gets a generic look. */
export const ART: Record<string, Art> = {
  jellyfin: { icon: "🎬", from: "#2b1a52", to: "#00a4dc", logo: `${ICONS}/jellyfin.png` },
  n8n: { icon: "🔁", from: "#5b1a2e", to: "#ea4b71", logo: `${ICONS}/n8n.png` },
  terraria: { icon: "🌳", from: "#1d4d2b", to: "#7bb661", banner: `${STEAM}/1281930/header.jpg`, logo: `${ICONS}/terraria.png` },
  minecraft: { icon: "⛏️", from: "#2d4a1e", to: "#8b6a3e", logo: `${ICONS}/minecraft.png` },
  rust: { icon: "🪨", from: "#3b1d14", to: "#ce422b", banner: `${STEAM}/252490/header.jpg`, logo: `${STEAM}/252490/capsule_sm_120.jpg` },
  // Catalog servers (Add server)
  valheim: { icon: "🪓", from: "#1f2a33", to: "#5d7a8c", banner: `${STEAM}/892970/header.jpg`, logo: `${STEAM}/892970/capsule_sm_120.jpg` },
  palworld: { icon: "🦊", from: "#14324a", to: "#3fa7d6", banner: `${STEAM}/1623730/header.jpg`, logo: `${STEAM}/1623730/capsule_sm_120.jpg` },
  factorio: { icon: "⚙️", from: "#3a2a1a", to: "#c97b2a", banner: `${STEAM}/427520/header.jpg`, logo: `${STEAM}/427520/capsule_sm_120.jpg` },
  paper: { icon: "📄", from: "#2b3a4a", to: "#6d8fb3", logo: `${ICONS}/minecraft.png` },
  pihole: { icon: "🛡️", from: "#3a0d14", to: "#f60d1a", logo: `${ICONS}/pi-hole.png` },
  filebrowser: { icon: "📁", from: "#0d2a3a", to: "#40a6e0", logo: `${ICONS}/filebrowser.png` },
  gitea: { icon: "🍵", from: "#1f3a1a", to: "#609926", logo: `${ICONS}/gitea.png` },
  actual: { icon: "💷", from: "#2a1a4a", to: "#8719e0", logo: `${ICONS}/actual-budget.png` },
  linkding: { icon: "🔖", from: "#1a2a3a", to: "#5ba3e6", logo: `${ICONS}/linkding.png` },
  memos: { icon: "📝", from: "#2a2a2a", to: "#9a9a9a", logo: `${ICONS}/memos.png` },
  ntfy: { icon: "🔔", from: "#0d3a32", to: "#33b5a5", logo: `${ICONS}/ntfy.png` },
  excalidraw: { icon: "✏️", from: "#2a2448", to: "#6965db", logo: `${ICONS}/excalidraw.png` },
  homebox: { icon: "📦", from: "#3a2a12", to: "#e0a030", logo: `${ICONS}/homebox.png` },
  "code-server": { icon: "💻", from: "#0d2440", to: "#007acc", logo: `${ICONS}/code-server.png` },
  openspeedtest: { icon: "⚡", from: "#0d2a3a", to: "#1fb6ff", logo: `${ICONS}/openspeedtest.png` },
  changedetection: { icon: "👀", from: "#2a1a3a", to: "#9d58d6", logo: `${ICONS}/changedetection.png` },
  dokuwiki: { icon: "📚", from: "#3a2a14", to: "#c9902e", logo: `${ICONS}/dokuwiki.png` },
  grocy: { icon: "🥕", from: "#1a3a1a", to: "#4caf50", logo: `${ICONS}/grocy.png` },
  paperless: { icon: "📄", from: "#123a24", to: "#17a34a", logo: `${ICONS}/paperless-ngx.png` },
  homepage: { icon: "🧭", from: "#1a2440", to: "#4f7cff", logo: `${ICONS}/homepage.png` },
  "uptime-kuma": { icon: "📈", from: "#123a2a", to: "#5cdd8b", logo: `${ICONS}/uptime-kuma.png` },
  homeassistant: { icon: "🏠", from: "#0d3a5c", to: "#41bdf5", logo: `${ICONS}/home-assistant.png` },
  navidrome: { icon: "🎵", from: "#1a2a4a", to: "#3b6fd1", logo: `${ICONS}/navidrome.png` },
  audiobookshelf: { icon: "🎧", from: "#2a1f3d", to: "#8a6cd1", logo: `${ICONS}/audiobookshelf.png` },
  syncthing: { icon: "🔄", from: "#0b2a4a", to: "#0891d1", logo: `${ICONS}/syncthing.png` },
  satisfactory: { icon: "🏭", from: "#3a2a12", to: "#e0902a", banner: `${STEAM}/526870/header.jpg`, logo: `${STEAM}/526870/capsule_sm_120.jpg` },
  zomboid: { icon: "🧟", from: "#2a1414", to: "#8c2a2a", banner: `${STEAM}/108600/header.jpg`, logo: `${STEAM}/108600/capsule_sm_120.jpg` },
  enshrouded: { icon: "🌫", from: "#1a2a3a", to: "#5a8ab0", banner: `${STEAM}/1203620/header.jpg`, logo: `${STEAM}/1203620/capsule_sm_120.jpg` },
  vrising: { icon: "🦇", from: "#2a0f14", to: "#a0202a", banner: `${STEAM}/1604030/header.jpg`, logo: `${STEAM}/1604030/capsule_sm_120.jpg` },
  corekeeper: { icon: "💎", from: "#1a1a3a", to: "#5a5ad0", banner: `${STEAM}/1621690/header.jpg`, logo: `${STEAM}/1621690/capsule_sm_120.jpg` },
  sevendays: { icon: "🧟", from: "#2a2214", to: "#8c6a2a", banner: `${STEAM}/251570/header.jpg`, logo: `${STEAM}/251570/capsule_sm_120.jpg` },
  cs2: { icon: "🎯", from: "#1a2230", to: "#de9b35", banner: `${STEAM}/730/header.jpg`, logo: `${STEAM}/730/capsule_sm_120.jpg` },
  modpack: { icon: "🧩", from: "#1e3a24", to: "#1bd96a", logo: `${ICONS}/minecraft.png` },
  bedrock: { icon: "🧱", from: "#1f3a24", to: "#5aa04a", logo: `${ICONS}/minecraft.png` },
  status: { icon: "📣", from: "#1b2838", to: "#66c0f4" },
  playit: { icon: "🌐", from: "#1a1f4a", to: "#5865f2" },
  adguard: { icon: "🛡", from: "#0f3a2c", to: "#67b279", logo: `${ICONS}/adguard-home.png` },
  jellyseerr: { icon: "🍿", from: "#24164a", to: "#7c3aed", logo: `${ICONS}/jellyseerr.png` },
  qbittorrent: { icon: "⬇", from: "#0f2a4a", to: "#2f73c9", logo: `${ICONS}/qbittorrent.png` },
  freshrss: { icon: "📰", from: "#0f2a3a", to: "#0062be", logo: `${ICONS}/freshrss.png` },
  mealie: { icon: "🍲", from: "#4a2a12", to: "#e58325", logo: `${ICONS}/mealie.png` },
  "stirling-pdf": { icon: "📄", from: "#3a1414", to: "#c94a4a", logo: `${ICONS}/stirling-pdf.png` },
  "it-tools": { icon: "🧰", from: "#123a2a", to: "#18a058", logo: `${ICONS}/it-tools.png` },
  kavita: { icon: "📚", from: "#2a1f12", to: "#4ac694", logo: `${ICONS}/kavita.png` },
  nextcloud: { icon: "☁", from: "#0a2a4a", to: "#0082c9", logo: `${ICONS}/nextcloud.png` },
  sonarr: { icon: "📺", from: "#0f2a3a", to: "#35c5f4", logo: `${ICONS}/sonarr.png` },
  radarr: { icon: "🎞", from: "#3a2a0f", to: "#ffc230", logo: `${ICONS}/radarr.png` },
  lidarr: { icon: "🎶", from: "#123a24", to: "#00a65b", logo: `${ICONS}/lidarr.png` },
  prowlarr: { icon: "🔎", from: "#3a1f0f", to: "#e66000", logo: `${ICONS}/prowlarr.png` },
  bazarr: { icon: "💬", from: "#1a1a3a", to: "#5a6fd6", logo: `${ICONS}/bazarr.png` },
  plex: { icon: "▶", from: "#1f1f1f", to: "#e5a00d", logo: `${ICONS}/plex.png` },
  "calibre-web": { icon: "📖", from: "#2a1a12", to: "#a0522d", logo: `${ICONS}/calibre-web.png` },
  portainer: { icon: "🐳", from: "#0a2a3a", to: "#13bef9", logo: `${ICONS}/portainer.png` },
  dozzle: { icon: "📜", from: "#1a2a3a", to: "#3d8fd1", logo: `${ICONS}/dozzle.png` },
  glances: { icon: "📊", from: "#1a2a1a", to: "#5fa35f", logo: `${ICONS}/glances.png` },
  netdata: { icon: "📈", from: "#0f2a1f", to: "#00ab44", logo: `${ICONS}/netdata.png` },
  "wg-easy": { icon: "🔐", from: "#3a0f14", to: "#88171a", logo: `${ICONS}/wireguard.png` },
  npm: { icon: "🔀", from: "#3a0f1f", to: "#f15833", logo: `${ICONS}/nginx-proxy-manager.png` },
  duplicati: { icon: "💾", from: "#0f2a3a", to: "#1e88e5", logo: `${ICONS}/duplicati.png` },
  heimdall: { icon: "🧭", from: "#1a1a2a", to: "#5c6bc0", logo: `${ICONS}/heimdall.png` },
  dashy: { icon: "🧭", from: "#0f2a2a", to: "#26a69a", logo: `${ICONS}/dashy.png` },
  searxng: { icon: "🔍", from: "#0f1f3a", to: "#3050ff", logo: `${ICONS}/searxng.png` },
  wallos: { icon: "💳", from: "#1a2a3a", to: "#007bff", logo: `${ICONS}/wallos.png` },
  ollama: { icon: "🤖", from: "#1a1a1a", to: "#6b6b6b", logo: `${ICONS}/open-webui.png` },
  "node-red": { icon: "🧩", from: "#3a0f0f", to: "#8f0000", logo: `${ICONS}/node-red.png` },
  gotify: { icon: "🔔", from: "#0f2a3a", to: "#1e88e5", logo: `${ICONS}/gotify.png` },
  vikunja: { icon: "✅", from: "#0f1f3a", to: "#1973ff", logo: `${ICONS}/vikunja.png` },
  mumble: { icon: "🎙", from: "#1a1a1a", to: "#ffa500", logo: `${ICONS}/mumble.png` },
  teamspeak: { icon: "🎧", from: "#0f1f3a", to: "#2580c3", logo: `${ICONS}/teamspeak.png` },
  luanti: { icon: "🧱", from: "#1a2a1a", to: "#53ac56", logo: `${ICONS}/minetest.png` },
  gmod: { icon: "🔧", from: "#1b2838", to: "#3d5a73", banner: `${STEAM}/4000/header.jpg`, logo: `${STEAM}/4000/capsule_sm_120.jpg` },
  tf2: { icon: "🎩", from: "#1b2838", to: "#3d5a73", banner: `${STEAM}/440/header.jpg`, logo: `${STEAM}/440/capsule_sm_120.jpg` },
  l4d2: { icon: "🧟", from: "#1b2838", to: "#3d5a73", banner: `${STEAM}/550/header.jpg`, logo: `${STEAM}/550/capsule_sm_120.jpg` },
  l4d: { icon: "🧟", from: "#1b2838", to: "#3d5a73", banner: `${STEAM}/500/header.jpg`, logo: `${STEAM}/500/capsule_sm_120.jpg` },
  css: { icon: "🔫", from: "#1b2838", to: "#3d5a73", banner: `${STEAM}/240/header.jpg`, logo: `${STEAM}/240/capsule_sm_120.jpg` },
  cs16: { icon: "🔫", from: "#1b2838", to: "#3d5a73", banner: `${STEAM}/10/header.jpg`, logo: `${STEAM}/10/capsule_sm_120.jpg` },
  hl2dm: { icon: "🔩", from: "#1b2838", to: "#3d5a73", banner: `${STEAM}/320/header.jpg`, logo: `${STEAM}/320/capsule_sm_120.jpg` },
  dods: { icon: "🪖", from: "#1b2838", to: "#3d5a73", banner: `${STEAM}/300/header.jpg`, logo: `${STEAM}/300/capsule_sm_120.jpg` },
  bmdm: { icon: "🔬", from: "#1b2838", to: "#3d5a73", banner: `${STEAM}/362890/header.jpg`, logo: `${STEAM}/362890/capsule_sm_120.jpg` },
  nmrih: { icon: "🧟", from: "#1b2838", to: "#3d5a73", banner: `${STEAM}/224260/header.jpg`, logo: `${STEAM}/224260/capsule_sm_120.jpg` },
  zps: { icon: "🧟", from: "#1b2838", to: "#3d5a73", banner: `${STEAM}/17500/header.jpg`, logo: `${STEAM}/17500/capsule_sm_120.jpg` },
  fof: { icon: "🤠", from: "#1b2838", to: "#3d5a73", banner: `${STEAM}/265630/header.jpg`, logo: `${STEAM}/265630/capsule_sm_120.jpg` },
  sven: { icon: "🔬", from: "#1b2838", to: "#3d5a73", banner: `${STEAM}/225840/header.jpg`, logo: `${STEAM}/225840/capsule_sm_120.jpg` },
  doi: { icon: "🪖", from: "#1b2838", to: "#3d5a73", banner: `${STEAM}/447820/header.jpg`, logo: `${STEAM}/447820/capsule_sm_120.jpg` },
  sandstorm: { icon: "🪖", from: "#1b2838", to: "#3d5a73", banner: `${STEAM}/581320/header.jpg`, logo: `${STEAM}/581320/capsule_sm_120.jpg` },
  squad: { icon: "🪖", from: "#1b2838", to: "#3d5a73", banner: `${STEAM}/393380/header.jpg`, logo: `${STEAM}/393380/capsule_sm_120.jpg` },
  mordhau: { icon: "⚔️", from: "#1b2838", to: "#3d5a73", banner: `${STEAM}/629760/header.jpg`, logo: `${STEAM}/629760/capsule_sm_120.jpg` },
  pavlov: { icon: "🥽", from: "#1b2838", to: "#3d5a73", banner: `${STEAM}/555160/header.jpg`, logo: `${STEAM}/555160/capsule_sm_120.jpg` },
  kf2: { icon: "🩸", from: "#1b2838", to: "#3d5a73", banner: `${STEAM}/232090/header.jpg`, logo: `${STEAM}/232090/capsule_sm_120.jpg` },
  unturned: { icon: "🧟", from: "#1b2838", to: "#3d5a73", banner: `${STEAM}/304930/header.jpg`, logo: `${STEAM}/304930/capsule_sm_120.jpg` },
  barotrauma: { icon: "🌊", from: "#1b2838", to: "#3d5a73", banner: `${STEAM}/602960/header.jpg`, logo: `${STEAM}/602960/capsule_sm_120.jpg` },
  ark: { icon: "🦖", from: "#1b2838", to: "#3d5a73", banner: `${STEAM}/346110/header.jpg`, logo: `${STEAM}/346110/capsule_sm_120.jpg` },
  dst: { icon: "🕯", from: "#1b2838", to: "#3d5a73", banner: `${STEAM}/322330/header.jpg`, logo: `${STEAM}/322330/capsule_sm_120.jpg` },
  hurtworld: { icon: "🏚", from: "#1b2838", to: "#3d5a73", banner: `${STEAM}/393420/header.jpg`, logo: `${STEAM}/393420/capsule_sm_120.jpg` },
  eco: { icon: "🌍", from: "#1b2838", to: "#3d5a73", banner: `${STEAM}/382310/header.jpg`, logo: `${STEAM}/382310/capsule_sm_120.jpg` },
  avorion: { icon: "🚀", from: "#1b2838", to: "#3d5a73", banner: `${STEAM}/445220/header.jpg`, logo: `${STEAM}/445220/capsule_sm_120.jpg` },
  quakelive: { icon: "💥", from: "#1b2838", to: "#3d5a73", banner: `${STEAM}/282440/header.jpg`, logo: `${STEAM}/282440/capsule_sm_120.jpg` },
  jc2mp: { icon: "🪂", from: "#1b2838", to: "#3d5a73", banner: `${STEAM}/259080/header.jpg`, logo: `${STEAM}/259080/capsule_sm_120.jpg` },
  warfork: { icon: "💥", from: "#1b2838", to: "#3d5a73", banner: `${STEAM}/671610/header.jpg`, logo: `${STEAM}/671610/capsule_sm_120.jpg` },
  openttd: { icon: "🚂", from: "#1b2838", to: "#3d5a73", banner: `${STEAM}/1536610/header.jpg`, logo: `${STEAM}/1536610/capsule_sm_120.jpg` },
  sonsoftheforest: { icon: "🌲", from: "#1b2838", to: "#3d5a73", banner: `${STEAM}/1326470/header.jpg`, logo: `${STEAM}/1326470/capsule_sm_120.jpg` },
  reforger: { icon: "🎖", from: "#1b2838", to: "#3d5a73", banner: `${STEAM}/1874880/header.jpg`, logo: `${STEAM}/1874880/capsule_sm_120.jpg` },
  tshock: { icon: "🌳", from: "#1b2838", to: "#3d5a73", banner: `${STEAM}/105600/header.jpg`, logo: `${STEAM}/105600/capsule_sm_120.jpg` },
  vanilla: { icon: "⛏️", from: "#2d4a1e", to: "#8b6a3e", logo: `${ICONS}/minecraft.png` },
  fabric: { icon: "🧵", from: "#2a2a1e", to: "#dbd0b4", logo: `${ICONS}/minecraft.png` },
  forge: { icon: "🔨", from: "#1e2a3a", to: "#3e6a8b", logo: `${ICONS}/minecraft.png` },
  vintagestory: { icon: "🪨", from: "#2a2214", to: "#8c7a4a" },
  mta: { icon: "🚗", from: "#2a1414", to: "#c94a2a" },
  veloren: { icon: "🗡", from: "#14324a", to: "#4aa0c9" },
};
export const DEFAULT_ART: Art = { icon: "📦", from: "#1b2838", to: "#2a475e" };

/** An image that quietly falls back to the emoji if it can't load (e.g. offline). */
export function ArtImage({ src, fallback, className }: { src?: string; fallback: string; className: string }) {
  const [failed, setFailed] = useState(false);
  if (!src || failed) return <span className={`${className} emoji`} aria-hidden>{fallback}</span>;
  return <img className={className} src={src} alt="" draggable={false} onError={() => setFailed(true)} />;
}

export const STATE_LABEL: Record<string, string> = {
  running: "Running",
  stopped: "Stopped",
  restarting: "Restarting",
  partial: "Partly running",
  paused: "Paused",
};

export function busyLabel(j: Job) {
  return { start: "Starting", stop: "Stopping", restart: "Restarting", update: "Updating", backup: "Backing up", restore: "Restoring" }[j];
}

interface Props {
  service: Service;
  busy?: Job;
  /** Live resource use; missing while stopped or before the first sample. */
  usage?: { cpuPercent: number; memUsed: number };
  disabled: boolean;
  onAction: (a: Action) => void;
  onOpen: () => void;
  /** Open the server's panel (players, mods, logs, versions, backups). */
  onManage: () => void;
  /** Your own emoji instead of the picture (Customise). */
  icon?: string;
}

/** A server at a glance: status, usage and one main button. Click it for everything else. */
export function ServiceCard({ service: s, busy, usage, disabled, onAction, onOpen, onManage, icon }: Props) {
  const art = ART[s.id] ?? DEFAULT_ART;
  const isUp = s.state === "running" || s.state === "partial" || s.state === "restarting";
  const [confirmStop, setConfirmStop] = useState(false);

  // "Stop" needs a second click within 3 s, so a game server isn't stopped by accident.
  useEffect(() => {
    if (!confirmStop) return;
    const t = setTimeout(() => setConfirmStop(false), 3000);
    return () => clearTimeout(t);
  }, [confirmStop]);

  const stop = (e: MouseEvent) => e.stopPropagation();

  return (
    <article
      className={`card state-${s.state}`}
      onClick={onManage}
      onKeyDown={(e) => (e.key === "Enter" || e.key === " ") && e.target === e.currentTarget && (e.preventDefault(), onManage())}
      role="button"
      tabIndex={0}
      aria-label={`${s.name}: ${STATE_LABEL[s.state] ?? s.state}. Open details`}
    >
      <div className={`art ${art.banner && !icon ? "has-banner" : ""}`} style={{ background: `linear-gradient(135deg, ${art.from}, ${art.to})` }}>
        {icon ? (
          <span className="art-logo emoji custom-emoji" aria-hidden>{icon}</span>
        ) : art.banner ? (
          <ArtImage src={art.banner} fallback={art.icon} className="art-banner" />
        ) : (
          <ArtImage src={art.logo} fallback={art.icon} className="art-logo" />
        )}
        <span className={`pill pill-${s.state}`}>
          <span className="dot" /> {busy ? `${busyLabel(busy)}…` : STATE_LABEL[s.state] ?? s.state}
        </span>
        {s.url && (
          <button className="btn open-corner" title={s.url} onClick={(e) => (stop(e), onOpen())}>
            Open <ExternalLink size={11} />
          </button>
        )}
      </div>

      <div className="card-body">
        <h3 title={s.id}>{s.name}</h3>
        <p className="subtle status">
          {usage ? <>CPU <strong>{pct(usage.cpuPercent)}</strong> · RAM <strong>{bytes(usage.memUsed)}</strong></> : s.status}
        </p>

        <div className="card-actions" onClick={stop}>
          {isUp ? (
            <button
              className={`btn wide ${confirmStop ? "danger" : "ghost"}`}
              disabled={disabled || !!busy}
              onClick={() => (confirmStop ? (setConfirmStop(false), onAction("stop")) : setConfirmStop(true))}
            >
              {busy === "stop" ? <span className="spinner" /> : <Square size={13} />} {confirmStop ? "Click again to stop" : "Stop"}
            </button>
          ) : (
            <button className="btn wide start" disabled={disabled || !!busy} onClick={() => onAction("start")}>
              {busy === "start" ? <span className="spinner" /> : <Play size={13} />} Start
            </button>
          )}
          <button className="btn ghost manage" onClick={onManage} title="Players, mods, logs, versions and backups">
            Manage <ChevronRight size={14} />
          </button>
        </div>
      </div>
    </article>
  );
}
