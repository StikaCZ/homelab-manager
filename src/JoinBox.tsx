import { useEffect, useState } from "react";
import { Globe, Router } from "lucide-react";
import { api, errorText, copyText } from "./api";
import { addresses } from "./appSettings";
import type { PublicStatus, RouterStatus, Service } from "./types";

interface JoinInfo {
  /** Port on the home network. */
  lan: number;
  /** Port over Tailscale, if different. */
  tailscale?: number;
  /** In-game steps; {addr} is replaced with the address. */
  how: string;
  /** The port a tunnel (e.g. playit.gg) should point at, with protocol. */
  tunnel: string;
}

/** Join details for the game servers we know. */
/** The LAN port players use for a game (the Mods tab puts it in the players' modpack). */
export const joinLanPort = (id: string): number | undefined => JOIN[id]?.lan;

const JOIN: Record<string, JoinInfo> = {
  minecraft: { lan: 25567, tailscale: 25566, how: "Minecraft (NeoForge 1.21.1, same mods) → Multiplayer → Add Server → {addr}", tunnel: "Minecraft Java, local port 25567" },
  terraria: { lan: 7777, how: "tModLoader → Multiplayer → Join via IP → {addr} (same tModLoader version and mods are synced for you)", tunnel: "Terraria, local port 7777" },
  rust: { lan: 28015, how: "Rust → press F1 → type: client.connect {addr}", tunnel: "UDP, local port 28015" },
  valheim: { lan: 2456, how: "Valheim → Join game → Add server → {addr}", tunnel: "UDP, local ports 2456-2457" },
  palworld: { lan: 8211, how: "Palworld → Join Multiplayer Game → enter {addr} at the bottom → Connect", tunnel: "UDP, local port 8211" },
  factorio: { lan: 34197, how: "Factorio → Multiplayer → Connect to address → {addr}", tunnel: "UDP, local port 34197" },
  paper: { lan: 25565, how: "Minecraft (latest) → Multiplayer → Add Server → {addr}", tunnel: "Minecraft Java, local port 25565" },
  bedrock: { lan: 19132, how: "Minecraft Bedrock → Play → Servers → Add Server → {addr}", tunnel: "Minecraft Bedrock, local port 19132" },
  satisfactory: { lan: 7778, how: "Satisfactory → Server Manager → Add Server → {addr}", tunnel: "UDP + TCP, local port 7778" },
  zomboid: { lan: 16261, how: "Project Zomboid → Join → add {addr}", tunnel: "UDP, local ports 16261-16262" },
  enshrouded: { lan: 15636, how: "Enshrouded → Play → Join → search for the server name", tunnel: "UDP, local ports 15636-15637" },
  vrising: { lan: 9876, how: "V Rising → Online Play → Direct Connect → {addr}", tunnel: "UDP, local ports 9876-9877" },
  sevendays: { lan: 26900, how: "7 Days to Die → Join a Game → Connect to IP → {addr}", tunnel: "TCP + UDP, local port 26900" },
  cs2: { lan: 27015, how: "CS2 → console (~) → connect {addr}", tunnel: "UDP + TCP, local port 27015" },
  modpack: { lan: 25568, how: "Install the same modpack (Modrinth App or Prism) → Multiplayer → Add Server → {addr}", tunnel: "Minecraft Java, local port 25568" },
};

export const hasJoinInfo = (id: string) => id in JOIN;

/** Best address to show friends (public one if set, else home network) + in-game steps. */
export function joinDefaults(id: string): { address: string; how: string } | null {
  const j = JOIN[id];
  if (!j) return null;
  const pub = localStorage.getItem("homelab.publicAddress." + id);
  const address = pub || `${addresses().lanIp}:${j.lan}`;
  return { address, how: j.how.replace("{addr}", address) };
}

const STORAGE = "homelab.publicAddress.";

/** Overview tab: addresses to join this game, with copy buttons. */
export function JoinBox({ service }: { service: Service }) {
  const j = JOIN[service.id];
  const [pub, setPub] = useState(() => localStorage.getItem(STORAGE + service.id) ?? "");
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState(pub);
  const [tunnel, setTunnel] = useState<PublicStatus | null>(null);
  const [working, setWorking] = useState<"on" | "off" | null>(null);
  const [tunnelError, setTunnelError] = useState<string | null>(null);
  const [confirmOff, setConfirmOff] = useState(false);

  const savePub = (v: string) => {
    v ? localStorage.setItem(STORAGE + service.id, v) : localStorage.removeItem(STORAGE + service.id);
    setPub(v);
  };
  const apply = (t: PublicStatus) => {
    setTunnel(t);
    if (t.state === "on" && t.address) savePub(t.address);
  };

  useEffect(() => {
    if (!j) return;
    api.publicStatus(service.id).then(apply).catch(() => setTunnel({ state: "unsupported" }));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [service.id]);
  useEffect(() => {
    if (!confirmOff) return;
    const t = setTimeout(() => setConfirmOff(false), 4000);
    return () => clearTimeout(t);
  }, [confirmOff]);

  async function setPublic(on: boolean) {
    setWorking(on ? "on" : "off");
    setTunnelError(null);
    setConfirmOff(false);
    try {
      const t = await api.publicSet(service.id, on);
      apply(t);
      if (!on && pub === tunnel?.address) savePub("");
    } catch (e) {
      setTunnelError(errorText(e));
    } finally {
      setWorking(null);
    }
  }

  if (!j) return null;
  const { lanIp, tailscaleIp } = addresses();
  const lan = `${lanIp}:${j.lan}`;
  const ts = tailscaleIp ? `${tailscaleIp}:${j.tailscale ?? j.lan}` : null;

  return (
    <section className="join-box">
      <h4>How to join</h4>
      <p className="small subtle">{j.how.replace("{addr}", "the address below")}</p>
      <JoinRow label="At home" hint="Same Wi-Fi / network as the server" addr={lan} />
      {ts && <JoinRow label="Tailscale" hint="Friends you've shared the server with in Tailscale" addr={ts} />}
      {tunnel?.state === "on" && tunnel.address && !editing ? (
        <div className="join-row">
          <span className="join-label" title="Anyone on the internet, through playit.gg">Internet</span>
          <code className="join-addr">{tunnel.address}</code>
          <CopyButton text={tunnel.address} />
          <button className={`btn small ${confirmOff ? "danger" : "ghost"}`} disabled={!!working} onClick={() => (confirmOff ? setPublic(false) : setConfirmOff(true))}>
            {working === "off" ? <span className="spinner" /> : confirmOff ? "Really make private?" : "Make private"}
          </button>
        </div>
      ) : (tunnel?.state === "off" || tunnel?.state === "pending" || tunnel?.state === "problem") && !pub && !editing ? (
        <div className="join-row muted">
          <span className="join-label">Internet</span>
          <span className="small subtle">
            {tunnel.state === "pending"
              ? "playit.gg is still setting up the address. Check again in a minute."
              : tunnel.state === "problem"
                ? `playit.gg couldn't open the tunnel${tunnel.detail ? `: ${tunnel.detail}` : "."}`
                : "Let friends without Tailscale join, with a free playit.gg address. No router setup."}
          </span>
          <button className="btn small play" disabled={!!working} onClick={() => setPublic(true)}>
            {working === "on" ? <><span className="spinner" /> Setting up…</> : tunnel.state === "off" ? <><Globe size={14} /> Make it public</> : "Check again"}
          </button>
        </div>
      ) : pub && !editing ? (
        <JoinRow label="Internet" hint="Anyone, via your public address" addr={pub} onEdit={() => { setDraft(pub); setEditing(true); }} />
      ) : editing ? (
        <div className="join-row">
          <span className="join-label">Internet</span>
          <input className="search" value={draft} placeholder="e.g. something.joinmc.link or 147.185.221.1:12345" onChange={(e) => setDraft(e.target.value)} />
          <button
            className="btn small play"
            onClick={() => {
              savePub(draft.trim());
              setEditing(false);
            }}
          >
            Save
          </button>
          <button className="btn small ghost" onClick={() => setEditing(false)}>Cancel</button>
        </div>
      ) : (
        <div className="join-row muted">
          <span className="join-label">Internet</span>
          <span className="small subtle">
            {tunnel?.state === "no-agent" ? (
              <>For friends without Tailscale: add <strong>playit.gg tunnel</strong> from <em>Add server</em> (free), then come back here for a one-click public address.</>
            ) : (
              <>For friends without Tailscale: make a playit.gg tunnel for <strong>{j.tunnel}</strong>, then</>
            )}
          </span>
          <button className="btn small ghost" onClick={() => { setDraft(""); setEditing(true); }}>Add address by hand</button>
        </div>
      )}
      {tunnelError && <p className="small fail-text join-error">Make it public (playit.gg): {tunnelError}</p>}
      <RouterRow id={service.id} lanIp={lanIp} />
    </section>
  );
}

/** "Your IP": forward this game's ports on the home router automatically (UPnP). */
function RouterRow({ id, lanIp }: { id: string; lanIp: string }) {
  const [st, setSt] = useState<RouterStatus | null>(null);
  const [working, setWorking] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [confirmClose, setConfirmClose] = useState(false);
  const j = JOIN[id];

  useEffect(() => {
    api.routerStatus(id).then(setSt).catch(() => setSt({ state: "unsupported" }));
  }, [id]);
  useEffect(() => {
    if (!confirmClose) return;
    const t = setTimeout(() => setConfirmClose(false), 4000);
    return () => clearTimeout(t);
  }, [confirmClose]);

  async function set(on: boolean) {
    setWorking(true);
    setError(null);
    setConfirmClose(false);
    try {
      setSt(await api.routerSet(id, on));
    } catch (e) {
      setError(errorText(e));
    } finally {
      setWorking(false);
    }
  }

  if (!st || st.state === "unsupported" || !j) return null;
  return (
    <>
      {error && <p className="small fail-text">{error}</p>}
      {st.state === "on" && st.address ? (
        <div className="join-row">
          <span className="join-label" title="Your home's public IP, forwarded on your router">Your IP</span>
          <code className="join-addr">{st.address}</code>
          <CopyButton text={st.address} />
          <button className={`btn small ${confirmClose ? "danger" : "ghost"}`} disabled={working} onClick={() => (confirmClose ? set(false) : setConfirmClose(true))}>
            {working ? <span className="spinner" /> : confirmClose ? "Really close it?" : "Close on router"}
          </button>
        </div>
      ) : (
        <div className="join-row muted">
          <span className="join-label">Your IP</span>
          <span className="small subtle">
            {st.state === "no-upnp" ? (
              <>Your router didn't answer. Turn on <strong>UPnP</strong> in its settings (Virgin Media: 192.168.0.1 → Advanced settings → Security → UPnP), then try again. Or forward port <strong>{j.lan}</strong> to {lanIp} by hand.</>
            ) : st.state === "refused" ? (
              <>Your router said no{st.detail ? ` (${st.detail})` : ""}. Check UPnP is on in its settings, or forward the port to {lanIp} by hand.</>
            ) : (
              <>Friends join with your home's IP: the app opens the port on your router for you (UPnP). Fastest for them, but they'll see your home IP.</>
            )}
          </span>
          <button className="btn small ghost" disabled={working} onClick={() => set(true)}>
            {working ? <><span className="spinner" /> Asking the router…</> : st.state === "off" ? <><Router size={14} /> Open on my router</> : "Try again"}
          </button>
        </div>
      )}
      {st.state === "on" && st.behindCgnat && (
        <p className="small warn-text">Your router itself is behind your internet provider's shared address, so this address won't work from outside. Use Make it public (playit.gg) instead.</p>
      )}
    </>
  );
}

function CopyButton({ text }: { text: string }) {
  const [copied, setCopied] = useState(false);
  return (
    <button
      className="btn small ghost"
      onClick={async () => {
        await copyText(text).catch(() => {});
        setCopied(true);
        setTimeout(() => setCopied(false), 1500);
      }}
    >
      {copied ? "Copied ✓" : "Copy"}
    </button>
  );
}

function JoinRow({ label, hint, addr, onEdit }: { label: string; hint: string; addr: string; onEdit?: () => void }) {
  return (
    <div className="join-row">
      <span className="join-label" title={hint}>{label}</span>
      <code className="join-addr">{addr}</code>
      <CopyButton text={addr} />
      {onEdit && <button className="btn small ghost" onClick={onEdit}>Change</button>}
    </div>
  );
}
