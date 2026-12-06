/**
 * Backgrounds you add yourself (pictures and videos), the live (animated) ones,
 * and reading a picture's main colour.
 *
 * Your pictures and videos are kept in this app's own storage (IndexedDB), on
 * this PC (or in this browser for the web version). Nothing is uploaded.
 */

export interface WallpaperInfo {
  id: string;
  name: string;
  kind: "image" | "video";
  /** Small preview (data URL). */
  thumb: string;
  /** Its main colour, for tinting the app (null if it couldn't be read). */
  color: string | null;
}
interface WallpaperRecord extends WallpaperInfo {
  blob: Blob;
}

const DB = "homelab-wallpapers";
const STORE = "items";
const MAX_IMAGE = 40 * 1024 * 1024;
const MAX_VIDEO = 600 * 1024 * 1024;

function db(): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    const req = indexedDB.open(DB, 1);
    req.onupgradeneeded = () => req.result.createObjectStore(STORE, { keyPath: "id" });
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject("Couldn't open the app's picture storage.");
  });
}

async function tx<T>(mode: IDBTransactionMode, work: (s: IDBObjectStore) => IDBRequest<T>): Promise<T> {
  const d = await db();
  return new Promise((resolve, reject) => {
    const req = work(d.transaction(STORE, mode).objectStore(STORE));
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error?.name === "QuotaExceededError" ? "There isn't enough room to keep that file." : "Couldn't save that file.");
  });
}

/** Your wallpapers, newest first (without the big files). */
export async function listWallpapers(): Promise<WallpaperInfo[]> {
  const all = (await tx<WallpaperRecord[]>("readonly", (s) => s.getAll())) ?? [];
  return all.map(({ blob: _b, ...info }) => info).sort((a, b) => b.id.localeCompare(a.id));
}

export async function removeWallpaper(id: string): Promise<void> {
  urls.delete(id);
  await tx("readwrite", (s) => s.delete(id));
}

const urls = new Map<string, { url: string; kind: "image" | "video"; color: string | null }>();

/** A wallpaper ready to show: a local URL for its file, plus its kind and colour. */
export async function openWallpaper(id: string): Promise<{ url: string; kind: "image" | "video"; color: string | null } | null> {
  const cached = urls.get(id);
  if (cached) return cached;
  const rec = await tx<WallpaperRecord | undefined>("readonly", (s) => s.get(id));
  if (!rec) return null;
  const v = { url: URL.createObjectURL(rec.blob), kind: rec.kind, color: rec.color };
  urls.set(id, v);
  return v;
}

/** Add a picture or a video. Big pictures are shrunk to 2560 px; videos are kept as they are. */
export async function addWallpaper(file: File): Promise<WallpaperInfo> {
  const isImage = file.type.startsWith("image/");
  const isVideo = file.type.startsWith("video/");
  if (!isImage && !isVideo) throw "Pick a picture or a video.";
  if (isImage && file.size > MAX_IMAGE) throw "That picture is too big (over 40 MB).";
  if (isVideo && file.size > MAX_VIDEO) throw "That video is too big (over 600 MB). Try a shorter or smaller one.";
  const name = file.name.replace(/\.[^.]+$/, "").slice(0, 40) || (isImage ? "Picture" : "Video");
  const id = `${Date.now()}-${Math.random().toString(36).slice(2, 8)}`;
  let blob: Blob = file;
  let thumb: string;
  if (isImage) {
    const src = URL.createObjectURL(file);
    try {
      const img = await loadImage(src);
      const scale = Math.min(1, 2560 / img.naturalWidth, 1600 / img.naturalHeight);
      if (scale < 1 || file.size > 6 * 1024 * 1024) blob = await toBlob(drawTo(img, img.naturalWidth * scale, img.naturalHeight * scale), "image/jpeg", 0.9);
      thumb = cover(img, img.naturalWidth, img.naturalHeight).toDataURL("image/jpeg", 0.8);
    } finally {
      URL.revokeObjectURL(src);
    }
  } else {
    thumb = await videoThumb(file);
  }
  const color = await pictureColor(thumb);
  const rec: WallpaperRecord = { id, name, kind: isImage ? "image" : "video", thumb, color, blob };
  await tx("readwrite", (s) => s.put(rec));
  const { blob: _b, ...info } = rec;
  return info;
}

function drawTo(src: CanvasImageSource, w: number, h: number) {
  const c = document.createElement("canvas");
  c.width = Math.max(1, Math.round(w));
  c.height = Math.max(1, Math.round(h));
  c.getContext("2d")!.drawImage(src, 0, 0, c.width, c.height);
  return c;
}

/** A 320×180 crop from the middle, for previews. */
function cover(src: CanvasImageSource, sw: number, sh: number) {
  const c = document.createElement("canvas");
  c.width = 320;
  c.height = 180;
  const k = Math.max(320 / sw, 180 / sh);
  const w = sw * k, h = sh * k;
  c.getContext("2d")!.drawImage(src, (320 - w) / 2, (180 - h) / 2, w, h);
  return c;
}

function toBlob(c: HTMLCanvasElement, type: string, q: number): Promise<Blob> {
  return new Promise((resolve, reject) => c.toBlob((b) => (b ? resolve(b) : reject("Couldn't read that picture.")), type, q));
}

/** A frame from about a second in, as the video's preview. */
function videoThumb(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const v = document.createElement("video");
    const src = URL.createObjectURL(file);
    const done = (fn: () => void) => { URL.revokeObjectURL(src); fn(); };
    v.muted = true;
    v.preload = "auto";
    v.src = src;
    v.onloadeddata = () => { v.currentTime = Math.min(1, (v.duration || 2) / 2); };
    v.onseeked = () => done(() => resolve(cover(v, v.videoWidth, v.videoHeight).toDataURL("image/jpeg", 0.8)));
    v.onerror = () => done(() => reject("This app can't play that video. MP4 (H.264) or WebM usually work."));
    setTimeout(() => done(() => reject("That video took too long to open.")), 15000);
  });
}

export interface LiveKind {
  id: string;
  name: string;
  color: string;
}
export const LIVE: LiveKind[] = [
  { id: "stars", name: "Starfield", color: "#8fb8ff" },
  { id: "aurora", name: "Northern lights", color: "#3ee6a8" },
  { id: "fireflies", name: "Fireflies", color: "#ffd166" },
  { id: "network", name: "Network", color: "#4c8dff" },
  { id: "snow", name: "Snow", color: "#a8d8ff" },
  { id: "rain", name: "Rain", color: "#6fa8dc" },
  { id: "bubbles", name: "Bubbles", color: "#2ec4b6" },
  { id: "matrix", name: "Matrix", color: "#3fdc6b" },
];

function loadImage(src: string, cors = false): Promise<HTMLImageElement> {
  return new Promise((resolve, reject) => {
    const img = new Image();
    if (cors) img.crossOrigin = "anonymous";
    img.onload = () => resolve(img);
    img.onerror = () => reject("Couldn't load that picture.");
    img.src = src;
  });
}

// ---- Colour matching ----

function rgbToHsl(r: number, g: number, b: number): [number, number, number] {
  r /= 255; g /= 255; b /= 255;
  const max = Math.max(r, g, b), min = Math.min(r, g, b);
  const l = (max + min) / 2;
  if (max === min) return [0, 0, l];
  const d = max - min;
  const s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
  const h = max === r ? (g - b) / d + (g < b ? 6 : 0) : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
  return [h * 60, s, l];
}

function hslToHex(h: number, s: number, l: number): string {
  const k = (n: number) => (n + h / 30) % 12;
  const a = s * Math.min(l, 1 - l);
  const f = (n: number) => l - a * Math.max(-1, Math.min(k(n) - 3, Math.min(9 - k(n), 1)));
  return "#" + [f(0), f(8), f(4)].map((x) => Math.round(x * 255).toString(16).padStart(2, "0")).join("");
}

/** The most colourful common shade in a picture, made bright enough for buttons. Null if it can't be read. */
export async function pictureColor(src: string): Promise<string | null> {
  try {
    const img = await loadImage(src, !src.startsWith("data:"));
    const c = document.createElement("canvas");
    c.width = 48;
    c.height = 48;
    const ctx = c.getContext("2d", { willReadFrequently: true })!;
    ctx.drawImage(img, 0, 0, 48, 48);
    const px = ctx.getImageData(0, 0, 48, 48).data;
    // 12 hue buckets, weighted by how colourful each pixel is.
    const buckets = Array.from({ length: 12 }, () => ({ w: 0, s: 0 }));
    for (let i = 0; i < px.length; i += 4) {
      const [h, s, l] = rgbToHsl(px[i], px[i + 1], px[i + 2]);
      if (l < 0.08 || l > 0.95) continue;
      const w = s * (1 - Math.abs(l - 0.5));
      const b = buckets[Math.floor(h / 30) % 12];
      b.w += w;
      b.s += s * w;
    }
    let best = 0;
    buckets.forEach((b, i) => b.w > buckets[best].w && (best = i));
    const b = buckets[best];
    if (b.w < 1) return null;
    const sat = Math.min(0.85, Math.max(0.5, b.s / b.w));
    return hslToHex(best * 30 + 15, sat, 0.62);
  } catch {
    return null; // e.g. a picture from a site that doesn't allow reading it
  }
}
