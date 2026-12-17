import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { api, errorText, copyText } from "./api";
import type { LogSource, Service } from "./types";

const POLL_MS = 2000;
const LINE_OPTIONS = [200, 500, 2000];

interface Props {
  service: Service;
}

interface Line {
  time: string;
  text: string;
  level: "error" | "warn" | "";
}

/** Live log viewer for one service (a tab of ServicePanel). Polls the last N lines every 2 s. */
export function LogsView({ service }: Props) {
  const [raw, setRaw] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [paused, setPaused] = useState(false);
  const [lines, setLines] = useState(500);
  const [query, setQuery] = useState("");
  const [follow, setFollow] = useState(true);
  const [copied, setCopied] = useState(false);
  /** "live" (the server's output) or a key from logSources. */
  const [source, setSource] = useState("live");
  const [sources, setSources] = useState<LogSource[]>([]);
  const boxRef = useRef<HTMLDivElement>(null);
  const searchRef = useRef<HTMLInputElement>(null);

  // Other logs to pick from (earlier runs, crashes, background jobs, what the app did).
  useEffect(() => {
    setSource("live");
    api.logSources(service.id).then(setSources).catch(() => setSources([]));
  }, [service.id]);

  // Poll loop: one request at a time, waits for each to finish.
  // Old runs and crash reports don't change, so they're read once.
  const fixed = source.startsWith("mc-old:") || source.startsWith("mc-crash:");
  useEffect(() => {
    if (paused) return;
    let stopped = false;
    let timer: ReturnType<typeof setTimeout>;
    setRaw(null);
    const tick = async () => {
      if (!document.hidden) {
        try {
          const text = source === "live" ? await api.getLogs(service.id, lines) : await api.logRead(service.id, source, lines);
          if (stopped) return;
          setRaw(text);
          setError(null);
        } catch (e) {
          if (!stopped) setError(errorText(e));
        }
      }
      if (!stopped && !fixed) timer = setTimeout(tick, source === "live" ? POLL_MS : POLL_MS * 3);
    };
    tick();
    return () => {
      stopped = true;
      clearTimeout(timer);
    };
  }, [service.id, lines, paused, source, fixed]);

  // Keyboard: Esc clears the search (the panel closes on Esc otherwise), Ctrl/Cmd+F focuses it.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        if (document.activeElement === searchRef.current && query) {
          setQuery("");
          e.preventDefault(); // tells ServicePanel not to close
        }
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "f") {
        e.preventDefault();
        searchRef.current?.focus();
      }
    };
    // Capture phase: runs before the panel's own Esc handler, so Esc clears the search instead of closing.
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [query]);

  const parsed = useMemo(() => (raw ? parseLines(raw) : []), [raw]);
  const shown = useMemo(() => {
    const q = query.trim().toLowerCase();
    return q ? parsed.filter((l) => l.text.toLowerCase().includes(q)) : parsed;
  }, [parsed, query]);

  // Stick to the bottom while following.
  useLayoutEffect(() => {
    const box = boxRef.current;
    if (box && follow) box.scrollTop = box.scrollHeight;
  }, [shown, follow]);

  function onScroll() {
    const box = boxRef.current;
    if (!box) return;
    const atBottom = box.scrollHeight - box.scrollTop - box.clientHeight < 40;
    if (atBottom !== follow) setFollow(atBottom);
  }

  async function copy() {
    try {
      await copyText(shown.map((l) => `${l.time} ${l.text}`.trim()).join("\n"));
    } catch (e) {
      setError(`Copy failed: ${errorText(e)}`);
      return;
    }
    setCopied(true);
    setTimeout(() => setCopied(false), 1500);
  }

  const errors = parsed.filter((l) => l.level === "error").length;

  return (
    <>
      <div className="logs-tools toolbar">
        {sources.length > 0 && (
          <select className="select logs-source" value={source} onChange={(e) => setSource(e.target.value)} title="Which log to show">
            <option value="live">Live output</option>
            {(["App", "Earlier", "Crashes", "Background"] as const).map((g) => {
              const list = sources.filter((x) => x.group === g);
              if (!list.length) return null;
              const label = { App: "What the app did", Earlier: "Earlier logs", Crashes: "Crash reports", Background: "Background jobs" }[g];
              return (
                <optgroup key={g} label={label}>
                  {list.map((x) => <option key={x.key} value={x.key}>{x.label}</option>)}
                </optgroup>
              );
            })}
          </select>
        )}
        <input
          ref={searchRef}
          className="search"
          placeholder="Search logs…  (Ctrl+F)"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
        />
        <select className="select" value={lines} onChange={(e) => setLines(Number(e.target.value))} title="How many lines to load">
          {LINE_OPTIONS.map((n) => (
            <option key={n} value={n}>Last {n}</option>
          ))}
        </select>
        <button className={`btn ${paused ? "play" : "ghost"}`} onClick={() => setPaused((p) => !p)}>
          {paused ? "Resume" : "Pause"}
        </button>
        <button className="btn ghost" onClick={copy} disabled={!shown.length}>
          {copied ? "Copied ✓" : "Copy"}
        </button>
        {errors > 0 && <span className="err-count">{errors} error{errors > 1 ? "s" : ""} in view</span>}
      </div>

        {error && <div className="logs-error">Couldn't load logs: {error}</div>}

        <div className="logs-box" ref={boxRef} onScroll={onScroll}>
          {raw === null && !error && <div className="subtle pad">Loading logs…</div>}
          {raw !== null && shown.length === 0 && (
            <div className="subtle pad">{query ? `No lines match "${query}".` : source === "live" ? "This service hasn't logged anything yet." : "This log is empty."}</div>
          )}
          {shown.map((l, i) => (
            <div key={i} className={`log-line ${l.level}`}>
              <span className="log-time">{l.time}</span>
              <span className="log-text">{query ? highlight(l.text, query) : l.text}</span>
            </div>
          ))}
        </div>

        <footer className="logs-foot subtle">
          <span>
            {query ? `${shown.length} of ${parsed.length} lines` : `${parsed.length} lines`}
            {paused ? " · paused" : fixed ? "" : " · live"}
          </span>
          {!follow && (
            <button className="btn ghost small" onClick={() => setFollow(true)}>
              ↓ Jump to latest
            </button>
          )}
        </footer>
    </>
  );
}

const TS = /^(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(?:\.\d+)?(?:Z|[+-]\d\d:\d\d)) ?(.*)$/;
const ERROR_RE = /\b(error|exception|fatal|failed|panic|crash)/i;
const WARN_RE = /\b(warn|warning)\b/i;

function parseLines(raw: string): Line[] {
  return raw
    .split("\n")
    .filter((l) => l.length > 0)
    .map((l) => {
      const m = TS.exec(l);
      const text = m ? m[2] : l;
      const time = m ? formatTime(m[1]) : "";
      const level = ERROR_RE.test(text) ? "error" : WARN_RE.test(text) ? "warn" : "";
      return { time, text, level };
    });
}

function formatTime(iso: string): string {
  // Docker gives nanoseconds; some browsers only parse up to milliseconds.
  const d = new Date(iso.replace(/(\.\d{3})\d+/, "$1"));
  if (isNaN(d.getTime())) return "";
  const today = new Date().toDateString() === d.toDateString();
  const hms = d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", second: "2-digit" });
  return today ? hms : `${d.toLocaleDateString([], { day: "2-digit", month: "short" })} ${hms}`;
}

function highlight(text: string, query: string) {
  const q = query.trim();
  if (!q) return text;
  const escaped = q.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const parts = text.split(new RegExp("(" + escaped + ")", "ig"));
  return parts.map((p, i) => (i % 2 === 1 ? <mark key={i}>{p}</mark> : p));
}
