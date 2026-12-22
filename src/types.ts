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

/** Bee Swarm macro (Roblox + Revolution Macro on the server's virtual desktop). */
export interface BssStatus {
  /** The setup exists on the server. */
  installed: boolean;
  /** The virtual desktop is up. */
  desktop: boolean;
  /** Roblox (Sober) is open. */
  roblox: boolean;
  /** The Revolution Macro app is open. */
  macroApp: boolean;
  /** Honey last read by the macro. */
  honey: number | null;
  /** Honey made since the macro was started. */
  session: number | null;
  /** Seconds since the macro last wrote to its log. */
  logAgeSecs: number | null;
  /** The macro's last non-debug log line. */
  last: string | null;
  /** Macro apps installed on the virtual desktop (Flatpaks; Roblox left out). */
  apps?: BssApp[];
  config?: BssConfig;
  /** The virtual screen's size, when it's running. */
  screen?: { width: number; height: number } | null;
}

export interface BssApp {
  id: string;
  name: string;
  version: string;
}

export interface BssConfig {
  /** The macro app that runs (a Flatpak id). */
  activeMacro: string;
  resolution: "1366x768" | "1600x900" | "1920x1080";
  /** Open Roblox and the macro after the server restarts. */
  autostart: boolean;
  /** Press the macro's Start button once it has opened. */
  autoMacro: boolean;
  /** If the macro was running when the server went down, reopen it and press Start. */
  resume: boolean;
  /** Close and reopen everything every N hours (0 = off). */
  restartHours: number;
  /** Daily hours as "HH:MM", both empty when off. */
  runFrom: string;
  runUntil: string;
}

/** Revolution Macro's main settings, as simple values. */
export interface RevSettings {
  field: string;
  pattern: string;
  minutes: number;
  backpack: number;
  fields: string[];
  patterns: string[];
  webhookUrl: string;
  /** "dispensers.wealthClock", "quest.blackBear", "join.reconnectAfterHours", … */
  values: Record<string, boolean | number>;
}

export type BssInput =
  | { kind: "click" | "double" | "right" | "move"; x: number; y: number }
  | { kind: "scroll"; x: number; y: number; dir: "up" | "down"; amount?: number }
  | { kind: "key"; key: string }
  | { kind: "text"; text: string };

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
  newWorldOptions: ("size" | "difficulty" | "evil" | "rustsize")[];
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
  /** Terraria: "random", "corruption" or "crimson". */
  evil?: string;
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
  /** Old backups deleted from this PC after the copy (keeps the newest 3 per service). */
  pruned?: number;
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
  /** How many backup files each server has. */
  backupCounts?: [string, number][];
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
  /** Minecraft: the map (from squaremap). On unless turned off. */
  showMap?: boolean;
  /** Minecraft: recent deaths, on the map and as a list. On unless turned off. */
  showDeaths?: boolean;
  /** Minecraft: where online players are right now. Off unless turned on. */
  livePlayers?: boolean;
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

/** Economy tab (Minecraft shop mods such as EconomyCraft). */
export interface Trade {
  time: string;
  player: string;
  kind: "buy" | "sell" | "reward" | "pay" | "auction" | "order" | "other";
  amount: number;
  balanceAfter: number | null;
  item: string | null;
  count: number;
  detail: string;
}
export interface Wallet {
  name: string;
  balance: number;
  earned: number;
  spent: number;
}
export interface ItemTotal {
  item: string;
  bought: number;
  sold: number;
  spent: number;
  earned: number;
}
export interface Economy {
  shopMod: string | null;
  note: string | null;
  currency: string;
  trades: Trade[];
  wallets: Wallet[];
  items: ItemTotal[];
  moneyTotal: number;
  spentTotal: number;
  earnedTotal: number;
  days: number;
}

/** Playtime pay: money every few minutes for players who aren't AFK. */
export interface PlaytimePay {
  enabled: boolean;
  amount: number;
  /** For players who haven't moved (AFK); 0 = nothing. */
  afkAmount?: number;
  minutes: number;
  tips: boolean;
}
export interface PlaytimeStatus {
  config: PlaytimePay;
  recent: string[];
}

/** Shop editor (EconomyCraft). */
export interface ShopItem {
  id: string;
  category: string;
  buy: number;
  sell: number;
}
export interface ShopCategory {
  name: string;
  /** Display name players see (null = the key). */
  label?: string | null;
  icon: string | null;
  enabled: boolean;
  items: number;
  buyable: number;
}
export interface ShopData {
  /** The mod's own settings, as it stores them. */
  settings: Record<string, unknown>;
  items: ShopItem[];
  categories: ShopCategory[];
  rules: ShopRules;
}
/** How prices follow each other when one changes (the app's own setting). */
export interface ShopRules {
  /** Run the rules when saving prices (follow-on changes are shown first). */
  enabled: boolean;
  /** Changing a buy price sets the sell price to sellPercent of it (unless the sell price was set too). */
  sellFollowsBuy: boolean;
  sellPercent: number;
  /** Crafted items move by the same % as their ingredients. */
  craftedFollow: boolean;
  /** Round buy prices ($1,250 rather than $1,237). */
  niceNumbers: boolean;
  /** Items the rules never change. */
  fixed: string[];
  /** Prices by rarity. */
  rarity: RaritySettings;
}
/** PC & updates: Debian updates and restarting the server PC. */
export interface SystemPackage {
  name: string;
  from: string;
  to: string;
  security: boolean;
}
export interface SystemUpdates {
  /** The root helper is installed and the sudo rule works. */
  ready: boolean;
  /** Installed but older than this app's helper: run the setup again. */
  outdated: boolean;
  /** The one command to run once (with sudo). */
  setupCommand: string;
  packages: SystemPackage[];
  rebootRequired: boolean;
  running: boolean;
  lastTime: number | null;
  lastOk: boolean | null;
  log: string[];
  os: string;
  kernel: string;
  warning: string | null;
}
/** Prices for the server's extras: paid teleports and the Black Market. */
export interface ServerExtras {
  tpCost: number;
  hereCost: number;
  /** /trigger home: back to your bed or respawn anchor. */
  homeCost: number;
  blackMarketMultiplier: number;
  blackMarketSlots: number;
  /** New stock every this many hours (1, 2, 3, 4, 6, 8, 12 or 24). */
  blackMarketHours: number;
}
export type Rarity = "common" | "uncommon" | "rare" | "epic" | "legendary";
/** One rarity tier: "adjust by rarity" sets prices to the baseline times these. */
export interface RarityTier {
  name: Rarity;
  buy: number;
  sell: number;
  /** Off = can't be bought in the shop. */
  buyable: boolean;
  /** Off = the shop won't buy it from players. */
  sellable: boolean;
}
export interface RaritySettings {
  tiers: RarityTier[];
  /** Item id -> tier, for items moved by hand. */
  overrides: Record<string, Rarity>;
}
/** One price that changes, and why. */
export interface PriceDiff {
  id: string;
  oldBuy: number;
  oldSell: number;
  buy: number;
  sell: number;
  why: string;
}
export interface PricePreview {
  changes: PriceDiff[];
  notes: string[];
}
export interface PriceChange {
  id: string;
  buy: number;
  sell: number;
  /** The sell price was set by hand (so "sell follows buy" leaves it alone). */
  sellEdited?: boolean;
  /** Move the item to this category too. */
  category?: string;
}
/** Last 7 days: [sold to the shop, $ paid out, bought from the shop, $ taken in]. */
export type SalesStat = [number, number, number, number];
export interface ItemInfo {
  madeFrom: { id: string; count: number; per: number }[];
  usedIn: string[];
  materialBuy: number | null;
  materialSell: number | null;
  suggestedBuy: number | null;
  suggestedSell: number | null;
}
export interface HistoryEntry {
  file: string;
  time: number;
  label: string;
  size: number;
}
export interface PriceProfile {
  name: string;
  time: number;
}
export interface RareInfo {
  groups: { key: string; name: string; how: string; each: boolean }[];
  /** Locked item -> its unlock group key. */
  locked: Record<string, string>;
  /** Items the Black Market never offers. */
  blackMarketExclude: string[];
}

/** Mod settings: a mod's config file. */
export interface ConfigFile {
  path: string;
  owner: string;
  size: number;
  modified: number;
}

/** A shop / economy mod (or Paper plugin) found on the server. */
export interface EconomyMod {
  id: string;
  file: string;
  folder: string;
  /** The app reads its trades and has a full price editor (EconomyCraft). */
  full: boolean;
}
