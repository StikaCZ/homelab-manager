/** Fonts you can pick (Settings → Look). They're bundled with the app (free OFL
 *  fonts from Fontsource), so they work offline; each is only loaded once used. */
import "@fontsource-variable/inter";
import "@fontsource-variable/nunito";
import "@fontsource-variable/outfit";
import "@fontsource-variable/space-grotesk";
import "@fontsource-variable/lora";
import "@fontsource-variable/jetbrains-mono";
import "@fontsource-variable/pixelify-sans";

export type FontKey = "default" | "rounded" | "geometric" | "modern" | "serif" | "mono" | "pixel" | "system";

export const FONTS: { key: FontKey; name: string; family: string }[] = [
  { key: "default", name: "Inter", family: '"Inter Variable", "Inter", system-ui, sans-serif' },
  { key: "rounded", name: "Rounded", family: '"Nunito Variable", system-ui, sans-serif' },
  { key: "geometric", name: "Geometric", family: '"Outfit Variable", system-ui, sans-serif' },
  { key: "modern", name: "Modern", family: '"Space Grotesk Variable", system-ui, sans-serif' },
  { key: "serif", name: "Serif", family: '"Lora Variable", Georgia, serif' },
  { key: "mono", name: "Code", family: '"JetBrains Mono Variable", ui-monospace, monospace' },
  { key: "pixel", name: "Pixel", family: '"Pixelify Sans Variable", ui-monospace, monospace' },
  { key: "system", name: "Your system's", family: "system-ui, -apple-system, \"Segoe UI\", Ubuntu, Cantarell, sans-serif" },
];
