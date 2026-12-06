import { useState } from "react";
import { ArrowDown, ArrowUp, Eye, EyeOff, GripVertical } from "lucide-react";
import { ART, ArtImage, DEFAULT_ART } from "./ServiceCard";
import { SECTION_NAMES, arrange, type CardPrefs, type DashboardPrefs, type UiPrefs } from "./ui";
import type { Service } from "./types";

interface Props {
  services: Service[];
  ui: UiPrefs;
  onSave: (u: UiPrefs) => void;
  onClose: () => void;
}

const GROUP_IDEAS = ["Games", "Media", "Tools", "Home"];

/** Servers page → Customise: order, names, icons, groups and visibility of the cards; dashboard sections. */
export function CustomiseDialog({ services, ui, onSave, onClose }: Props) {
  const [tab, setTab] = useState<"cards" | "dashboard">("cards");
  const [cards, setCards] = useState<CardPrefs>(ui.cards);
  const [dash, setDash] = useState<DashboardPrefs>(ui.dashboard);
  const [drag, setDrag] = useState<string | null>(null);

  // Everything in the current order (hidden ones included, so they can be shown again).
  const ordered = (() => {
    const { groups, hidden } = arrange(services, { ...cards, hidden: [] });
    return [...groups.flatMap((g) => g.items), ...hidden];
  })();
  const ids = ordered.map((s) => s.id);
  const groupNames = [...new Set([...Object.values(cards.groups).map((g) => g.trim()).filter(Boolean), ...GROUP_IDEAS])];

  const move = (id: string, to: number) => {
    const next = ids.filter((x) => x !== id);
    next.splice(Math.max(0, Math.min(to, next.length)), 0, id);
    setCards({ ...cards, order: next });
  };
  const setMap = (key: "names" | "icons" | "groups", id: string, v: string) => {
    const m = { ...cards[key] };
    if (v.trim()) m[id] = v;
    else delete m[id];
    setCards({ ...cards, [key]: m });
  };
  const toggleHidden = (id: string) =>
    setCards({ ...cards, hidden: cards.hidden.includes(id) ? cards.hidden.filter((x) => x !== id) : [...cards.hidden, id] });

  const moveSection = (i: number, d: number) => {
    const s = [...dash.sections];
    const j = i + d;
    if (j < 0 || j >= s.length) return;
    [s[i], s[j]] = [s[j], s[i]];
    setDash({ sections: s });
  };

  const save = () => {
    // Keep only the servers that exist, so old ids don't pile up.
    const known = new Set(ids);
    const keep = (m: Record<string, string>) => Object.fromEntries(Object.entries(m).filter(([k]) => known.has(k)));
    onSave({
      ...ui,
      cards: { order: ids, hidden: cards.hidden.filter((x) => known.has(x)), names: keep(cards.names), icons: keep(cards.icons), groups: keep(cards.groups) },
      dashboard: dash,
    });
    onClose();
  };

  return (
    <div className="logs-backdrop center" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <section className="dialog customise-dialog" role="dialog" aria-label="Customise">
        <header className="add-head-row">
          <h2>Customise</h2>
          <button className="btn ghost close" onClick={onClose} aria-label="Close">✕</button>
        </header>
        <div className="chips">
          <button className={`chip-btn ${tab === "cards" ? "active" : ""}`} onClick={() => setTab("cards")}>Server cards</button>
          <button className={`chip-btn ${tab === "dashboard" ? "active" : ""}`} onClick={() => setTab("dashboard")}>Dashboard</button>
        </div>

        {tab === "cards" && (
          <>
            <p className="subtle small">Drag to reorder. Give a server your own name, an emoji instead of its picture, or a group (cards with the same group sit together).</p>
            <datalist id="group-ideas">{groupNames.map((g) => <option key={g} value={g} />)}</datalist>
            <ul className="customise-list">
              {ordered.map((s, i) => {
                const art = ART[s.id] ?? DEFAULT_ART;
                const hidden = cards.hidden.includes(s.id);
                return (
                  <li
                    key={s.id}
                    className={`${hidden ? "hidden-row" : ""} ${drag === s.id ? "dragging" : ""}`}
                    draggable
                    onDragStart={(e) => { setDrag(s.id); e.dataTransfer.effectAllowed = "move"; }}
                    onDragOver={(e) => { e.preventDefault(); if (drag && drag !== s.id) move(drag, i); }}
                    onDragEnd={() => setDrag(null)}
                  >
                    <GripVertical size={16} className="grip" aria-hidden />
                    <span className="customise-art" style={{ background: `linear-gradient(135deg, ${art.from}, ${art.to})` }}>
                      {cards.icons[s.id] ? <span className="emoji">{cards.icons[s.id]}</span> : <ArtImage src={art.logo} fallback={art.icon} className="mini-logo" />}
                    </span>
                    <input className="search" value={cards.names[s.id] ?? ""} placeholder={s.name} maxLength={40} onChange={(e) => setMap("names", s.id, e.target.value)} aria-label={`Name for ${s.name}`} />
                    <input className="search emoji-input" value={cards.icons[s.id] ?? ""} placeholder="🙂" maxLength={4} onChange={(e) => setMap("icons", s.id, e.target.value)} aria-label={`Emoji for ${s.name}`} title="An emoji (Win+. or Ctrl+. opens the emoji picker)" />
                    <input className="search group-input" list="group-ideas" value={cards.groups[s.id] ?? ""} placeholder="Group" maxLength={24} onChange={(e) => setMap("groups", s.id, e.target.value)} aria-label={`Group for ${s.name}`} />
                    <span className="row-buttons">
                      <button className="btn ghost icon-btn" onClick={() => move(s.id, i - 1)} disabled={i === 0} aria-label="Move up"><ArrowUp size={14} /></button>
                      <button className="btn ghost icon-btn" onClick={() => move(s.id, i + 1)} disabled={i === ordered.length - 1} aria-label="Move down"><ArrowDown size={14} /></button>
                      <button className="btn ghost icon-btn" onClick={() => toggleHidden(s.id)} title={hidden ? "Show this card" : "Hide this card"} aria-label={hidden ? "Show" : "Hide"}>
                        {hidden ? <EyeOff size={14} /> : <Eye size={14} />}
                      </button>
                    </span>
                  </li>
                );
              })}
            </ul>
          </>
        )}

        {tab === "dashboard" && (
          <>
            <p className="subtle small">Choose what the Servers page shows, and in which order.</p>
            <ul className="customise-list sections">
              {dash.sections.map((sec, i) => (
                <li key={sec.key} className={sec.on ? "" : "hidden-row"}>
                  <label className="start-now">
                    <input type="checkbox" checked={sec.on} onChange={() => setDash({ sections: dash.sections.map((x) => (x.key === sec.key ? { ...x, on: !x.on } : x)) })} />
                    {SECTION_NAMES[sec.key]}
                  </label>
                  <span className="row-buttons">
                    <button className="btn ghost icon-btn" onClick={() => moveSection(i, -1)} disabled={i === 0} aria-label="Move up"><ArrowUp size={14} /></button>
                    <button className="btn ghost icon-btn" onClick={() => moveSection(i, 1)} disabled={i === dash.sections.length - 1} aria-label="Move down"><ArrowDown size={14} /></button>
                  </span>
                </li>
              ))}
            </ul>
          </>
        )}

        <div className="dialog-actions">
          <button className="btn ghost" onClick={() => { setCards({ order: [], hidden: [], names: {}, icons: {}, groups: {} }); setDash({ sections: dash.sections.map((x) => ({ ...x, on: true })).sort((a, b) => ["stats", "health", "jellyfin", "servers"].indexOf(a.key) - ["stats", "health", "jellyfin", "servers"].indexOf(b.key)) }); }}>Reset</button>
          <button className="btn ghost" onClick={onClose}>Cancel</button>
          <button className="btn play" onClick={save}>Save</button>
        </div>
      </section>
    </div>
  );
}
