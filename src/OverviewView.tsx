import { useEffect, useState, type ReactNode } from "react";
import { Archive, ChevronRight, Clapperboard, ExternalLink, Globe, Play, Plug, Puzzle, RotateCw, ScrollText, Sparkles, Square, Users } from "lucide-react";
import { bytes, pct } from "./format";
import { busyLabel, STATE_LABEL } from "./ServiceCard";
import { JoinBox } from "./JoinBox";
import { McHealth } from "./McHealth";
import { ServiceHealthCard } from "./ServiceHealthCard";
import type { PanelTab } from "./ServicePanel";
import type { Action, Job, Service } from "./types";

interface Props {
  service: Service;
  busy?: Job;
  usage?: { cpuPercent: number; memUsed: number };
  hasPlayers: boolean;
  hasMods: boolean;
  onAction: (a: Action) => void;
  onOpen: (url: string) => void;
  onTab: (t: PanelTab) => void;
  onRemove: () => void;
}

/** First tab of a server's panel: status, controls, and shortcuts to everything else. */
export function OverviewView({ service: s, busy, usage, hasPlayers, hasMods, onAction, onOpen, onTab, onRemove }: Props) {
  const isUp = s.state === "running" || s.state === "partial" || s.state === "restarting";
  const [confirmStop, setConfirmStop] = useState(false);
  const [removeText, setRemoveText] = useState("");
  const [removing, setRemoving] = useState(false);
  useEffect(() => {
    if (!confirmStop) return;
    const t = setTimeout(() => setConfirmStop(false), 3000);
    return () => clearTimeout(t);
  }, [confirmStop]);

  const off = !!busy;
  const modsLabel = s.id === "rust" || s.id === "paper" ? "Plugins" : "Mods";
  const shortcuts: { tab: PanelTab; icon: ReactNode; title: string; text: string }[] = [
    ...(hasPlayers ? [{ tab: "players" as PanelTab, icon: <Users size={18} />, title: "Players", text: "Who's online, bans, chat" }] : []),
    ...(s.id === "jellyfin" ? [{ tab: "media" as PanelTab, icon: <Clapperboard size={18} />, title: "Add films & shows", text: "Drop videos in, named for you" }] : []),
    ...(s.id === "jellyfin" ? [{ tab: "customise" as PanelTab, icon: <Sparkles size={18} />, title: "Customise", text: "Theme, plugins, GPU, libraries" }] : []),
    ...(hasPlayers ? [{ tab: "settings" as PanelTab, icon: <Globe size={18} />, title: "World", text: "Settings, seeds, worlds" }] : []),
    ...(hasMods ? [{ tab: "mods" as PanelTab, icon: s.id === "rust" ? <Plug size={18} /> : <Puzzle size={18} />, title: modsLabel, text: `Add and remove ${modsLabel.toLowerCase()}` }] : []),
    { tab: "logs", icon: <ScrollText size={18} />, title: "Logs", text: "Live server output" },
    { tab: "maintenance", icon: <Archive size={18} />, title: "Backups & updates", text: "Versions, backups, restore" },
  ];

  return (
    <div className="maint overview">
      <section className="ov-status">
        <div className={`ov-state state-${s.state}`}>
          <span className="dot" />
          <strong>{busy ? `${busyLabel(busy)}…` : STATE_LABEL[s.state] ?? s.state}</strong>
          <span className="subtle">{s.status}</span>
        </div>
        <dl className="ov-facts">
          {usage && (
            <>
              <dt>CPU</dt><dd>{pct(usage.cpuPercent)} of the server</dd>
              <dt>Memory</dt><dd>{bytes(usage.memUsed)}</dd>
            </>
          )}
          {s.ports.length > 0 && (<><dt>Ports</dt><dd>{s.ports.map((p) => <span key={p} className="chip">{p}</span>)}</dd></>)}
          <dt>Image</dt><dd className="mono subtle">{s.image}</dd>
          {s.dir && (<><dt>Folder</dt><dd className="mono subtle">{s.dir}</dd></>)}
        </dl>
      </section>

      <div className="ov-controls">
        {isUp ? (
          <>
            <button className={`btn ${confirmStop ? "danger" : ""}`} disabled={off} onClick={() => (confirmStop ? (setConfirmStop(false), onAction("stop")) : setConfirmStop(true))}>
              {busy === "stop" ? <span className="spinner" /> : <Square size={13} />} {confirmStop ? "Click again to stop" : "Stop"}
            </button>
            <button className="btn" disabled={off} onClick={() => onAction("restart")}>
              {busy === "restart" ? <span className="spinner" /> : <RotateCw size={13} />} Restart
            </button>
          </>
        ) : (
          <button className="btn start" disabled={off} onClick={() => onAction("start")}>
            {busy === "start" ? <span className="spinner" /> : <Play size={13} />} Start
          </button>
        )}
        {s.url && <button className="btn ghost" onClick={() => onOpen(s.url!)}>Open {s.name} <ExternalLink size={13} /></button>}
      </div>

      <JoinBox service={s} />

      <div className="mc-health">
        <ServiceHealthCard id={s.id} onTab={onTab} />
      </div>
      {s.id === "minecraft" && <McHealth running={s.state === "running"} />}

      <div className="ov-shortcuts">
        {shortcuts.map((c) => (
          <button key={c.tab} className="ov-shortcut" onClick={() => onTab(c.tab)}>
            <span className="ov-icon" aria-hidden>{c.icon}</span>
            <span>
              <strong>{c.title}</strong>
              <span className="subtle small">{c.text}</span>
            </span>
            <span className="ov-arrow"><ChevronRight size={16} /></span>
          </button>
        ))}
      </div>

      <details className="danger-zone">
        <summary>Remove this server…</summary>
        <p className="small">
          Stops {s.name} and moves its folder to <code>/opt/homelab/.trash/</code>. Nothing is deleted, so it can be put back by hand.
          Type <strong>{s.id}</strong> to confirm.
        </p>
        <div className="install-row">
          <input className="search" value={removeText} onChange={(e) => setRemoveText(e.target.value)} placeholder={s.id} />
          <button
            className="btn danger"
            disabled={removeText.trim() !== s.id || removing || !!busy}
            onClick={async () => {
              setRemoving(true);
              await onRemove();
              setRemoving(false);
            }}
          >
            {removing ? <><span className="spinner" /> Removing…</> : `Remove ${s.name}`}
          </button>
        </div>
      </details>
    </div>
  );
}
