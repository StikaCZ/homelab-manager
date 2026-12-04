import type { Service, Stats } from "./types";

const GiB = 1024 ** 3;

/** Roughly how much memory each game server needs to start and run.
 *  Minecraft and Rust match their mem_limit in compose.yaml; Terraria is what it uses with Infernum loaded. */
export const MEMORY_NEED: Record<string, number> = {
  minecraft: 6 * GiB,
  rust: 7 * GiB,
  terraria: 2.5 * GiB,
  // Catalog games
  valheim: 4.5 * GiB,
  palworld: 10 * GiB,
  factorio: 2 * GiB,
  paper: 3 * GiB,
  bedrock: 1.5 * GiB,
  satisfactory: 8 * GiB,
  zomboid: 4.5 * GiB,
  enshrouded: 6 * GiB,
  vrising: 5 * GiB,
  corekeeper: 1.5 * GiB,
  sevendays: 8 * GiB,
  cs2: 3 * GiB,
  modpack: 5 * GiB,
};

/** Only game servers are ever suggested for stopping — never Jellyfin, n8n, etc. */
export const GAMES = new Set(Object.keys(MEMORY_NEED));

/** Keep this much free for the system and the other services. */
export const HEADROOM = 0.5 * GiB;

export interface Candidate {
  service: Service;
  memUsed: number;
}

export interface GuardCheck {
  need: number;
  free: number;
  candidates: Candidate[];
  /** ids pre-selected: the fewest (biggest first) that make enough room */
  suggested: string[];
}

/** Returns null when starting `target` fits (or we can't tell), otherwise what to do about it. */
export function checkStart(target: Service, services: Service[], stats: Stats | null): GuardCheck | null {
  const need = MEMORY_NEED[target.id];
  if (!need || !stats) return null;
  const free = stats.host.memTotal - stats.host.memUsed;
  if (free - HEADROOM >= need) return null;

  // What a running server uses now; if there's no sample for it yet, assume its usual size.
  const usedBy = (s: Service) =>
    stats.containers.filter((c) => s.containers.includes(c.name)).reduce((t, c) => t + c.memUsed, 0) ||
    MEMORY_NEED[s.id] ||
    0;
  const candidates = services
    .filter((s) => s.id !== target.id && GAMES.has(s.id) && s.state === "running")
    .map((s) => ({ service: s, memUsed: usedBy(s) }))
    .sort((a, b) => b.memUsed - a.memUsed);

  const suggested: string[] = [];
  let room = free - HEADROOM;
  for (const c of candidates) {
    if (room >= need) break;
    suggested.push(c.service.id);
    room += c.memUsed;
  }
  return { need, free, candidates, suggested };
}
