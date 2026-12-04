import { useState } from "react";
import { Archive, Bell, Clapperboard, Globe, Plus, Server } from "lucide-react";
import { BrandMark, COLORS, DEFAULT_NAME, ICONS, ThemePicker, applyColor, applyTheme } from "./brand";
import { api, errorText } from "./api";

interface Props {
  initial: { name: string; icon: string; color: string; theme: string };
  onDone: (b: { name: string; icon: string; color: string; theme: string }) => void;
}

const TOUR = [
  { icon: <Server size={22} />, title: "Your servers at a glance", text: "Every game server and app on one page. Start, stop and restart with one click; the strip at the top tells you if anything needs a look." },
  { icon: <Plus size={22} />, title: "Add a server in a minute", text: "Pick a game (Valheim, Palworld, Satisfactory…) or an app, answer a couple of questions, done. Or paste your own compose file." },
  { icon: <Globe size={22} />, title: "Friends can join", text: "Each game shows how to join at home, over Tailscale, or from anywhere with one click on “Make it public”. Player history shows who played and for how long." },
  { icon: <Archive size={22} />, title: "Backups happen by themselves", text: "Turn on nightly backups once. Every update makes one first, and you can restore any of them in two clicks." },
  { icon: <Bell size={22} />, title: "Know what's going on", text: "Your phone pings when something crashes, the disk fills up, or someone joins a game." },
  { icon: <Clapperboard size={22} />, title: "Films & shows", text: "Drop videos onto Jellyfin's card: they're named and filed so the posters come up right." },
];

/** First start: welcome, name & icon, and a short tour. */
export function Welcome({ initial, onDone }: Props) {
  const [step, setStep] = useState(0);
  const [name, setName] = useState(initial.name);
  const [icon, setIcon] = useState(initial.icon || "server");
  const [color, setColor] = useState(initial.color || "blue");
  const [theme, setTheme] = useState(initial.theme || "midnight");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const shown = name.trim() || DEFAULT_NAME;

  async function finish() {
    setSaving(true);
    setError(null);
    try {
      await api.brandSet(shown, icon, color, theme);
      onDone({ name: shown, icon, color, theme });
    } catch (e) {
      setError(errorText(e));
      setSaving(false);
    }
  }

  const pickColor = (c: string) => {
    setColor(c);
    applyColor(c);
  };

  return (
    <div className="setup welcome">
      <div className="setup-card">
        <div className="welcome-dots">
          {[0, 1, 2].map((i) => <span key={i} className={i === step ? "on" : i < step ? "done" : ""} />)}
        </div>

        {step === 0 && (
          <div className="welcome-step center">
            <BrandMark icon={icon} color={color} size={34} />
            <h1>Welcome!</h1>
            <p className="subtle">This app runs your home server for you: game servers, Jellyfin, backups and more, without the terminal.</p>
            <p className="subtle small">First, let's make it yours. It takes about a minute.</p>
            <button className="btn play big" onClick={() => setStep(1)}>Let's go →</button>
          </div>
        )}

        {step === 1 && (
          <div className="welcome-step">
            <h2>What should we call it?</h2>
            <p className="subtle small">Shown at the top of the app, in the window title and on your players' status page.</p>
            <input
              className="search wide welcome-name"
              autoFocus
              maxLength={32}
              value={name}
              placeholder={`e.g. Sam's Server, The Bunker, ${DEFAULT_NAME}`}
              onChange={(e) => setName(e.target.value)}
              onKeyDown={(e) => e.key === "Enter" && setStep(2)}
            />

            <h4 className="welcome-label">Icon</h4>
            <div className="icon-grid">
              {Object.entries(ICONS).map(([k, Icon]) => (
                <button key={k} className={`icon-pick ${icon === k ? "active" : ""}`} onClick={() => setIcon(k)} title={k} aria-label={k}>
                  <Icon size={20} />
                </button>
              ))}
            </div>

            <h4 className="welcome-label">Colour</h4>
            <div className="color-row">
              {Object.entries(COLORS).map(([k, c]) => (
                <button key={k} className={`color-pick ${color === k ? "active" : ""}`} style={{ background: c }} onClick={() => pickColor(k)} title={k} aria-label={k} />
              ))}
            </div>

            <h4 className="welcome-label">Design</h4>
            <ThemePicker value={theme} color={color} onPick={(k) => { setTheme(k); applyTheme(k); }} />

            <div className="brand-preview">
              <span className="subtle small">Preview</span>
              <div className="brand"><BrandMark icon={icon} color={color} /><span>{shown}</span></div>
            </div>

            <div className="dialog-actions">
              <button className="btn ghost" onClick={() => setStep(0)}>Back</button>
              <button className="btn play" onClick={() => setStep(2)}>Next →</button>
            </div>
          </div>
        )}

        {step === 2 && (
          <div className="welcome-step">
            <h2>Here's what {shown} can do</h2>
            <div className="tour">
              {TOUR.map((t) => (
                <div key={t.title} className="tour-card">
                  <span className="tour-icon">{t.icon}</span>
                  <div>
                    <strong>{t.title}</strong>
                    <span className="subtle small">{t.text}</span>
                  </div>
                </div>
              ))}
            </div>
            {error && <div className="logs-error">{error}</div>}
            <div className="dialog-actions">
              <button className="btn ghost" onClick={() => setStep(1)} disabled={saving}>Back</button>
              <button className="btn play" onClick={finish} disabled={saving}>{saving ? <span className="spinner" /> : "Start using it →"}</button>
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
