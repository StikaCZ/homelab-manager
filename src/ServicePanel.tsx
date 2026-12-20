import { useEffect, useState, type ReactNode } from "react";
import { ErrorBoundary } from "./ErrorBoundary";
import { Archive, Coins, Globe, Plug, Puzzle, ScrollText, Sparkles, Users, Clapperboard, Map as MapIcon } from "lucide-react";
import { BackupsView } from "./BackupsView";
import { GameSettingsView } from "./GameSettingsView";
import { MediaAdder } from "./MediaAdder";
import { MapView } from "./MapView";
import { EconomyView } from "./EconomyView";
import { JellyfinView } from "./JellyfinView";
import { LogsView } from "./LogsView";
import { ModsView } from "./ModsView";
import { GameModsView } from "./GameModsView";
import { OverviewView } from "./OverviewView";
import { PlayersView } from "./PlayersView";
import { RustPluginsView } from "./RustPluginsView";
import { ART, ArtImage, DEFAULT_ART, STATE_LABEL } from "./ServiceCard";
import { TmodView } from "./TmodView";
import { api } from "./api";
import type { Action, Job, Service } from "./types";

export type PanelTab = "overview" | "players" | "settings" | "customise" | "media" | "mods" | "logs" | "maintenance" | "map" | "economy";

/** Games with a Map tab. */
const HAS_MAP = new Set(["minecraft", "paper", "modpack", "rust", "terraria"]);

/** Services with a mod manager (plus any Minecraft server from the catalog, see hasMods). */
export const HAS_MODS = new Set(["minecraft", "terraria", "rust", "paper", "fabric", "forge", "modpack", "vanilla", "valheim", "dst", "zomboid", "luanti"]);
/** Games whose mods come from Thunderstore, Steam Workshop or ContentDB (GameModsView). */
const GAME_MODS = new Set(["valheim", "dst", "zomboid", "luanti"]);
/** Minecraft servers made with the itzg image (catalog or adopted) get the mod manager too. */
export const hasModsFor = (s: Service) => HAS_MODS.has(s.id) || s.image.includes("itzg/minecraft-server");
/** Game servers with player monitoring. */
export const HAS_PLAYERS = new Set(["minecraft", "terraria", "rust"]);
/** Servers with a World/Settings tab: the player games, more games, and any itzg Minecraft server. */
const HAS_SETTINGS = new Set(["minecraft", "terraria", "tshock", "rust", "valheim", "palworld", "zomboid", "factorio"]);
const hasSettingsFor = (s: Service) => HAS_SETTINGS.has(s.id) || s.image.includes("itzg/minecraft-server") || s.image.includes("ryshe/terraria");

interface Props {
  service: Service;
  tab: PanelTab;
  busy?: Job;
  usage?: { cpuPercent: number; memUsed: number };
  onTab: (t: PanelTab) => void;
  onClose: () => void;
  onAction: (a: Action) => void;
  onOpen: (url: string) => void;
  onSwitchVersion: (version: string) => void;
  onBackup: () => void;
  onRestore: (file: string) => void;
  onRestart: () => void;
  onRemove: () => void;
}

/** Everything about one server, in tabs: Overview · Players · Mods · Logs · Versions & backups. */
export function ServicePanel(p: Props) {
  const { service, tab, busy, onTab, onClose } = p;
  const hasMods = hasModsFor(service);
  const hasPlayers = HAS_PLAYERS.has(service.id);
  const hasSettings = hasSettingsFor(service);
  /** Minecraft servers with a shop mod (like EconomyCraft) switched on: the Economy tab. */
  const isMinecraft = ["minecraft", "paper", "fabric", "forge", "modpack"].includes(service.id) || service.image.includes("itzg/minecraft-server");
  const [hasEconomy, setHasEconomy] = useState(false);
  useEffect(() => {
    setHasEconomy(false);
    if (!isMinecraft) return;
    let stopped = false;
    api.economyAvailable(service.id).then((ok) => !stopped && setHasEconomy(ok)).catch(() => {});
    return () => {
      stopped = true;
    };
  }, [service.id, isMinecraft]);
  const isJellyfin = service.id === "jellyfin";
  const hasMap = HAS_MAP.has(service.id) || service.image.includes("itzg/minecraft-server");
  const current: PanelTab =
    (tab === "mods" && !hasMods) || (tab === "players" && !hasPlayers) || (tab === "settings" && !hasSettings) || (tab === "economy" && !hasEconomy) || ((tab === "customise" || tab === "media") && !isJellyfin) || (tab === "map" && !hasMap) ? "overview" : tab;
  const art = ART[service.id] ?? DEFAULT_ART;

  // Esc closes, unless a child (e.g. the log search) already handled it.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !e.defaultPrevented) onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);

  const working = busy === "update" || busy === "backup" || busy === "restore";

  return (
    <div className="logs-backdrop" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <section className="logs" role="dialog" aria-label={service.name}>
        <header className="panel-head" style={{ background: `linear-gradient(110deg, ${art.from}cc, ${art.to}55 60%, transparent), #171d26` }}>
          <ArtImage src={art.logo} fallback={art.icon} className="panel-icon" />
          <div className="logs-title">
            <h2>{service.name}</h2>
            <span className={`panel-state state-${service.state}`}><span className="dot" /> {STATE_LABEL[service.state] ?? service.state}</span>
          </div>
          <button className="btn ghost close" onClick={onClose} aria-label="Close">✕</button>
        </header>
        <nav className="tabs panel-tabs" role="tablist">
          <TabButton active={current === "overview"} onClick={() => onTab("overview")}>Overview</TabButton>
          {hasPlayers && <TabButton active={current === "players"} onClick={() => onTab("players")}><Users size={14} /> Players</TabButton>}
          {isJellyfin && <TabButton active={current === "media"} onClick={() => onTab("media")}><Clapperboard size={14} /> Add films &amp; shows</TabButton>}
          {isJellyfin && <TabButton active={current === "customise"} onClick={() => onTab("customise")}><Sparkles size={14} /> Customise</TabButton>}
          {hasSettings && <TabButton active={current === "settings"} onClick={() => onTab("settings")}><Globe size={14} /> {hasPlayers ? "World" : "Settings"}</TabButton>}
          {hasMap && <TabButton active={current === "map"} onClick={() => onTab("map")}><MapIcon size={14} /> Map</TabButton>}
          {hasEconomy && <TabButton active={current === "economy"} onClick={() => onTab("economy")}><Coins size={14} /> Economy</TabButton>}
          {hasMods && <TabButton active={current === "mods"} onClick={() => onTab("mods")}>{service.id === "rust" || service.id === "paper" ? <><Plug size={14} /> Plugins</> : <><Puzzle size={14} /> Mods</>}</TabButton>}
          <TabButton active={current === "logs"} onClick={() => onTab("logs")}><ScrollText size={14} /> Logs</TabButton>
          <TabButton active={current === "maintenance"} onClick={() => onTab("maintenance")}>
            <Archive size={14} /> Backups &amp; updates {working ? <span className="spinner" /> : null}
          </TabButton>
        </nav>

        <ErrorBoundary key={current} onClose={onClose}>
        {current === "overview" ? (
          <OverviewView service={service} busy={busy} usage={p.usage} hasPlayers={hasPlayers} hasMods={hasMods} onAction={p.onAction} onOpen={p.onOpen} onTab={onTab} onRemove={p.onRemove} />
        ) : current === "logs" ? (
          <LogsView service={service} />
        ) : current === "map" ? (
          <MapView service={service} />
        ) : current === "economy" ? (
          <EconomyView service={service} />
        ) : current === "customise" ? (
          <JellyfinView />
        ) : current === "media" ? (
          <MediaAdder />
        ) : current === "settings" ? (
          <GameSettingsView service={service} onRestart={p.onRestart} restarting={busy === "restart"} />
        ) : current === "players" ? (
          <PlayersView service={service} onOpenUrl={(u) => api.openUrl(u)} />
        ) : current === "mods" ? (
          service.id === "rust" ? (
            <RustPluginsView service={service} onOpenUrl={(u) => api.openUrl(u)} />
          ) : GAME_MODS.has(service.id) ? (
            <GameModsView service={service} onRestart={p.onRestart} restarting={busy === "restart"} />
          ) : service.id === "terraria" ? (
            <TmodView service={service} onRestart={p.onRestart} restarting={busy === "restart"} onOpenUrl={(u) => api.openUrl(u)} />
          ) : (
            <ModsView service={service} onRestart={p.onRestart} restarting={busy === "restart"} />
          )
        ) : (
          <BackupsView service={service} busy={busy} onSwitchVersion={p.onSwitchVersion} onBackup={p.onBackup} onRestore={p.onRestore} />
        )}
        </ErrorBoundary>
      </section>
    </div>
  );
}

function TabButton({ active, onClick, children }: { active: boolean; onClick: () => void; children: ReactNode }) {
  return (
    <button role="tab" aria-selected={active} className={`tab ${active ? "active" : ""}`} onClick={onClick}>
      {children}
    </button>
  );
}
