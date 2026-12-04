import { bytes, duration, pct } from "./format";
import type { HostStats } from "./types";

type Level = "ok" | "warn" | "crit";

function level(percent: number, warn: number, crit: number): Level {
  return percent >= crit ? "crit" : percent >= warn ? "warn" : "ok";
}

interface TileProps {
  label: string;
  value: string;
  detail: string;
  percent?: number;
  lvl?: Level;
  tooltip: string;
}

function Tile({ label, value, detail, percent, lvl = "ok", tooltip }: TileProps) {
  return (
    <div className={`tile tile-${lvl}`} title={tooltip}>
      <div className="tile-label">
        {label}
        {lvl !== "ok" && <span className={`tile-flag ${lvl}`}>{lvl === "crit" ? "Very high" : "High"}</span>}
      </div>
      <div className="tile-value">{value}</div>
      {percent !== undefined && (
        <div className="meter" role="meter" aria-valuenow={Math.round(percent)} aria-valuemin={0} aria-valuemax={100} aria-label={label}>
          <div className="meter-fill" style={{ width: `${Math.min(100, Math.max(0, percent))}%` }} />
        </div>
      )}
      <div className="tile-detail">{detail}</div>
    </div>
  );
}

/** The server at a glance: CPU, memory, disk, uptime. */
export function HostStatsBar({ host }: { host: HostStats | null }) {
  if (!host) {
    return (
      <div className="tiles">
        {[0, 1, 2, 3].map((i) => <div key={i} className="tile skeleton-tile" />)}
      </div>
    );
  }
  const memPct = host.memTotal ? (host.memUsed / host.memTotal) * 100 : 0;
  const diskPct = host.diskTotal ? (host.diskUsed / host.diskTotal) * 100 : 0;
  return (
    <div className="tiles">
      <Tile
        label="CPU"
        value={pct(host.cpuPercent)}
        percent={host.cpuPercent}
        lvl={level(host.cpuPercent, 80, 95)}
        detail={`${host.cpuCores} cores · load ${host.load1.toFixed(2)}`}
        tooltip="Whole-server CPU use, measured over half a second. Load = processes waiting for CPU (1-minute average)."
      />
      <Tile
        label="Memory"
        value={bytes(host.memUsed)}
        percent={memPct}
        lvl={level(memPct, 85, 95)}
        detail={`${pct(memPct)} of ${bytes(host.memTotal)}`}
        tooltip="Memory in use (excluding cache the system can free)."
      />
      <Tile
        label="Disk"
        value={bytes(host.diskUsed)}
        percent={diskPct}
        lvl={level(diskPct, 80, 90)}
        detail={`${pct(diskPct)} of ${bytes(host.diskTotal)}`}
        tooltip="Space used on the server's main disk (/)."
      />
      <Tile label="Uptime" value={duration(host.uptimeSecs)} detail="since last reboot" tooltip="How long the server has been running." />
    </div>
  );
}
