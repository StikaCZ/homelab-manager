/** Your look, server-card and dashboard choices (saved in settings as `ui`). */

import { LIVE } from "./wallpapers";
import { FONTS, type FontKey } from "./fonts";

/** Patterns, one of your wallpapers (a picture or video you added), or a live (animated) one. */
export type Background = "none" | "glow" | "aurora" | "grid" | "dots" | "wallpaper" | "live";
export type TextSize = "small" | "normal" | "large";
export type Corners = "sharp" | "normal" | "round";

export interface Look {
  background: Background;
  /** For "wallpaper": the id of one of your wallpapers (wallpapers.ts). */
  wallpaper: string;
  /** For "live": a LIVE id. */
  live: string;
  /** Panels, buttons and highlights take on the background's colour. */
  matchColor: boolean;
  textSize: TextSize;
  /** "default" = the design's own font. */
  font: FontKey;
  corners: Corners;
  compact: boolean;
  /** Motion effects (motion.ts): magnetic buttons, spotlight, tilt, scroll reveal… */
  motion: boolean;
  /** A custom cursor (dot + ring). Only with motion on, and only with a mouse. */
  cursor: boolean;
}

export interface CardPrefs {
  /** Server ids in your order; servers not listed go after, in the usual order. */
  order: string[];
  hidden: string[];
  /** Your own names and emoji icons, by server id. */
  names: Record<string, string>;
  icons: Record<string, string>;
  /** Group name by server id ("Games", "Media", …). */
  groups: Record<string, string>;
}

export type SectionKey = "stats" | "health" | "jellyfin" | "beeswarm" | "servers";
export interface DashboardPrefs {
  /** All sections, in order, with whether they're shown. */
  sections: { key: SectionKey; on: boolean }[];
}

export interface UiPrefs {
  look: Look;
  cards: CardPrefs;
  dashboard: DashboardPrefs;
}

export const SECTION_NAMES: Record<SectionKey, string> = {
  stats: "Server load (CPU, memory, disk)",
  health: "Health warnings",
  jellyfin: "Jellyfin (recently added, watching now)",
  beeswarm: "Bee Swarm macro (Roblox on the server)",
  servers: "Server cards",
};

export const DEFAULT_UI: UiPrefs = {
  look: { background: "none", wallpaper: "", live: "stars", matchColor: false, textSize: "normal", font: "default", corners: "normal", compact: false, motion: true, cursor: false },
  cards: { order: [], hidden: [], names: {}, icons: {}, groups: {} },
  dashboard: { sections: (["stats", "health", "jellyfin", "beeswarm", "servers"] as SectionKey[]).map((key) => ({ key, on: true })) },
};

const isObj = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null && !Array.isArray(v);
const strings = (v: unknown): string[] => (Array.isArray(v) ? v.filter((x): x is string => typeof x === "string") : []);
const stringMap = (v: unknown): Record<string, string> =>
  isObj(v) ? Object.fromEntries(Object.entries(v).filter((e): e is [string, string] => typeof e[1] === "string")) : {};
const oneOf = <T extends string>(v: unknown, options: readonly T[], fallback: T): T => (options.includes(v as T) ? (v as T) : fallback);

/** Whatever was saved (maybe by an older version) → complete, valid prefs. */
export function readUi(saved: unknown): UiPrefs {
  const s = isObj(saved) ? saved : {};
  const look = isObj(s.look) ? s.look : {};
  const cards = isObj(s.cards) ? s.cards : {};
  const dash = isObj(s.dashboard) ? s.dashboard : {};
  const savedSections = Array.isArray(dash.sections) ? dash.sections.filter(isObj) : [];
  const sections: DashboardPrefs["sections"] = [];
  for (const x of savedSections) {
    const key = x.key as SectionKey;
    if (key in SECTION_NAMES && !sections.some((y) => y.key === key)) sections.push({ key, on: x.on !== false });
  }
  // Sections added in a newer version go just above the server cards, not below them.
  for (const d of DEFAULT_UI.dashboard.sections) {
    if (sections.some((y) => y.key === d.key)) continue;
    const at = d.key === "servers" ? -1 : sections.findIndex((y) => y.key === "servers");
    if (at < 0) sections.push({ ...d });
    else sections.splice(at, 0, { ...d });
  }
  return {
    look: {
      // "image" was the old name for a picture from a web link.
      background: oneOf(look.background, ["none", "glow", "aurora", "grid", "dots", "wallpaper", "live"] as const, "none"),
      wallpaper: typeof look.wallpaper === "string" ? look.wallpaper : "",
      live: typeof look.live === "string" && LIVE.some((l) => l.id === look.live) ? look.live : "stars",
      matchColor: look.matchColor === true,
      textSize: oneOf(look.textSize, ["small", "normal", "large"] as const, "normal"),
      font: oneOf(look.font, FONTS.map((f) => f.key), "default"),
      corners: oneOf(look.corners, ["sharp", "normal", "round"] as const, "normal"),
      compact: look.compact === true,
      motion: look.motion !== false,
      cursor: look.cursor === true,
    },
    cards: {
      order: strings(cards.order),
      hidden: strings(cards.hidden),
      names: stringMap(cards.names),
      icons: stringMap(cards.icons),
      groups: stringMap(cards.groups),
    },
    dashboard: { sections },
  };
}

/** Put the look on the page (data attributes on <html>, read by styles.css).
 *  Your wallpapers load from storage, so App shows those itself (showWallpaper). */
export function applyLook(look: Look) {
  const root = document.documentElement;
  if (look.background !== "wallpaper") {
    if (look.background === "none") delete root.dataset.bg;
    else root.dataset.bg = look.background;
    root.style.removeProperty("--bg-image");
  }
  // A picked font wins over the design's (e.g. Retro terminal's monospace).
  const font = FONTS.find((f) => f.key === look.font);
  if (!font || look.font === "default") root.style.removeProperty("--font-picked");
  else root.style.setProperty("--font-picked", font.family);
  if (look.font === "default") delete root.dataset.font;
  else root.dataset.font = look.font;
  if (look.textSize === "normal") delete root.dataset.text;
  else root.dataset.text = look.textSize;
  if (look.corners === "normal") delete root.dataset.corners;
  else root.dataset.corners = look.corners;
  if (look.compact) root.dataset.compact = "";
  else delete root.dataset.compact;
}

/** Servers in your order, split into your groups. Hidden ones are left out (and counted). */
export function arrange<T extends { id: string }>(items: T[], cards: CardPrefs): { groups: { name: string; items: T[] }[]; hidden: T[] } {
  const pos = (id: string) => {
    const i = cards.order.indexOf(id);
    return i === -1 ? cards.order.length + items.findIndex((x) => x.id === id) : i;
  };
  const sorted = [...items].sort((a, b) => pos(a.id) - pos(b.id));
  const hidden = sorted.filter((x) => cards.hidden.includes(x.id));
  const shown = sorted.filter((x) => !cards.hidden.includes(x.id));
  const groups: { name: string; items: T[] }[] = [];
  for (const x of shown) {
    const name = (cards.groups[x.id] ?? "").trim();
    let g = groups.find((y) => y.name === name);
    if (!g) groups.push((g = { name, items: [] }));
    g.items.push(x);
  }
  // Ungrouped servers last, so the named groups lead.
  groups.sort((a, b) => (a.name === "" ? 1 : 0) - (b.name === "" ? 1 : 0));
  return { groups, hidden };
}

/** Show one of your wallpapers (or none): a picture goes behind the page; a video is played by App. */
export function showWallpaper(w: { url: string; kind: "image" | "video" } | null) {
  const root = document.documentElement;
  if (!w) {
    delete root.dataset.bg;
    root.style.removeProperty("--bg-image");
  } else if (w.kind === "image") {
    root.dataset.bg = "image";
    root.style.setProperty("--bg-image", `url("${w.url}")`);
  } else {
    root.dataset.bg = "video";
    root.style.removeProperty("--bg-image");
  }
}

const TINTED: [string, number][] = [["--bg", 10], ["--bg-2", 10], ["--panel", 14], ["--panel-2", 16], ["--border", 20], ["--border-strong", 24]];

/** Give the panels a hue of `color` (null = the design's own colours). Re-run after changing design. */
export function applyTint(color: string | null) {
  const root = document.documentElement;
  for (const [v] of TINTED) root.style.removeProperty(v);
  if (!color) return;
  const cs = getComputedStyle(root);
  for (const [v, pct] of TINTED) {
    const base = cs.getPropertyValue(v).trim();
    if (base) root.style.setProperty(v, `color-mix(in srgb, ${color} ${pct}%, ${base})`);
  }
}
