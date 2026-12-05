import { useEffect, useState, type FormEvent, type ReactNode } from "react";
import { LOGGED_OUT } from "./api";
import { BrandMark } from "./brand";

type Auth = { hasPassword: boolean; loggedIn: boolean };

/** Web version only: choose a password on the first visit, then log in. */
export function WebLogin({ children }: { children: ReactNode }) {
  const [auth, setAuth] = useState<Auth | null>(null);
  const [password, setPassword] = useState("");
  const [repeat, setRepeat] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const load = () =>
    fetch("/api/auth", { credentials: "same-origin" })
      .then((r) => r.json())
      .then(setAuth)
      .catch(() => setError("Can't reach the app. Is the container running?"));

  useEffect(() => {
    load();
    const out = () => setAuth((a) => (a ? { ...a, loggedIn: false } : a));
    window.addEventListener(LOGGED_OUT, out);
    return () => window.removeEventListener(LOGGED_OUT, out);
  }, []);

  if (auth?.loggedIn) return <>{children}</>;

  const first = auth ? !auth.hasPassword : false;

  async function submit(e: FormEvent) {
    e.preventDefault();
    setError(null);
    if (first && password !== repeat) return setError("The two passwords don't match.");
    setBusy(true);
    try {
      const r = await fetch(first ? "/api/auth/setup" : "/api/auth/login", {
        method: "POST",
        credentials: "same-origin",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ password }),
      });
      const data = await r.json().catch(() => ({}));
      if (!r.ok) throw new Error(data.error ?? `The server answered ${r.status}.`);
      setPassword("");
      setRepeat("");
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="setup welcome">
      <form className="setup-card web-login" onSubmit={submit}>
        <div className="welcome-step center">
          <BrandMark icon="server" color="blue" size={34} />
          <h1>{first ? "Choose a password" : "Log in"}</h1>
          <p className="subtle small">
            {first
              ? "This page controls your server, so it needs a password. Pick one only you know (at least 8 characters)."
              : "Enter the password for this homelab."}
          </p>
        </div>
        {auth && (
          <div className="welcome-step">
            <input className="search wide" type="password" autoFocus autoComplete={first ? "new-password" : "current-password"} placeholder="Password" value={password} onChange={(e) => setPassword(e.target.value)} />
            {first && <input className="search wide" type="password" autoComplete="new-password" placeholder="Password again" value={repeat} onChange={(e) => setRepeat(e.target.value)} />}
            {error && <p className="logs-error small">{error}</p>}
            <button className="btn play" type="submit" disabled={busy || !password}>
              {busy ? <span className="spinner" /> : first ? "Save and continue" : "Log in"}
            </button>
          </div>
        )}
        {!auth && error && <p className="logs-error small">{error}</p>}
      </form>
    </div>
  );
}
