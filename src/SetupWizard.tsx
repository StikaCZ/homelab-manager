import { useState } from "react";
import { api, errorText, inWeb, copyText } from "./api";
import type { AppKey, SetupCheck } from "./types";

interface Props {
  /** Pre-filled server (e.g. from current settings). */
  initialHost: string;
  onDone: () => void;
  /** Shown as a "Cancel" button when opened from Settings. */
  onCancel?: () => void;
}

/** The install command for the server's Linux ("ID ID_LIKE" from /etc/os-release). */
function installCmd(os: string, what: "docker" | "python"): string {
  const has = (...ids: string[]) => os.split(/\s+/).some((x) => ids.includes(x));
  if (has("arch", "manjaro", "endeavouros", "cachyos"))
    return what === "docker" ? "sudo pacman -S --needed docker docker-compose && sudo systemctl enable --now docker" : "sudo pacman -S --needed python";
  if (has("alpine"))
    return what === "docker" ? "sudo apk add docker docker-cli-compose && sudo rc-update add docker default && sudo service docker start" : "sudo apk add python3";
  if (has("opensuse", "suse", "opensuse-leap", "opensuse-tumbleweed", "sles"))
    return what === "docker" ? "sudo zypper install -y docker docker-compose && sudo systemctl enable --now docker" : "sudo zypper install -y python3";
  if (has("fedora", "rhel", "centos", "rocky", "almalinux"))
    return what === "docker" ? "curl -fsSL https://get.docker.com | sudo sh && sudo systemctl enable --now docker" : "sudo dnf install -y python3";
  // Debian, Ubuntu, Raspberry Pi OS, Mint and most others
  return what === "docker" ? "curl -fsSL https://get.docker.com | sudo sh" : "sudo apt install -y python3";
}

function Copyable({ text }: { text: string }) {
  const [copied, setCopied] = useState(false);
  return (
    <div className="copy-cmd">
      <code>{text}</code>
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
    </div>
  );
}

/** First-run setup: connect to a server, set up the key, check Docker and folders. */
export function SetupWizard({ initialHost, onDone, onCancel }: Props) {
  const [host, setHost] = useState(initialHost);
  const [useAppKey, setUseAppKey] = useState(true);
  const [key, setKey] = useState<AppKey | null>(null);
  const [check, setCheck] = useState<SetupCheck | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [lanIp, setLanIp] = useState("");
  const [tsIp, setTsIp] = useState("");

  const user = host.includes("@") ? host.split("@")[0] : check?.user || "you";
  const address = host.includes("@") ? host.split("@")[1] : host;

  async function makeKey() {
    setBusy("key");
    setError(null);
    try {
      setKey(await api.setupKey());
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(null);
    }
  }

  async function test() {
    setBusy("check");
    setError(null);
    try {
      const c = await api.setupCheck(host, useAppKey);
      setCheck(c);
      if (c.connected) {
        setLanIp((v) => v || c.lanIps[0] || (address.match(/^\d+\.\d+\.\d+\.\d+$/) ? address : ""));
        setTsIp((v) => v || c.tailscale || "");
      }
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(null);
    }
  }

  async function finish() {
    setBusy("save");
    setError(null);
    try {
      await api.setupSave(host, useAppKey, lanIp, tsIp, check?.home || "/home/" + user);
      onDone();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(null);
    }
  }

  const ready = !!check?.connected && check.docker && check.dockerAccess && check.homelabDir && !!lanIp;
  const sshUser = check?.user || user;

  return (
    <div className="setup">
      <div className="setup-card">
        <h1>Connect to your server</h1>
        <p className="subtle">Now let's connect to the server it runs on. It takes a couple of minutes, once.</p>
        {error && <div className="logs-error">{error}</div>}

        {/* ---- 1. Server ---- */}
        <section className="setup-step">
          <h3><span className="step-no">1</span> Your server</h3>
          <p className="small subtle">A Linux server (or PC) that's on your network and has SSH. Enter its user and address, or an alias from <code>~/.ssh/config</code>.</p>
          <input className="search wide" placeholder="user@192.168.1.50" value={host} onChange={(e) => { setHost(e.target.value); setCheck(null); }} />
        </section>

        {/* ---- 2. Key ---- */}
        <section className="setup-step">
          <h3><span className="step-no">2</span> How the app logs in</h3>
          <label className="choice">
            <input type="radio" checked={useAppKey} onChange={() => { setUseAppKey(true); setCheck(null); }} />
            <span>
              <strong>A key just for this app</strong> (recommended)
              <span className="subtle small">{inWeb ? "The app makes its own key and keeps it in its data folder. Only someone who can log in to this page or read that folder can use it." : "No passwords or unlocking, ever: works straight after you log in and from the app menu. Trade-off: anyone who uses this PC can reach the server, so lock your PC when you're away."}</span>
            </span>
          </label>
          {!inWeb && <label className="choice">
            <input type="radio" checked={!useAppKey} onChange={() => { setUseAppKey(false); setCheck(null); }} />
            <span>
              <strong>My existing SSH key</strong>
              <span className="subtle small">If <code>ssh {host || "user@server"}</code> already works in a terminal. If your key has a passphrase, you unlock it once after each login.</span>
            </span>
          </label>}
          {useAppKey && (
            <div className="step-body">
              {!key ? (
                <button className="btn" disabled={!!busy} onClick={makeKey}>{busy === "key" ? <span className="spinner" /> : "Create the app's key"}</button>
              ) : (
                <>
                  {inWeb ? (
                    <>
                      <p className="small">{key.created ? "Key created." : "Using the app's existing key."} Now let the server accept it: log in to the server as <strong>{host.split("@")[0] || "your user"}</strong> and run this once:</p>
                      <Copyable text={`mkdir -p ~/.ssh && echo '${key.publicKey}' >> ~/.ssh/authorized_keys && chmod 600 ~/.ssh/authorized_keys`} />
                    </>
                  ) : (
                    <>
                      <p className="small">{key.created ? "Key created." : "Using the app's existing key."} Now let the server accept it: run this once in a terminal and enter the server password when asked:</p>
                      <Copyable text={`ssh-copy-id -i ${key.path}.pub ${host || "user@server"}`} />
                    </>
                  )}
                </>
              )}
            </div>
          )}
        </section>

        {/* ---- 3. Check ---- */}
        <section className="setup-step">
          <h3><span className="step-no">3</span> Check the server</h3>
          <button className="btn play" disabled={!host.trim() || !!busy || (useAppKey && !key)} onClick={test}>
            {busy === "check" ? <><span className="spinner" /> Checking…</> : check ? "Check again" : "Connect & check"}
          </button>
          {check && (
            <ul className="checks">
              <li className={check.connected ? "ok" : "bad"}>
                {check.connected ? `Connected to ${check.hostname} as ${check.user}` : check.error}
              </li>
              {check.connected && (
                <>
                  <li className={check.docker ? "ok" : "bad"}>
                    {check.docker ? "Docker is installed" : "Docker isn't installed. On the server, run:"}
                    {!check.docker && <Copyable text={installCmd(check.os, "docker")} />}
                  </li>
                  {check.docker && (
                    <li className={check.dockerAccess ? "ok" : "bad"}>
                      {check.dockerAccess ? `${check.user} can use Docker` : `${check.user} isn't allowed to use Docker yet. On the server, run this, then log out and in again:`}
                      {!check.dockerAccess && <Copyable text={`sudo usermod -aG docker ${sshUser}`} />}
                    </li>
                  )}
                  <li className={check.python ? "ok" : "bad"}>
                    {check.python ? "Python is installed" : "Python 3 isn't installed (the app's helpers need it). On the server, run:"}
                    {!check.python && <Copyable text={installCmd(check.os, "python")} />}
                  </li>
                  <li className={check.homelabDir ? "ok" : "bad"}>
                    {check.homelabDir ? "/opt/homelab is ready" : "The folder for your servers doesn't exist yet. On the server, run:"}
                    {!check.homelabDir && <Copyable text={`sudo mkdir -p /opt/homelab/backups && sudo chown -R ${sshUser}: /opt/homelab`} />}
                  </li>
                </>
              )}
            </ul>
          )}
        </section>

        {/* ---- 4. Addresses ---- */}
        {check?.connected && (
          <section className="setup-step">
            <h3><span className="step-no">4</span> Addresses</h3>
            <p className="small subtle">Found automatically. Used for join addresses and links. You can change them later in Settings.</p>
            <div className="settings-grid">
              <label className="setting">
                <span className="setting-label">Home-network address</span>
                <input className="search" value={lanIp} onChange={(e) => setLanIp(e.target.value)} />
              </label>
              <label className="setting">
                <span className="setting-label">Tailscale address (optional)</span>
                <input className="search" value={tsIp} onChange={(e) => setTsIp(e.target.value)} placeholder="not using Tailscale" />
              </label>
            </div>
          </section>
        )}

        <div className="dialog-actions">
          {onCancel && <button className="btn ghost" onClick={onCancel} disabled={!!busy}>Cancel</button>}
          <button className="btn play" disabled={!ready || !!busy} onClick={finish} title={ready ? "" : "Finish the steps above first"}>
            {busy === "save" ? <span className="spinner" /> : "Finish setup →"}
          </button>
        </div>
      </div>
    </div>
  );
}
