import { Anchor, Bird, Castle, Cat, Cloud, Crown, Dog, Flame, Gamepad2, Ghost, House, Moon, Mountain, Rocket, Server, Shield, TreePine, Zap, type LucideIcon } from "lucide-react";

/** Icons you can pick for your homelab. Keys are what's saved in settings. */
export const ICONS: Record<string, LucideIcon> = {
  server: Server, house: House, castle: Castle, rocket: Rocket, gamepad: Gamepad2, mountain: Mountain,
  flame: Flame, tree: TreePine, ghost: Ghost, cat: Cat, dog: Dog, zap: Zap,
  shield: Shield, cloud: Cloud, moon: Moon, crown: Crown, bird: Bird, anchor: Anchor,
};

/** Accent colours you can pick. */
export const COLORS: Record<string, string> = {
  blue: "#4c8dff", green: "#3fb950", purple: "#a371f7", pink: "#db61a2",
  orange: "#f0883e", yellow: "#d4a72c", red: "#e5534b", teal: "#2ec4b6",
};

export const DEFAULT_NAME = "My homelab";

/** Apply the chosen colour to the whole app (buttons, links, highlights). */
export function applyColor(key: string) {
  document.documentElement.style.setProperty("--accent", COLORS[key] ?? COLORS.blue);
}

/** The homelab's icon on a tinted square. */
export function BrandMark({ icon, color, size = 18 }: { icon: string; color: string; size?: number }) {
  const Icon = ICONS[icon] ?? Server;
  const c = COLORS[color] ?? COLORS.blue;
  return (
    <span className="brand-mark" style={{ color: c, background: `color-mix(in srgb, ${c} 16%, transparent)` }} aria-hidden>
      <Icon size={size} />
    </span>
  );
}

/** App designs. `preview` = [sidebar, background, panel, text, accent-ish] for the little picture. */
export const THEMES: { key: string; name: string; preview: [string, string, string, string] }[] = [
  { key: "midnight", name: "Midnight", preview: ["#0e1013", "#13161a", "#22262c", "#c8ccd2"] },
  { key: "light", name: "Light", preview: ["#eceef1", "#f3f4f6", "#ffffff", "#2a3037"] },
  { key: "oled", name: "Pure black", preview: ["#000000", "#000000", "#151517", "#c9ccd1"] },
  { key: "nord", name: "Nord", preview: ["#2e3440", "#2b303b", "#3f4656", "#d8dee9"] },
  { key: "forest", name: "Forest", preview: ["#0f1712", "#0c130f", "#1c2921", "#cbd7cd"] },
  { key: "coffee", name: "Coffee", preview: ["#191411", "#15110e", "#2b231d", "#e0d4c6"] },
  { key: "dusk", name: "Dusk", preview: ["#17141f", "#13111a", "#262132", "#d6d0e3"] },
  { key: "retro", name: "Retro terminal", preview: ["#060a06", "#040704", "#0e190e", "#9ef0a9"] },
];

export function applyTheme(key: string) {
  const k = THEMES.some((t) => t.key === key) ? key : "midnight";
  if (k === "midnight") delete document.documentElement.dataset.theme;
  else document.documentElement.dataset.theme = k;
}

/** Little previews of each design to click on. */
export function ThemePicker({ value, color, onPick }: { value: string; color: string; onPick: (k: string) => void }) {
  const accent = COLORS[color] ?? COLORS.blue;
  return (
    <div className="theme-grid">
      {THEMES.map((t) => {
        const [side, bg, panel, text] = t.preview;
        return (
          <button key={t.key} className={`theme-pick ${value === t.key ? "active" : ""}`} onClick={() => onPick(t.key)}>
            <span className="theme-mini" style={{ background: bg }}>
              <span className="side" style={{ background: side }}>
                <i style={{ background: accent }} /><i style={{ background: text }} /><i style={{ background: text }} />
              </span>
              <span className="main">
                <b style={{ background: panel }} /><b style={{ background: panel }} /><b style={{ background: panel }} /><b style={{ background: accent, opacity: 0.8 }} />
              </span>
            </span>
            {t.name}
          </button>
        );
      })}
    </div>
  );
}
