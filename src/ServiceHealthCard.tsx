import { useEffect, useRef, useState } from "react";
import { AlertTriangle, CheckCircle2, Gauge } from "lucide-react";
import { api, errorText } from "./api";
import { bytes } from "./format";
import type { PanelTab } from "./ServicePanel";
import type { ServiceHealth } from "./types";

const POLL_MS = 10_000;
/** About 5 minutes of history at one point every 10 s. */
const POINTS = 30;

/** Overview tab, every server: is it healthy, CPU and memory (with a small live graph), restarts and recent errors. */
export function ServiceHealthCard({ id, onTab }: { id: string; onTab: (t: PanelTab) => void }) {
  const [h, setH] = useState<ServiceHealth | null>(null);
  const [error, setError] = useState<string | null>(null);
  const cpuHist = useRef<number[]>([]);
  const memHist = useRef<number[]>([]);

  useEffect(() => {
    let stopped = false;
    cpuHist.current = [];
    memHist.current = [];
    let inFlight = false; // a slow server mustn't pile checks up
    const tick = async () => {
      if (document.hidden || inFlight) return;
      inFlight = true;
      try {
        const next = await api.serviceHealth(id);
        if (stopped) return;
        const cpu = next.containers.reduce((t, c) => t + (c.cpu ?? 0), 0);
        const mem = next.containers.reduce((t, c) => t + (c.memUsed ?? 0), 0);
        cpuHist.current = [...cpuHist.current, cpu].slice(-POINTS);
        memHist.current = [...memHist.current, mem].slice(-POINTS);
        setH(next);
        setError(null);
      } catch (e) {
        if (!stopped) setError(errorText(e));
      } finally {
        inFlight = false;
      }
    };
    tick();
    const t = setInterval(tick, POLL_MS);
    return () => {
      stopped = true;
      clearInterval(t);
    };
  }, [id]);

  if (!h) {
    return (
      <section className="health-box">
        <h3 className="maint-heading"><Gauge size={16} /> Health &amp; lag</h3>
        {error ? <div className="logs-error">{error}</div> : <p className="subtle small"><span className="spinner" /> Checking…</p>}
      </section>
    );
  }

  const cpu = h.containers.reduce((t, c) => t + (c.cpu ?? 0), 0);
  const mem = h.containers.reduce((t, c) => t + (c.memUsed ?? 0), 0);
  const limit = h.containers.reduce((t, c) => t + c.memLimit, 0);
  const memMax = limit > 0 && h.containers.every((c) => c.memLimit > 0) ? limit : h.hostTotal;
  const restarts = h.containers.reduce((t, c) => t + c.restarts, 0);
  const running = h.containers.filter((c) => c.state === "running").length;
  const lag = cpu > 80 ? "bad" : cpu > 50 ? "watch" : "ok";

  return (
    <section className="health-box">
      <h3 className="maint-heading"><Gauge size={16} /> Health &amp; lag</h3>
      {error && <div className="logs-error">{error}</div>}
      <p className={`health-verdict ${h.verdict === "good" ? "ok" : h.verdict === "watch" ? "watch" : "bad"}`}>
        {h.verdict === "good" ? <CheckCircle2 size={16} /> : <AlertTriangle size={16} />}
        {h.verdict === "good" ? "Healthy." : h.verdict === "watch" ? "Mostly fine, but keep an eye on it:" : "Something's wrong:"}
      </p>
      {h.notes.length > 0 && (
        <ul className="drive-notes small">
          {h.notes.map((n) => <li key={n}>{n}</li>)}
        </ul>
      )}

      <div className="health-graphs">
        <div>
          <span className="small">CPU <strong className={`lag-${lag}`}>{cpu.toFixed(0)}%</strong> <span className="subtle">of the server ({h.cores} cores)</span></span>
          <Spark points={cpuHist.current} max={100} />
        </div>
        <div>
          <span className="small">Memory <strong>{bytes(mem)}</strong> <span className="subtle">of {bytes(memMax)}{memMax === limit ? " (its limit)" : " (whole server)"}</span></span>
          <Spark points={memHist.current} max={memMax || 1} />
        </div>
      </div>
      <p className="subtle small">
        {h.containers.length > 1 && `${running} of ${h.containers.length} parts running · `}
        {restarts > 0 ? `${restarts} automatic restart${restarts > 1 ? "s" : ""} · ` : ""}
        {h.errorsLastHour} error{h.errorsLastHour === 1 ? "" : "s"} and {h.warningsLastHour} warning{h.warningsLastHour === 1 ? "" : "s"} in the logs in the last hour · {bytes(h.hostAvailable)} of the server's memory free
      </p>
      {lag !== "ok" && <p className="small">High CPU is the most common cause of lag. If it stays high, check the Logs tab or give it a quieter time to do heavy jobs.</p>}

      {h.containers.length > 1 && (
        <details>
          <summary className="small subtle">Each part</summary>
          <ul className="drive-notes small">
            {h.containers.map((c) => (
              <li key={c.name}>
                <strong>{c.name}</strong>: {c.state}{c.health ? ` (${c.health})` : ""} · CPU {(c.cpu ?? 0).toFixed(0)}% · {c.memUsed !== null ? bytes(c.memUsed) : "?"}
                {c.memLimit > 0 ? ` of ${bytes(c.memLimit)}` : ""}{c.restarts > 0 ? ` · restarted ${c.restarts}×` : ""}
              </li>
            ))}
          </ul>
        </details>
      )}
      {h.recentErrors.length > 0 && (
        <details>
          <summary className="small subtle">Newest errors in the logs</summary>
          <pre className="evidence">{h.recentErrors.join("\n")}</pre>
          <button className="btn ghost small" onClick={() => onTab("logs")}>Open the Logs tab</button>
        </details>
      )}
    </section>
  );
}

/** A tiny line graph. */
function Spark({ points, max }: { points: number[]; max: number }) {
  if (points.length < 2) return <div className="spark empty subtle small">graph fills in over the next minute…</div>;
  const w = 200;
  const hgt = 36;
  const step = w / (POINTS - 1);
  const start = POINTS - points.length;
  const d = points.map((v, i) => `${i ? "L" : "M"}${((start + i) * step).toFixed(1)},${(hgt - Math.min(1, v / max) * (hgt - 2) - 1).toFixed(1)}`).join(" ");
  return (
    <svg className="spark" viewBox={`0 0 ${w} ${hgt}`} preserveAspectRatio="none" aria-hidden>
      <path d={`${d} L${w},${hgt} L${(start * step).toFixed(1)},${hgt} Z`} className="spark-fill" />
      <path d={d} className="spark-line" />
    </svg>
  );
}
