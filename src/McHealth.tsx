import { useEffect, useState } from "react";
import { Activity, AlertTriangle, CheckCircle2, MemoryStick, RotateCw, Stethoscope } from "lucide-react";
import { api, errorText } from "./api";
import { bytes } from "./format";
import type { CrashCheck, McLag, McMemory, RestartStatus } from "./types";

const GB = 1024 ** 3;

/** Minecraft's Overview tab: why it crashed, memory, lag and a friendly restart. */
export function McHealth({ running }: { running: boolean }) {
  return (
    <div className="mc-health">
      <CrashSection />
      <MemorySection />
      {running && <LagSection />}
      <RestartSection running={running} />
    </div>
  );
}

/** Repeats `fn` every `ms` while the window is visible. */
function usePoll(fn: () => void, ms: number, on = true) {
  useEffect(() => {
    if (!on) return;
    fn();
    const t = setInterval(() => !document.hidden && fn(), ms);
    return () => clearInterval(t);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [ms, on]);
}

function when(unix: number) {
  const d = new Date(unix * 1000);
  const today = d.toDateString() === new Date().toDateString();
  const t = d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
  return today ? `today at ${t}` : `${d.toLocaleDateString([], { day: "numeric", month: "short" })} at ${t}`;
}

// ---------------------------------------------------------------- crashes

function CrashSection() {
  const [c, setC] = useState<CrashCheck | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);

  async function load() {
    setBusy("check");
    try {
      setC(await api.mcCrashCheck());
      setError(null);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(null);
    }
  }
  useEffect(() => {
    load();
  }, []);

  async function turnOff(file: string) {
    setBusy(file);
    setError(null);
    try {
      await api.mcSetEnabled("minecraft", file, false);
      setNotice(`Turned off ${file} (moved to mods-disabled, nothing deleted). Restart the server to try again.`);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(null);
    }
  }

  const problems = c?.findings ?? [];
  const fine = c && (problems.length === 0 || c.crashIsOld);

  return (
    <section className="health-box">
      <h3 className="maint-heading"><Stethoscope size={16} /> Why did it crash?</h3>
      {error && <div className="logs-error">{error}</div>}
      {notice && <div className="notice" onClick={() => setNotice(null)}>✓ {notice}</div>}
      {!c && !error && <p className="subtle small"><span className="spinner" /> Reading crash reports and logs…</p>}
      {c && (
        <>
          <p className={`health-verdict ${fine ? "ok" : "bad"}`}>
            {fine ? <CheckCircle2 size={16} /> : <AlertTriangle size={16} />}
            {problems.length === 0
              ? c.crashFile
                ? "No problems found in the newest crash report or the logs."
                : "No crashes found."
              : c.crashIsOld
                ? `Running fine now. The last crash was ${c.crashTime ? when(c.crashTime) : "a while ago"}, before this start.`
                : c.running
                  ? "It's running, but something went wrong recently:"
                  : "It's stopped. Here's why:"}
          </p>
          {c.crashesToday > 1 && !c.crashIsOld && <p className="subtle small">{c.crashesToday} crashes in the last 24 hours{c.restarts > 0 ? `, ${c.restarts} automatic restarts` : ""}.</p>}
          {problems.length > 0 && (
            <details open={!c.crashIsOld}>
              <summary className="small">{c.crashIsOld ? "What happened last time" : `${problems.length} problem${problems.length > 1 ? "s" : ""}`}</summary>
              <ul className="findings">
                {problems.map((f, i) => (
                  <li key={i} className={`finding ${f.kind}`}>
                    <strong>{f.title}</strong>
                    <span className="small">{f.detail}</span>
                    {f.modFile && !c.crashIsOld && (
                      <button className="btn small" disabled={!!busy} onClick={() => turnOff(f.modFile!)}>
                        {busy === f.modFile ? <span className="spinner" /> : null} Turn off {f.modFile}
                      </button>
                    )}
                    {f.kind === "memory" && <span className="small subtle">The memory slider is just below.</span>}
                  </li>
                ))}
              </ul>
              {c.evidence.length > 0 && (
                <details>
                  <summary className="small subtle">What the logs say</summary>
                  <pre className="evidence">{c.evidence.join("\n")}</pre>
                </details>
              )}
            </details>
          )}
          <button className="btn ghost small" disabled={!!busy} onClick={load}>
            {busy === "check" ? <span className="spinner" /> : null} Check again
          </button>
          <span className="subtle small"> Full crash reports are in the Logs tab.</span>
        </>
      )}
    </section>
  );
}

// ---------------------------------------------------------------- memory

function MemorySection() {
  const [m, setM] = useState<McMemory | null>(null);
  const [gb, setGb] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  async function load() {
    try {
      const next = await api.mcMemory();
      setM(next);
      setGb((g) => g ?? Math.round(next.javaMax / GB));
      setError(null);
    } catch (e) {
      setError(errorText(e));
    }
  }
  usePoll(load, 30_000);

  async function save() {
    if (gb === null) return;
    setBusy(true);
    setError(null);
    try {
      setNotice(await api.mcMemorySet(gb));
      await load();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  }

  const live = m?.heapLive && m.heapMax ? m.heapLive / m.heapMax : null;
  const level = live === null ? "" : live > 0.85 ? "bad" : live > 0.7 ? "watch" : "ok";
  const current = m ? Math.round(m.javaMax / GB) : 0;
  const maxGb = m ? Math.max(2, Math.floor(m.maxAllowed / GB)) : 2;

  return (
    <section className="health-box">
      <h3 className="maint-heading"><MemoryStick size={16} /> Memory</h3>
      {error && <div className="logs-error">{error}</div>}
      {notice && <div className="notice" onClick={() => setNotice(null)}>✓ {notice}</div>}
      {!m && !error && <p className="subtle small"><span className="spinner" /> Checking memory…</p>}
      {m && (
        <>
          {live !== null ? (
            <>
              <div className="meter big" title="How full Java's memory is after it cleans up">
                <div className="meter-fill" style={{ width: `${Math.min(100, live * 100)}%`, background: level === "bad" ? "var(--danger)" : level === "watch" ? "var(--warn)" : undefined }} />
              </div>
              <p className="small">
                The world needs <strong>{bytes(m.heapLive!)}</strong> of the <strong>{bytes(m.heapMax!)}</strong> Java may use ({Math.round(live * 100)}%).{" "}
                {level === "bad" && "That's very close to the limit: it may crash or lag. Give it more, or use fewer mods."}
                {level === "watch" && "Getting full. Fine for now, but watch it when lots of people play."}
                {level === "ok" && "Plenty of room."}
              </p>
            </>
          ) : (
            <p className="subtle small">{m.running ? "Java hasn't cleaned up yet since it started; check again in a minute." : "The server is off."}</p>
          )}
          <p className="subtle small">
            Java: {bytes(m.javaMax)} · container limit: {m.containerLimit ? bytes(m.containerLimit) : "none"}
            {m.containerUsed > 0 && ` · using ${bytes(m.containerUsed)} now`} · whole server: {bytes(m.hostAvailable)} free of {bytes(m.hostTotal)}
          </p>
          <div className="mem-slider">
            <label className="small">
              Give Java <strong>{gb ?? current} GB</strong>
              <input type="range" min={2} max={maxGb} step={1} value={gb ?? current} onChange={(e) => setGb(Number(e.target.value))} />
            </label>
            <button className="btn small" disabled={busy || gb === null || gb === current} onClick={save}>
              {busy ? <span className="spinner" /> : null} Save
            </button>
          </div>
          {maxGb <= current && (
            <p className="subtle small">
              This is the most the server can spare: it has {bytes(m.hostTotal)} in total and Debian, Docker and your other servers need the rest. More RAM in the server would allow more.
            </p>
          )}
        </>
      )}
    </section>
  );
}

// ---------------------------------------------------------------- lag

function LagSection() {
  const [lag, setLag] = useState<McLag | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [profiling, setProfiling] = useState(false);
  const [link, setLink] = useState<string | null>(null);

  usePoll(async () => {
    try {
      setLag(await api.mcLag());
      setError(null);
    } catch (e) {
      setError(errorText(e));
    }
  }, 10_000);

  async function profile() {
    setProfiling(true);
    setError(null);
    setLink(null);
    try {
      setLink(await api.mcLagProfile());
    } catch (e) {
      setError(errorText(e));
    } finally {
      setProfiling(false);
    }
  }

  const o = lag?.overall;
  const level = !o ? "" : o.tps >= 19.5 ? "ok" : o.tps >= 15 ? "watch" : "bad";

  return (
    <section className="health-box">
      <h3 className="maint-heading"><Activity size={16} /> Lag</h3>
      {error && <div className="logs-error">{error}</div>}
      {!lag && !error && <p className="subtle small"><span className="spinner" /> Measuring…</p>}
      {lag && !lag.online && <p className="subtle small">{lag.note}</p>}
      {o && (
        <>
          <p className={`health-verdict ${level}`}>
            <strong className="tps">{o.tps.toFixed(1)}</strong> ticks a second (20 is perfect) ·{" "}
            {level === "ok" ? "Smooth" : level === "watch" ? "A bit laggy" : "Laggy"}
          </p>
          <p className="subtle small">
            Each tick takes {o.mspt.toFixed(0)} ms (it must stay under 50 ms).{" "}
            {lag.worlds.filter((w) => w.mspt > 1).map((w) => `${w.name}: ${w.mspt.toFixed(0)} ms`).join(" · ")}
            {lag.players > 0 ? ` · ${lag.players} playing` : " · nobody playing"}
          </p>
          <button className="btn small" disabled={profiling} onClick={profile} title="Records for 30 seconds with the spark mod and gives you a report showing which mods take the most time">
            {profiling ? <><span className="spinner" /> Recording for 30 seconds…</> : "Find what's causing lag"}
          </button>
          {link && (
            <p className="small">
              Report ready: <a href={link} onClick={(e) => (e.preventDefault(), api.openUrl(link))}>{link}</a>. The biggest bars are the mods using the most time.
            </p>
          )}
        </>
      )}
    </section>
  );
}

// ---------------------------------------------------------------- restart

const MINUTES = [0, 1, 5, 10, 15];

function RestartSection({ running }: { running: boolean }) {
  const [st, setSt] = useState<RestartStatus | null>(null);
  const [minutes, setMinutes] = useState(5);
  const [reason, setReason] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [now, setNow] = useState(() => Date.now() / 1000);

  const load = async () => {
    try {
      setSt(await api.mcRestartStatus());
    } catch {
      /* the countdown keeps going on the server either way */
    }
  };
  usePoll(load, st?.active ? 3000 : 20_000);
  useEffect(() => {
    if (!st?.active) return;
    const t = setInterval(() => setNow(Date.now() / 1000), 1000);
    return () => clearInterval(t);
  }, [st?.active]);

  async function act(work: () => Promise<string>) {
    setBusy(true);
    setError(null);
    try {
      setNotice(await work());
      await load();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  }

  const left = st?.active && st.at ? Math.max(0, Math.round(st.at - now)) : null;
  const stageText: Record<string, string> = { saving: "Saving the world…", restarting: "Restarting…" };

  return (
    <section className="health-box">
      <h3 className="maint-heading"><RotateCw size={16} /> Restart nicely</h3>
      {error && <div className="logs-error">{error}</div>}
      {notice && <div className="notice" onClick={() => setNotice(null)}>✓ {notice}</div>}
      {st?.active ? (
        <div className="install-row">
          <span className="small">
            <span className="spinner" />{" "}
            {st.stage === "counting" && left !== null ? `Restarting in ${left >= 60 ? `${Math.floor(left / 60)}:${String(left % 60).padStart(2, "0")}` : `${left} s`}. Players can see the countdown in chat.` : stageText[st.stage ?? ""] ?? "Working…"}
          </span>
          {st.stage === "counting" && <button className="btn small ghost" disabled={busy} onClick={() => act(api.mcRestartCancel)}>Cancel</button>}
        </div>
      ) : (
        <>
          <p className="subtle small">Warns players in chat with a countdown, saves the world, then restarts. If nobody is on, it restarts straight away.</p>
          <div className="install-row">
            <select className="select" value={minutes} onChange={(e) => setMinutes(Number(e.target.value))}>
              {MINUTES.map((m) => <option key={m} value={m}>{m === 0 ? "Now (save first)" : `In ${m} minute${m > 1 ? "s" : ""}`}</option>)}
            </select>
            <input className="search" placeholder="Why? (shown in chat, optional)" maxLength={80} value={reason} onChange={(e) => setReason(e.target.value)} />
            <button className="btn" disabled={busy || !running} onClick={() => act(() => api.mcRestartCountdown(minutes, reason))}>
              {busy ? <span className="spinner" /> : <RotateCw size={13} />} Restart
            </button>
          </div>
          {st?.stage === "failed" && <p className="logs-error">The last restart failed: {st.note}</p>}
        </>
      )}
    </section>
  );
}
