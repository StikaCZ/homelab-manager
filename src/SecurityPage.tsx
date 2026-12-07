import { useEffect, useState, type ReactNode } from "react";
import { CheckCircle2, Globe, Info, ShieldCheck, XCircle, AlertTriangle } from "lucide-react";
import { api, cached, errorText, copyText, remember } from "./api";
import type { SecurityReport, Service } from "./types";

interface Props {
  services: Service[];
  sshHost: string;
  lanIp: string;
  onGo: (page: "backups" | "alerts") => void;
  onOpenPanel: (id: string, tab: "overview" | "settings") => void;
  onScore?: (score: number) => void;
}

type Fix =
  | { kind: "command"; cmd: string; note?: string }
  | { kind: "action"; action: string; target: string; label: string }
  | { kind: "go"; label: string; run: () => void };

interface Item {
  key: string;
  group: string;
  title: string;
  /** What to do, for the "Next:" line (defaults to the title). */
  todo?: string;
  ok: boolean;
  level: "bad" | "warn" | "info";
  weight: number;
  why: string;
  fix?: Fix;
}

function CopyCmd({ cmd }: { cmd: string }) {
  const [copied, setCopied] = useState(false);
  return (
    <div className="copy-cmd">
      <code>{cmd}</code>
      <button className="btn small ghost" onClick={async () => { await copyText(cmd).catch(() => {}); setCopied(true); setTimeout(() => setCopied(false), 1500); }}>
        {copied ? "Copied ✓" : "Copy"}
      </button>
    </div>
  );
}

/** Security: a checklist with a score, and a fix for each problem. */
export function SecurityPage({ services, sshHost, lanIp, onGo, onOpenPanel, onScore }: Props) {
  // The last result shows straight away; a fresh check runs behind it.
  const [r, setR] = useState<SecurityReport | null>(() => cached<SecurityReport>("homelab.securityReport"));
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [checking, setChecking] = useState(false);

  async function load() {
    setChecking(true);
    try {
      const fresh = await api.securityCheck();
      setR(fresh);
      remember("homelab.securityReport", fresh);
      setError(null);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setChecking(false);
    }
  }
  useEffect(() => { load(); }, []);

  if (!r) return error ? <div className="logs-error">{error}</div> : <p className="subtle"><span className="spinner" /> Checking your server…</p>;

  const nameOf = (id: string) => services.find((s) => s.id === id)?.name ?? id;
  const isPublic = (id: string) => r.tunnels.some((t) => t.id === id && t.state === "on");
  const ssh = (inner: string) => `ssh -t ${sshHost} '${inner}'`;
  const items: Item[] = [];
  const add = (i: Item) => items.push(i);

  for (const c of r.checks) {
    switch (c.id) {
      case "ssh_password":
        if (c.ok === null) break;
        add({ key: c.id, group: "Logging in to the server", title: "Password logins are off", todo: "turn off password logins", ok: c.ok, level: "bad", weight: 3,
          why: "With passwords on, anyone who reaches the server can keep guessing. Keys can't be guessed. The app already uses a key, so this won't lock it out.",
          fix: { kind: "command", cmd: ssh('printf "PasswordAuthentication no\\nKbdInteractiveAuthentication no\\nPermitRootLogin no\\n" | sudo tee /etc/ssh/sshd_config.d/00-homelab.conf >/dev/null && sudo sshd -t && sudo systemctl reload ssh && echo Done'),
            note: "Other devices that log in with the server password will need a key too (ssh-copy-id)." } });
        break;
      case "ssh_root":
        add({ key: c.id, group: "Logging in to the server", title: "Nobody can log in as root", todo: "stop root logins", ok: !!c.ok, level: "warn", weight: 2,
          why: "Root can do anything. Logging in as your own user and using sudo when needed is safer.",
          fix: { kind: "command", cmd: ssh('printf "PermitRootLogin no\\n" | sudo tee /etc/ssh/sshd_config.d/01-homelab-root.conf >/dev/null && sudo sshd -t && sudo systemctl reload ssh && echo Done') } });
        break;
      case "auto_updates":
        if (c.ok === null) break; // a Linux the app can't check updates on (Arch, Alpine…)
        add({ key: c.id, group: "Updates", title: "Security updates install by themselves", todo: "turn on automatic security updates", ok: !!c.ok, level: "warn", weight: 2,
          why: "Linux gets security fixes all the time. This installs them every day without you doing anything.",
          fix: { kind: "command", cmd: ssh(c.detail === "dnf"
            ? "(sudo dnf install -y dnf-automatic || sudo dnf install -y dnf5-plugin-automatic) && (sudo systemctl enable --now dnf-automatic-install.timer 2>/dev/null || sudo systemctl enable --now dnf5-automatic.timer) && echo Done"
            : "sudo apt-get install -y unattended-upgrades && echo unattended-upgrades unattended-upgrades/enable_auto_updates boolean true | sudo debconf-set-selections && sudo dpkg-reconfigure -f noninteractive unattended-upgrades && echo Done") } });
        break;
      case "pending_updates":
        if (c.ok === null) break;
        add({ key: c.id, group: "Updates", title: c.ok ? "No security updates waiting" : `${c.detail} security update${c.detail === "1" ? "" : "s"} waiting`, todo: "install the waiting security updates", ok: !!c.ok, level: "warn", weight: 1,
          why: "These fix known problems. Installing takes a minute or two; game servers keep running.",
          fix: { kind: "command", cmd: ssh(r.checks.find((x) => x.id === "auto_updates")?.detail === "dnf" ? "sudo dnf upgrade -y --security && echo Done" : "sudo apt-get update && sudo apt-get upgrade -y && echo Done") } });
        break;
      case "mc_online_mode":
        add({ key: `${c.id}-${c.target}`, group: "Game servers", title: `${nameOf(c.target!)}: only real Minecraft accounts can join`, todo: `turn on online mode for ${nameOf(c.target!)}`, ok: !!c.ok, level: "bad", weight: 3,
          why: "With online mode off, anyone can join pretending to be anyone, including you (with your op rights).",
          fix: { kind: "action", action: "mc_online_mode", target: c.target!, label: "Turn online mode on" } });
        break;
      case "mc_whitelist": {
        const pub = isPublic(c.target!);
        add({ key: `${c.id}-${c.target}`, group: "Game servers",
          title: pub ? `${nameOf(c.target!)}: whitelist on (it's public)` : `${nameOf(c.target!)}: whitelist`, todo: `turn on the whitelist for ${nameOf(c.target!)}`,
          ok: !!c.ok || !pub, level: pub ? "bad" : "info", weight: pub ? 3 : 0,
          why: pub
            ? "It's reachable from the internet, so strangers can find and join it. With the whitelist on, only people you've added can."
            : c.ok ? "Only people you've added can join." : "Off, but the server is only reachable at home or over Tailscale, so that's fine. Turn it on before making it public.",
          fix: c.ok ? undefined : { kind: "action", action: "mc_whitelist", target: c.target!, label: "Turn whitelist on (keeps everyone who's played)" } });
        break;
      }
      case "tm_password": {
        const pub = isPublic("terraria");
        add({ key: c.id, group: "Game servers", title: pub ? "Terraria has a password (it's public)" : "Terraria password", todo: "give Terraria a password", ok: !!c.ok || !pub, level: pub ? "warn" : "info", weight: pub ? 2 : 0,
          why: pub ? "Anyone with the address can join and grief your world. A password keeps it to friends." : "No password, but it's only reachable at home or over Tailscale.",
          fix: c.ok ? undefined : { kind: "go", label: "Set a password (World tab)", run: () => onOpenPanel("terraria", "settings") } });
        break;
      }
      case "docker_risky":
        add({ key: c.id, group: "Apps", title: "No container has full control of the server", todo: "check the containers with full control", ok: !!c.ok, level: "warn", weight: 2,
          why: c.ok ? "None of your containers can take over the server." : `${c.detail}. If one of these were hacked, the attacker would control the whole server. Fine if you trust the app; otherwise remove it.` });
        break;
      case "vw_signups":
        add({ key: c.id, group: "Apps", title: "Vaultwarden: sign-ups are closed", todo: "close Vaultwarden sign-ups", ok: !!c.ok, level: "warn", weight: 2,
          why: "Once your account exists, nobody else needs to be able to make one on your password server.",
          fix: { kind: "action", action: "vw_signups", target: "vaultwarden", label: "Close sign-ups" } });
        break;
      case "nightly":
        add({ key: c.id, group: "Safety net", title: "Nightly backups are on", todo: "turn on nightly backups", ok: !!c.ok, level: "warn", weight: 1,
          why: "If something does go wrong (a bad mod, a hack, a dying disk), a backup gets you back.",
          fix: { kind: "go", label: "Set up backups", run: () => onGo("backups") } });
        break;
      case "alerts":
        add({ key: c.id, group: "Safety net", title: "Phone alerts are on", todo: "turn on phone alerts", ok: !!c.ok, level: "info", weight: 1,
          why: "So you hear about crashes, a full disk or cheat warnings straight away.",
          fix: { kind: "go", label: "Set up alerts", run: () => onGo("alerts") } });
        break;
    }
  }
  if (r.jellyfinNoPassword) {
    const n = r.jellyfinNoPassword;
    add({ key: "jf", group: "Apps", title: n.length ? `Jellyfin: ${n.join(", ")} ${n.length === 1 ? "has" : "have"} no password` : "Every Jellyfin user has a password", todo: "give every Jellyfin user a password", ok: n.length === 0, level: "warn", weight: 2,
      why: "Anyone on your network (or Tailscale) could sign in as that user, including an admin.",
      fix: n.length ? { kind: "go", label: "Open Jellyfin users", run: () => api.openUrl(`http://${lanIp}:8096/web/#/dashboard/users`) } : undefined });
  }

  const scored = items.filter((i) => i.weight > 0);
  const total = scored.reduce((t, i) => t + i.weight, 0);
  const got = scored.filter((i) => i.ok).reduce((t, i) => t + i.weight, 0);
  const score = total ? Math.round((got / total) * 10) : 10;
  if (localStorage.getItem("homelab.securityScore") !== String(score)) {
    localStorage.setItem("homelab.securityScore", String(score));
    setTimeout(() => onScore?.(score), 0);
  }
  const todo = items.filter((i) => !i.ok).sort((a, b) => b.weight - a.weight);
  const groups = [...new Set(items.map((i) => i.group))];

  async function runFix(f: Extract<Fix, { kind: "action" }>, key: string) {
    setBusy(key); setError(null); setNotice(null);
    try { setNotice(await api.securityFix(f.action, f.target)); await load(); }
    catch (e) { setError(errorText(e)); } finally { setBusy(null); }
  }

  const fixUi = (i: Item): ReactNode => {
    if (i.ok || !i.fix) return null;
    const f = i.fix;
    if (f.kind === "command") return (
      <div className="sec-fix">
        <span className="small subtle">Run this in a terminal (it asks for your server password once, for sudo):</span>
        <CopyCmd cmd={f.cmd} />
        {f.note && <span className="small subtle">{f.note}</span>}
      </div>
    );
    if (f.kind === "action") return <button className="btn small play" disabled={!!busy} onClick={() => runFix(f, i.key)}>{busy === i.key ? <span className="spinner" /> : f.label}</button>;
    return <button className="btn small" onClick={f.run}>{f.label}</button>;
  };

  return (
    <div className="security">
      {error && <div className="logs-error">{error}</div>}
      {notice && !error && <div className="notice" onClick={() => setNotice(null)}>✓ {notice}</div>}

      <section className={`sec-score ${score >= 8 ? "good" : score >= 5 ? "ok" : "low"}`}>
        <div className="sec-ring"><ShieldCheck size={22} /><strong>{score}</strong><span>/10</span></div>
        <div>
          <h3>{score >= 9 ? "Nicely locked down" : score >= 7 ? "In good shape" : score >= 5 ? "A few things to fix" : "Needs some attention"}</h3>
          <p className="subtle small">
            {todo.length === 0 ? "Nothing left to fix." : `Next: ${todo[0].todo ?? todo[0].title}${todo.length > 1 ? `, then ${todo.length - 1} more below` : ""}.`}
          </p>
        </div>
        <button className="btn small ghost push-right" disabled={checking} onClick={load}>{checking ? <span className="spinner" /> : "Check again"}</button>
      </section>

      <section className="nightly page-card">
        <div className="nightly-head"><Globe size={15} /> <strong>Reachable from the internet</strong></div>
        <div className="nightly-body">
          {r.tunnels.filter((t) => t.state === "on").length === 0 ? (
            <p className="small subtle">Nothing. Your servers are only reachable at home and over Tailscale. ("Make it public" on a game changes that.)</p>
          ) : (
            <ul className="sec-public">
              {r.tunnels.filter((t) => t.state === "on").map((t) => (
                <li key={t.id}>
                  <strong>{nameOf(t.id)}</strong> <code>{t.address}</code>
                  <button className="btn small ghost" onClick={() => onOpenPanel(t.id, "overview")}>Manage</button>
                </li>
              ))}
            </ul>
          )}
          <p className="small subtle">Your router keeps everything else closed. The server's web apps (Jellyfin, n8n…) can't be reached from outside unless you set that up yourself.</p>
        </div>
      </section>

      {groups.map((g) => (
        <section key={g} className="nightly page-card">
          <div className="nightly-head"><strong>{g}</strong></div>
          <ul className="sec-list">
            {items.filter((i) => i.group === g).map((i) => (
              <li key={i.key} className={i.ok ? "ok" : i.level}>
                {i.ok ? <CheckCircle2 size={17} /> : i.level === "bad" ? <XCircle size={17} /> : i.level === "warn" ? <AlertTriangle size={17} /> : <Info size={17} />}
                <div className="sec-body">
                  <strong>{i.title}</strong>
                  <span className="small subtle">{i.why}</span>
                  {fixUi(i)}
                </div>
              </li>
            ))}
          </ul>
        </section>
      ))}
    </div>
  );
}
