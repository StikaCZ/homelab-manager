import { useEffect, useState } from "react";
import { bytes } from "./format";
import { HEADROOM, type GuardCheck } from "./memory";
import type { Service } from "./types";

interface Props {
  target: Service;
  check: GuardCheck;
  onConfirm: (stopIds: string[]) => void;
  onStartAnyway: () => void;
  onCancel: () => void;
}

/** "Not enough memory" dialog shown before starting a game server. */
export function StartGuard({ target, check, onConfirm, onStartAnyway, onCancel }: Props) {
  const [picked, setPicked] = useState<Set<string>>(new Set(check.suggested));

  useEffect(() => {
    // Capture phase + preventDefault: Esc closes only this dialog, not the panel behind it.
    const onKey = (e: KeyboardEvent) => { if (e.key === "Escape") { e.preventDefault(); onCancel(); } };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [onCancel]);

  const freed = check.candidates.filter((c) => picked.has(c.service.id)).reduce((t, c) => t + c.memUsed, 0);
  const after = check.free - HEADROOM + freed;
  const enough = after >= check.need;
  const names = check.candidates.filter((c) => picked.has(c.service.id)).map((c) => c.service.name);

  return (
    <div className="logs-backdrop center" onMouseDown={(e) => e.target === e.currentTarget && onCancel()}>
      <section className="dialog" role="dialog" aria-label="Not enough memory">
        <h2>Not enough memory for {target.name}</h2>
        <p>
          {target.name} needs about <strong>{bytes(check.need)}</strong>, but only <strong>{bytes(check.free)}</strong> is free
          right now. Starting it anyway would likely crash it, or squeeze the other servers.
        </p>

        {check.candidates.length > 0 ? (
          <>
            <p className="subtle">Stop these game servers first to make room:</p>
            <ul className="guard-list">
              {check.candidates.map((c) => (
                <li key={c.service.id}>
                  <label>
                    <input
                      type="checkbox"
                      checked={picked.has(c.service.id)}
                      onChange={() => {
                        const n = new Set(picked);
                        n.has(c.service.id) ? n.delete(c.service.id) : n.add(c.service.id);
                        setPicked(n);
                      }}
                    />
                    <strong>{c.service.name}</strong>
                    <span className="subtle"> · using {bytes(c.memUsed)}</span>
                  </label>
                </li>
              ))}
            </ul>
            <div className={`guard-meter ${enough ? "ok" : "short"}`}>
              Free after stopping: <strong>{bytes(Math.max(0, after))}</strong> of {bytes(check.need)} needed
              {enough ? " ✓" : " (still not enough)"}
            </div>
          </>
        ) : (
          <p className="subtle">No other game servers are running to stop. Something else is using the memory.</p>
        )}

        <div className="dialog-actions">
          <button className="btn ghost" onClick={onCancel}>Cancel</button>
          <button className="btn ghost" onClick={onStartAnyway} title="Start without stopping anything">Start anyway</button>
          {check.candidates.length > 0 && (
            <button className="btn play" disabled={picked.size === 0} onClick={() => onConfirm([...picked])}>
              Stop {names.length ? names.join(" & ") : "selected"} and start {target.name}
            </button>
          )}
        </div>
      </section>
    </div>
  );
}
