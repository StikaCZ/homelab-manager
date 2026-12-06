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

/** A saved colour (a key like "blue", or "#rrggbb" from the colour picker) as a CSS colour. */
export function colorHex(key: string | undefined | null): string {
  if (key && /^#[0-9a-fA-F]{6}$/.test(key)) return key;
  return COLORS[key ?? ""] ?? COLORS.blue;
}

/** Apply the chosen colour to the whole app (buttons, links, highlights). */
export function applyColor(key: string) {
  document.documentElement.style.setProperty("--accent", colorHex(key));
}

/** The homelab's icon on a tinted square. */
export function BrandMark({ icon, color, size = 18 }: { icon: string; color: string; size?: number }) {
  const Icon = ICONS[icon] ?? Server;
  const c = colorHex(color);
  return (
    <span className="brand-mark" style={{ color: c, background: `color-mix(in srgb, ${c} 16%, transparent)` }} aria-hidden>
      <Icon size={size} />
    </span>
  );
}

/** App designs. `preview` = [sidebar, background, panel, text, accent-ish] for the little picture. */
export const THEMES: { key: string; name: string; preview: [string, string, string, string]; /** A fancier backdrop for the little picture. */ previewBg?: string }[] = [
  { key: "midnight", name: "Midnight", preview: ["#0e1013", "#13161a", "#22262c", "#c8ccd2"] },
  { key: "light", name: "Light", preview: ["#eceef1", "#f3f4f6", "#ffffff", "#2a3037"] },
  { key: "oled", name: "Pure black", preview: ["#000000", "#000000", "#151517", "#c9ccd1"] },
  { key: "nord", name: "Nord", preview: ["#2e3440", "#2b303b", "#3f4656", "#d8dee9"] },
  { key: "forest", name: "Forest", preview: ["#0f1712", "#0c130f", "#1c2921", "#cbd7cd"] },
  { key: "coffee", name: "Coffee", preview: ["#191411", "#15110e", "#2b231d", "#e0d4c6"] },
  { key: "dusk", name: "Dusk", preview: ["#17141f", "#13111a", "#262132", "#d6d0e3"] },
  { key: "retro", name: "Retro terminal", preview: ["#060a06", "#040704", "#0e190e", "#9ef0a9"] },
  { key: "ocean", name: "Ocean", preview: ["#0a1620", "#08121a", "#14283a", "#cfe3f2"] },
  { key: "rose", name: "Rose", preview: ["#1c1216", "#170f12", "#2c1d23", "#ecd6dd"] },
  { key: "sand", name: "Sand", preview: ["#efe7da", "#f6f1e8", "#fffdf8", "#3b3227"] },
  { key: "glass", name: "Liquid glass", preview: ["rgba(255,255,255,0.10)", "#111428", "rgba(255,255,255,0.16)", "#ffffff"],
    previewBg: "radial-gradient(circle at 15% 20%, #4c8dff 0, transparent 55%), radial-gradient(circle at 90% 25%, #ff4fd8 0, transparent 55%), radial-gradient(circle at 60% 100%, #2ec4b6 0, transparent 60%), #0d1020" },
  { key: "glass-light", name: "Liquid glass light", preview: ["rgba(255,255,255,0.5)", "#dfe7f8", "rgba(255,255,255,0.7)", "#26304a"],
    previewBg: "radial-gradient(circle at 15% 20%, #9cc0ff 0, transparent 55%), radial-gradient(circle at 90% 25%, #ffb3e6 0, transparent 55%), radial-gradient(circle at 60% 100%, #9fe6dc 0, transparent 60%), #e8eefb" },
  { key: "neon", name: "Neon", preview: ["#07060d", "#0b0a14", "#1a1630", "#d9d4ff"] },
  { key: "dracula", name: "Dracula", preview: ["#21222c", "#282a36", "#3a3c50", "#f8f8f2"] },
  { key: "catppuccin", name: "Catppuccin", preview: ["#181825", "#1e1e2e", "#313244", "#cdd6f4"] },
  { key: "solarized", name: "Solarized", preview: ["#00242e", "#002b36", "#0b4352", "#eee8d5"] },
  { key: "pastel", name: "Pastel", preview: ["#f4eefc", "#fbf7ff", "#ffffff", "#3d3550"],
    previewBg: "radial-gradient(circle at 85% 0, #ffd6ec 0, transparent 60%), radial-gradient(circle at 10% 0, #d6e8ff 0, transparent 60%), #fbf7ff" },
];

export function applyTheme(key: string) {
  const k = THEMES.some((t) => t.key === key) ? key : "midnight";
  if (k === "midnight") delete document.documentElement.dataset.theme;
  else document.documentElement.dataset.theme = k;
}

/** Little previews of each design to click on. */
export function ThemePicker({ value, color, onPick }: { value: string; color: string; onPick: (k: string) => void }) {
  const accent = colorHex(color);
  return (
    <div className="theme-grid">
      {THEMES.map((t) => {
        const [side, bg, panel, text] = t.preview;
        return (
          <button key={t.key} className={`theme-pick ${value === t.key ? "active" : ""}`} onClick={() => onPick(t.key)}>
            <span className="theme-mini" style={{ background: t.previewBg ?? bg }}>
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
