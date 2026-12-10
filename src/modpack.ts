// A modpack file (.mrpack) for players: the server's mods that players need,
// with links to Modrinth, so the Modrinth App or Prism Launcher can set up a
// matching game in one go. Format: https://support.modrinth.com/en/articles/8802351

import * as modrinth from "./modrinth";
import type { McInfo, McMod } from "./types";

/** Only useful on the server, even though Modrinth says players may have them. */
const SERVER_TOOLS = new Set([
  "chunky", "spark", "fallingtree", "veinminer", "economycraft",
  // Terrain only happens on the server; on a player's PC these can even stop the game starting.
  "terralith", "tectonic", "lithosphere", "continents", "geophilic",
]);
/** Nice to have but heavy: players can untick them in the launcher. */
const OPTIONAL = new Set(["distanthorizons"]);

/** "Optimized": the Fabulously Optimized mods that also exist for NeoForge
 *  (faster rendering, more FPS, shaders, smoother everything). Each is looked up
 *  for the server's Minecraft version; ones without a NeoForge build are left out. */
export const OPTIMIZED = [
  "sodium", "sodium-extra", "reeses-sodium-options", "iris", "immediatelyfast", "entityculling",
  "moreculling", "ferrite-core", "modernfix-mvus", "lithium", "dynamic-fps", "better-block-entities",
  "cubes-without-borders", "entity-model-features", "entitytexturefeatures", "animaticarefabricated",
  "ixeris", "lambdynamiclights",
];
/** Fabric-only libraries that multi-loader jars list as needed; NeoForge doesn't use them. */
const FABRIC_ONLY = new Set(["P7dR8mSH" /* Fabric API */, "Ha28R6CL" /* Fabric Language Kotlin */]);

export type PackKind = "normal" | "optimized";

interface PackFile {
  path: string;
  hashes: { sha1: string; sha512: string };
  env: { client: string; server: string };
  downloads: string[];
  fileSize: number;
}

function packFile(v: modrinth.Version, optional: boolean, sha1?: string): PackFile | null {
  const f = (sha1 && v.files.find((x) => x.hashes.sha1 === sha1)) || modrinth.primaryFile(v);
  if (!f) return null;
  return {
    path: `mods/${f.filename}`,
    hashes: { sha1: f.hashes.sha1, sha512: f.hashes.sha512 },
    env: { client: optional ? "optional" : "required", server: "unsupported" },
    downloads: [f.url],
    fileSize: f.size,
  };
}

/** The newest NeoForge build of a mod plus everything it needs, or null if any part is missing. */
async function withDeps(id: string, gv: string, have: Set<string>, depth = 0): Promise<modrinth.Version[] | null> {
  const v = await modrinth.latestVersion(id, "neoforge", gv);
  if (!v) return null;
  if (v.dependencies.some((d) => d.dependency_type === "incompatible" && d.project_id && have.has(d.project_id))) return null;
  const out = [v];
  for (const d of v.dependencies) {
    if (d.dependency_type !== "required" || !d.project_id || have.has(d.project_id) || FABRIC_ONLY.has(d.project_id)) continue;
    if (out.some((x) => x.project_id === d.project_id)) continue;
    const sub = depth < 2 ? await withDeps(d.project_id, gv, new Set([...have, ...out.map((x) => x.project_id)]), depth + 1) : null;
    if (!sub) return null;
    out.push(...sub);
  }
  return out;
}

/** One mod in the pack, for showing what's in it. */
export interface PackEntry {
  title: string;
  icon: string | null;
  file: string;
  /** "join": needed to play on the server; "speed": an Optimized extra; "optional": players can untick it. */
  kind: "join" | "speed" | "optional";
}

export interface Modpack {
  kind: PackKind;
  gameVersion: string;
  neoforge: string;
  files: PackFile[];
  entries: PackEntry[];
  /** Jars Modrinth doesn't know: players have to copy these by hand. */
  unknown: string[];
}

/** Work out what goes in the pack (nothing is saved yet). */
export async function buildModpack(mods: McMod[], info: McInfo, kind: PackKind = "normal"): Promise<Modpack> {
  if (!info.neoforge) throw "Couldn't read the server's NeoForge version.";
  const on = mods.filter((m) => m.enabled);
  const found = await modrinth.identify(on.map((m) => m.sha1));
  const projs = await modrinth.projects([...new Set(Object.values(found).map((v) => v.project_id))]);
  const byId: Record<string, modrinth.Project> = Object.fromEntries(projs.map((p) => [p.id, p]));

  const files: PackFile[] = [];
  const kinds: Record<string, PackEntry["kind"]> = {}; // project id -> kind
  const have = new Set<string>(); // project ids in the pack (or on the server)
  const unknown: string[] = [];
  for (const m of on) {
    const v = found[m.sha1];
    const p = v && byId[v.project_id];
    if (!v || !p) {
      unknown.push(m.file);
      continue;
    }
    have.add(p.id);
    if (p.client_side === "unsupported" || SERVER_TOOLS.has(p.slug)) continue;
    const f = packFile(v, OPTIONAL.has(p.slug), m.sha1);
    if (!f) continue;
    files.push(f);
    kinds[p.id] = OPTIONAL.has(p.slug) ? "optional" : "join";
  }

  // Optimized: add the speed-up mods the server doesn't already have.
  if (kind === "optimized") {
    const wanted = (await modrinth.projects(OPTIMIZED)).filter((p) => !have.has(p.id));
    for (const p of wanted) {
      if (have.has(p.id)) continue; // pulled in as another one's dependency
      const vs = await withDeps(p.id, info.gameVersion, have).catch(() => null);
      if (!vs) continue;
      for (const v of vs) {
        if (have.has(v.project_id)) continue;
        const f = packFile(v, false);
        if (!f) continue;
        have.add(v.project_id);
        files.push(f);
        kinds[v.project_id] = "speed";
      }
    }
  }
  files.sort((a, b) => a.path.localeCompare(b.path));

  // Names and icons for the list.
  const missing = Object.keys(kinds).filter((id) => !byId[id]);
  for (const p of await modrinth.projects(missing).catch(() => [])) byId[p.id] = p;
  const order = { join: 0, optional: 1, speed: 2 };
  const entries: PackEntry[] = Object.entries(kinds)
    .map(([id, k]) => {
      const f = files.find((x) => x.downloads[0].includes(`/data/${id}/`));
      return { title: byId[id]?.title ?? f?.path.slice(5) ?? id, icon: byId[id]?.icon_url ?? null, file: f?.path.slice(5) ?? "", kind: k };
    })
    .sort((a, b) => order[a.kind] - order[b.kind] || a.title.localeCompare(b.title));

  return { kind, gameVersion: info.gameVersion, neoforge: info.neoforge, files, entries, unknown };
}

/** The .mrpack file itself, with the name players see in their launcher. */
export function packBytes(pack: Modpack, name: string): { bytes: Uint8Array; fileName: string } {
  const title = name.trim() || `Minecraft ${pack.gameVersion}`;
  const version = `${pack.gameVersion}-${new Date().toISOString().slice(0, 10)}`;
  const index = {
    formatVersion: 1,
    game: "minecraft",
    versionId: version,
    name: title,
    summary: pack.kind === "optimized" ? "Everything you need to join the server, plus Sodium, Iris and other speed-ups." : "Everything you need to join the server.",
    files: pack.files,
    dependencies: { minecraft: pack.gameVersion, neoforge: pack.neoforge },
  };
  const safe = title.replace(/[^A-Za-z0-9_-]+/g, "-").replace(/^-|-$/g, "") || "modpack";
  return { bytes: zip("modrinth.index.json", new TextEncoder().encode(JSON.stringify(index, null, 2))), fileName: `${safe}-${version}.mrpack` };
}

// --- A zip with one uncompressed file (all a .mrpack needs).

const CRC = (() => {
  const t = new Uint32Array(256);
  for (let n = 0; n < 256; n++) {
    let c = n;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    t[n] = c >>> 0;
  }
  return t;
})();

function crc32(data: Uint8Array): number {
  let c = 0xffffffff;
  for (const b of data) c = CRC[(c ^ b) & 0xff] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}

export function zip(name: string, data: Uint8Array): Uint8Array {
  const fname = new TextEncoder().encode(name);
  const crc = crc32(data);
  const local = 30 + fname.length;
  const central = 46 + fname.length;
  const out = new Uint8Array(local + data.length + central + 22);
  const v = new DataView(out.buffer);
  let o = 0;
  const u32 = (x: number) => (v.setUint32(o, x, true), (o += 4));
  const u16 = (x: number) => (v.setUint16(o, x, true), (o += 2));
  // Local file header
  u32(0x04034b50); u16(20); u16(0x0800); u16(0); u16(0); u16(0x21);
  u32(crc); u32(data.length); u32(data.length); u16(fname.length); u16(0);
  out.set(fname, o); o += fname.length;
  out.set(data, o); o += data.length;
  // Central directory
  const cd = o;
  u32(0x02014b50); u16(20); u16(20); u16(0x0800); u16(0); u16(0); u16(0x21);
  u32(crc); u32(data.length); u32(data.length); u16(fname.length); u16(0); u16(0); u16(0); u16(0); u32(0); u32(0);
  out.set(fname, o); o += fname.length;
  // End of central directory
  u32(0x06054b50); u16(0); u16(0); u16(1); u16(1); u32(central); u32(cd); u16(0);
  return out;
}

/** Download a file in the browser (the web version). */
export function downloadBlob(fileName: string, bytes: Uint8Array) {
  const url = URL.createObjectURL(new Blob([bytes as BlobPart], { type: "application/zip" }));
  const a = document.createElement("a");
  a.href = url;
  a.download = fileName;
  document.body.append(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 10_000);
}
