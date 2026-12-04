import { useEffect, useState } from "react";
import { api, errorText } from "./api";
import { GAMES } from "./memory";
import type { Schedule, Service } from "./types";

const DAYS = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const ORDER = [1, 2, 3, 4, 5, 6, 0]; // show Monday first
const ACTION_LABEL = { restart: "Restart", start: "Start", stop: "Stop" } as const;
const pad = (n: number) => String(n).padStart(2, "0");

function daysText(days: number[]) {
  if (days.length === 0 || days.length === 7) return "every day";
  const sorted = ORDER.filter((d) => days.includes(d));
  if (sorted.join() === "1,2,3,4,5") return "on weekdays";
  if (sorted.join() === "6,0") return "at weekends";
  return "on " + sorted.map((d) => DAYS[d]).join(", ");
}

/** Schedules page: restart/start/stop servers at set times (cron on the server). */
export function SchedulesPage({ services }: { services: Service[] }) {
  const [list, setList] = useState<Schedule[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [form, setForm] = useState<Schedule>({ service: services[0]?.id ?? "", action: "restart", days: [], hour: 5, minute: 0 });

  useEffect(() => {
    api.schedulesList().then(setList).catch((e) => setError(errorText(e)));
  }, []);

  const nameOf = (id: string) => services.find((s) => s.id === id)?.name ?? id;

  async function persist(next: Schedule[], msg: string) {
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      await api.schedulesSave(next);
      setList(await api.schedulesList());
      setNotice(msg);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  }

  const games = services.filter((s) => GAMES.has(s.id));
  const addNightlyRestarts = () => {
    const extra = games
      .filter((g) => !(list ?? []).some((s) => s.service === g.id && s.action === "restart"))
      .map((g) => ({ service: g.id, action: "restart" as const, days: [], hour: 5, minute: 0 }));
    if (extra.length) persist([...(list ?? []), ...extra], `Added a 05:00 restart for ${extra.map((e) => nameOf(e.service)).join(", ")}.`);
    else setNotice("Every game server already has a restart schedule.");
  };

  return (
    <div>
      {error && <div className="logs-error">{error}</div>}
      {notice && !error && <div className="notice" onClick={() => setNotice(null)}>✓ {notice}</div>}

      <section className="nightly page-card">
        <div className="nightly-head"><strong>Schedules</strong> <span className="subtle">run on the server, even when this PC is off</span></div>
        <div className="nightly-body">
          {list === null && !error && <p className="subtle">Loading…</p>}
          {list && list.length === 0 && <p className="subtle">No schedules yet.</p>}
          {list && list.length > 0 && (
            <ul className="mod-list">
              {list.map((s, i) => (
                <li key={i} className="mod-row">
                  <div className="mod-icon placeholder">{s.action === "restart" ? "↻" : s.action === "start" ? "▶" : "■"}</div>
                  <div className="mod-name">
                    <strong>{ACTION_LABEL[s.action]} {nameOf(s.service)}</strong>
                    <span className="subtle small">at {pad(s.hour)}:{pad(s.minute)} {daysText(s.days)}</span>
                  </div>
                  <button className="btn small ghost" disabled={busy} onClick={() => persist(list.filter((_, j) => j !== i), "Schedule removed.")}>Remove</button>
                </li>
              ))}
            </ul>
          )}
          {games.length > 0 && (
            <button className="btn ghost small" disabled={busy || list === null} onClick={addNightlyRestarts}>
              Restart all game servers every night at 05:00
            </button>
          )}
        </div>
      </section>

      <section className="nightly page-card">
        <div className="nightly-head"><strong>Add a schedule</strong></div>
        <div className="nightly-body">
          <div className="schedule-form">
            <select className="select" value={form.action} onChange={(e) => setForm({ ...form, action: e.target.value as Schedule["action"] })}>
              <option value="restart">Restart</option>
              <option value="start">Start</option>
              <option value="stop">Stop</option>
            </select>
            <select className="select" value={form.service} onChange={(e) => setForm({ ...form, service: e.target.value })}>
              {services.map((s) => <option key={s.id} value={s.id}>{s.name}</option>)}
            </select>
            <span className="subtle">at</span>
            <input
              className="search time"
              type="time"
              value={`${pad(form.hour)}:${pad(form.minute)}`}
              onChange={(e) => {
                const [h, m] = e.target.value.split(":").map(Number);
                if (!isNaN(h) && !isNaN(m)) setForm({ ...form, hour: h, minute: m });
              }}
            />
          </div>
          <div className="day-picks">
            {ORDER.map((d) => (
              <button
                key={d}
                type="button"
                className={`chip-btn ${form.days.includes(d) ? "active" : ""}`}
                onClick={() => setForm({ ...form, days: form.days.includes(d) ? form.days.filter((x) => x !== d) : [...form.days, d] })}
              >
                {DAYS[d]}
              </button>
            ))}
            <span className="subtle small">{form.days.length === 0 ? "No days picked = every day" : daysText(form.days)}</span>
          </div>
          {form.action === "start" && GAMES.has(form.service) && (
            <p className="small fail-text">Scheduled starts don't check memory. Pair them with a stop of the other big game servers just before.</p>
          )}
          <button className="btn play" disabled={busy || !form.service || list === null} onClick={() => persist([...(list ?? []), form], `Added: ${ACTION_LABEL[form.action]} ${nameOf(form.service)} at ${pad(form.hour)}:${pad(form.minute)} ${daysText(form.days)}.`)}>
            {busy ? <><span className="spinner" /> Saving…</> : "Add schedule"}
          </button>
        </div>
      </section>
    </div>
  );
}
