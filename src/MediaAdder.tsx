import { useEffect, useRef, useState } from "react";
import { Clapperboard, FolderOpen, Film, Tv, Upload, X } from "lucide-react";
import { api, errorText, inWeb } from "./api";
import { bytes } from "./format";
import type { MediaItem, MediaProgress } from "./types";

const pad = (n: number | null) => String(n ?? 0).padStart(2, "0");

/** Where Jellyfin will see it, as a short preview. */
function preview(i: MediaItem): string {
  const ext = i.path.split(".").pop()?.toLowerCase() ?? "";
  const t = i.title.trim() || "?";
  if (i.kind === "episode") return `Shows / ${t} / Season ${pad(i.season ?? 1)} / ${t} S${pad(i.season ?? 1)}E${pad(i.episode)}.${ext}`;
  const name = i.year ? `${t} (${i.year})` : t;
  return `Films / ${name} / ${name}.${ext}`;
}

const fileName = (p: string) => p.split(/[\\/]/).pop() ?? p;

/** Jellyfin → "Add films & shows": drop or pick videos, check the names, copy them over. */
export function MediaAdder() {
  const [items, setItems] = useState<MediaItem[]>([]);
  const [progress, setProgress] = useState<Record<number, MediaProgress>>({});
  const [uploading, setUploading] = useState(false);
  const [hover, setHover] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [reading, setReading] = useState(false);
  const uploadingRef = useRef(false);
  const progressRef = useRef<Record<number, MediaProgress>>({});
  uploadingRef.current = uploading;

  async function addPaths(paths: string[]) {
    if (!paths.length || uploadingRef.current) return;
    setReading(true);
    setError(null);
    try {
      const found = await api.mediaGuess(paths);
      if (!found.length) setError("No video files there (mkv, mp4, avi, mov…).");
      setItems((old) => {
        const have = new Set(old.map((i) => i.path));
        return [...old, ...found.filter((f) => !have.has(f.path))];
      });
      setNotice(null);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setReading(false);
    }
  }

  useEffect(() => {
    let stopDrop: (() => void) | undefined;
    let stopProgress: (() => void) | undefined;
    api.onFileDrop((p) => addPaths(p), setHover).then((f) => (stopDrop = f));
    api.onMediaProgress((p) => {
      progressRef.current = { ...progressRef.current, [p.index]: p };
      setProgress(progressRef.current);
    }).then((f) => (stopProgress = f));
    return () => {
      stopDrop?.();
      stopProgress?.();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const patch = (n: number, p: Partial<MediaItem>) => setItems((old) => old.map((i, j) => (j === n ? { ...i, ...p } : i)));
  /** Change the show name on every episode that had the same name (one edit fixes a whole season). */
  const renameShow = (n: number, title: string) => {
    const before = items[n].title;
    setItems((old) => old.map((i, j) => (j === n || (i.kind === "episode" && i.title === before) ? { ...i, title } : i)));
  };

  async function upload() {
    setUploading(true);
    setError(null);
    setNotice(null);
    setProgress({});
    progressRef.current = {};
    try {
      setNotice(await api.mediaUpload(items));
      setItems([]);
      setProgress({});
    } catch (e) {
      setError(errorText(e));
      // Keep only what didn't make it, so "Try again" doesn't copy things twice.
      const p = progressRef.current;
      setItems((old) => old.filter((_, j) => p[j]?.state !== "done"));
      setProgress({});
    } finally {
      setUploading(false);
    }
  }

  const total = items.reduce((t, i) => t + i.size, 0);
  const films = items.filter((i) => i.kind === "movie").length;
  const episodes = items.length - films;
  const missing = items.some((i) => !i.title.trim() || (i.kind === "episode" && !i.episode));

  return (
    <div className={`maint media-adder ${hover ? "hover" : ""}`}>
      {error && <pre className="logs-error update-log">{error}</pre>}
      {notice && !error && <div className="notice" onClick={() => setNotice(null)}>✓ {notice}</div>}

      {items.length === 0 ? (
        <div className={`drop-zone ${hover ? "hover" : ""}`}>
          <Clapperboard size={34} />
          <strong>{reading ? "Looking for videos…" : "Drop films or show folders here"}</strong>
          <span className="subtle small">Names are tidied up for you so Jellyfin finds the right posters and info.</span>
          <div className="drop-actions">
            <button className="btn play" onClick={() => api.mediaPick(false).then(addPaths)} disabled={reading}><Upload size={14} /> Choose videos</button>
            <button className="btn" onClick={() => api.mediaPick(true).then(addPaths)} disabled={reading}><FolderOpen size={14} /> Choose a folder</button>
          </div>
          <span className="subtle small">A whole season? Pick its folder.{inWeb ? "" : " Subtitles next to a video (.srt) come along too."}</span>
        </div>
      ) : (
        <>
          <div className="add-head">
            <h3 className="maint-heading">
              {films > 0 && `${films} film${films > 1 ? "s" : ""}`}{films > 0 && episodes > 0 && " · "}{episodes > 0 && `${episodes} episode${episodes > 1 ? "s" : ""}`}
              <span className="subtle"> · {bytes(total)}</span>
            </h3>
            {!uploading && (
              <div className="drop-actions">
                <button className="btn small ghost" onClick={() => api.mediaPick(false).then(addPaths)}>+ Videos</button>
                <button className="btn small ghost" onClick={() => api.mediaPick(true).then(addPaths)}>+ Folder</button>
                <button className="btn small ghost" onClick={() => setItems([])}>Clear</button>
              </div>
            )}
          </div>
          <p className="subtle small">Check the names: that's what Jellyfin uses to find posters. You can drop more files any time.</p>

          <ul className="media-list">
            {items.map((i, n) => {
              const pr = progress[n];
              return (
                <li key={i.path} className={`media-row ${pr?.state ?? ""}`}>
                  <div className="media-kind">
                    <button className={`chip-btn ${i.kind === "movie" ? "active" : ""}`} disabled={uploading} onClick={() => patch(n, { kind: "movie" })} title="Film"><Film size={13} /></button>
                    <button className={`chip-btn ${i.kind === "episode" ? "active" : ""}`} disabled={uploading} onClick={() => patch(n, { kind: "episode", season: i.season ?? 1, episode: i.episode ?? 1 })} title="Episode of a show"><Tv size={13} /></button>
                  </div>
                  <div className="media-fields">
                    <div className="media-inputs">
                      <input
                        className="search"
                        value={i.title}
                        placeholder={i.kind === "episode" ? "Show name" : "Film title"}
                        disabled={uploading}
                        onChange={(e) => (i.kind === "episode" ? renameShow(n, e.target.value) : patch(n, { title: e.target.value }))}
                      />
                      {i.kind === "movie" ? (
                        <input className="search num" placeholder="Year" inputMode="numeric" value={i.year ?? ""} disabled={uploading}
                          onChange={(e) => patch(n, { year: /^\d{0,4}$/.test(e.target.value) && e.target.value ? Number(e.target.value) : null })} />
                      ) : (
                        <>
                          <label className="se">S<input className="search num" inputMode="numeric" value={i.season ?? ""} disabled={uploading} onChange={(e) => patch(n, { season: Number(e.target.value.replace(/\D/g, "")) || null })} /></label>
                          <label className="se">E<input className="search num" inputMode="numeric" value={i.episode ?? ""} disabled={uploading} onChange={(e) => patch(n, { episode: Number(e.target.value.replace(/\D/g, "")) || null })} /></label>
                        </>
                      )}
                    </div>
                    <span className="subtle small mono" title={i.path}>
                      {fileName(i.path)} · {bytes(i.size)}{i.subs.length > 0 && ` · ${i.subs.length} subtitle${i.subs.length > 1 ? "s" : ""}`}
                    </span>
                    <span className="small media-dest">→ {preview(i)}</span>
                    {pr && (pr.state === "copying" || pr.state === "done") && (
                      <div className="bar"><div className="bar-fill" style={{ width: `${pr.percent}%` }} /></div>
                    )}
                    {pr?.state === "failed" && <span className="small fail-text">{pr.message}</span>}
                  </div>
                  <div className="media-status">
                    {pr?.state === "copying" ? <span className="small">{pr.percent}%</span>
                      : pr?.state === "done" ? <span className="small ok-text">✓ Added</span>
                      : pr?.state === "skipped" ? <span className="small subtle">Stopped</span>
                      : !uploading && <button className="btn ghost small icon" onClick={() => setItems((old) => old.filter((_, j) => j !== n))} title="Leave this one out"><X size={14} /></button>}
                  </div>
                </li>
              );
            })}
          </ul>

          <div className="settings-actions">
            {uploading ? (
              <>
                <span className="subtle"><span className="spinner" /> Copying to the server… keep {inWeb ? "this page" : "the app"} open.</span>
                <button className="btn ghost" onClick={() => api.mediaCancel()}>Stop</button>
              </>
            ) : (
              <button className="btn play" disabled={missing || items.length === 0} onClick={upload}>
                Add {items.length} to Jellyfin
              </button>
            )}
            {missing && !uploading && <span className="small fail-text">Fill in the missing names / episode numbers first.</span>}
          </div>
        </>
      )}
    </div>
  );
}
