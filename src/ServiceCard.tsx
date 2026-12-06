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
