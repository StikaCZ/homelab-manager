// Tiny client for Modrinth's public API (no account or key needed).
// Docs: https://docs.modrinth.com/api/

const API = "https://api.modrinth.com/v2";

export interface Hit {
  project_id: string;
  slug: string;
  title: string;
  description: string;
  author: string;
  downloads: number;
  icon_url: string | null;
}

export interface ModFile {
  url: string;
  filename: string;
  primary: boolean;
  hashes: { sha1: string; sha512: string };
  size: number;
}

export interface Version {
  id: string;
  project_id: string;
  version_number: string;
  /** "release", "beta" or "alpha". */
  version_type?: string;
  files: ModFile[];
  dependencies: { project_id: string | null; version_id: string | null; dependency_type: string }[];
}

export interface Project {
  id: string;
  slug: string;
  title: string;
  icon_url: string | null;
  client_side: "required" | "optional" | "unsupported" | "unknown";
}

async function get<T>(path: string): Promise<T> {
  const r = await fetch(API + path);
  if (!r.ok) throw `Modrinth answered ${r.status}`;
  return r.json();
}

/** Modrinth's mod categories, with friendlier names. */
export const CATEGORIES: [string, string][] = [
  ["technology", "Tech"],
  ["magic", "Magic"],
  ["adventure", "Adventure"],
  ["worldgen", "World gen"],
  ["mobs", "Mobs"],
  ["equipment", "Gear"],
  ["food", "Food"],
  ["decoration", "Building"],
  ["storage", "Storage"],
  ["transportation", "Transport"],
  ["optimization", "Performance"],
  ["utility", "Utility"],
  ["game-mechanics", "Gameplay"],
  ["economy", "Economy"],
  ["management", "Server admin"],
  ["library", "Libraries"],
];

/** What a Paper server can run. */
const PLUGIN_LOADERS = ["paper", "purpur", "spigot", "bukkit"];

export type Sort = "relevance" | "downloads" | "follows" | "newest" | "updated";
export const PAGE = 50;

/** Server-compatible mods for this loader + Minecraft version. */
export function search(
  query: string,
  loader: string,
  gameVersion: string,
  opts: { category?: string; sort?: Sort; offset?: number } = {},
): Promise<{ hits: Hit[]; total_hits: number }> {
  // Paper servers use plugins (which also come as Spigot/Bukkit/Purpur builds); the rest use mods.
  const plugins = loader === "paper";
  const facets: string[][] = plugins
    ? [PLUGIN_LOADERS.map((l) => `categories:${l}`), [`versions:${gameVersion}`], ["project_type:plugin"]]
    : [
        [`categories:${loader}`],
        [`versions:${gameVersion}`],
        ["project_type:mod"],
        ["server_side:required", "server_side:optional"], // skip client-only mods
      ];
  if (opts.category) facets.push([`categories:${opts.category}`]);
  const index = opts.sort ?? (query ? "relevance" : "downloads");
  const q = new URLSearchParams({ query, limit: String(PAGE), offset: String(opts.offset ?? 0), index, facets: JSON.stringify(facets) });
  return get(`/search?${q}`);
}

/** Newest version of a project that fits the server, or null. */
export async function latestVersion(projectId: string, loader: string, gameVersion: string): Promise<Version | null> {
  const loaders = loader === "paper" ? PLUGIN_LOADERS : [loader];
  const q = new URLSearchParams({ loaders: JSON.stringify(loaders), game_versions: JSON.stringify([gameVersion]) });
  const versions = await get<Version[]>(`/project/${encodeURIComponent(projectId)}/version?${q}`);
  // Newest stable build; only use a beta/alpha when the mod has no stable one for this version.
  return versions.find((v) => v.version_type === "release") ?? versions[0] ?? null;
}

export function primaryFile(v: Version): ModFile | undefined {
  return v.files.find((f) => f.primary) ?? v.files[0];
}

/** Which Modrinth versions the installed jars are (by SHA-1). Unknown jars are simply missing. */
export async function identify(sha1s: string[]): Promise<Record<string, Version>> {
  if (sha1s.length === 0) return {};
  const r = await fetch(`${API}/version_files`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ hashes: sha1s, algorithm: "sha1" }),
  });
  if (!r.ok) throw `Modrinth answered ${r.status}`;
  return r.json();
}

export async function projects(ids: string[]): Promise<Project[]> {
  if (ids.length === 0) return [];
  return get(`/projects?${new URLSearchParams({ ids: JSON.stringify(ids) })}`);
}

export function compact(n: number): string {
  return n >= 1e6 ? `${(n / 1e6).toFixed(1)}M` : n >= 1e3 ? `${Math.round(n / 1e3)}k` : String(n);
}
