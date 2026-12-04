import { createContext, useCallback, useContext, useEffect, useState, type ReactNode } from "react";
import { api, errorText } from "./api";
import type { BlockedIp } from "./types";

interface Ctx {
  list: BlockedIp[] | null;
  blocked: (ip: string) => boolean;
  block: (ip: string, note: string) => Promise<void>;
  unblock: (ip: string) => Promise<void>;
  busy: string | null;
  message: { text: string; ok: boolean } | null;
}

const BlockCtx = createContext<Ctx | null>(null);

/** Shares the blocked-IP list between the Players tab's sections. */
export function BlockedIpsProvider({ children }: { children: ReactNode }) {
  const [list, setList] = useState<BlockedIp[] | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [message, setMessage] = useState<Ctx["message"]>(null);

  const load = useCallback(async () => {
    try {
      setList(await api.ipbanList());
    } catch (e) {
      setMessage({ text: errorText(e), ok: false });
    }
  }, []);
  useEffect(() => {
    load();
  }, [load]);

  const run = async (ip: string, work: () => Promise<string>) => {
    setBusy(ip);
    setMessage(null);
    try {
      setMessage({ text: await work(), ok: true });
    } catch (e) {
      setMessage({ text: errorText(e), ok: false });
    } finally {
      setBusy(null);
      load();
    }
  };

  const value: Ctx = {
    list,
    blocked: (ip) => !!list?.some((b) => b.ip === ip),
    block: (ip, note) => run(ip, () => api.ipbanAdd(ip, note)),
    unblock: (ip) => run(ip, () => api.ipbanRemove(ip)),
    busy,
    message,
  };
  return <BlockCtx.Provider value={value}>{children}</BlockCtx.Provider>;
}

const isPublicV4 = (ip: string | null | undefined) =>
  !!ip && /^\d{1,3}(\.\d{1,3}){3}$/.test(ip) && !/^100\.(6[4-9]|[7-9]\d|1[01]\d|12[0-7])\./.test(ip);

/** Home-network (private) addresses: blocking these can cut off your own devices. */
const isHome = (ip: string) => /^(10\.|192\.168\.|172\.(1[6-9]|2\d|3[01])\.)/.test(ip);

/** Small "Block IP" button for a player's address (two clicks). */
export function BlockIpButton({ ip, note }: { ip: string | null | undefined; note: string }) {
  const c = useContext(BlockCtx);
  const [asking, setAsking] = useState(false);
  useEffect(() => {
    if (!asking) return;
    const t = setTimeout(() => setAsking(false), 4000);
    return () => clearTimeout(t);
  }, [asking]);
  if (!c || !ip || !isPublicV4(ip)) return null;
  if (c.blocked(ip)) return <span className="chip blocked-chip" title="This IP is blocked">blocked</span>;
  return (
    <button
      className={`btn small ${asking ? "danger" : "ghost"} danger-text`}
      disabled={!!c.busy}
      title={`Block ${ip} from all your servers`}
      onClick={(e) => {
        e.stopPropagation();
        if (asking) {
          setAsking(false);
          c.block(ip, note);
        } else setAsking(true);
      }}
    >
      {c.busy === ip ? <span className="spinner" /> : asking ? (isHome(ip) ? `Block ${ip}? It's on your home network` : `Block ${ip}?`) : "Block IP"}
    </button>
  );
}

/** The Blocked IPs section: list, unblock, and block any address by hand. */
export function BlockedIpsSection() {
  const c = useContext(BlockCtx);
  const [ip, setIp] = useState("");
  const [note, setNote] = useState("");
  if (!c) return null;
  return (
    <section className="blocked-ips">
      <h3 className="maint-heading">Blocked IPs <span className="subtle">({c.list?.length ?? 0}) · apply to all your servers</span></h3>
      {c.message && <div className={c.message.ok ? "notice" : "logs-error"}>{c.message.ok ? "✓ " : ""}{c.message.text}</div>}
      {c.list && c.list.length === 0 && <p className="subtle small">Nobody's blocked.</p>}
      {c.list && c.list.length > 0 && (
        <ul className="mod-list">
          {c.list.map((b) => (
            <li key={b.ip} className="mod-row off">
              <div className="mod-name">
                <strong className="mono">{b.ip}</strong>
                <span className="subtle small">{b.note || "no note"}{b.date ? ` · since ${b.date}` : ""}</span>
              </div>
              <button className="btn small ghost" disabled={!!c.busy} onClick={() => c.unblock(b.ip)}>
                {c.busy === b.ip ? <span className="spinner" /> : "Unblock"}
              </button>
            </li>
          ))}
        </ul>
      )}
      <form
        className="install-row"
        onSubmit={(e) => {
          e.preventDefault();
          if (ip.trim()) c.block(ip.trim(), note.trim()).then(() => { setIp(""); setNote(""); });
        }}
      >
        <input className="search" placeholder="IP address, e.g. 85.12.4.9" value={ip} onChange={(e) => setIp(e.target.value)} />
        <input className="search" placeholder="Note (optional)" value={note} onChange={(e) => setNote(e.target.value)} />
        <button className="btn danger" type="submit" disabled={!ip.trim() || !!c.busy}>Block</button>
      </form>
      <p className="small subtle">
        Blocked at the server's firewall, so it works for every game and app and stays after a reboot. Players who join through Tailscale can't be
        blocked by IP: remove them from your tailnet instead.
      </p>
    </section>
  );
}
