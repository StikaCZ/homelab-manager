import { useEffect, useState } from "react";
import { Bug, Monitor, Play, RotateCw, ScrollText, Settings2, Square } from "lucide-react";
import { api } from "./api";
import type { BssStatus } from "./types";

interface Props {
  /** Changes when the server list refreshes; used to re-check the status. */
  tick: number;
  /** Opens the Bee Swarm page (screen control, macro apps and settings). */
  onManage: () => void;
}

/** How often the live screen refreshes while it's shown. */
const SCREEN_EVERY = 15_000;
/** How often the status is re-checked. */
const STATUS_EVERY = 30_000;

const fmt = (n: number) => n.toLocaleString();

/** Servers page: Roblox + Revolution Macro on the server's virtual desktop. */
export function BeeSwarmStrip({ tick, onManage }: Props) {
  const [st, setSt] = useState<BssStatus | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [screen, setScreen] = useState<string | null>(null);
  const [showScreen, setShowScreen] = useState(false);
  const [log, setLog] = useState<string | null>(null);

  const [checkedAt, setCheckedAt] = useState(0);

  const refresh = () => {
    setCheckedAt(Date.now());
    return api.bssStatus().then(setSt).catch(() => setSt(null));
  };

  // The server list refreshes often; the status only needs checking every so often.
  useEffect(() => {
    if (Date.now() - checkedAt < STATUS_EVERY) return;
    refresh();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [tick]);

  useEffect(() => {
    if (!showScreen) return;
    let stop = false;
    const grab = () => api.bssScreenshot().then((s) => !stop && setScreen(s)).catch(() => {});
    grab();
    const t = setInterval(grab, SCREEN_EVERY);
    return () => {
      stop = true;
      clearInterval(t);
    };
  }, [showScreen]);

  if (!st?.installed) return null;

  const act = async (action: "start" | "stop" | "restart") => {
    setBusy(action);
    setError(null);
    try {
      await api.bssAction(action);
    } catch (e) {
      setError(String(e));
    }
    setBusy(null);
    refresh();
  };

  const toggleLog = async () => {
    if (log !== null) return setLog(null);
    setLog(await api.bssLogs(40).catch((e) => `Couldn't read the macro's log: ${e}`));
  };

  const running = st.roblox && st.macroApp;
  // The macro writes to its log every few seconds while it's working.
  const working = running && st.logAgeSecs !== null && st.logAgeSecs < 120;
  const state = !st.desktop ? "Screen is off" : working ? "Macroing" : running ? "Open, not macroing" : st.roblox || st.macroApp ? "Partly open" : "Closed";

  return (
    <section className="jf-strip bss-strip">
      <div className="jf-head">
        <Bug size={16} />
        <strong>Bee Swarm</strong>
        <span className={`bss-state ${working ? "on" : running ? "idle" : "off"}`}>
          <span className="dot" /> {busy ? `${busy === "stop" ? "Closing" : busy === "start" ? "Opening" : "Restarting"}…` : state}
        </span>
        {st.honey !== null && (
          <span className="subtle small">
            🍯 {fmt(st.honey)}
            {st.session ? ` · +${fmt(st.session)} this run` : ""}
          </span>
        )}
        <span className="push-right" />
        {!running ? (
          <button className="btn small play" disabled={!!busy} onClick={() => act("start")} title="Open Roblox and Revolution Macro on the server">
            <Play size={14} /> Open
          </button>
        ) : (
          <>
            <button className="btn small ghost" disabled={!!busy} onClick={() => act("restart")} title="Close and reopen Roblox and the macro">
              <RotateCw size={14} /> Restart
            </button>
            <button
              className="btn small ghost"
              disabled={!!busy}
              onClick={() => confirm("Close Roblox and Revolution Macro on the server? Macroing stops until you open them again.") && act("stop")}
            >
              <Square size={14} /> Close
            </button>
          </>
        )}
        <button className={`btn small ghost${showScreen ? " active" : ""}`} onClick={() => setShowScreen((v) => !v)} title="See the server's Bee Swarm screen">
          <Monitor size={14} /> Screen
        </button>
        <button className={`btn small ghost${log !== null ? " active" : ""}`} onClick={toggleLog} title="The macro's recent activity">
          <ScrollText size={14} /> Log
        </button>
        <button className="btn small" onClick={onManage} title="Control the screen, add macros, change settings and the schedule">
          <Settings2 size={14} /> Manage
        </button>
      </div>

      {st.last && <p className="subtle small bss-last">{st.last}</p>}
      {error && <p className="small bss-error">{error}</p>}

      {showScreen &&
        (screen ? (
          <img className="bss-screen" src={screen} alt="The server's Bee Swarm screen" />
        ) : (
          <p className="subtle small">{st.desktop ? "Loading the screen…" : "The virtual screen isn't running. Press Open to start it."}</p>
        ))}
      {showScreen && screen && <p className="subtle small">Updates every 15 seconds. To control it, open the Bee Swarm viewer on your PC.</p>}

      {log !== null && <pre className="bss-log">{log.trim() || "Nothing in the macro's log yet."}</pre>}
    </section>
  );
}
