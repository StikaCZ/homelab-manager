import { useEffect, useState } from "react";
import { AlertTriangle, CheckCircle2, Info, XCircle } from "lucide-react";
import { api } from "./api";
import type { HealthIssue } from "./types";

type Go = "disk" | "backups" | "alerts";

interface Props {
  /** Changes whenever the server list refreshes, so the check re-runs now and then. */
  tick: number;
  knownIds: Set<string>;
  onGo: (page: Go) => void;
  onLogs: (id: string) => void;
}

const EVERY = 5 * 60 * 1000;

/** Top of the Servers page: "All good", or what needs a look and a button to fix it. */
export function HealthStrip({ tick, knownIds, onGo, onLogs }: Props) {
  const [issues, setIssues] = useState<HealthIssue[] | null>(null);
  const [checkedAt, setCheckedAt] = useState(0);
  const [showTips, setShowTips] = useState(false);
  const [hidden, setHidden] = useState<Set<string>>(() => new Set(JSON.parse(localStorage.getItem("homelab.hiddenTips") ?? "[]")));

  async function check() {
    try {
      setIssues(await api.healthCheck());
      setCheckedAt(Date.now());
    } catch {
      /* the connection banner already says when the server can't be reached */
    }
  }
  useEffect(() => {
    if (Date.now() - checkedAt > EVERY) check();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [tick]);

  if (!issues) return null;
  const problems = issues.filter((i) => i.level !== "info");
  const tips = issues.filter((i) => i.level === "info" && !hidden.has(i.title));
  const hide = (title: string) => {
    const next = new Set(hidden).add(title);
    setHidden(next);
    localStorage.setItem("homelab.hiddenTips", JSON.stringify([...next]));
  };

  const action = (i: HealthIssue) => {
    if (i.kind === "disk") return <button className="btn small" onClick={() => onGo("disk")}>Free up space</button>;
    if (i.kind === "crash" && i.target && knownIds.has(i.target)) return <button className="btn small" onClick={() => onLogs(i.target!)}>See logs</button>;
    if (i.kind === "backup") return <button className="btn small" onClick={() => onGo("backups")}>Backups</button>;
    if (i.kind === "alerts") return <button className="btn small" onClick={() => onGo("alerts")}>Set up</button>;
    return null;
  };

  return (
    <section className={`health ${problems.some((p) => p.level === "bad") ? "bad" : problems.length ? "warn" : "ok"}`}>
      {problems.length === 0 ? (
        <div className="health-ok">
          <CheckCircle2 size={16} /> <strong>All good</strong>
          <span className="subtle small">No crashes, disk and memory fine{tips.length ? "" : ", backups up to date"}.</span>
          {tips.length > 0 && (
            <button className="link-btn small" onClick={() => setShowTips(!showTips)}>
              {tips.length} suggestion{tips.length > 1 ? "s" : ""}
            </button>
          )}
          <button className="link-btn small push-right" onClick={check}>Check again</button>
        </div>
      ) : (
        <ul className="health-list">
          {problems.map((i, n) => (
            <li key={n} className={i.level}>
              {i.level === "bad" ? <XCircle size={16} /> : <AlertTriangle size={16} />}
              <div>
                <strong>{i.title}</strong>
                <span className="subtle small">{i.detail}</span>
              </div>
              {action(i)}
            </li>
          ))}
        </ul>
      )}
      {(problems.length > 0 || showTips) && tips.length > 0 && (
        <ul className="health-list tips">
          {tips.map((i) => (
            <li key={i.title} className="info">
              <Info size={16} />
              <div>
                <strong>{i.title}</strong>
                <span className="subtle small">{i.detail}</span>
              </div>
              {action(i)}
              <button className="link-btn small" onClick={() => hide(i.title)} title="Don't show this again">Hide</button>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
