export type Action = "start" | "stop" | "restart";
/** Anything that can be in progress on a service. */
export type Job = Action | "update" | "backup" | "restore";

export interface Backup {
  file: string;
  size: number;
  /** Unix seconds */
  created: number;
}

export interface ConnectionInfo {
  host: string;
  dockerVersion: string;
  /** The server's processor (uname -m): x86_64, aarch64, armv7l… */
  arch?: string;
  /** Local mode (web version on the server itself): no SSH. */
  local?: boolean;
}

export interface Service {
  id: string;
  name: string;
  url: string | null;
  /** running | stopped | restarting | partial | paused | … */
  state: string;
  status: string;
  image: string;
  ports: string[];
  containers: string[];
  /** The folder its compose file is in, wherever that is. */
  dir?: string;
}

export interface HostStats {
  cpuPercent: number;
  cpuCores: number;
  load1: number;
  memTotal: number;
  memUsed: number;
  diskTotal: number;
  diskUsed: number;
  uptimeSecs: number;
}

export interface ContainerStats {
  name: string;
  /** 100 = one full core */
  cpuPercent: number;
  memUsed: number;
}

export interface Stats {
  host: HostStats;
  containers: ContainerStats[];
}

export interface McMod {
  file: string;
  enabled: boolean;
  size: number;
  sha1: string;
}

export interface McInfo {
  loader: string;
  gameVersion: string;
  /** "26.3.0.119" (null if it couldn't be read, or not a NeoForge server). */
  neoforge: string | null;
  /** "mods", or "plugins" on Paper servers. */
  folder: "mods" | "plugins";
}

/** Mods put aside when Minecraft was upgraded. */
export interface OldMods {
  /** The Minecraft version they were for. */
  gameVersion: string;
  mods: McMod[];
}

export interface TmodMod {
  workshopId: string | null;
  name: string;
  enabled: boolean;
  size: number;
}

export interface SecurityReport {
  checks: { id: string; ok: boolean | null; detail: string; target: string | null }[];
  tunnels: { id: string; address: string; state: string }[];
  jellyfinNoPassword: string[] | null;
}

export interface SummaryConfig {
  enabled: boolean;
  day: number;
  hour: number;
  phone: boolean;
  discord: boolean;
  name: string;
}

export interface SummaryStatus {
  config: SummaryConfig;
  hasPhone: boolean;
  hasDiscord: boolean;
}

export interface AutoUpdateConfig {
  enabled: boolean;
  hour: number;
  servers: string[];
}

export interface AutoUpdateStatus {
  config: AutoUpdateConfig;
  running: boolean;
  recent: { time: string; result: "UPDATED" | "UP-TO-DATE" | "SKIPPED" | "FAILED"; id: string; detail: string }[];
}

export interface JoinNotify {
  enabled: boolean;
  leaves: boolean;
  phone: boolean;
  discord: boolean;
  skip: string[];
}

export interface JoinNotifyStatus {
  config: JoinNotify;
  hasPhone: boolean;
  hasDiscord: boolean;
}

export interface JfDashboard {
  needsKey?: boolean;
  base?: string;
  counts?: { movies: number; shows: number; episodes: number };
  recent?: { id: string; kind: "movie" | "show"; title: string; detail: string; added: string | null; newEpisodes: number }[];
  watching?: { user: string; title: string; device: string; percent: number | null; paused: boolean }[];
}

export interface MediaItem {
  path: string;
  size: number;
  kind: "movie" | "episode";
  title: string;
  year: number | null;
  season: number | null;
  episode: number | null;
  subs: [string, string][];
}

export interface MediaProgress {
  index: number;
  percent: number;
  state: "copying" | "done" | "failed" | "skipped";
  message: string | null;
}

export interface HealthIssue {
  level: "bad" | "warn" | "info";
  kind: string;
  target: string | null;
  title: string;
  detail: string;
}

export interface PublicStatus {
  state: "no-agent" | "off" | "pending" | "on" | "problem" | "unsupported";
  address?: string | null;
  detail?: string | null;
}

export interface AppUpdateInfo {
  canUpdate: boolean;
  fromLauncher: boolean;
  newerCode: boolean;
  installedAt: number | null;
  project: string;
}

export interface WorkshopItem {
  id: string;
  title: string;
  image: string | null;
  subscriptions: number;
  size: number;
  description: string;
}

export interface NightlyStatus {
  available: boolean;
  enabled: boolean;
  hour: number | null;
  running: boolean;
  lastRun: string | null;
  results: { id: string; ok: boolean; detail: string }[];
}

export interface RustPlugin {
  name: string;
  enabled: boolean;
  size: number;
  version: string | null;
  author: string | null;
}

export interface Player {
  id: string;
  name: string;
  ping: number | null;
  address: string | null;
  connectedSecs: number | null;
  violation: number | null;
}

export interface PlayerEvent {
  time: string;
  kind: "join" | "leave" | "chat" | "warn" | "kick" | "ban";
  player: string;
  text: string;
}

export interface PlayersSnapshot {
  online: Player[];
  events: PlayerEvent[];
  bans: { id: string; name: string; reason: string | null }[];
  whitelist: string[] | null;
  actions: string[];
  notes: string[];
}

export interface VersionInfo {
  kind: "docker" | "tmodloader" | "neoforge" | "rust";
  product: string;
  current: string | null;
  latest: string | null;
  available: string[];
  note: string | null;
  /** NeoForge: a newer Minecraft is out; the NeoForge version that runs it. */
  upgrade?: string | null;
  /** How to show a version in the list ("26.3.0.119 · Minecraft 26.3"). */
  labels?: Record<string, string>;
}

export interface AlertChecks {
  crash: boolean;
  disk: boolean;
  mem: boolean;
  backup: boolean;
  cheat: boolean;
}

export interface AlertsStatus {
  available: boolean;
  enabled: boolean;
  url: string | null;
  checks: AlertChecks;
  diskPct: number;
  memPct: number;
  discordWebhook: string;
  announce: boolean;
}

export interface GameField {
  key: string;
  label: string;
  kind: "number" | "text" | "bool" | "select";
  value: string;
  options: [string, string][];
  min: number | null;
  max: number | null;
  help: string;
  /** Heading it's shown under ("Basics", "Performance"…). */
  group?: string;
}

export interface GameWorld {
  id: string;
  name: string;
  detail: string;
  current: boolean;
}

export interface GameSettings {
  fields: GameField[];
  worlds: GameWorld[];
  newWorldOptions: ("size" | "difficulty" | "rustsize")[];
  running: boolean;
  /** Worlds can be listed, loaded and made here (default: yes). */
  hasWorlds?: boolean;
  /** Minecraft: live game rules. */
  gameRules?: boolean;
  /** Saving applies by itself (the server is recreated). */
  appliesLive?: boolean;
}

/** Minecraft game rules: changed live over RCON. */
export interface GameRule {
  key: string;
  label: string;
  kind: "bool" | "number";
  value: string;
  min: number | null;
  max: number | null;
  group: string;
  help: string;
}
export interface GameRules {
  available: boolean;
  note: string | null;
  rules: GameRule[];
}

export interface NewWorld {
  name: string;
  seed: string;
  size: string;
  difficulty: string;
}

export interface CatalogInput {
  key: string;
  label: string;
  kind: "text" | "password" | "number" | "path";
  default: string;
  optional: boolean;
  help: string;
}

export interface CatalogTemplate {
  id: string;
  name: string;
  category: "game" | "app";
  description: string;
  memoryGb: number;
  ports: { port: number; proto: string }[];
  inputs: CatalogInput[];
  connect: string;
  /** Only runs on Intel/AMD (x86-64) servers. */
  x86Only?: boolean;
}

export interface LastCopy {
  time: number;
  ok: boolean;
  files: number;
  bytes: number;
  error: string | null;
}

export interface OffsiteStatus {
  enabled: boolean;
  dest: string;
  lastCopy: LastCopy | null;
  storedBytes: number;
  storedFiles: number;
}

export interface AppSettings {
  sshHost: string;
  lanIp: string;
  tailscaleIp: string;
  offsiteEnabled: boolean;
  offsiteDest: string | null;
  useAppKey: boolean;
  serverHome: string;
  setupDone: boolean;
  name: string;
  icon: string;
  color: string;
  welcomed: boolean;
  theme: string;
  /** Look, server cards and dashboard (see ui.ts); null until first saved. */
  ui?: unknown;
  /** Web version in local mode: the user it manages this machine as (no SSH). */
  localUser?: string | null;
}

export interface ServerProbe {
  addresses: string[];
  tailscale: string | null;
  hostname: string;
}

export interface Schedule {
  service: string;
  action: "restart" | "start" | "stop";
  /** 0 = Sunday … 6 = Saturday; empty = every day */
  days: number[];
  hour: number;
  minute: number;
}

export interface DiskReport {
  total: number;
  used: number;
  backups: [string, number][];
  trash: [string, number][];
  imagesTotal: number;
  imagesReclaimable: number;
  leftovers: { path: string; what: string; size: number }[];
  /** Some folders took too long to measure; their sizes are left out. */
  partial?: boolean;
}

export interface PlaySession {
  start: string;
  end: string | null;
  secs: number;
  ip: string;
}

export interface PlayerStats {
  name: string;
  steamId: string | null;
  ips: string[];
  firstSeen: string;
  lastSeen: string;
  sessions: number;
  totalSecs: number;
  online: boolean;
  recent: PlaySession[];
}

export interface PlayerHistory {
  tracking: boolean;
  players: PlayerStats[];
}

export interface JellyfinStatus {
  needsKey?: boolean;
  server?: { name: string; version: string };
  libraries?: { name: string; type: string; paths: string[] }[];
  /** "homelab" (our theme) | "custom" (someone else's CSS) | "" */
  theme?: string;
  gpu?: string;
  plugins?: { name: string; version: string; status: string }[];
}

export interface SetupCheck {
  connected: boolean;
  error: string | null;
  hostname: string;
  user: string;
  home: string;
  docker: boolean;
  dockerAccess: boolean;
  homelabDir: boolean;
  lanIps: string[];
  tailscale: string | null;
  python: boolean;
  /** "ID ID_LIKE" from /etc/os-release, e.g. "ubuntu debian". */
  os: string;
  arch: string;
}

export interface AppKey {
  path: string;
  publicKey: string;
  created: boolean;
}

export interface BlockedIp {
  ip: string;
  note: string;
  date: string;
}

export interface StatusServer {
  id: string;
  name: string;
  address: string;
  how: string;
}

export interface StatusConfig {
  title: string;
  showNames: boolean;
  servers: StatusServer[];
  icon?: string;
  color?: string;
  /** dark | light | midnight | auto */
  theme?: string;
  /** plain | glow | gradient | stripes */
  background?: string;
  /** list | grid */
  layout?: string;
  /** Shown at the top of the page. */
  message?: string;
}

export interface StatusInfo {
  enabled: boolean;
  config: StatusConfig | null;
  url: string;
}

/** A compose stack outside /opt/homelab that could be moved in. */
export interface AdoptCandidate {
  project: string;
  dir: string;
  file: string;
  /** Why it can't be added (empty = it can). */
  problems: string[];
}

/** Web version: is there a newer release, and can it update itself? */
export interface WebUpdateInfo {
  current: string;
  latest: string | null;
  newer: boolean;
  /** The server it manages is the one running it, so "Update now" works. */
  canUpdate: boolean;
  composeDir: string | null;
  releaseUrl: string;
}

/** "Open on my router" (UPnP) for a game. */
export interface RouterStatus {
  state: "on" | "off" | "no-upnp" | "refused" | "unsupported";
  address?: string | null;
  detail?: string | null;
  behindCgnat?: boolean;
}

/** Map tab: a game's world. */
export interface GameMap {
  seed: string | null;
  size: string | null;
  version: string | null;
  world: string | null;
  image: string | null;
  links: { label: string; url: string }[];
  note: string | null;
  /** The picture is being drawn: look again in a few seconds. */
  drawing?: boolean;
}

/** Update notifications (Alerts page). */
export interface GameWatch {
  enabled: boolean;
  wipe: boolean;
  phone: boolean;
  discord: boolean;
}
export interface GameWatchStatus {
  config: GameWatch;
  hasPhone: boolean;
  hasDiscord: boolean;
}

/** Chunky: generating the Minecraft world ahead of time (World tab). */
export interface ChunkyTask {
  world: string;
  state: "running" | "paused" | "done";
  chunks: number;
  percent: number;
  eta: string | null;
  rate: number | null;
  shape: string | null;
  radius: number | null;
  center: [number, number] | null;
}
export interface ChunkyStatus {
  installed: boolean;
  online: boolean;
  note: string | null;
  tasks: ChunkyTask[];
  selection: ChunkyTask | null;
  players: number;
  autoPause: boolean;
  oldAuto: boolean;
  /** Distant Horizons far-away view pre-generation (null if the mod isn't installed). */
  dh: DhStatus | null;
}
export interface DhStatus {
  running: boolean;
  wanted: boolean;
  finished: boolean;
  world: string | null;
  radius: number | null;
  center: [number, number] | null;
  percent: number | null;
  eta: string | null;
  rate: number | null;
}
export interface DhStart {
  world: "overworld" | "the_nether" | "the_end";
  radius: number;
  center: "spawn" | "chunky" | "custom";
  x?: number;
  z?: number;
}
export interface ChunkyStart {
  world: "overworld" | "the_nether" | "the_end";
  shape: "square" | "circle";
  radius: number;
  center: "spawn" | "custom";
  x?: number;
  z?: number;
}

/** Minecraft health (Overview tab): why it crashed, memory, lag, restart countdown. */
export interface CrashFinding {
  kind: "memory" | "mod" | "missing" | "clash" | "other";
  title: string;
  detail: string;
  modId: string | null;
  modFile: string | null;
}
export interface CrashCheck {
  running: boolean;
  restarts: number;
  startedAt: string | null;
  crashFile: string | null;
  crashTime: number | null;
  crashIsOld: boolean;
  crashesToday: number;
  findings: CrashFinding[];
  evidence: string[];
}
export interface McMemory {
  javaMax: number;
  javaMin: number;
  containerLimit: number;
  containerUsed: number;
  heapLive: number | null;
  heapMax: number | null;
  hostTotal: number;
  hostAvailable: number;
  maxAllowed: number;
  running: boolean;
}
export interface WorldTps {
  name: string;
  tps: number;
  mspt: number;
}
export interface McLag {
  online: boolean;
  note: string | null;
  overall: WorldTps | null;
  worlds: WorldTps[];
  players: number;
}
export interface RestartStatus {
  active: boolean;
  at: number | null;
  stage: "counting" | "saving" | "restarting" | "done" | "cancelled" | "failed" | null;
  note: string | null;
}

/** Disk page: drive health and moving Minecraft to another disk. */
export interface DriveHealth {
  verdict: "good" | "watch" | "bad";
  passed: boolean | null;
  hours: number | null;
  temperature: number | null;
  reallocated: number | null;
  pending: number | null;
  uncorrectable: number | null;
  cableErrors: number | null;
  lifeLeft: number | null;
  notes: string[];
}
export interface Drive {
  name: string;
  model: string;
  size: number;
  ssd: boolean;
  transport: string;
  system: boolean;
  inUse: boolean;
  mounts: string[];
  prepared: boolean;
  partition: string | null;
  health: DriveHealth | null;
}
export interface MoveStatus {
  stage: "copying" | "stopping" | "switching" | "starting" | "done" | "failed";
  note: string | null;
  active: boolean;
}
export interface DrivesReport {
  drives: Drive[];
  note: string | null;
  minecraftSize: number;
  minecraftOn: string | null;
  oldCopy: boolean;
  moving: MoveStatus | null;
}

/** Logs tab: other things to read besides the live output. */
export interface LogSource {
  key: string;
  label: string;
  group: "App" | "Earlier" | "Crashes" | "Background";
}

/** Any server's health (Overview tab): CPU, memory, restarts, recent errors. */
export interface ContainerHealth {
  name: string;
  state: string;
  health: string | null;
  restarts: number;
  oomKilled: boolean;
  exitCode: number;
  startedAt: string | null;
  /** Percent of the whole server. */
  cpu: number | null;
  memUsed: number | null;
  memLimit: number;
}
export interface ServiceHealth {
  containers: ContainerHealth[];
  cores: number;
  hostTotal: number;
  hostAvailable: number;
  errorsLastHour: number;
  warningsLastHour: number;
  recentErrors: string[];
  verdict: "good" | "watch" | "bad";
  notes: string[];
}

/** Mods tab for other games (Valheim, Don't Starve Together, Project Zomboid, Luanti). */
export interface GameMod {
  id: string;
  name: string;
  version: string | null;
  url: string | null;
}
export interface GameMods {
  source: "thunderstore" | "workshop" | "contentdb";
  browseUrl: string;
  pasteHint: string;
  canSearch: boolean;
  mods: GameMod[];
  notes: string[];
}
export interface GameModHit {
  reference: string;
  title: string;
  description: string;
  author: string;
  icon: string | null;
  downloads: number | null;
}

/** Live Minecraft map (squaremap), shown in the Map tab. */
export interface LiveMap {
  installed: boolean;
  port: number | null;
  running: boolean;
  answering: boolean;
  lanIp: string;
}

/** Minecraft world border (World tab). */
export interface WorldBorder {
  available: boolean;
  note: string | null;
  centerX: number;
  centerZ: number;
  size: number;
  off: boolean;
  players: { name: string; x: number; z: number }[];
  /** Chunky's area: [x, z, radius, shape]. */
  chunky: [number, number, number, string] | null;
}
