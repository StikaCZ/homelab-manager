import { useEffect, useState } from "react";

/** "diamond_axe" / "minecraft:diamond_axe" -> "Diamond Axe" */
export const itemName = (i: string) => i.replace(/^[a-z0-9_]+:/, "").split("_").map((w) => (w[0]?.toUpperCase() ?? "") + w.slice(1)).join(" ");
export const iconUrl = (i: string) => `https://minecraft.wiki/w/Special:FilePath/Invicon_${itemName(i).replace(/ /g, "_")}.png`;
/** "blocks.wood" -> "Blocks › Wood" */
export const catName = (c: string) => c.split(".").map((p) => (p[0] ?? "").toUpperCase() + p.slice(1)).join(" › ");
export const money = (n: number) => "$" + Math.round(n).toLocaleString();

/** Item picture from the Minecraft wiki; if it can't load, a coloured letter instead of a blank gap. */
export function ItemIcon({ id }: { id: string }) {
  const [failed, setFailed] = useState(false);
  useEffect(() => setFailed(false), [id]);
  if (failed) {
    const name = itemName(id);
    const hue = [...id].reduce((h, c) => (h * 31 + c.charCodeAt(0)) % 360, 0);
    return <span className="eco-icon icon-fallback" style={{ background: `hsl(${hue} 45% 35%)` }} title={name}>{name[0]}</span>;
  }
  return <img className="eco-icon" src={iconUrl(id)} alt="" loading="lazy" decoding="async" onError={() => setFailed(true)} />;
}

/** A price box you can clear and retype: empty while typing is fine; leaving it empty puts the old price back. */
export function PriceInput({ value, onCommit, bad, title, allowZero }: { value: number; onCommit: (n: number) => void; bad?: boolean; title?: string; allowZero?: boolean }) {
  const [text, setText] = useState(String(value));
  const [focused, setFocused] = useState(false);
  const [atFocus, setAtFocus] = useState(value);
  useEffect(() => { if (!focused) setText(String(value)); }, [value, focused]);
  const ok = (n: number) => (allowZero ? n >= 0 : n > 0);
  return (
    <input className={`search price ${bad ? "bad" : ""}`} inputMode="numeric" value={text} title={title}
      onFocus={(e) => { setFocused(true); setAtFocus(value); e.currentTarget.select(); }}
      onChange={(e) => {
        const t = e.target.value.replace(/[^0-9]/g, "");
        setText(t);
        const n = parseInt(t, 10);
        if (t !== "" && ok(n)) onCommit(n);
      }}
      onBlur={() => { setFocused(false); const n = parseInt(text, 10); if (text === "" || !ok(n)) setText(String(value)); }}
      onKeyDown={(e) => {
        if (e.key === "Escape" && atFocus !== value) { onCommit(atFocus); setText(String(atFocus)); }
        if (e.key === "Enter" || e.key === "Escape") e.currentTarget.blur();
      }} />
  );
}

/** Prices as a spreadsheet (CSV): item, name, category, buy, sell. */
export function toCsv(rows: { id: string; category: string; buy: number; sell: number }[]): string {
  const esc = (s: string) => (/[",\n]/.test(s) ? `"${s.replace(/"/g, '""')}"` : s);
  return ["item,name,category,buy,sell", ...rows.map((r) => [r.id, itemName(r.id), r.category, r.buy, r.sell].map((v) => esc(String(v))).join(","))].join("\n") + "\n";
}

/** Read a CSV made by toCsv (or edited in Excel / Google Sheets). Unknown columns are ignored. */
export function fromCsv(text: string): { id: string; buy?: number; sell?: number; category?: string }[] {
  const lines = text.replace(/\r/g, "").split("\n").filter((l) => l.trim());
  if (!lines.length) return [];
  const split = (l: string) => {
    const out: string[] = [];
    let cur = "", quoted = false;
    for (let i = 0; i < l.length; i++) {
      const c = l[i];
      if (quoted) {
        if (c === '"' && l[i + 1] === '"') { cur += '"'; i++; } else if (c === '"') quoted = false; else cur += c;
      } else if (c === '"') quoted = true;
      else if (c === "," || c === ";" || c === "\t") { out.push(cur); cur = ""; } else cur += c;
    }
    out.push(cur);
    return out.map((s) => s.trim());
  };
  const head = split(lines[0]).map((h) => h.toLowerCase());
  const col = (n: string) => head.indexOf(n);
  const [ci, cb, cs, cc] = [col("item"), col("buy"), col("sell"), col("category")];
  if (ci < 0) throw "The spreadsheet needs an 'item' column (like minecraft:oak_log).";
  const num = (s: string | undefined) => {
    if (s === undefined || s === "") return undefined;
    // "$1,250", "1 250" and European "1.250" all mean 1250 (prices are whole dollars).
    const n = Math.round(Number(s.replace(/[$,\s]/g, "").replace(/\.(?=\d{3}$)/, "")));
    return Number.isFinite(n) && n >= 0 ? n : undefined;
  };
  return lines.slice(1).map(split).filter((r) => r[ci]).map((r) => ({
    id: r[ci].includes(":") ? r[ci] : "minecraft:" + r[ci],
    buy: cb >= 0 ? num(r[cb]) : undefined,
    sell: cs >= 0 ? num(r[cs]) : undefined,
    category: cc >= 0 && r[cc] ? r[cc] : undefined,
  }));
}
