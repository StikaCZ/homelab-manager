import type { UiPrefs } from "./ui";
import { downloadBlob } from "./modpack";
import type { OldMods, Action, AlertChecks, AlertsStatus, AppKey, BlockedIp, StatusConfig, StatusInfo, AppSettings, SetupCheck, JellyfinStatus, BssStatus, BssApp, BssConfig, BssInput, RevSettings, PlayerHistory, Backup, CatalogTemplate, DiskReport, Schedule, ServerProbe, LastCopy, OffsiteStatus, GameSettings, NewWorld, ConnectionInfo, McInfo, McMod, NightlyStatus, PlayersSnapshot, RustPlugin, Service, Stats, TmodMod, VersionInfo, WorkshopItem, AppUpdateInfo, HealthIssue, PublicStatus, MediaItem, MediaProgress, JfDashboard, JoinNotify, JoinNotifyStatus, SummaryConfig, SummaryStatus, AutoUpdateConfig, AutoUpdateStatus, SecurityReport, AdoptCandidate, WebUpdateInfo, RouterStatus, GameMap, GameWatch, GameWatchStatus, ChunkyStatus, ChunkyStart, DhStart, CrashCheck, McMemory, McLag, RestartStatus, DrivesReport, LogSource, ServiceHealth, GameMods, GameModHit, GameRules, LiveMap, WorldBorder, Economy, PlaytimePay, PlaytimeStatus, ShopData, ShopRules, PriceChange, PricePreview, Rarity, ServerExtras, SystemUpdates, SalesStat, ItemInfo, HistoryEntry, PriceProfile, RareInfo, ConfigFile, EconomyMod } from "./types";

/** True inside the Tauri window; false in a plain browser (design preview). */
export const inTauri = "__TAURI_INTERNALS__" in window;
/** True in the web version (Docker image): built with VITE_WEB=1, talks to /api. */
export const inWeb = import.meta.env.VITE_WEB === "1";

/** A page's last result, kept in this browser so it can show at once next time. */
export function cached<T>(key: string): T | null {
  try {
    const v = localStorage.getItem(key);
    return v ? (JSON.parse(v) as T) : null;
  } catch {
    return null;
  }
}
export function remember(key: string, value: unknown): void {
  try {
    localStorage.setItem(key, JSON.stringify(value));
  } catch {
    /* storage full or blocked: it just loads normally next time */
  }
}

/** Copy to the clipboard. Browsers only allow navigator.clipboard on https or
 *  localhost, so the web version on http://<server>:8080 needs the old way. */
export async function copyText(text: string): Promise<void> {
  try {
    if (navigator.clipboard && window.isSecureContext) return await navigator.clipboard.writeText(text);
  } catch {
    /* fall through */
  }
  const ta = document.createElement("textarea");
  ta.value = text;
  ta.setAttribute("readonly", "");
  ta.style.position = "fixed";
  ta.style.opacity = "0";
  document.body.appendChild(ta);
  ta.select();
  try {
    document.execCommand("copy");
  } finally {
    ta.remove();
  }
}

/** The web version tells the login screen when the session ran out. */
export const LOGGED_OUT = "hm-logged-out";

async function webCall<T>(url: string, body: BodyInit, headers: Record<string, string>): Promise<T> {
  const r = await fetch(url, { method: "POST", headers, body, credentials: "same-origin" });
  if (r.status === 401) window.dispatchEvent(new Event(LOGGED_OUT));
  const data = await r.json().catch(() => null);
  if (!r.ok) throw (data && typeof data.error === "string" ? data.error : `The server answered ${r.status}.`);
  return data as T;
}

async function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (inWeb) return webCall<T>(`/api/cmd/${cmd}`, JSON.stringify(args ?? {}), { "Content-Type": "application/json" });
  const core = await import("@tauri-apps/api/core");
  return core.invoke<T>(cmd, args);
}

export interface Api {
  checkConnection(): Promise<ConnectionInfo>;
  appUpdateInfo(): Promise<AppUpdateInfo>;
  healthCheck(): Promise<HealthIssue[]>;
  jfDashboard(): Promise<JfDashboard>;
  joinNotifyGet(): Promise<JoinNotifyStatus>;
  summaryGet(): Promise<SummaryStatus>;
  securityCheck(): Promise<SecurityReport>;
  securityFix(action: string, target: string): Promise<string>;
  summarySet(config: SummaryConfig): Promise<void>;
  summarySendNow(config: SummaryConfig): Promise<string>;
  autoupdateGet(): Promise<AutoUpdateStatus>;
  autoupdateSet(config: AutoUpdateConfig): Promise<void>;
  autoupdateRunNow(): Promise<void>;
  joinNotifySet(config: JoinNotify): Promise<void>;
  /** Native file/folder picker. */
  mediaPick(folders: boolean): Promise<string[]>;
  /** Files dropped on the window. Returns a function that stops listening. */
  onFileDrop(cb: (paths: string[]) => void, hover?: (over: boolean) => void): Promise<() => void>;
  onMediaProgress(cb: (p: MediaProgress) => void): Promise<() => void>;
  mediaGuess(paths: string[]): Promise<MediaItem[]>;
  mediaUpload(items: MediaItem[]): Promise<string>;
  mediaCancel(): Promise<void>;
  publicStatus(id: string): Promise<PublicStatus>;
  publicSet(id: string, on: boolean): Promise<PublicStatus>;
  /** "Open on my router" (UPnP port forwarding). */
  routerStatus(id: string): Promise<RouterStatus>;
  routerSet(id: string, on: boolean): Promise<RouterStatus>;
  appUpdate(): Promise<string>;
  appRestart(): Promise<void>;
  listServices(): Promise<Service[]>;
  serviceAction(id: string, action: Action): Promise<void>;
  getLogs(id: string, lines: number): Promise<string>;
  getStats(): Promise<Stats>;
  updateService(id: string): Promise<{ updated: boolean }>;
  backupService(id: string): Promise<string>;
  listBackups(id: string): Promise<Backup[]>;
  restoreBackup(id: string, file: string): Promise<void>;
  /** Mods for any Minecraft server: `server` is its id ("minecraft", "paper", "fabric"…). */
  mcInfo(server: string): Promise<McInfo>;
  /** Give the user a file: a Save dialog in the desktop app, a download in the browser. False if they cancelled. */
  saveFile(fileName: string, bytes: Uint8Array): Promise<boolean>;
  mcOldMods(server: string): Promise<OldMods[]>;
  mcOldModsRemove(server: string, gameVersion: string): Promise<void>;
  mcListMods(server: string): Promise<McMod[]>;
  mcSetEnabled(server: string, file: string, enabled: boolean): Promise<void>;
  mcRemoveMod(server: string, file: string): Promise<void>;
  mcInstallUrl(server: string, url: string, file: string, sha512: string): Promise<void>;
  mcUploadMod(server: string, file: File): Promise<void>;
  tmList(): Promise<TmodMod[]>;
  tmSetEnabled(name: string, enabled: boolean): Promise<void>;
  tmInstall(link: string): Promise<string>;
  tmRemove(workshopId: string): Promise<void>;
  tmUpdateAll(): Promise<void>;
  tmWorkshopInfo(ids: string[]): Promise<WorkshopItem[]>;
  tmSearch(query: string): Promise<WorkshopItem[]>;
  nightlyStatus(): Promise<NightlyStatus>;
  nightlySet(enabled: boolean, hour: number): Promise<void>;
  nightlyRunNow(): Promise<void>;
  rustList(): Promise<RustPlugin[]>;
  rustSetEnabled(name: string, enabled: boolean): Promise<void>;
  rustRemove(name: string): Promise<void>;
  rustInstall(downloadUrl: string): Promise<string>;
  rustSearch(query: string, page: number): Promise<string>;
  playersSnapshot(game: string): Promise<PlayersSnapshot>;
  playersHistory(game: string): Promise<PlayerHistory>;
  ipbanList(): Promise<BlockedIp[]>;
  statusGet(): Promise<StatusInfo>;
  statusSave(enabled: boolean, config: StatusConfig): Promise<string>;
  ipbanAdd(ip: string, note: string): Promise<string>;
  ipbanRemove(ip: string): Promise<string>;
  jfStatus(): Promise<JellyfinStatus>;
  bssStatus(): Promise<BssStatus>;
  bssAction(action: "start" | "stop" | "restart"): Promise<void>;
  bssScreenshot(quality?: number): Promise<string | null>;
  bssLogs(lines: number): Promise<string>;
  bssInput(input: BssInput): Promise<void>;
  bssInstallUrl(url: string): Promise<{ app: BssApp }>;
  bssInstallFile(file: File): Promise<{ app: BssApp }>;
  bssRemove(id: string): Promise<void>;
  bssSetActive(id: string): Promise<void>;
  bssConfigSet(config: Partial<BssConfig>): Promise<{ config: BssConfig }>;
  bssRevGet(): Promise<RevSettings>;
  bssRevSet(changes: { values?: Record<string, boolean | number>; webhookUrl?: string; field?: string; pattern?: string; minutes?: number; backpack?: number }): Promise<{ restarted: boolean }>;
  jfSetKey(key: string): Promise<void>;
  jfApply(action: string, opts: { css?: string; plugins?: string[]; libraries?: { name: string; kind: string; path: string }[]; language?: string }): Promise<string>;
  playersTrackingEnable(): Promise<void>;
  versionsInfo(id: string): Promise<VersionInfo>;
  alertsStatus(): Promise<AlertsStatus>;
  catalogList(): Promise<CatalogTemplate[]>;
  offsiteStatus(): Promise<OffsiteStatus>;
  offsiteSet(enabled: boolean, dest: string): Promise<void>;
  offsiteCopy(): Promise<LastCopy>;
  catalogAddCustom(id: string, compose: string, env: string, start: boolean): Promise<string>;
  /** Servers outside /opt/homelab that could be moved in. */
  adoptScan(): Promise<AdoptCandidate[]>;
  adoptRun(project: string): Promise<string>;
  adoptAdd(dir: string, start: boolean): Promise<string>;
  catalogAdd(template: string, values: Record<string, string>, start: boolean): Promise<string>;
  catalogRemove(id: string): Promise<string>;
  gameSettings(id: string): Promise<GameSettings>;
  gameSettingsSave(id: string, values: Record<string, string>): Promise<string>;
  gameWorldLoad(id: string, world: string): Promise<string>;
  gameWorldNew(id: string, world: NewWorld): Promise<string>;
  gameWorldDelete(id: string, world: string): Promise<string>;
  alertsSet(enabled: boolean, checks: AlertChecks, diskPct: number, memPct: number, discordWebhook: string, announce: boolean): Promise<void>;
  settingsGet(): Promise<AppSettings>;
  brandSet(name: string, icon: string, color: string, theme: string): Promise<void>;
  welcomeReset(): Promise<void>;
  /** Save look, server-card and dashboard choices. */
  uiSet(ui: UiPrefs): Promise<void>;
  /** Bring the app's scripts on the server up to date (after an app update). */
  scriptsRefresh(): Promise<number>;
  /** Web version only: newer release? / pull it and restart. */
  webUpdateInfo(): Promise<WebUpdateInfo>;
  webUpdateRun(): Promise<void>;
  setWindowTitle(title: string): Promise<void>;
  settingsSet(sshHost: string, lanIp: string, tailscaleIp: string): Promise<void>;
  settingsProbe(): Promise<ServerProbe>;
  setupKey(): Promise<AppKey>;
  setupCheck(host: string, useAppKey: boolean): Promise<SetupCheck>;
  setupSave(host: string, useAppKey: boolean, lanIp: string, tailscaleIp: string, serverHome: string): Promise<void>;
  setupMarkDone(): Promise<void>;
  schedulesList(): Promise<Schedule[]>;
  schedulesSave(list: Schedule[]): Promise<void>;
  diskReport(): Promise<DiskReport>;
  diskClean(what: string): Promise<string>;
  alertsTest(): Promise<void>;
  versionsSwitch(id: string, version: string): Promise<string>;
  playersAction(game: string, action: string, id: string, name: string, reason: string): Promise<string>;
  /** Admin tools (make admin, game mode, say, time, weather, console…). */
  playersTool(game: string, tool: string, id: string, name: string, text: string): Promise<string>;
  /** Map tab: seed, map picture and links for a game. */
  gameMap(id: string): Promise<GameMap>;
  /** Update notifications: get / save / check now (returns what it found). */
  chunkyStatus(): Promise<ChunkyStatus>;
  chunkyStart(job: ChunkyStart): Promise<string>;
  chunkyAction(action: "pause" | "continue" | "cancel"): Promise<string>;
  chunkyAuto(enabled: boolean): Promise<void>;
  dhStart(job: DhStart): Promise<string>;
  dhStop(): Promise<string>;
  /** Logs tab: earlier runs, crash reports, background jobs and what the app did. */
  logSources(id: string): Promise<LogSource[]>;
  logRead(id: string, key: string, lines: number): Promise<string>;
  /** Minecraft health. */
  mcCrashCheck(): Promise<CrashCheck>;
  mcMemory(): Promise<McMemory>;
  mcMemorySet(gb: number): Promise<string>;
  mcLag(): Promise<McLag>;
  /** A 30-second spark recording; returns its link. */
  mcLagProfile(): Promise<string>;
  mcRestartStatus(): Promise<RestartStatus>;
  mcRestartCountdown(minutes: number, reason: string): Promise<string>;
  mcRestartCancel(): Promise<string>;
  /** Disk page: drive health and moving Minecraft to another disk. */
  drivesReport(): Promise<DrivesReport>;
  drivePrepare(name: string, confirm: string): Promise<string>;
  mcMoveTo(name: string): Promise<string>;
  mcMoveCleanup(): Promise<string>;
  /** Any server: CPU, memory, restarts and recent errors. */
  serviceHealth(id: string): Promise<ServiceHealth>;
  /** Mods for Valheim, Don't Starve Together, Project Zomboid and Luanti. */
  gameModsList(id: string): Promise<GameMods>;
  gameModsSearch(id: string, query: string): Promise<GameModHit[]>;
  gameModsAdd(id: string, reference: string): Promise<string>;
  gameModsRemove(id: string, item: string): Promise<string>;
  /** Minecraft game rules (tick speed, sleeping…): read and change live. */
  gameRules(id: string): Promise<GameRules>;
  gameRuleSet(id: string, key: string, value: string): Promise<string>;
  /** Live Minecraft map (squaremap) in the Map tab. */
  liveMapStatus(id: string): Promise<LiveMap>;
  /** Minecraft world border: read, and set (size 0 = remove). */
  mcBorder(id: string): Promise<WorldBorder>;
  /** What players buy and sell in the server's shop mod (last `days` days, up to 7). */
  economyReport(id: string, days: number): Promise<Economy>;
  /** Is a shop mod the app understands installed and switched on? (Shows the Economy tab.) */
  economyAvailable(id: string): Promise<boolean>;
  /** Shop / economy mods and plugins on the server. */
  economyMods(id: string): Promise<EconomyMod[]>;
  /** Playtime pay (main Minecraft server). */
  playtimeGet(): Promise<PlaytimeStatus>;
  playtimeSet(config: PlaytimePay): Promise<string>;
  /** Shop editor (EconomyCraft): settings, prices, categories. Changes load at the next restart. */
  shopGet(id: string): Promise<ShopData>;
  shopSettingsSet(id: string, settings: Record<string, unknown>): Promise<string>;
  shopPricesSet(id: string, changes: PriceChange[]): Promise<string>;
  /** Save the price-rule settings. */
  shopRulesSet(id: string, rules: ShopRules): Promise<string>;
  /** What saving these changes would do with the price rules: every price that changes, and why. Saves nothing. */
  shopPricesPreview(id: string, changes: PriceChange[], rules: ShopRules): Promise<PricePreview>;
  /** Each item's rarity tier (from what it's made of, plus your own changes). */
  shopRarity(id: string, rules: ShopRules): Promise<Record<string, Rarity>>;
  /** Every price from the baseline times its rarity tier's multipliers: what would change. Saves nothing. */
  shopRarityAdjust(id: string, rules: ShopRules): Promise<PricePreview>;
  /** Use the current prices as the baseline for rarity adjusting. */
  shopRarityRebase(id: string): Promise<string>;
  /** Shop: last 7 days of trading per item. */
  shopSales(id: string): Promise<Record<string, SalesStat>>;
  /** Shop: what an item is made from, what uses it, and a suggested price. */
  shopItemInfo(id: string, item: string): Promise<ItemInfo>;
  /** Shop: every saved copy of the price list (newest first) and putting one back. */
  shopHistory(id: string): Promise<HistoryEntry[]>;
  shopHistoryRestore(id: string, file: string): Promise<string>;
  /** Shop: named price profiles ("Normal", "Event weekend"). */
  shopProfiles(id: string): Promise<PriceProfile[]>;
  shopProfileSave(id: string, name: string): Promise<string>;
  shopProfileApply(id: string, name: string): Promise<string>;
  shopProfileDelete(id: string, name: string): Promise<string>;
  /** Shop: add an item it doesn't list yet. */
  shopItemAdd(id: string, item: string, category: string, buy: number, sell: number): Promise<string>;
  shopCategoryRename(id: string, key: string, label: string): Promise<string>;
  shopCategoriesOrder(id: string, keys: string[]): Promise<string>;
  /** Rare shop: unlock groups, locked items, Black Market exclusions. */
  rareGet(): Promise<RareInfo>;
  rareItemSet(item: string, group: string | null): Promise<string>;
  rareBlackMarketSet(item: string, allowed: boolean): Promise<string>;
  /** Debian updates waiting on the server PC (refresh = download the latest package lists first). */
  systemUpdatesGet(refresh: boolean): Promise<SystemUpdates>;
  /** Install every waiting Debian update (in the background). */
  systemUpdatesInstall(): Promise<string>;
  /** Restart the server PC in `minutes` (Minecraft is saved first). */
  systemReboot(minutes: number): Promise<string>;
  systemRebootCancel(): Promise<string>;
  /** Paid teleports and Black Market prices (Minecraft). */
  extrasGet(): Promise<ServerExtras>;
  extrasSet(extras: ServerExtras): Promise<string>;
  shopCategorySet(id: string, name: string, icon: string | null, enabled: boolean): Promise<string>;
  /** Mod settings: list, read and save mods' config files. */
  modConfigList(id: string): Promise<ConfigFile[]>;
  modConfigRead(id: string, path: string): Promise<string>;
  modConfigWrite(id: string, path: string, text: string): Promise<string>;
  mcBorderSet(id: string, x: number, z: number, size: number, seconds: number): Promise<string>;
  /** Chunkbase in its own app window (desktop) or a new tab (web). */
  openMapWindow(url: string): Promise<void>;
  liveMapSetup(id: string): Promise<string>;
  liveMapRender(id: string, what: "spawn" | "all" | "cancel"): Promise<string>;
  gamewatchGet(): Promise<GameWatchStatus>;
  gamewatchSet(config: GameWatch): Promise<void>;
  gamewatchCheck(config: GameWatch): Promise<string>;
  openUrl(url: string): Promise<void>;
}

const real: Api = {
  checkConnection: () => invoke("check_connection"),
  appUpdateInfo: () => invoke("app_update_info"),
  healthCheck: () => invoke("health_check"),
  jfDashboard: () => invoke("jf_dashboard"),
  joinNotifyGet: () => invoke("join_notify_get"),
  summaryGet: () => invoke("summary_get"),
  securityCheck: () => invoke("security_check"),
  securityFix: (action, target) => invoke("security_fix", { action, target }),
  summarySet: (config) => invoke("summary_set", { config }),
  summarySendNow: (config) => invoke("summary_send_now", { config }),
  autoupdateGet: () => invoke("autoupdate_get"),
  autoupdateSet: (config) => invoke("autoupdate_set", { config }),
  autoupdateRunNow: () => invoke("autoupdate_run_now"),
  joinNotifySet: (config) => invoke("join_notify_set", { config }),
  async mediaPick(folders) {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const r = await open(
      folders
        ? { multiple: true, directory: true, title: "Choose folders with films or shows" }
        : { multiple: true, title: "Choose videos", filters: [{ name: "Videos", extensions: ["mkv", "mp4", "m4v", "avi", "mov", "webm", "ts", "wmv", "mpg", "mpeg"] }] },
    );
    return r === null ? [] : Array.isArray(r) ? r : [r];
  },
  async onFileDrop(cb, hover) {
    const { getCurrentWebview } = await import("@tauri-apps/api/webview");
    return getCurrentWebview().onDragDropEvent((e) => {
      const p = e.payload;
      if (p.type === "drop") { hover?.(false); if (p.paths.length) cb(p.paths); }
      else if (p.type === "enter" || p.type === "over") hover?.(true);
      else hover?.(false);
    });
  },
  async onMediaProgress(cb) {
    const { listen } = await import("@tauri-apps/api/event");
    return listen<MediaProgress>("media-progress", (e) => cb(e.payload));
  },
  mediaGuess: (paths) => invoke("media_guess", { paths }),
  mediaUpload: (items) => invoke("media_upload", { items }),
  mediaCancel: () => invoke("media_cancel"),
  publicStatus: (id) => invoke("public_status", { id }),
  publicSet: (id, on) => invoke("public_set", { id, on }),
  routerStatus: (id) => invoke("router_status", { id }),
  routerSet: (id, on) => invoke("router_set", { id, on }),
  appUpdate: () => invoke("app_update"),
  appRestart: () => invoke("app_restart"),
  listServices: () => invoke("list_services"),
  serviceAction: (id, action) => invoke("service_action", { id, action }),
  getLogs: (id, lines) => invoke("get_logs", { id, lines }),
  getStats: () => invoke("get_stats"),
  updateService: (id) => invoke("update_service", { id }),
  backupService: (id) => invoke("backup_service", { id }),
  listBackups: (id) => invoke("list_backups", { id }),
  restoreBackup: (id, file) => invoke("restore_backup", { id, file }),
  mcInfo: (server) => invoke("mc_info", { server }),
  async saveFile(fileName, bytes) {
    const { save } = await import("@tauri-apps/plugin-dialog");
    const path = await save({ defaultPath: fileName, title: fileName.endsWith(".csv") ? "Save spreadsheet" : "Save modpack" });
    if (!path) return false;
    await invoke("save_file", { path, data: Array.from(bytes) });
    return true;
  },
  mcOldMods: (server) => invoke("mc_old_mods", { server }),
  mcOldModsRemove: (server, gameVersion) => invoke("mc_old_mods_remove", { server, gameVersion }),
  mcListMods: (server) => invoke("mc_list_mods", { server }),
  mcSetEnabled: (server, file, enabled) => invoke("mc_set_enabled", { server, file, enabled }),
  mcRemoveMod: (server, file) => invoke("mc_remove_mod", { server, file }),
  mcInstallUrl: (server, url, file, sha512) => invoke("mc_install_url", { server, url, file: safeFileName(file), sha512 }),
  tmList: () => invoke("tm_list_mods"),
  tmSetEnabled: (name, enabled) => invoke("tm_set_enabled", { name, enabled }),
  tmInstall: (link) => invoke("tm_install", { link }),
  tmRemove: (workshopId) => invoke("tm_remove", { workshopId }),
  tmUpdateAll: () => invoke("tm_update_all"),
  tmWorkshopInfo: (ids) => invoke("tm_workshop_info", { ids }),
  tmSearch: (query) => invoke("tm_search", { query }),
  nightlyStatus: () => invoke("nightly_status"),
  nightlySet: (enabled, hour) => invoke("nightly_set", { enabled, hour }),
  nightlyRunNow: () => invoke("nightly_run_now"),
  rustList: () => invoke("rust_list_plugins"),
  rustSetEnabled: (name, enabled) => invoke("rust_set_enabled", { name, enabled }),
  rustRemove: (name) => invoke("rust_remove_plugin", { name }),
  rustInstall: (downloadUrl) => invoke("rust_install_plugin", { downloadUrl }),
  rustSearch: (query, page) => invoke("rust_search_plugins", { query, page }),
  playersSnapshot: (game) => invoke("players_snapshot", { game }),
  playersHistory: (game) => invoke("players_history", { game }),
  ipbanList: () => invoke("ipban_list"),
  statusGet: () => invoke("status_get"),
  statusSave: (enabled, config) => invoke("status_save", { enabled, config }),
  ipbanAdd: (ip, note) => invoke("ipban_add", { ip, note }),
  ipbanRemove: (ip) => invoke("ipban_remove", { ip }),
  jfStatus: () => invoke("jf_status"),
  bssStatus: () => invoke("bss_status"),
  bssAction: (action) => invoke("bss_action", { action }),
  bssScreenshot: (quality = 55) => invoke("bss_screenshot", { quality }),
  bssLogs: (lines) => invoke("bss_logs", { lines }),
  bssInput: (input) => invoke("bss_input", { input }),
  bssInstallUrl: (url) => invoke("bss_install_url", { url }),
  bssInstallFile: async (file) => {
    const core = await import("@tauri-apps/api/core");
    const bytes = new Uint8Array(await file.arrayBuffer());
    return core.invoke("bss_install_file", bytes, { headers: { "x-filename": safeFileName(file.name) } });
  },
  bssRemove: (id) => invoke("bss_remove", { id }),
  bssSetActive: (id) => invoke("bss_set_active", { id }),
  bssConfigSet: (config) => invoke("bss_config_set", { config }),
  bssRevGet: () => invoke("bss_rev_get"),
  bssRevSet: (changes) => invoke("bss_rev_set", { changes }),
  jfSetKey: (key) => invoke("jf_set_key", { key }),
  jfApply: (action, opts) => invoke("jf_apply", { action, ...opts }),
  playersTrackingEnable: () => invoke("players_tracking_enable"),
  versionsInfo: (id) => invoke("versions_info", { id }),
  alertsStatus: () => invoke("alerts_status"),
  catalogList: () => invoke("catalog_list"),
  offsiteStatus: () => invoke("offsite_status"),
  offsiteSet: (enabled, dest) => invoke("offsite_set", { enabled, dest }),
  offsiteCopy: () => invoke("offsite_copy"),
  catalogAddCustom: (id, compose, env, start) => invoke("catalog_add_custom", { id, compose, env, start }),
  adoptScan: () => invoke("adopt_scan"),
  adoptRun: (project) => invoke("adopt_run", { project }),
  adoptAdd: (dir, start) => invoke("adopt_add", { dir, start }),
  catalogAdd: (template, values, start) => invoke("catalog_add", { template, values, start }),
  catalogRemove: (id) => invoke("catalog_remove", { id }),
  gameSettings: (id) => invoke("game_settings", { id }),
  gameSettingsSave: (id, values) => invoke("game_settings_save", { id, values }),
  gameWorldLoad: (id, world) => invoke("game_world_load", { id, world }),
  gameWorldNew: (id, world) => invoke("game_world_new", { id, world }),
  gameWorldDelete: (id, world) => invoke("game_world_delete", { id, world }),
  alertsSet: (enabled, checks, diskPct, memPct, discordWebhook, announce) => invoke("alerts_set", { enabled, checks, diskPct, memPct, discordWebhook, announce }),
  settingsGet: () => invoke("settings_get"),
  brandSet: (name, icon, color, theme) => invoke("brand_set", { name, icon, color, theme }),
  welcomeReset: () => invoke("welcome_reset"),
  uiSet: (ui) => invoke("ui_set", { ui }),
  scriptsRefresh: () => invoke("scripts_refresh"),
  webUpdateInfo: () => invoke("web_update_info"),
  webUpdateRun: async () => { await invoke("web_update_run"); },
  async setWindowTitle(title) {
    document.title = title;
    const { getCurrentWindow } = await import("@tauri-apps/api/window");
    await getCurrentWindow().setTitle(title).catch(() => {});
  },
  settingsSet: (sshHost, lanIp, tailscaleIp) => invoke("settings_set", { sshHost, lanIp, tailscaleIp }),
  settingsProbe: () => invoke("settings_probe"),
  setupKey: () => invoke("setup_key"),
  setupCheck: (host, useAppKey) => invoke("setup_check", { host, useAppKey }),
  setupSave: (host, useAppKey, lanIp, tailscaleIp, serverHome) => invoke("setup_save", { host, useAppKey, lanIp, tailscaleIp, serverHome }),
  setupMarkDone: () => invoke("setup_mark_done"),
  schedulesList: () => invoke("schedules_list"),
  schedulesSave: (list) => invoke("schedules_save", { list }),
  diskReport: () => invoke("disk_report"),
  diskClean: (what) => invoke("disk_clean", { what }),
  alertsTest: () => invoke("alerts_test"),
  versionsSwitch: (id, version) => invoke("versions_switch", { id, version }),
  playersAction: (game, action, id, name, reason) => invoke("players_action", { game, action, id, name, reason }),
  playersTool: (game, tool, id, name, text) => invoke("players_tool", { game, tool, id, name, text }),
  gameMap: (id) => invoke("game_map", { id }),
  chunkyStatus: () => invoke("chunky_status"),
  chunkyStart: (job) => invoke("chunky_start", { job }),
  chunkyAction: (action) => invoke("chunky_action", { action }),
  chunkyAuto: (enabled) => invoke("chunky_auto", { enabled }),
  dhStart: (job) => invoke("dh_start", { job }),
  dhStop: () => invoke("dh_stop"),
  logSources: (id) => invoke("log_sources", { id }),
  logRead: (id, key, lines) => invoke("log_read", { id, key, lines }),
  mcCrashCheck: () => invoke("mc_crash_check"),
  mcMemory: () => invoke("mc_memory"),
  mcMemorySet: (gb) => invoke("mc_memory_set", { gb }),
  mcLag: () => invoke("mc_lag"),
  mcLagProfile: () => invoke("mc_lag_profile"),
  mcRestartStatus: () => invoke("mc_restart_status"),
  mcRestartCountdown: (minutes, reason) => invoke("mc_restart_countdown", { minutes, reason }),
  mcRestartCancel: () => invoke("mc_restart_cancel"),
  drivesReport: () => invoke("drives_report"),
  drivePrepare: (name, confirm) => invoke("drive_prepare", { name, confirm }),
  mcMoveTo: (name) => invoke("mc_move_to", { name }),
  mcMoveCleanup: () => invoke("mc_move_cleanup"),
  serviceHealth: (id) => invoke("service_health", { id }),
  gameModsList: (id) => invoke("game_mods_list", { id }),
  gameModsSearch: (id, query) => invoke("game_mods_search", { id, query }),
  gameModsAdd: (id, reference) => invoke("game_mods_add", { id, reference }),
  gameModsRemove: (id, item) => invoke("game_mods_remove", { id, item }),
  gameRules: (id) => invoke("game_rules", { id }),
  gameRuleSet: (id, key, value) => invoke("game_rule_set", { id, key, value }),
  liveMapStatus: (id) => invoke("live_map_status", { id }),
  mcBorder: (id) => invoke("mc_border", { id }),
  economyReport: (id, days) => invoke("economy_report", { id, days }),
  economyAvailable: (id) => invoke("economy_available", { id }),
  economyMods: (id) => invoke("economy_mods", { id }),
  playtimeGet: () => invoke("playtime_get"),
  playtimeSet: (config) => invoke("playtime_set", { config }),
  shopGet: (id) => invoke("shop_get", { id }),
  shopSettingsSet: (id, settings) => invoke("shop_settings_set", { id, settings }),
  shopPricesSet: (id, changes) => invoke("shop_prices_set", { id, changes }),
  shopCategorySet: (id, name, icon, enabled) => invoke("shop_category_set", { id, name, icon, enabled }),
  shopRulesSet: (id, rules) => invoke("shop_rules_set", { id, rules }),
  shopPricesPreview: (id, changes, rules) => invoke("shop_prices_preview", { id, changes, rules }),
  shopRarity: (id, rules) => invoke("shop_rarity", { id, rules }),
  shopRarityAdjust: (id, rules) => invoke("shop_rarity_adjust", { id, rules }),
  shopRarityRebase: (id) => invoke("shop_rarity_rebase", { id }),
  extrasGet: () => invoke("extras_get"),
  shopSales: (id) => invoke("shop_sales", { id }),
  shopItemInfo: (id, item) => invoke("shop_item_info", { id, item }),
  shopHistory: (id) => invoke("shop_history", { id }),
  shopHistoryRestore: (id, file) => invoke("shop_history_restore", { id, file }),
  shopProfiles: (id) => invoke("shop_profiles", { id }),
  shopProfileSave: (id, name) => invoke("shop_profile_save", { id, name }),
  shopProfileApply: (id, name) => invoke("shop_profile_apply", { id, name }),
  shopProfileDelete: (id, name) => invoke("shop_profile_delete", { id, name }),
  shopItemAdd: (id, item, category, buy, sell) => invoke("shop_item_add", { id, item, category, buy, sell }),
  shopCategoryRename: (id, key, label) => invoke("shop_category_rename", { id, key, label }),
  shopCategoriesOrder: (id, keys) => invoke("shop_categories_order", { id, keys }),
  rareGet: () => invoke("rare_get"),
  rareItemSet: (item, group) => invoke("rare_item_set", { item, group }),
  rareBlackMarketSet: (item, allowed) => invoke("rare_black_market_set", { item, allowed }),
  systemUpdatesGet: (refresh) => invoke("system_updates_get", { refresh }),
  systemUpdatesInstall: () => invoke("system_updates_install"),
  systemReboot: (minutes) => invoke("system_reboot", { minutes }),
  systemRebootCancel: () => invoke("system_reboot_cancel"),
  extrasSet: (extras) => invoke("extras_set", { extras }),
  modConfigList: (id) => invoke("mod_config_list", { id }),
  modConfigRead: (id, path) => invoke("mod_config_read", { id, path }),
  modConfigWrite: (id, path, text) => invoke("mod_config_write", { id, path, text }),
  mcBorderSet: (id, x, z, size, seconds) => invoke("mc_border_set", { id, x, z, size, seconds }),
  openMapWindow: (url) => invoke("open_map_window", { url }),
  liveMapSetup: (id) => invoke("live_map_setup", { id }),
  liveMapRender: (id, what) => invoke("live_map_render", { id, what }),
  gamewatchGet: () => invoke("gamewatch_get"),
  gamewatchSet: (config) => invoke("gamewatch_set", { config }),
  gamewatchCheck: (config) => invoke("gamewatch_check", { config }),
  mcUploadMod: async (server, file) => {
    const core = await import("@tauri-apps/api/core");
    const bytes = new Uint8Array(await file.arrayBuffer());
    await core.invoke("mc_upload_mod", bytes, { headers: { "x-filename": safeFileName(file.name), "x-server": server } });
  },
  openUrl: async (url) => {
    if (!/^https?:\/\//i.test(url)) throw "Only web links (http/https) can be opened.";
    const opener = await import("@tauri-apps/plugin-opener");
    await opener.openUrl(url);
  },
};

// ---- Browser preview: fake data shaped like the real server. ----
// Add ?offline to the URL to preview the "can't connect" state.
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
const mockServices: Service[] = [
  { id: "jellyfin", containers: ["jellyfin"], name: "Jellyfin", url: "http://192.168.1.50:8096", state: "running", status: "Up 2 hours (healthy)", image: "jellyfin/jellyfin:latest", ports: ["7359/udp", "8096/tcp"] },
  { id: "n8n", containers: ["n8n"], name: "n8n", url: "http://192.168.1.50:5678", state: "running", status: "Up 2 hours", image: "docker.n8n.io/n8nio/n8n:latest", ports: ["5678/tcp"] },
  { id: "terraria", containers: ["terraria"], name: "Terraria (Infernum)", url: null, state: "running", status: "Up 25 minutes", image: "mcr.microsoft.com/dotnet/runtime-deps:8.0", ports: ["7777/tcp"] },
  { id: "minecraft", containers: ["minecraft"], name: "Survival World", url: null, state: "stopped", status: "Exited (0) 3 minutes ago", image: "itzg/minecraft-server:java21", ports: ["25566/tcp", "25567/tcp"] },
  { id: "rust", containers: ["rust"], name: "Rust", url: null, state: "running", status: "Up 12 minutes", image: "didstopia/rust-server:latest", ports: ["28015/udp", "28016/udp", "28017/tcp", "28082/tcp"] },
];
const offline = new URLSearchParams(location.search).has("offline");
const mockVer: Record<string, string> = {};
let mockTracking = false;
const mockStatus: StatusInfo = { enabled: false, config: null, url: "http://192.168.1.50:8099" };
let mockBans2: BlockedIp[] = [{ ip: "203.0.113.66", note: "griefing", date: "2026-12-02" }];
const mockBss = {
  on: true,
  apps: [{ id: "com.revolutionmacro.RevolutionMacro", name: "RevolutionMacro", version: "" }] as BssApp[],
  config: { activeMacro: "com.revolutionmacro.RevolutionMacro", resolution: "1366x768", autostart: false, autoMacro: false, resume: true, restartHours: 0, runFrom: "", runUntil: "" } as BssConfig,
  rev: {
    field: "pinetree", pattern: "AI Gather", minutes: 10, backpack: 98, webhookUrl: "",
    fields: ["pinetree", "blueflower", "bamboo", "stump", "mountain", "rose", "pepper", "coconut", "strawberry", "pumpkin", "cactus", "pineapple", "spider", "mushroom", "clover", "sunflower", "dandelion"],
    patterns: ["AI Gather", "Kettle", "CornerXSnake", "e_lol", "BlueFlower", "Bamboo"],
    values: {
      "dispensers.wealthClock": true, "dispensers.glue": true, "dispensers.blueberry": true, "dispensers.strawberry": true, "dispensers.coconut": true, "dispensers.treat": true, "dispensers.honey": true, "dispensers.royalJelly": true, "dispensers.antPass": true, "dispensers.roboPass": true,
      "beesmas.stockings": true, "beesmas.honeyWreath": true, "beesmas.beesmasFeast": true, "beesmas.gingerbreadHouse": true, "beesmas.snowMachine": true, "beesmas.candles": true, "beesmas.samovar": false, "beesmas.lidArt": false,
      "quest.polarBear": false, "quest.blackBear": true, "quest.brownBear": false, "quest.rileyBee": false, "quest.buckoBee": true,
      "boost.blueBooster": true, "boost.redBooster": false, "boost.mountainBooster": false, "planters.auto": true,
      "discord.enabled": false, "discord.disconnectEnabled": false, "discord.reconnectErrorEnabled": false, "discord.unexpectedDeathEnabled": false, "discord.planterMissingEnabled": false,
      "join.reconnectAfterHours": 12, "join.preferredHiveSlot": 1, "player.moveSpeed": 27,
    },
  } as RevSettings,
};
const mockJf = { key: false, theme: "", gpu: "none", plugins: [] as string[], libs: [{ name: "Films", type: "movies", paths: ["/media"] }] };
const mockOffsite: OffsiteStatus = { enabled: true, dest: "/home/you/HomelabBackups", lastCopy: null, storedBytes: 0, storedFiles: 0 };
const mockGames: Record<string, GameSettings> = {
  minecraft: {
    running: true, newWorldOptions: [], gameRules: true,
    fields: [
      { key: "motd", label: "Message of the day", kind: "text", value: "Survival World", options: [], min: null, max: null, help: "Shown in the multiplayer server list." },
      { key: "max-players", label: "Max players", kind: "number", value: "10", options: [], min: 1, max: 100, help: "" },
      { key: "difficulty", label: "Difficulty", kind: "select", value: "normal", options: [["peaceful", "Peaceful"], ["easy", "Easy"], ["normal", "Normal"], ["hard", "Hard"]], min: null, max: null, help: "" },
      { key: "pvp", label: "PvP", kind: "bool", value: "true", options: [], min: null, max: null, help: "Players can hurt each other." },
      { key: "white-list", label: "Whitelist only", kind: "bool", value: "true", options: [], min: null, max: null, help: "Only players on the whitelist (Players tab) can join." },
      { key: "view-distance", label: "View distance (chunks)", kind: "number", value: "10", options: [], min: 3, max: 32, help: "Lower = less CPU and memory." },
    ],
    worlds: [
      { id: "world", name: "world", detail: "412M · last played 2026-12-03", current: true },
      { id: "creative_test", name: "creative_test", detail: "38M · last played 2026-11-20", current: false },
    ],
  },
  terraria: {
    running: true, newWorldOptions: ["size", "difficulty"],
    fields: [
      { key: "maxplayers", label: "Max players", kind: "number", value: "8", options: [], min: 1, max: 255, help: "" },
      { key: "password", label: "Server password", kind: "text", value: "", options: [], min: null, max: null, help: "Leave empty for no password." },
      { key: "secure", label: "Cheat protection", kind: "select", value: "1", options: [["1", "On"], ["0", "Off"]], min: null, max: null, help: "" },
    ],
    worlds: [
      { id: "Infernum.wld", name: "Infernum", detail: "18M · last saved 2026-12-03", current: true },
    ],
  },
  rust: {
    running: false, newWorldOptions: ["rustsize"],
    fields: [
      { key: "RUST_SERVER_NAME", label: "Server name", kind: "text", value: "Homelab Rust", options: [], min: null, max: null, help: "Shown in the Rust server browser." },
      { key: "RUST_SERVER_MAXPLAYERS", label: "Max players", kind: "number", value: "10", options: [], min: 1, max: 200, help: "" },
    ],
    worlds: [{ id: "2000:12345", name: "Map 12345 (size 2000)", detail: "saved map", current: true }],
  },
};
const mockAlerts: AlertsStatus = { available: true, enabled: false, url: null, checks: { crash: true, disk: true, mem: true, backup: true, cheat: true }, diskPct: 85, memPct: 95, discordWebhook: "", announce: false };
const mockSettings: AppSettings = { sshHost: "debian", lanIp: "192.168.1.50", tailscaleIp: "100.100.10.20", offsiteEnabled: true, offsiteDest: null, useAppKey: false, serverHome: "/home/you", setupDone: new URLSearchParams(location.search).has("setup") ? false : true, name: "", icon: "server", color: "blue", theme: "midnight", welcomed: !new URLSearchParams(location.search).has("welcome") };
let mockSetupTries = 0;
let mockSchedules: Schedule[] = [{ service: "minecraft", action: "restart", days: [], hour: 5, minute: 0 }];
let mockTrash = ["uptime-kuma-20261204-101500"];
let mockImagesClean = false;
let mockLeftovers = ["/srv/survival", "/home/you/jellyfin", "/path/to", "/opt/homelab/terraria/data"];
const mockOnline: Record<string, import("./types").Player[]> = {
  rust: [
    { id: "76561198000000001", name: "Sam", ping: 31, address: "192.168.0.20", connectedSecs: 3300, violation: 0 },
    { id: "76561198000000099", name: "xX_Sus_Xx", ping: 140, address: "85.12.4.9", connectedSecs: 240, violation: 2.4 },
  ],
  minecraft: [
    { id: "Sam", name: "Sam", ping: null, address: null, connectedSecs: null, violation: null },
    { id: "Bob", name: "Bob", ping: null, address: null, connectedSecs: null, violation: null },
  ],
};
const mockBans: Record<string, { id: string; name: string; reason: string | null }[]> = {
  rust: [{ id: "76561198000000666", name: "Griefer99", reason: "griefing" }],
};
let mockWhitelist = ["Sam", "Bob", "Alex"];
let mockRust: RustPlugin[] = [
  { name: "Kits", enabled: true, size: 162_000, version: "4.4.10", author: "k1lly0u" },
  { name: "RemoverTool", enabled: false, size: 98_000, version: "4.3.41", author: "Tryhard" },
];
const mockNightly: NightlyStatus = { available: true, enabled: false, hour: null, running: false, lastRun: null, results: [] };
let mockTmod: TmodMod[] = [
  ["2824688072", "CalamityMod", true, 480_000_000], ["3459129920", "InfernumMode", true, 190_000_000],
  ["2824688266", "CalamityModMusic", true, 700_000_000], ["2563309347", "MagicStorage", true, 5_600_000],
  ["2619954303", "RecipeBrowser", true, 1_400_000], ["2669644269", "BossChecklist", true, 3_300_000],
  ["2563528791", "DirectionalMelee", false, 115_000], ["3449156562", "CalamityFables", false, 227_000_000],
].map(([workshopId, name, enabled, size]) => ({ workshopId, name, enabled, size }) as TmodMod);
const mockPublic: Record<string, PublicStatus> = {};
const mockSecFixed = new Set<string>();
let mockSummary: SummaryConfig = { enabled: false, day: 0, hour: 18, phone: true, discord: false, name: "" };
let mockAutoUpdate: AutoUpdateConfig = { enabled: false, hour: 5, servers: [] };
let mockJoinNotify: JoinNotify = { enabled: false, leaves: false, phone: true, discord: false, skip: [] };
const mockMediaListeners = new Set<(p: MediaProgress) => void>();
let mockMediaCancel = false;
let mockSysRunning = false;
let mockProfiles: string[] = ["Normal"];
let mockExtras: ServerExtras = { tpCost: 1000, hereCost: 1000, homeCost: 500, blackMarketMultiplier: 2, blackMarketSlots: 6, blackMarketHours: 24 };
const mockWorkshop: WorkshopItem[] = [
  ["2824688072", "Calamity Mod", 1_900_000, "The biggest content mod: new bosses, biomes, items and an endgame."],
  ["3459129920", "Infernum Mode", 420_000, "Reworks every boss into a harder, more cinematic fight. Needs Calamity."],
  ["2824688266", "Calamity Mod Music", 1_200_000, "Soundtrack for the Calamity Mod."],
  ["2563309347", "Magic Storage", 1_700_000, "Store all your items in one searchable network."],
  ["2619954303", "Recipe Browser", 1_500_000, "Look up any recipe and what an item is used for."],
  ["2669644269", "Boss Checklist", 1_600_000, "Shows which bosses you've beaten and what comes next."],
  ["2563528791", "Directional Melee", 90_000, "Swing melee weapons towards the cursor."],
  ["3449156562", "Calamity Fables", 60_000, "Extra story content for Calamity."],
  ["2565639705", "Thorium Mod", 1_100_000, "A huge content mod with new classes, bosses and biomes."],
  ["2563851005", "Fargo's Mutant Mod", 1_300_000, "Buy summons, infinite items and quality-of-life helpers."],
  ["2563372007", "Alchemist NPC Lite", 700_000, "NPCs that sell potions and ingredients."],
  ["2570931073", "Wing Slot Extra", 800_000, "A separate slot for wings."],
].map(([id, title, subscriptions, description]) => ({
  id, title, subscriptions, description, size: 5_000_000,
  image: `https://picsum.photos/seed/${id}/96`,
}) as WorkshopItem);
let mockMods: McMod[] = [
  "antixray-neoforge-1.4.8+1.21.1.jar", "appleskin-neoforge-mc1.21-3.0.9.jar", "balm-neoforge-1.21.1-21.0.67.jar",
  "bookshelf-neoforge-1.21.1-21.1.81.jar", "botanypots-neoforge-1.21.1-21.1.44.jar", "create-1.21.1-6.0.10.jar",
  "create-aeronautics-bundled-1.21.1-1.3.2.jar", "FarmersDelight-1.21.1-1.3.4.jar", "Jade-1.21.1-NeoForge-15.10.6.jar",
  "mmoecon-1.1.3+zelezo-counts.1-1.21.1-NeoForge.jar", "prickle-neoforge-1.21.1-21.1.11.jar", "sable-neoforge-1.21.1-2.0.6.jar",
  "travelersbackpack-neoforge-1.21.1-10.1.41.jar", "waystones-neoforge-1.21.1-21.1.47.jar",
].map((file, i) => ({ file, enabled: true, size: 300_000 + i * 410_000, sha1: "mock" + i }));
const now = () => Math.floor(Date.now() / 1000);
const mockBackups: Record<string, Backup[]> = {
  jellyfin: [
    { file: "jellyfin-20261202-030000.tar.gz", size: 41_200_000, created: now() - 86400 - 3600 },
    { file: "jellyfin-20261201-030000.tar.gz", size: 40_900_000, created: now() - 2 * 86400 - 3600 },
  ],
};

const mockAdopt: AdoptCandidate[] = [
  { project: "portainer", dir: "/home/you/portainer", file: "docker-compose.yml", problems: [] },
  { project: "pihole", dir: "/opt/stacks/pihole", file: "compose.yaml", problems: [] },
  { project: "My Media", dir: "/home/you/media", file: "docker-compose.yml", problems: ["its name (My Media) has characters the app can't use; add a line like  name: myserver  at the top of its compose file"] },
];

const mockRouter: Record<string, RouterStatus> = {};
const mockWatch: GameWatch = { enabled: false, wipe: true, phone: true, discord: false };
const mockChunky: ChunkyStatus = {
  installed: true,
  online: true,
  note: null,
  tasks: [{ world: "minecraft:overworld", state: "running", chunks: 6440, percent: 4.53, eta: "1:55:36", rate: 19.6, shape: "square", radius: 3000, center: [1352, 761] }],
  selection: { world: "minecraft:overworld", state: "running", chunks: 0, percent: 0, eta: null, rate: null, shape: "square", radius: 3000, center: [1352, 761] },
  players: 0,
  autoPause: true,
  oldAuto: false,
  dh: { running: false, wanted: true, finished: false, world: "minecraft:overworld", radius: 20000, center: [1352, 761], percent: null, eta: null, rate: null },
};

let mockPlaytime: PlaytimePay = { enabled: false, amount: 50, afkAmount: 0, minutes: 15, tips: true };
let mockBorder: WorldBorder = { available: true, note: null, centerX: 0, centerZ: 0, size: 59999968, off: true, players: [], chunky: [1024, 464, 50000, "square"] };
let mockLiveMap: LiveMap = { installed: false, port: null, running: true, answering: false, lanIp: "192.168.1.50" };
const mockRules = [
  { key: "players_sleeping_percentage", label: "Players who must sleep to skip the night (%)", kind: "number" as const, value: "100", min: 0, max: 100, group: "Day, night & sleep", help: "100 = everyone, 50 = half, 0 = one person is enough." },
  { key: "advance_time", label: "Day/night cycle", kind: "bool" as const, value: "true", min: null, max: null, group: "Day, night & sleep", help: "" },
  { key: "random_tick_speed", label: "Tick speed (crops, trees, grass growth)", kind: "number" as const, value: "3", min: 0, max: 100, group: "World", help: "3 is normal." },
  { key: "mob_griefing", label: "Mob griefing", kind: "bool" as const, value: "true", min: null, max: null, group: "World", help: "" },
  { key: "keep_inventory", label: "Keep inventory when you die", kind: "bool" as const, value: "false", min: null, max: null, group: "Players", help: "" },
];
let mockGameMods: { id: string; name: string; version: string | null; url: string | null }[] = [{ id: "RandyKnapp-EpicLoot", name: "EpicLoot", version: "0.16.2", url: null }];
let mockRestart: RestartStatus = { active: false, at: null, stage: null, note: null };
const GB = 1073741824;
const mockDrives: DrivesReport = {
  drives: [
    { name: "sda", model: "WDC WD5000AAKX-75U6AA0", size: 500107862016, ssd: false, transport: "sata", system: true, inUse: true, mounts: ["/", "[SWAP]"], prepared: false, partition: "/dev/sda1",
      health: { verdict: "good", passed: true, hours: 61000, temperature: 38, reallocated: 0, pending: 0, uncorrectable: 0, cableErrors: 0, lifeLeft: null, notes: ["It has been running for about 7 years in total. Old hard drives can fail without warning, so keep backups on."] } },
    { name: "sdb", model: "SAMSUNG MZ7LN128HAHQ", size: 128035676160, ssd: true, transport: "sata", system: false, inUse: false, mounts: [], prepared: false, partition: null,
      health: { verdict: "good", passed: true, hours: 9000, temperature: 30, reallocated: 0, pending: 0, uncorrectable: 0, cableErrors: 0, lifeLeft: 97, notes: [] } },
  ],
  note: null, minecraftSize: 5_300_000_000, minecraftOn: "sda", oldCopy: false, moving: null,
};

const mock: Api = {
  async mediaPick(folders) {
    await sleep(300);
    return folders ? ["/home/you/Videos/Great Show"] : ["/home/you/Downloads/Big.Buck.Bunny.2008.1080p.BluRay.x264.mkv", "/home/you/Downloads/Sintel.2010.720p.mp4"];
  },
  async onFileDrop() {
    return () => {};
  },
  async onMediaProgress(cb) {
    mockMediaListeners.add(cb);
    return () => mockMediaListeners.delete(cb);
  },
  async mediaGuess(paths) {
    await sleep(300);
    const items: MediaItem[] = [];
    for (const p of paths) {
      if (p.endsWith("Great Show")) {
        for (let e = 1; e <= 3; e++) items.push({ path: `${p}/Season 1/Great.Show.S01E0${e}.mkv`, size: 900_000_000, kind: "episode", title: "Great Show", year: null, season: 1, episode: e, subs: [] });
      } else {
        const name = p.split("/").pop()!.replace(/\.[^.]+$/, "").replace(/[._]/g, " ");
        const m = /^(.*?)\s(19\d\d|20\d\d)\b/.exec(name);
        items.push({ path: p, size: 2_400_000_000, kind: "movie", title: m ? m[1] : name, year: m ? Number(m[2]) : null, season: null, episode: null, subs: p.includes("Sintel") ? [[p.replace(/mp4$/, "en.srt"), ".en.srt"]] : [] });
      }
    }
    return items;
  },
  async mediaUpload(items) {
    mockMediaCancel = false;
    for (let i = 0; i < items.length; i++) {
      if (mockMediaCancel) { mockMediaListeners.forEach((cb) => cb({ index: i, percent: 0, state: "skipped", message: null })); continue; }
      for (let p = 0; p <= 100; p += 20) {
        mockMediaListeners.forEach((cb) => cb({ index: i, percent: p, state: "copying", message: null }));
        await sleep(250);
      }
      mockMediaListeners.forEach((cb) => cb({ index: i, percent: 100, state: "done", message: null }));
    }
    return `Added ${items.length} file${items.length === 1 ? "" : "s"} to Jellyfin. Jellyfin is scanning: new things appear in a minute or two.`;
  },
  async mediaCancel() {
    mockMediaCancel = true;
  },
  async securityCheck() {
    await sleep(900);
    return {
      checks: [
        { id: "ssh_password", ok: mockSecFixed.has("ssh") ? true : false, detail: "yes", target: null },
        { id: "ssh_root", ok: true, detail: "prohibit-password", target: null },
        { id: "auto_updates", ok: false, detail: "missing", target: null },
        { id: "pending_updates", ok: false, detail: "3", target: null },
        { id: "mc_online_mode", ok: true, detail: "true", target: "minecraft" },
        { id: "mc_whitelist", ok: mockSecFixed.has("mc_whitelist"), detail: "", target: "minecraft" },
        { id: "tm_password", ok: false, detail: "", target: "terraria" },
        { id: "docker_risky", ok: true, detail: "", target: null },
        { id: "nightly", ok: true, detail: "", target: null },
        { id: "alerts", ok: true, detail: "", target: null },
      ],
      tunnels: [{ id: "minecraft", address: "survival.joinmc.link", state: "on" }],
      jellyfinNoPassword: [],
    } as SecurityReport;
  },
  async securityFix(action) {
    await sleep(1200);
    mockSecFixed.add(action);
    return action === "mc_whitelist" ? "Whitelist is on. 4 players who played before were added, so nobody you know is locked out." : "Done.";
  },
  async summaryGet() {
    await sleep(300);
    return { config: { ...mockSummary }, hasPhone: true, hasDiscord: true };
  },
  async summarySet(config) {
    await sleep(600);
    mockSummary = { ...config };
  },
  async summarySendNow(config) {
    await sleep(1500);
    return `Weekly summary · ${config.name || "Your homelab"}\n🎮 31 h played this week by 4 players\n   • Survival World: 22 h\n   • Terraria (Infernum): 9.0 h\n🏆 Most played: Alex (12 h), Sam (9.5 h), Jo (6.0 h)\n👋 New this week: Jo\n💾 Backups: 35 saved, all fine\n⬆️ Updated automatically: Jellyfin\n🗄 Disk: 11% used, 398 GB free`;
  },
  async autoupdateGet() {
    await sleep(300);
    return { config: { ...mockAutoUpdate, servers: [...mockAutoUpdate.servers] }, running: false, recent: [
      { time: "2026-12-04 05:31:10", result: "UPDATED", id: "jellyfin", detail: "" },
      { time: "2026-12-04 05:30:40", result: "UP-TO-DATE", id: "n8n", detail: "" },
      { time: "2026-12-03 05:30:12", result: "SKIPPED", id: "minecraft", detail: "players online: Alex" },
    ] } as AutoUpdateStatus;
  },
  async autoupdateSet(config) {
    await sleep(600);
    mockAutoUpdate = { ...config, servers: [...config.servers] };
  },
  async autoupdateRunNow() {
    await sleep(400);
  },
  async joinNotifyGet() {
    await sleep(300);
    return { config: { ...mockJoinNotify, skip: [...mockJoinNotify.skip] }, hasPhone: true, hasDiscord: false };
  },
  async joinNotifySet(config) {
    await sleep(800);
    mockJoinNotify = { ...config, skip: [...config.skip] };
  },
  async jfDashboard() {
    await sleep(600);
    const h = (n: number) => new Date(Date.now() - n * 3600_000).toISOString();
    return {
      base: "https://picsum.photos/seed",
      counts: { movies: 214, shows: 18, episodes: 642 },
      watching: [{ user: "alex", title: "Great Show S01E03", device: "Living room TV", percent: 42, paused: false }],
      recent: [
        { id: "bunny", kind: "movie", title: "Big Buck Bunny", detail: "2008", added: h(0.3), newEpisodes: 0 },
        { id: "great", kind: "show", title: "Great Show", detail: "S01E03 The Third", added: h(0.5), newEpisodes: 3 },
        { id: "sintel", kind: "movie", title: "Sintel", detail: "2010", added: h(5), newEpisodes: 0 },
        { id: "tears", kind: "movie", title: "Tears of Steel", detail: "2012", added: h(30), newEpisodes: 0 },
        { id: "spring", kind: "movie", title: "Spring", detail: "2019", added: h(80), newEpisodes: 0 },
        { id: "nature", kind: "show", title: "Nature Walks", detail: "S02E01 Forest", added: h(200), newEpisodes: 1 },
        { id: "cosmos", kind: "movie", title: "Cosmos Laundromat", detail: "2015", added: h(400), newEpisodes: 0 },
      ],
    } as JfDashboard;
  },
  async healthCheck() {
    await sleep(700);
    return [
      { level: "warn", kind: "crash", target: "n8n", title: "n8n has restarted 4 times", detail: "It crashed and came back on its own. Worth a look at its logs." },
      { level: "info", kind: "reboot", target: null, title: "The server wants a restart", detail: "Updates were installed that only take effect after a reboot." },
    ] as HealthIssue[];
  },
  async publicStatus(id) {
    await sleep(500);
    return mockPublic[id] ?? { state: "off" };
  },
  async routerStatus(id) {
    await sleep(900);
    return mockRouter[id] ?? { state: "off" };
  },
  async routerSet(id, on) {
    await sleep(1800);
    mockRouter[id] = on ? { state: "on", address: "82.17.0.10:28015" } : { state: "off" };
    return mockRouter[id];
  },
  async publicSet(id, on) {
    await sleep(2500);
    mockPublic[id] = on ? { state: "on", address: id === "minecraft" ? "survival.joinmc.link" : `example-${id}.gl.at.ply.gg:41234` } : { state: "off" };
    return mockPublic[id];
  },
  async appUpdateInfo() {
    await sleep(100);
    return { canUpdate: true, fromLauncher: true, newerCode: true, installedAt: Math.floor(Date.now() / 1000) - 7200, project: "/home/you/Projects/homelab-manager-v2" };
  },
  async appUpdate() {
    await sleep(4000);
    return "Updated. Restart the app to use the new version.";
  },
  async appRestart() {
    location.reload();
  },
  async checkConnection() {
    await sleep(400);
    if (offline) throw "Your SSH key is locked. Run `ssh-add` in a terminal, or start the app from a terminal where ssh already works.";
    return { host: "debian", dockerVersion: "29.8.1", arch: new URLSearchParams(location.search).has("arm") ? "aarch64" : "x86_64" };
  },
  async listServices() {
    await sleep(250);
    if (offline) throw "Can't reach the server (debian). Is it switched on and on the network?";
    return mockServices.map((s) => ({ ...s }));
  },
  async serviceAction(id, action) {
    await sleep(1500);
    const s = mockServices.find((x) => x.id === id);
    if (!s) throw `'${id}' isn't a stack in /opt/homelab.`;
    if (action === "stop") Object.assign(s, { state: "stopped", status: "Exited (0) just now" });
    else Object.assign(s, { state: "running", status: "Up 1 second" });
  },
  async getLogs(id, lines) {
    await sleep(200);
    // A fake log that grows by a line every couple of seconds.
    const start = Date.now() - 60 * 60 * 1000;
    const count = Math.min(lines, 120 + Math.floor((Date.now() % 600000) / 2000));
    const samples = [
      "[INFO] Server started on port 7777",
      "[INFO] Player Sam joined the game",
      "[WARN] Can't keep up! Is the server overloaded?",
      "[INFO] Saving world…",
      "[INFO] World saved",
      "[ERROR] Failed to load mod config: file not found",
      `[INFO] ${id}: health check OK`,
    ];
    return Array.from({ length: count }, (_, i) => {
      const t = new Date(start + i * 30000).toISOString();
      return `${t} ${samples[(i * 3 + Math.floor(i / 5)) % samples.length]}`;
    }).join("\n") + "\n";
  },
  async getStats() {
    await sleep(600);
    if (offline) throw "Can't reach the server (debian).";
    const wobble = (base: number, spread: number) => Math.max(0, base + (Math.random() - 0.5) * spread);
    const GiB = 1024 ** 3;
    const running = new Set(mockServices.filter((s) => s.state === "running").map((s) => s.id));
    const all = [
      { name: "jellyfin", cpuPercent: wobble(3, 4), memUsed: 410 * 1024 ** 2 },
      { name: "n8n", cpuPercent: wobble(0.5, 0.6), memUsed: 390 * 1024 ** 2 },
      { name: "terraria", cpuPercent: wobble(28, 20), memUsed: 2.1 * GiB },
      { name: "minecraft", cpuPercent: wobble(45, 30), memUsed: 4.6 * GiB },
      { name: "rust", cpuPercent: wobble(35, 20), memUsed: 5.8 * GiB },
    ];
    return {
      host: {
        cpuPercent: wobble(24, 12), cpuCores: 4, load1: wobble(0.9, 0.4),
        memTotal: 11.6 * GiB, memUsed: wobble(9.4 * GiB, 0.3 * GiB),
        diskTotal: 446 * GiB, diskUsed: 47 * GiB, uptimeSecs: 4 * 86400 + 8 * 3600,
      },
      containers: all.filter((c) => running.has(c.name)),
    };
  },
  async updateService(id) {
    await sleep(3000);
    if (!mockServices.some((s) => s.id === id)) throw `'${id}' isn't a stack in /opt/homelab.`;
    return { updated: id === "n8n" };
  },
  async backupService(id) {
    await sleep(2500);
    const d = new Date();
    const p = (n: number) => String(n).padStart(2, "0");
    const file = `${id}-${d.getFullYear()}${p(d.getMonth() + 1)}${p(d.getDate())}-${p(d.getHours())}${p(d.getMinutes())}${p(d.getSeconds())}.tar.gz`;
    (mockBackups[id] ??= []).unshift({ file, size: 30_000_000 + Math.random() * 20_000_000, created: now() });
    mockBackups[id] = mockBackups[id].slice(0, 7);
    return file;
  },
  async listBackups(id) {
    await sleep(300);
    return [...(mockBackups[id] ?? [])];
  },
  async restoreBackup(id, file) {
    await sleep(3000);
    const list = (mockBackups[id] ??= []);
    if (!list.some((b) => b.file === file)) throw `Backup ${file} wasn't found on the server.`;
    // Like the real thing: replace any older safety copy with a fresh one.
    mockBackups[id] = list.filter((b) => !b.file.includes("before-restore") || b.file === file);
    mockBackups[id].unshift({ file: `${id}-before-restore-${Date.now()}.tar.gz`, size: 35_000_000, created: now() });
  },
  async tmList() {
    await sleep(500);
    return mockTmod.map((m) => ({ ...m })).sort((a, b) => a.name.toLowerCase().localeCompare(b.name.toLowerCase()));
  },
  async tmSetEnabled(name, enabled) {
    await sleep(300);
    const m = mockTmod.find((x) => x.name === name);
    if (m) m.enabled = enabled;
  },
  async tmInstall(link) {
    await sleep(2500);
    const id = /(\d{6,12})/.exec(link)?.[1];
    if (!id) throw "That doesn't look like a Steam Workshop link or ID.";
    const name = mockWorkshop.find((w) => w.id === id)?.title.replace(/[^A-Za-z]/g, "") ?? `WorkshopMod${id.slice(-4)}`;
    mockTmod.push({ workshopId: id, name, enabled: true, size: 3_000_000 });
    return name;
  },
  async tmRemove(workshopId) {
    await sleep(500);
    mockTmod = mockTmod.filter((m) => m.workshopId !== workshopId);
  },
  async tmUpdateAll() {
    await sleep(3000);
  },
  async tmWorkshopInfo(ids) {
    await sleep(400);
    return mockWorkshop.filter((w) => ids.includes(w.id));
  },
  async tmSearch(query) {
    await sleep(600);
    const q = query.trim().toLowerCase();
    return q ? mockWorkshop.filter((w) => w.title.toLowerCase().includes(q) || w.description.toLowerCase().includes(q)) : mockWorkshop;
  },
  async gameSettings(id) {
    await sleep(400);
    const g = mockGames[id];
    if (!g) throw `No game settings for '${id}'.`;
    return JSON.parse(JSON.stringify(g));
  },
  async gameSettingsSave(id, values) {
    await sleep(600);
    for (const f of mockGames[id].fields) if (f.key in values) f.value = values[f.key];
    return id === "rust" ? "Saved. Rust picked up the new settings." : "Saved. Restart the server to apply.";
  },
  async gameWorldLoad(id, world) {
    await sleep(1500);
    mockGames[id].worlds.forEach((w) => (w.current = w.id === world));
    return `Loaded ${world}. The server is restarting with it. Backup made first.`;
  },
  async gameWorldDelete(id, world) {
    await sleep(900);
    mockGames[id].worlds = mockGames[id].worlds.filter((w) => w.id !== world);
    return `Deleted ${world}. Older backups still have it until they're cleaned up.`;
  },
  async gameWorldNew(id, w) {
    await sleep(1800);
    const g = mockGames[id];
    g.worlds.forEach((x) => (x.current = false));
    const idv = id === "rust" ? `${w.size}:${w.seed}` : id === "terraria" ? `${w.name}.wld` : w.name;
    g.worlds.unshift({ id: idv, name: id === "rust" ? `Map ${w.seed} (size ${w.size})` : w.name, detail: "new, generating…", current: true });
    return `Set up the new world ${w.name}. The old world is kept. Backup made first.`;
  },
  async offsiteStatus() {
    await sleep(200);
    return { ...mockOffsite };
  },
  async offsiteSet(enabled, dest) {
    await sleep(200);
    Object.assign(mockOffsite, { enabled, dest });
  },
  async offsiteCopy() {
    await sleep(2500);
    const last = { time: Math.floor(Date.now() / 1000), ok: true, files: 2, bytes: 640_000_000, error: null };
    Object.assign(mockOffsite, { lastCopy: last, storedBytes: mockOffsite.storedBytes + last.bytes, storedFiles: mockOffsite.storedFiles + 2 });
    return last;
  },
  async catalogList() {
    await sleep(200);
    const X86 = ["valheim", "satisfactory", "zomboid", "enshrouded", "vrising", "corekeeper", "sevendays", "cs2"];
    const t = (id: string, name: string, category: "game" | "app", description: string, memoryGb: number, ports: [number, string][], inputs: CatalogTemplate["inputs"], connect: string): CatalogTemplate =>
      ({ id, name, category, description, memoryGb, ports: ports.map(([port, proto]) => ({ port, proto })), inputs, connect, x86Only: X86.includes(id) });
    return [
      t("valheim", "Valheim", "game", "Viking survival co-op. Dedicated server with automatic updates and backups of the world.", 4, [[2456, "udp"], [2457, "udp"]], [
        { key: "SERVER_NAME", label: "Server name", kind: "text", default: "Homelab Valheim", optional: false, help: "Shown in the server list." },
        { key: "WORLD_NAME", label: "World name", kind: "text", default: "Dedicated", optional: false, help: "" },
        { key: "SERVER_PASS", label: "Password", kind: "password", default: "", optional: false, help: "At least 5 characters." },
      ], "In Valheim: Join game → Add server → 192.168.1.50:2456."),
      t("palworld", "Palworld", "game", "Creature-collecting survival. Heavy on memory: plan for 8 GB or more.", 10, [[8211, "udp"], [27015, "udp"]], [], "Join 192.168.1.50:8211."),
      t("factorio", "Factorio", "game", "Factory-building. Light on memory; makes a new map on first start.", 1.5, [[34197, "udp"]], [], "Connect to 192.168.1.50."),
      t("paper", "Minecraft (Paper)", "game", "A second, plugin-friendly Minecraft server (latest version, no mods).", 3, [[25565, "tcp"]], [], "Add server 192.168.1.50."),
      t("bedrock", "Minecraft Bedrock", "game", "Minecraft for consoles, phones, tablets and the Windows edition.", 1.5, [[19132, "udp"]], [], "Add server 192.168.1.50 port 19132."),
      t("satisfactory", "Satisfactory", "game", "Co-op factory building in 3D. Needs a lot of memory: plan for 8 GB or more.", 8, [[7778, "udp"], [7778, "tcp"], [8888, "tcp"]], [
        { key: "MAXPLAYERS", label: "Max players", kind: "number", default: "4", optional: false, help: "1 to 8 works best." },
      ], "Server Manager → Add Server → 192.168.1.50 port 7778."),
      t("zomboid", "Project Zomboid", "game", "Zombie survival sandbox. Build, loot and survive together for as long as you can.", 4, [[16261, "udp"], [16262, "udp"]], [
        { key: "SERVER_NAME", label: "World name", kind: "text", default: "homelab", optional: false, help: "Letters and numbers only." },
        { key: "SERVER_PASSWORD", label: "Password", kind: "password", default: "", optional: true, help: "Leave empty for no password." },
        { key: "MAX_PLAYERS", label: "Max players", kind: "number", default: "8", optional: false, help: "1 to 32." },
      ], "Join → add 192.168.1.50 port 16261."),
      t("enshrouded", "Enshrouded", "game", "Survival and building in a fog-covered fantasy world, up to 16 players.", 6, [[15636, "udp"], [15637, "udp"]], [], "Search for the server name in Join."),
      t("vrising", "V Rising", "game", "Vampire survival: build a castle, hunt bosses and raid (or don't) with friends.", 5, [[9876, "udp"], [9877, "udp"]], [], "Direct Connect → 192.168.1.50:9876."),
      t("corekeeper", "Core Keeper", "game", "Cosy underground mining and crafting, up to 8 players. Light on memory, no router setup needed.", 1.5, [], [], "Join with the Game ID from the Logs tab."),
      t("sevendays", "7 Days to Die", "game", "Zombie survival with crafting and base building; every 7th night a horde attacks.", 8, [[26900, "tcp"], [26900, "udp"]], [], "Connect to IP → 192.168.1.50 port 26900."),
      t("cs2", "Counter-Strike 2", "game", "A private CS2 server for matches with friends. The first start downloads about 60 GB.", 3, [[27015, "tcp"], [27015, "udp"]], [], "connect 192.168.1.50:27015"),
      t("modpack", "Minecraft modpack", "game", "Any modpack from Modrinth (Cobblemon, Fabulously Optimized, Better MC…), set up automatically.", 5, [[25568, "tcp"]], [
        { key: "MODPACK", label: "Modrinth modpack", kind: "text", default: "cobblemon-fabric", optional: false, help: "The name at the end of its Modrinth link." },
      ], "Add Server → 192.168.1.50:25568."),
      t("adguard", "AdGuard Home", "app", "Blocks ads and trackers for every device on your network (phones and TVs too) by acting as their DNS server.", 0.2, [[53, "udp"], [53, "tcp"], [3000, "tcp"]], [], "Open http://192.168.1.50:3000 for the setup, then set your router's DNS to 192.168.1.50."),
      t("playit", "playit.gg tunnel", "app", "Lets friends without Tailscale join your game servers over the internet, without opening router ports. Free.", 0.05, [], [
        { key: "SECRET_KEY", label: "playit secret key", kind: "password", default: "", optional: false, help: "From playit.gg → Agents → Add agent → Docker." },
      ], "Add a tunnel per game at playit.gg, then put the address in the game's How to join box."),
      t("jellyseerr", "Jellyseerr", "app", "Request films and series for Jellyfin.", 0.3, [[5055, "tcp"]], [], "Open http://192.168.1.50:5055."),
      t("nextcloud", "Nextcloud", "app", "Your own Google Drive / Dropbox: files, photos, calendar and contacts.", 0.6, [[8088, "tcp"]], [], "Open http://192.168.1.50:8088."),
      t("mealie", "Mealie", "app", "Recipe manager and meal planner.", 0.5, [[9925, "tcp"]], [], "Open http://192.168.1.50:9925."),
      t("pihole", "Pi-hole", "app", "The classic network-wide ad blocker.", 0.2, [[53, "udp"], [53, "tcp"], [8053, "tcp"]], [], "Open http://192.168.1.50:8053."),
      t("filebrowser", "File Browser", "app", "Browse, upload and share the server's files from a web page.", 0.1, [[8095, "tcp"]], [], "Open http://192.168.1.50:8095."),
      t("gitea", "Gitea", "app", "Your own GitHub on your server.", 0.3, [[3010, "tcp"], [2222, "tcp"]], [], "Open http://192.168.1.50:3010."),
      t("actual", "Actual Budget", "app", "Simple, private budgeting.", 0.2, [[5006, "tcp"]], [], "Open http://192.168.1.50:5006."),
      t("linkding", "linkding", "app", "A fast, tidy bookmark manager.", 0.1, [[9090, "tcp"]], [], "Open http://192.168.1.50:9090."),
      t("memos", "Memos", "app", "Quick notes and a private timeline.", 0.1, [[5230, "tcp"]], [], "Open http://192.168.1.50:5230."),
      t("ntfy", "ntfy", "app", "Your own push notifications.", 0.1, [[8093, "tcp"]], [], "Open http://192.168.1.50:8093."),
      t("excalidraw", "Excalidraw", "app", "A hand-drawn style whiteboard.", 0.05, [[8094, "tcp"]], [], "Open http://192.168.1.50:8094."),
      t("homebox", "Homebox", "app", "Keep track of everything you own.", 0.1, [[7745, "tcp"]], [], "Open http://192.168.1.50:7745."),
      t("code-server", "VS Code (code-server)", "app", "Visual Studio Code in your browser.", 0.5, [[8443, "tcp"]], [], "Open http://192.168.1.50:8443."),
      t("openspeedtest", "OpenSpeedTest", "app", "Test the speed between any device and your server.", 0.05, [[3005, "tcp"]], [], "Open http://192.168.1.50:3005."),
      t("changedetection", "changedetection.io", "app", "Watches web pages and tells you when they change.", 0.2, [[5005, "tcp"]], [], "Open http://192.168.1.50:5005."),
      t("dokuwiki", "DokuWiki", "app", "A simple wiki, no database needed.", 0.1, [[8097, "tcp"]], [], "Open http://192.168.1.50:8097."),
      t("grocy", "Grocy", "app", "Groceries, shopping lists and chores.", 0.1, [[9283, "tcp"]], [], "Open http://192.168.1.50:9283."),
      t("paperless", "Paperless-ngx", "app", "Scan your paper post and make it searchable.", 1.0, [[8010, "tcp"]], [], "Open http://192.168.1.50:8010."),
      t("homepage", "Homepage", "app", "A start page for your homelab: every service as a tile.", 0.2, [[3030, "tcp"]], [], "Open http://192.168.1.50:3030."),
      t("uptime-kuma", "Uptime Kuma", "app", "Watches websites and services and tells you when one goes down.", 0.3, [[3001, "tcp"]], [], "Open http://192.168.1.50:3001."),
      t("homeassistant", "Home Assistant", "app", "Smart-home hub: lights, sensors, automations.", 0.8, [[8123, "tcp"]], [], "Open http://192.168.1.50:8123."),
      t("navidrome", "Navidrome", "app", "Your own music streaming from a folder of music files.", 0.3, [[4533, "tcp"]], [
        { key: "MUSIC_DIR", label: "Music folder on the server", kind: "path", default: "/home/you/Music", optional: false, help: "An existing folder on the Debian server." },
      ], "Open http://192.168.1.50:4533."),
      t("audiobookshelf", "Audiobookshelf", "app", "Audiobooks and podcasts, with progress sync and phone apps.", 0.4, [[13378, "tcp"]], [], "Open http://192.168.1.50:13378."),
      t("syncthing", "Syncthing", "app", "Keeps folders in sync between your PC, phone and the server.", 0.3, [[8384, "tcp"]], [], "Open http://192.168.1.50:8384."),
    ];
  },
  async adoptScan() {
    await sleep(1200);
    return mockAdopt.filter((c) => !mockServices.some((s) => s.id === c.project));
  },
  async adoptRun(project) {
    await sleep(2500);
    const c = mockAdopt.find((x) => x.project === project);
    if (!c) throw "That server wasn't found any more. Look again.";
    mockServices.push({ id: project, containers: [project], name: project, url: null, state: "stopped", status: "Created", image: project, ports: [], dir: c.dir });
    return `${project} added from ${c.dir} (press Start when you want it running). Its files stay where they are, and it gets backups, logs, updates and alerts like the others.`;
  },
  async adoptAdd(dir, start) {
    await sleep(2000);
    const d = dir.trim().replace(/\/(docker-)?compose\.ya?ml$/, "").replace(/\/+$/, "");
    if (!d.startsWith("/")) throw "Type the full path, starting with / (for example /home/you/pihole). Tip: run pwd in that folder.";
    const id = d.split("/").pop()!.toLowerCase().replace(/[^a-z0-9_-]/g, "");
    if (mockServices.some((s) => s.id === id)) return `${id} is already in the app.`;
    mockServices.push({ id, containers: [id], name: id, url: null, state: start ? "running" : "stopped", status: start ? "Up 1 second" : "Created", image: id, ports: [], dir: d });
    return `${id} added from ${d}${start ? " and started" : " (press Start when you want it running)"}. Its files stay where they are, and it gets backups, logs, updates and alerts like the others.`;
  },
  async catalogAddCustom(id, compose, _env, start) {
    await sleep(2000);
    if (!/^[a-z0-9_-]{1,32}$/.test(id)) throw "The name can only use lowercase letters, numbers, - and _ (max 32 characters).";
    if (!/^services:\s*$/m.test(compose)) throw 'That doesn\'t look like a compose file: it needs a "services:" section.';
    if (mockServices.some((s) => s.id === id)) throw `There's already a server called ${id}. Pick another name.`;
    mockServices.push({ id, containers: [id], name: id, url: null, state: start ? "running" : "stopped", status: start ? "Up 1 second" : "Created", image: id, ports: [] });
    return `${id} added. It's in /opt/homelab/${id} and gets backups, logs, updates and alerts like the others.`;
  },
  async catalogAdd(template, _values, start) {
    await sleep(2000);
    if (mockServices.some((s) => s.id === template)) throw `${template} is already added.`;
    mockServices.push({ id: template, containers: [template], name: template, url: null, state: start ? "running" : "stopped", status: start ? "Up 1 second" : "Created", image: template, ports: [] });
    return `${template} added. Open its card to manage it.`;
  },
  async catalogRemove(id) {
    await sleep(1000);
    const i = mockServices.findIndex((s) => s.id === id);
    if (i >= 0) mockServices.splice(i, 1);
    return `Removed ${id}. Its files are kept in /opt/homelab/.trash.`;
  },
  async alertsStatus() {
    await sleep(300);
    return { ...mockAlerts, checks: { ...mockAlerts.checks } };
  },
  async alertsSet(enabled, checks, diskPct, memPct, discordWebhook, announce) {
    await sleep(700);
    Object.assign(mockAlerts, { enabled, checks, diskPct, memPct, discordWebhook, announce, url: mockAlerts.url ?? "https://ntfy.sh/homelab-example-topic" });
  },
  async brandSet(name, icon, color, theme) {
    await sleep(200);
    Object.assign(mockSettings, { name, icon, color, theme, welcomed: true });
  },
  async welcomeReset() {
    mockSettings.welcomed = false;
  },
  async uiSet(ui) {
    mockSettings.ui = JSON.parse(JSON.stringify(ui));
  },
  async scriptsRefresh() {
    return 0;
  },
  async webUpdateInfo() {
    await sleep(400);
    return { current: "0.7.0", latest: "0.7.1", newer: true, canUpdate: true, composeDir: "/home/you/homelab-manager-web", releaseUrl: "https://github.com/StikaCZ/homelab-manager/releases/latest" };
  },
  async webUpdateRun() {
    await sleep(800);
  },
  async setWindowTitle(title) {
    document.title = title;
  },
  async settingsGet() {
    await sleep(150);
    return { ...mockSettings };
  },
  async settingsSet(sshHost, lanIp, tailscaleIp) {
    await sleep(300);
    Object.assign(mockSettings, { sshHost, lanIp, tailscaleIp });
  },
  async setupKey() {
    await sleep(400);
    return { path: "/home/you/.ssh/homelab_manager_ed25519", publicKey: "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIExampleOnlyNotARealKey homelab-manager@pc", created: true };
  },
  async setupCheck(host) {
    await sleep(900);
    mockSetupTries++;
    if (!host.includes("@") && host !== "debian") return { connected: false, error: "Can't reach that address.", hostname: "", user: "", home: "", docker: false, dockerAccess: false, homelabDir: false, lanIps: [], tailscale: null, python: false, os: "", arch: "" };
    return { connected: true, error: null, hostname: "debian", user: "alex", home: "/home/you", docker: true, dockerAccess: mockSetupTries > 1, homelabDir: mockSetupTries > 1, lanIps: ["192.168.1.50"], tailscale: "100.100.10.20", python: true, os: "debian", arch: "x86_64" };
  },
  async setupSave(sshHost, useAppKey, lanIp, tailscaleIp, serverHome) {
    await sleep(300);
    Object.assign(mockSettings, { sshHost, useAppKey, lanIp, tailscaleIp, serverHome, setupDone: true });
  },
  async setupMarkDone() {
    mockSettings.setupDone = true;
  },
  async settingsProbe() {
    await sleep(600);
    return { hostname: "debian", addresses: ["192.168.1.50", "172.17.0.1"], tailscale: "100.100.10.20" };
  },
  async schedulesList() {
    await sleep(300);
    return mockSchedules.map((s) => ({ ...s, days: [...s.days] }));
  },
  async schedulesSave(list) {
    await sleep(500);
    mockSchedules = list.map((s) => ({ ...s }));
  },
  async diskReport() {
    await sleep(700);
    const GB = 1e9;
    return {
      total: 478 * GB, used: 52 * GB,
      backups: [["minecraft", 3.4 * GB], ["jellyfin", 0.25 * GB], ["n8n", 0.01 * GB], ["terraria", 0.12 * GB], ["premigration", 0.7 * GB]],
      trash: mockTrash.map((t) => [t, 0.4 * GB] as [string, number]),
      imagesTotal: 14.2 * GB, imagesReclaimable: mockImagesClean ? 0 : 4.6 * GB,
      leftovers: mockLeftovers.map((p) => ({ path: p, what: "Leftover from the move to Docker", size: 0.7 * GB })),
    };
  },
  async diskClean(what) {
    await sleep(1200);
    if (what === "images") mockImagesClean = true;
    else if (what === "trash") mockTrash = [];
    else mockLeftovers = mockLeftovers.filter((p) => p !== what);
    return what === "images" ? "Removed unused Docker images." : what === "trash" ? "Emptied the trash." : `Deleted ${what}.`;
  },
  async alertsTest() {
    await sleep(800);
    if (!mockAlerts.enabled) throw "Turn alerts on first.";
  },
  async versionsInfo(id) {
    await sleep(500);
    if (id === "rust") return { kind: "rust", product: "Rust", current: null, latest: null, available: [], note: "Rust installs the newest version from Steam every time it starts, so Update = Restart. Steam doesn't offer older Rust versions." };
    if (id === "terraria") return { kind: "tmodloader", product: "tModLoader", current: mockVer.terraria ?? "v2026.9.3.1", latest: "v2026.10.3.1", available: ["v2026.10.3.1", "v2026.9.3.1", "v2026.8.3.0", "v2026.7.3.2"], note: "Players' tModLoader must match the server. After switching, use \"Update all mods\" in the Mods tab." };
    if (id === "minecraft") {
      const labels: Record<string, string> = { "26.3.0.119": "26.3.0.119 · Minecraft 26.3", "26.1.2.130": "26.1.2.130 · Minecraft 26.1.2", "21.1.268": "21.1.268 · Minecraft 1.21.1", "21.1.250": "21.1.250 · Minecraft 1.21.1", "21.1.247": "21.1.247 · Minecraft 1.21.1" };
      return { kind: "neoforge", product: "NeoForge", current: mockVer.minecraft ?? "21.1.247", latest: "21.1.268", upgrade: "26.3.0.119", labels, available: Object.keys(labels), note: "Your server runs Minecraft 1.21.1. Builds for 1.21.1 keep your mods and world as they are. Players need the matching NeoForge." };
    }
    return { kind: "docker", product: id, current: mockVer[id] ?? "latest (10.11.3)", latest: "10.11.4", available: ["latest", "10.11.4", "10.11.3", "10.10.7"], note: `Versions are tags of the ${id} Docker image.` };
  },
  async versionsSwitch(id, version) {
    await sleep(3000);
    mockVer[id] = version;
    return id === "rust" ? "Rust restarted and installed the newest version from Steam." : `Switched to ${version}. Backup made first.`;
  },
  async bssStatus() {
    await sleep(300);
    const on = mockBss.on;
    return {
      installed: true, desktop: true, roblox: on, macroApp: on, honey: 3_052_489_930_097, session: on ? 740_200 : null, logAgeSecs: on ? 3 : 900,
      last: on ? "[19:48:08] INFO: Gathering at Pine Tree (AI Gather)" : null,
      apps: mockBss.apps, config: { ...mockBss.config }, screen: { width: 1366, height: 768 },
    };
  },
  async bssInput() {
    await sleep(100);
  },
  async bssInstallUrl(url) {
    await sleep(2000);
    const app = { id: "com.example.OtherMacro", name: url.split("/").pop()?.replace(".flatpak", "") || "Other macro", version: "1.0" };
    mockBss.apps.push(app);
    return { app };
  },
  async bssInstallFile(file) {
    await sleep(2000);
    const app = { id: "com.example.UploadedMacro", name: file.name.replace(".flatpak", ""), version: "1.0" };
    mockBss.apps.push(app);
    return { app };
  },
  async bssRemove(id) {
    await sleep(800);
    mockBss.apps = mockBss.apps.filter((a) => a.id !== id);
  },
  async bssSetActive(id) {
    await sleep(500);
    mockBss.config.activeMacro = id;
  },
  async bssConfigSet(config) {
    await sleep(700);
    Object.assign(mockBss.config, config);
    return { config: { ...mockBss.config } };
  },
  async bssRevGet() {
    await sleep(300);
    return JSON.parse(JSON.stringify(mockBss.rev));
  },
  async bssRevSet(changes) {
    await sleep(900);
    Object.assign(mockBss.rev.values, changes.values ?? {});
    for (const k of ["field", "pattern", "minutes", "backpack", "webhookUrl"] as const) if (changes[k] !== undefined) Object.assign(mockBss.rev, { [k]: changes[k] });
    return { restarted: mockBss.on };
  },
  async bssAction(action) {
    await sleep(1500);
    mockBss.on = action !== "stop";
  },
  async bssScreenshot() {
    await sleep(300);
    // A stand-in "screen" so the preview has something to click on.
    const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="1366" height="768"><rect width="100%" height="100%" fill="#3b7a3b"/><rect x="384" y="196" width="598" height="397" fill="#eee"/><text x="683" y="400" font-size="28" text-anchor="middle" font-family="sans-serif">Revolution Macro (preview)</text></svg>`;
    return `data:image/svg+xml;base64,${btoa(svg)}`;
  },
  async bssLogs() {
    await sleep(300);
    return "[19:47:55] INFO: Collecting Coconut Dispenser\n[19:48:08] INFO: Gathering at Pine Tree (AI Gather)\n";
  },
  async jfStatus() {
    await sleep(400);
    if (!mockJf.key) return { needsKey: true };
    return {
      server: { name: "Media", version: "12.1.0" },
      libraries: mockJf.libs,
      theme: mockJf.theme,
      gpu: mockJf.gpu,
      plugins: mockJf.plugins.map((name) => ({ name, version: "1.0", status: "Active" })),
    };
  },
  async jfSetKey(key) {
    await sleep(300);
    if (!/^[A-Za-z0-9_-]{16,128}$/.test(key.trim())) throw "That doesn't look like a Jellyfin API key.";
    mockJf.key = true;
  },
  async jfApply(action, opts) {
    await sleep(1500);
    if (action === "theme") { mockJf.theme = opts.css ? "homelab" : ""; return opts.css ? "Theme applied. Reload Jellyfin (Ctrl+Shift+R)." : "Theme removed."; }
    if (action === "plugins") { mockJf.plugins.push(...(opts.plugins ?? [])); return `Installed ${(opts.plugins ?? []).join(", ")}. Jellyfin is restarting.`; }
    if (action === "gpu") { mockJf.gpu = "vaapi"; return "Hardware transcoding is on (VA-API, Intel i965 driver). The GPU decodes: h264, mpeg2video, vc1."; }
    mockJf.libs.push(...(opts.libraries ?? []).map((l) => ({ name: l.name, type: l.kind, paths: [l.path] })));
    return `Added ${(opts.libraries ?? []).map((l) => l.name).join(", ")}. Jellyfin is scanning them now.`;
  },
  async statusGet() {
    await sleep(300);
    return { ...mockStatus, config: mockStatus.config ? { ...mockStatus.config, servers: [...mockStatus.config.servers] } : null };
  },
  async statusSave(enabled, config) {
    await sleep(1200);
    Object.assign(mockStatus, { enabled, config });
    return enabled ? `Status page is live at ${mockStatus.url} (updates every 2 minutes).` : "Status page turned off.";
  },
  async ipbanList() {
    await sleep(200);
    return mockBans2.map((b) => ({ ...b }));
  },
  async ipbanAdd(ip, note) {
    await sleep(800);
    if (!/^\d{1,3}(\.\d{1,3}){3}$/.test(ip)) throw "That isn't an IPv4 address (like 85.12.4.9).";
    if (ip.startsWith("100.")) throw "That's a Tailscale address: remove them from your tailnet instead.";
    if (!mockBans2.some((b) => b.ip === ip)) mockBans2.push({ ip, note, date: new Date().toISOString().slice(0, 10) });
    return `Blocked ${ip}: it can't reach any of your servers now.`;
  },
  async ipbanRemove(ip) {
    await sleep(600);
    mockBans2 = mockBans2.filter((b) => b.ip !== ip);
    return `Unblocked ${ip}.`;
  },
  async playersHistory() {
    await sleep(400);
    if (!mockTracking) return { tracking: false, players: [] };
    const iso = (hAgo: number) => new Date(Date.now() - hAgo * 3600000).toISOString().slice(0, 19);
    const s = (startH: number, endH: number | null, ip: string) => ({ start: iso(startH), end: endH === null ? null : iso(endH), secs: Math.round(((startH - (endH ?? 0)) * 3600)), ip });
    return {
      tracking: true,
      players: [
        { name: "Sam", steamId: null, ips: ["192.168.0.20"], firstSeen: iso(300), lastSeen: iso(0), sessions: 14, totalSecs: 162000, online: true,
          recent: [s(0.9, null, "192.168.0.20"), s(26, 23.5, "192.168.0.20"), s(50, 47, "192.168.0.20")] },
        { name: "Bob_2", steamId: null, ips: ["85.12.4.9", "85.12.4.33"], firstSeen: iso(120), lastSeen: iso(5), sessions: 6, totalSecs: 41000, online: false,
          recent: [s(8, 5, "85.12.4.9"), s(30, 28.2, "85.12.4.33")] },
        { name: "Alex", steamId: null, ips: ["100.101.7.3"], firstSeen: iso(400), lastSeen: iso(96), sessions: 2, totalSecs: 5400, online: false,
          recent: [s(97.5, 96, "100.101.7.3")] },
      ],
    };
  },
  async playersTrackingEnable() {
    await sleep(1500);
    mockTracking = true;
  },
  async playersSnapshot(game) {
    await sleep(500);
    const t = (minAgo: number) => new Date(Date.now() - minAgo * 60000).toISOString();
    const rust = game === "rust";
    const online = mockOnline[game] ?? [];
    return {
      online: online.map((p) => ({ ...p })),
      events: [
        { time: t(1), kind: "chat", player: "Sam", text: "anyone want to raid tonight?" },
        { time: t(3), kind: "warn", player: "xX_Sus_Xx", text: rust ? "Kicking xX_Sus_Xx[76561198000000099]: FlyHack Violation Level 3" : "xX_Sus_Xx moved too quickly! 18,0,4" },
        { time: t(4), kind: "join", player: "xX_Sus_Xx", text: "joined" },
        { time: t(12), kind: "chat", player: "Bob", text: "gg" },
        { time: t(25), kind: "join", player: "Bob", text: "joined" },
        { time: t(40), kind: "leave", player: "Alex", text: "left" },
        { time: t(55), kind: "join", player: "Sam", text: "joined" },
      ],
      bans: mockBans[game] ?? [],
      whitelist: game === "minecraft" ? [...mockWhitelist] : null,
      actions: game === "minecraft" ? ["kick", "ban", "unban", "whitelist_add", "whitelist_remove"] : game === "rust" ? ["kick", "ban", "unban"] : ["kick", "ban"],
      notes: game === "terraria" ? ["The console pipe isn't set up yet, so the live list and kick/ban can't work. See \"Terraria console\" in the README (one restart)."] : [],
    };
  },
  async chunkyStatus() {
    await sleep(400);
    return structuredClone(mockChunky);
  },
  async chunkyStart(job) {
    await sleep(800);
    mockChunky.tasks = [{ world: `minecraft:${job.world}`, state: "running", chunks: 0, percent: 0, eta: null, rate: null, shape: job.shape, radius: job.radius, center: [job.x ?? 0, job.z ?? 0] }];
    return "Chunky started. It works in the background; you can close this.";
  },
  async chunkyAction(action) {
    await sleep(500);
    if (action === "cancel") mockChunky.tasks = [];
    else mockChunky.tasks.forEach((t) => (t.state = action === "pause" ? "paused" : "running"));
    return action === "pause" ? "Paused" : action === "cancel" ? "Cancelled" : "Continuing";
  },
  async chunkyAuto(enabled) {
    await sleep(500);
    mockChunky.autoPause = enabled;
  },
  async dhStart(job) {
    await sleep(700);
    mockChunky.dh = { running: false, wanted: true, finished: false, world: `minecraft:${job.world}`, radius: job.radius, center: [job.x ?? 0, job.z ?? 0], percent: null, eta: null, rate: null };
    return "Saved. It starts by itself once Chunky has finished, and only while nobody is playing.";
  },
  async dhStop() {
    await sleep(400);
    if (mockChunky.dh) mockChunky.dh = { ...mockChunky.dh, wanted: false, running: false };
    return "Stopped. The far-away view it already made stays.";
  },
  async logSources(id) {
    await sleep(200);
    const out: LogSource[] = [{ key: "activity", label: "What the app did (this server)", group: "App" }, { key: "activity-all", label: "What the app did (everything)", group: "App" }];
    if (id === "minecraft") out.push({ key: "mc-latest", label: "Server log file (latest.log)", group: "Earlier" }, { key: "mc-old:2026-12-10-3.log.gz", label: "Earlier run: 2026-12-10-3", group: "Earlier" }, { key: "mc-crash:crash-2026-12-10_21.42.59-fml.txt", label: "Crash 2026-12-10 21.42.59-fml", group: "Crashes" }, { key: "bg:chunky.log", label: "Chunky / far view (background)", group: "Background" });
    return out;
  },
  async logRead(_id, key) {
    await sleep(300);
    if (key.startsWith("activity")) return "2026-12-11T13:40:02+00:00 Memory set to 6 GB for Java (8 GB for the container)  (desktop)\n2026-12-11T13:41:10+00:00 Restarted  (web)\n";
    return "2026-12-11T13:40:02+00:00 Chunky paused: 1 player online\n2026-12-11T13:52:00+00:00 Chunky carrying on: nobody is online\n";
  },
  async mcCrashCheck() {
    await sleep(500);
    return {
      running: true, restarts: 0, startedAt: "2026-12-11T09:30:38Z", crashFile: "crash-2026-12-10_21.42.59-fml.txt", crashTime: 1796938979, crashIsOld: true, crashesToday: 6,
      findings: [{ kind: "clash", title: "tectonic clashes with another mod", detail: "It says: \"This Tectonic beta doesn't have compat with Terralith, come back later.\". Turn it off (or swap it for another version), then start the server again.", modId: "tectonic", modFile: "tectonic-3.1.0+beta3-neoforge-26.3.jar" }],
      evidence: ["Exception message: java.lang.IllegalStateException: This Tectonic beta doesn't have compat with Terralith, come back later."],
    };
  },
  async mcMemory() {
    await sleep(300);
    return { javaMax: 6 * GB, javaMin: 2 * GB, containerLimit: 8 * GB, containerUsed: 6.6 * GB, heapLive: 5.2 * GB, heapMax: 6 * GB, hostTotal: 11.6 * GB, hostAvailable: 2.8 * GB, maxAllowed: 6 * GB, running: true };
  },
  async mcMemorySet(gb) {
    await sleep(600);
    return `Java now gets ${gb} GB (the container ${gb + 2} GB). It takes effect after a restart.`;
  },
  async mcLag() {
    await sleep(300);
    return { online: true, note: null, overall: { name: "Overall", tps: 19.6, mspt: 41.2 }, worlds: [{ name: "Overworld", tps: 19.6, mspt: 40.9 }, { name: "The Nether", tps: 20, mspt: 0.2 }, { name: "The End", tps: 20, mspt: 0.1 }], players: 2 };
  },
  async mcLagProfile() {
    await sleep(2000);
    return "https://spark.lucko.me/example";
  },
  async mcRestartStatus() {
    await sleep(200);
    return { ...mockRestart };
  },
  async mcRestartCountdown(minutes) {
    await sleep(400);
    mockRestart = { active: true, at: Math.floor(Date.now() / 1000) + minutes * 60, stage: "counting", note: null };
    return minutes ? `Players are warned in chat. It restarts in ${minutes} minutes (sooner if everyone leaves).` : "Saving and restarting now.";
  },
  async mcRestartCancel() {
    await sleep(300);
    mockRestart = { active: false, at: null, stage: "cancelled", note: null };
    return "Cancelled. Players are told the restart is off.";
  },
  async drivesReport() {
    await sleep(700);
    return structuredClone(mockDrives);
  },
  async drivePrepare(name) {
    await sleep(1200);
    const d = mockDrives.drives.find((x) => x.name === name);
    if (d) Object.assign(d, { prepared: true, partition: `/dev/${name}1` });
    return `${name} is ready. Now move Minecraft onto it.`;
  },
  async mcMoveTo() {
    await sleep(600);
    mockDrives.moving = { stage: "copying", note: "Copying while the server keeps running", active: true };
    return "Moving… The server keeps running while most of it is copied, then stops for a minute to switch over.";
  },
  async openMapWindow(url) {
    window.open(url, "_blank", "noopener");
  },
  async shopGet() {
    await sleep(300);
    return {
      settings: { economy: { starting_balance: 250, daily_reward: 100, tax_rate: 0.15 }, selling: { enabled: true, daily_limit: 0 }, dynamic_prices: { enabled: false, max_multiplier: 3 }, orders: { enabled: true }, auction: { enabled: true } },
      items: [
        { id: "minecraft:diamond", category: "ores", buy: 0, sell: 84 },
        { id: "minecraft:oak_log", category: "blocks.wood", buy: 12, sell: 4 },
        { id: "minecraft:ender_chest", category: "blocks.end", buy: 1500, sell: 69 },
        { id: "minecraft:red_shulker_box", category: "dyes", buy: 2000, sell: 150 },
      ],
      categories: [
        { name: "ores", icon: "minecraft:diamond", enabled: true, items: 48, buyable: 3 },
        { name: "blocks", icon: "minecraft:grass_block", enabled: true, items: 400, buyable: 380 },
        { name: "blocks.wood", icon: "minecraft:oak_log", enabled: true, items: 92, buyable: 67 },
      ],
      rules: {
        enabled: true, sellFollowsBuy: true, sellPercent: 25, craftedFollow: true, niceNumbers: true, fixed: ["minecraft:red_shulker_box"],
        rarity: { tiers: (["common", "uncommon", "rare", "epic", "legendary"] as Rarity[]).map((name) => ({ name, buy: 1, sell: 1, buyable: true, sellable: true })), overrides: {} },
      },
    };
  },
  async shopSettingsSet() {
    await sleep(300);
    return "Shop settings saved. They load when Minecraft restarts.";
  },
  async shopPricesSet(_id, changes) {
    await sleep(300);
    return `Saved ${changes.length} prices. They load when Minecraft restarts.`;
  },
  async shopRulesSet() {
    await sleep(200);
    return "Price rules saved.";
  },
  async shopPricesPreview(_id, changes, rules) {
    await sleep(400);
    const out = changes.map((c) => ({ id: c.id, oldBuy: 0, oldSell: 0, buy: c.buy, sell: rules.sellFollowsBuy && !c.sellEdited ? Math.floor((c.buy * rules.sellPercent) / 100) : c.sell, why: "you changed it" }));
    if (rules.craftedFollow && changes.some((c) => c.id === "minecraft:diamond")) out.push({ id: "minecraft:diamond_pickaxe", oldBuy: 1250, oldSell: 40, buy: 1800, sell: 40, why: "made from diamond" });
    return { changes: out, notes: [] };
  },
  async shopRarity() {
    await sleep(200);
    return { "minecraft:diamond": "rare", "minecraft:oak_log": "common", "minecraft:ender_chest": "rare", "minecraft:red_shulker_box": "epic" };
  },
  async shopRarityAdjust(_id, rules) {
    await sleep(400);
    const rare = rules.rarity.tiers.find((t) => t.name === "rare");
    return { changes: [{ id: "minecraft:ender_chest", oldBuy: 1500, oldSell: 69, buy: Math.round(1500 * (rare?.buy ?? 1)), sell: Math.round(69 * (rare?.sell ?? 1)), why: `Rare: buy x${rare?.buy}, sell x${rare?.sell}` }], notes: [] };
  },
  async shopSales() {
    await sleep(200);
    return { "minecraft:oak_log": [1200, 4800, 40, 960], "minecraft:diamond": [12, 1800, 2, 840] } as Record<string, SalesStat>;
  },
  async shopItemInfo(_id, item) {
    await sleep(200);
    return item.includes("chestplate")
      ? { madeFrom: [{ id: "minecraft:diamond", count: 8, per: 1 }], usedIn: ["minecraft:netherite_chestplate"], materialBuy: 3360, materialSell: 1200, suggestedBuy: 3700, suggestedSell: 900 }
      : { madeFrom: [], usedIn: ["minecraft:oak_planks"], materialBuy: null, materialSell: null, suggestedBuy: null, suggestedSell: null };
  },
  async shopHistory() {
    await sleep(200);
    const now = Math.floor(Date.now() / 1000);
    return [
      { file: "prices.json.before-app-20261213-124500", time: now - 600, label: "Saved in the app", size: 240000 },
      { file: "prices.json.before-wood-20261213-121840", time: now - 3600, label: "Before: wood", size: 240000 },
    ];
  },
  async shopHistoryRestore() { await sleep(300); return "Restored."; },
  async shopProfiles() { await sleep(200); return mockProfiles.map((name) => ({ name, time: Math.floor(Date.now() / 1000) })); },
  async shopProfileSave(_id, name) { await sleep(200); if (!mockProfiles.includes(name)) mockProfiles.push(name); return `Saved the current prices as "${name}".`; },
  async shopProfileApply(_id, name) { await sleep(300); return `Switched to "${name}".`; },
  async shopProfileDelete(_id, name) { await sleep(200); mockProfiles = mockProfiles.filter((p) => p !== name); return `Deleted the profile "${name}".`; },
  async shopItemAdd(_id, item) { await sleep(300); return `Added ${item}.`; },
  async shopCategoryRename() { await sleep(200); return "Category renamed."; },
  async shopCategoriesOrder() { await sleep(200); return "Category order saved."; },
  async rareGet() {
    await sleep(200);
    return {
      groups: [{ key: "diamond", name: "Diamond gear", how: "mine a diamond yourself", each: false }, { key: "netherite", name: "Netherite", how: "mine ancient debris yourself", each: false }],
      locked: { "minecraft:diamond": "diamond" },
      blackMarketExclude: [],
    };
  },
  async rareItemSet(_item, group) { await sleep(200); return group ? `Locked behind ${group}.` : "Unlocked for everyone."; },
  async rareBlackMarketSet(_item, allowed) { await sleep(200); return allowed ? "Can appear in the Black Market." : "Won't appear in the Black Market."; },
  async systemUpdatesGet() {
    await sleep(400);
    return {
      ready: true, outdated: false, setupCommand: "ssh -t debian sudo sh /opt/homelab/bin/homelab-system-setup.sh",
      packages: mockSysRunning ? [] : [
        { name: "libunbound8", from: "1.22.0-2", to: "1.22.0-2+deb13u1", security: true },
        { name: "docker-ce", from: "5:29.0.1", to: "5:29.1.0", security: false },
        { name: "tailscale", from: "1.90.1", to: "1.92.3", security: false },
      ],
      rebootRequired: !mockSysRunning, running: false, lastTime: null, lastOk: null,
      log: mockSysRunning ? ["Started", "Setting up docker-ce (5:29.1.0) ...", "@@exit 0"] : [], os: "Debian GNU/Linux 13 (trixie)", kernel: "6.12.107+deb13-amd64", warning: null,
    };
  },
  async systemUpdatesInstall() {
    await sleep(300);
    mockSysRunning = true;
    return "Installing updates in the background.";
  },
  async systemReboot(minutes) {
    await sleep(300);
    return `Restarting in ${minutes} minute(s).`;
  },
  async systemRebootCancel() {
    await sleep(200);
    return "Restart cancelled.";
  },
  async extrasGet() {
    await sleep(200);
    return { ...mockExtras };
  },
  async extrasSet(extras) {
    await sleep(200);
    mockExtras = { ...extras };
    return "Saved. Teleport prices change within a minute; the Black Market's number of items changes with the next day's stock.";
  },
  async shopRarityRebase() {
    await sleep(200);
    return "The current prices are now the starting point for rarity adjusting.";
  },
  async shopCategorySet(_id, name) {
    await sleep(300);
    return `Saved the ${name} category. It loads when Minecraft restarts.`;
  },
  async modConfigList() {
    await sleep(300);
    return [
      { path: "config/DistantHorizons.toml", owner: "DistantHorizons", size: 18000, modified: 1797090000 },
      { path: "config/economycraft/config.json", owner: "economycraft", size: 1196, modified: 1797090000 },
    ];
  },
  async modConfigRead(_id, path) {
    await sleep(200);
    return path.endsWith(".json") ? '{\n  "example": true\n}\n' : "[common]\n\tnumberOfThreads = 2\n";
  },
  async modConfigWrite(_id, path) {
    await sleep(300);
    return `Saved ${path.split("/").pop()}. A copy of the old one was kept. Restart the server to use it.`;
  },
  async playtimeGet() {
    await sleep(200);
    return { config: { ...mockPlaytime }, recent: ["2026-12-12T17:30:01+0000 Paid $25 to Alex, Steve; AFK, not paid: Sam"] };
  },
  async playtimeSet(config) {
    await sleep(400);
    mockPlaytime = { ...config };
    return config.enabled ? `Playtime pay is on: $${config.amount} every ${config.minutes} minutes for everyone who isn't AFK.` : "Playtime pay is off.";
  },
  async economyMods(id) {
    await sleep(200);
    return id === "minecraft" ? [{ id: "economycraft", file: "economycraft-neoforge-1.12.0_26.3.jar", folder: "mods", full: true }] : [];
  },
  async economyAvailable(id) {
    return id === "minecraft";
  },
  async economyReport(_id, days) {
    await sleep(300);
    const now = Date.now();
    const t = (m: number) => new Date(now - m * 60000).toISOString();
    return {
      shopMod: "EconomyCraft", note: null, currency: "$", days,
      trades: [
        { time: t(1), player: "Steve", kind: "buy", amount: -842, balanceAfter: 158, item: "diamond_axe", count: 1, detail: "Diamond Axe" },
        { time: t(3), player: "Alex", kind: "sell", amount: 420, balanceAfter: 1420, item: "emerald", count: 14, detail: "14x Emerald" },
        { time: t(9), player: "Robin", kind: "reward", amount: 100, balanceAfter: 1100, item: null, count: 1, detail: "" },
      ],
      wallets: [{ name: "Steve", balance: 1474, earned: 3924, spent: 3450 }, { name: "Alex", balance: 543, earned: 434, spent: 891 }],
      items: [{ item: "emerald", bought: 0, sold: 14, spent: 0, earned: 420 }, { item: "diamond_axe", bought: 1, sold: 0, spent: 842, earned: 0 }],
      moneyTotal: 2017, spentTotal: 842, earnedTotal: 420,
    };
  },
  async mcBorder() {
    await sleep(300);
    return { ...mockBorder, players: [{ name: "Steve", x: 820, z: -340 }] };
  },
  async mcBorderSet(_id, x, z, size) {
    await sleep(400);
    mockBorder = size <= 0 ? { ...mockBorder, off: true, size: 59999968, centerX: 0, centerZ: 0 } : { ...mockBorder, off: false, size, centerX: x, centerZ: z };
    return size <= 0 ? "The world border is off." : `The border is now ${size} blocks wide around ${x}, ${z}.`;
  },
  async liveMapStatus() {
    await sleep(300);
    return { ...mockLiveMap };
  },
  async liveMapSetup() {
    await sleep(900);
    mockLiveMap = { ...mockLiveMap, port: 8124, running: true, answering: false };
    return "The live map is set up on port 8124. The server is restarting to load it; the map appears in a minute or two.";
  },
  async liveMapRender(_id, what) {
    await sleep(400);
    return what === "cancel" ? "Stopped drawing." : "Drawing… refresh the map in a few minutes.";
  },
  async gameRules() {
    await sleep(400);
    return { available: true, note: null, rules: mockRules.map((r) => ({ ...r })) };
  },
  async gameRuleSet(_id, key, value) {
    await sleep(300);
    const r = mockRules.find((x) => x.key === key);
    if (r) r.value = value;
    return `${r?.label ?? key} is now ${value === "true" ? "on" : value === "false" ? "off" : value}. It works straight away.`;
  },
  async gameModsList(id) {
    await sleep(300);
    const workshop = id === "dst" || id === "zomboid";
    return {
      source: id === "valheim" ? "thunderstore" : workshop ? "workshop" : "contentdb",
      browseUrl: id === "valheim" ? "https://thunderstore.io/c/valheim/" : workshop ? "https://steamcommunity.com/app/322330/workshop/" : "https://content.luanti.org/packages/?type=mod",
      pasteHint: id === "valheim" ? "Paste a Thunderstore link" : workshop ? "Paste a Steam Workshop link" : "Search below, or paste a ContentDB link",
      canSearch: id === "luanti",
      mods: [...mockGameMods],
      notes: ["Mock data: this is the browser preview."],
    };
  },
  async gameModsSearch(_id, query) {
    await sleep(400);
    return [{ reference: "TenPlus1/mobs", title: `Mobs Redo (${query || "popular"})`, description: "Adds lots of animals and monsters.", author: "TenPlus1", icon: null, downloads: 120000 }];
  },
  async gameModsAdd(_id, reference) {
    await sleep(800);
    mockGameMods.push({ id: reference.replace(/\W+/g, "-"), name: reference, version: null, url: null });
    return `Installed ${reference}. Restart the server to load it.`;
  },
  async gameModsRemove(_id, item) {
    await sleep(400);
    mockGameMods = mockGameMods.filter((m) => m.id !== item);
    return `Removed ${item}.`;
  },
  async serviceHealth(id) {
    await sleep(400);
    const cpu = 5 + Math.random() * (id === "minecraft" ? 60 : 15);
    return {
      containers: [{ name: id, state: "running", health: id === "jellyfin" ? "healthy" : null, restarts: 0, oomKilled: false, exitCode: 0, startedAt: "2026-12-11T09:30:38Z", cpu, memUsed: (id === "minecraft" ? 6.6 : 0.4) * GB, memLimit: (id === "minecraft" ? 8 : 0) * GB }],
      cores: 4, hostTotal: 11.6 * GB, hostAvailable: 2.8 * GB, errorsLastHour: 2, warningsLastHour: 5,
      recentErrors: ["[11Dec2026 13:07:47] [Worker-Main-1/ERROR]: Detected unsafe terrain read during worldgen"],
      verdict: "good", notes: [],
    };
  },
  async mcMoveCleanup() {
    await sleep(600);
    mockDrives.oldCopy = false;
    return "Deleted the old copy. That space is free again.";
  },
  async gamewatchGet() {
    await sleep(300);
    return { config: { ...mockWatch }, hasPhone: true, hasDiscord: false };
  },
  async gamewatchSet(config) {
    await sleep(600);
    Object.assign(mockWatch, config);
  },
  async gamewatchCheck() {
    await sleep(1500);
    return "Terraria: tModLoader v2026.10.3.1 is out\n   You have v2026.9.2.0. Steam updates players' tModLoader by itself, so update the server too.\nJellyfin has an update\n   A newer version is available.";
  },
  async gameMap(id) {
    await sleep(600);
    if (id === "rust") return { seed: "12345", size: "2000", version: null, world: null, image: null, links: [{ label: "Open on RustMaps", url: "https://rustmaps.com/map/2000_12345" }], note: "The map picture appears once the server has finished starting (it uploads it to Facepunch)." };
    if (id === "terraria") return { seed: null, size: "Large", version: null, world: "Survival", image: null, links: [{ label: "Get TEdit", url: "https://www.binaryconstruct.com/tedit/" }], note: "Terraria doesn't publish a map picture." };
    return { seed: "-4172144997902289642", size: null, version: "1.21.1", world: "world", image: null, links: [{ label: "Seed map (Chunkbase)", url: "https://www.chunkbase.com/apps/seed-map#seed=-4172144997902289642&platform=java_1_21&dimension=overworld" }, { label: "Find structures (Chunkbase)", url: "https://www.chunkbase.com/apps/village-finder#seed=-4172144997902289642&platform=java_1_21" }], note: "The seed map shows how the world was generated: biomes, villages, strongholds, temples." };
  },
  async playersTool(_game, tool, _id, name, text) {
    await sleep(500);
    if (tool === "console") return text.startsWith("list") ? "There are 2 of a max of 20 players online: Steve, Alex" : "Done.";
    if (tool === "say") return "Message sent to everyone.";
    return name ? `Done: ${tool} for ${name}.` : `Done: ${tool}.`;
  },
  async playersAction(game, action, id, name, reason) {
    await sleep(600);
    const list = (mockOnline[game] ??= []);
    if (action === "kick" || action === "ban") mockOnline[game] = list.filter((p) => p.id !== id);
    if (action === "ban") (mockBans[game] ??= []).push({ id, name, reason: reason || null });
    if (action === "unban") mockBans[game] = (mockBans[game] ?? []).filter((b) => b.id !== id);
    if (action === "whitelist_add" && !mockWhitelist.includes(name)) mockWhitelist.push(name);
    if (action === "whitelist_remove") mockWhitelist = mockWhitelist.filter((n) => n !== name);
    return `Done: ${action.replace("_", " ")} ${name}.`;
  },
  async rustList() {
    await sleep(400);
    return mockRust.map((p) => ({ ...p })).sort((a, b) => a.name.toLowerCase().localeCompare(b.name.toLowerCase()));
  },
  async rustSetEnabled(name, enabled) {
    await sleep(300);
    const p = mockRust.find((x) => x.name === name);
    if (p) p.enabled = enabled;
  },
  async rustRemove(name) {
    await sleep(300);
    mockRust = mockRust.filter((p) => p.name !== name);
  },
  async rustInstall(url) {
    await sleep(1200);
    const name = /plugins\/(\w+)\.cs$/.exec(url)?.[1];
    if (!name) throw "Only plugins from umod.org can be installed.";
    mockRust = mockRust.filter((p) => p.name !== name);
    mockRust.push({ name, enabled: true, size: 40_000, version: "1.0.0", author: "someone" });
    return name;
  },
  async rustSearch(query, page) {
    // The browser preview asks uMod directly (the real app goes through the server).
    const q = new URLSearchParams({ query, page: String(page), sort: "title", sortdir: "asc", "categories[]": "rust" });
    const r = await fetch(`https://umod.org/plugins/search.json?${q}`);
    if (!r.ok) throw `uMod answered ${r.status}`;
    return r.text();
  },
  async nightlyStatus() {
    await sleep(300);
    return { ...mockNightly, results: [...mockNightly.results] };
  },
  async nightlySet(enabled, hour) {
    await sleep(800);
    Object.assign(mockNightly, { enabled, hour: enabled ? hour : null });
  },
  async nightlyRunNow() {
    await sleep(400);
    mockNightly.running = true;
    setTimeout(() => {
      const ts = new Date().toISOString().slice(0, 19).replace("T", " ");
      Object.assign(mockNightly, {
        running: false,
        lastRun: ts,
        results: mockServices.map((s) => ({ id: s.id, ok: true, detail: `${s.id}-${ts.replace(/[-: ]/g, "").slice(0, 8)}-${ts.replace(/[-: ]/g, "").slice(8)}.tar.gz` })),
      });
    }, 6000);
  },
  async mcInfo(server) {
    if (server === "paper") return { loader: "paper", gameVersion: "1.21.4", neoforge: null, folder: "plugins" };
    if (server === "fabric") return { loader: "fabric", gameVersion: "1.21.4", neoforge: null, folder: "mods" };
    return { loader: "neoforge", gameVersion: "1.21.1", neoforge: "21.1.228", folder: "mods" };
  },
  async saveFile(fileName, bytes) {
    downloadBlob(fileName, bytes);
    return true;
  },
  async mcOldMods() {
    return [];
  },
  async mcOldModsRemove() {},
  async mcListMods() {
    await sleep(400);
    return mockMods.map((m) => ({ ...m })).sort((a, b) => a.file.toLowerCase().localeCompare(b.file.toLowerCase()));
  },
  async mcSetEnabled(_server, file, enabled) {
    await sleep(300);
    const m = mockMods.find((x) => x.file === file);
    if (!m) throw `${file} wasn't found.`;
    m.enabled = enabled;
  },
  async mcRemoveMod(_server, file) {
    await sleep(300);
    mockMods = mockMods.filter((x) => x.file !== file);
  },
  async mcInstallUrl(_server, _url, file) {
    await sleep(1200);
    mockMods = mockMods.filter((x) => x.file !== file);
    mockMods.push({ file, enabled: true, size: 2_000_000, sha1: "new-" + file });
  },
  async mcUploadMod(_server, file) {
    await sleep(800);
    if (!file.name.endsWith(".jar")) throw `${file.name} isn't a valid .jar file.`;
    mockMods.push({ file: file.name, enabled: true, size: file.size, sha1: "up-" + file.name });
  },
  async openUrl(url) {
    window.open(url, "_blank");
  },
};

// ---- Web version: films & shows picked in the browser, uploaded to the server ----
// Files are kept here by an id ("web:<n>/<name>") that stands in for a path.
const webFiles = new Map<string, File>();
let webFileCount = 0;
const webProgress = new Set<(p: MediaProgress) => void>();
let webXhr: XMLHttpRequest | null = null;
let webCancel = false;

function keepFiles(files: Iterable<File>): string[] {
  const ids: string[] = [];
  for (const f of files) {
    const name = (f as File & { webkitRelativePath?: string }).webkitRelativePath || f.name;
    const id = `web:${++webFileCount}/${name}`;
    webFiles.set(id, f);
    ids.push(id);
  }
  return ids;
}

function pickFiles(folders: boolean): Promise<string[]> {
  return new Promise((resolve) => {
    const input = document.createElement("input");
    input.type = "file";
    input.multiple = true;
    if (folders) input.setAttribute("webkitdirectory", "");
    else input.accept = "video/*,.mkv,.avi,.m4v,.ts,.wmv,.flv";
    input.onchange = () => resolve(keepFiles(input.files ?? []));
    input.oncancel = () => resolve([]);
    input.click();
  });
}

function sendFile(file: File, ticket: string, index: number): Promise<void> {
  return new Promise((resolve, reject) => {
    const xhr = new XMLHttpRequest();
    webXhr = xhr;
    xhr.open("POST", `/api/upload/media?ticket=${encodeURIComponent(ticket)}`);
    xhr.withCredentials = true;
    let last = -1;
    xhr.upload.onprogress = (e) => {
      if (!e.lengthComputable) return;
      const percent = Math.min(99, Math.floor((e.loaded / e.total) * 100));
      if (percent !== last) {
        last = percent;
        webProgress.forEach((cb) => cb({ index, percent, state: "copying", message: null }));
      }
    };
    xhr.onload = () => {
      if (xhr.status === 401) window.dispatchEvent(new Event(LOGGED_OUT));
      if (xhr.status >= 200 && xhr.status < 300) resolve();
      else {
        let msg = `The server answered ${xhr.status}.`;
        try { msg = JSON.parse(xhr.responseText).error ?? msg; } catch { /* keep */ }
        reject(msg);
      }
    };
    xhr.onerror = () => reject("The connection dropped.");
    xhr.onabort = () => reject("Stopped.");
    xhr.send(file);
  });
}

/** The web version: the same calls over /api; nothing that needs the desktop window. */
const web: Api = {
  ...real,
  bssInstallFile: (file) => webCall("/api/upload/bss_install_file", file, { "Content-Type": "application/octet-stream", "x-filename": safeFileName(file.name) }),
  async saveFile(fileName, bytes) {
    downloadBlob(fileName, bytes);
    return true;
  },
  mediaPick: (folders) => pickFiles(folders),
  async onFileDrop(cb, hover) {
    let depth = 0;
    const enter = (e: DragEvent) => { if (e.dataTransfer?.types.includes("Files")) { e.preventDefault(); depth++; hover?.(true); } };
    const over = (e: DragEvent) => { if (e.dataTransfer?.types.includes("Files")) e.preventDefault(); };
    const leave = () => { depth = Math.max(0, depth - 1); if (!depth) hover?.(false); };
    const drop = (e: DragEvent) => {
      if (!e.dataTransfer?.files.length) return;
      e.preventDefault();
      depth = 0;
      hover?.(false);
      cb(keepFiles(e.dataTransfer.files));
    };
    window.addEventListener("dragenter", enter);
    window.addEventListener("dragover", over);
    window.addEventListener("dragleave", leave);
    window.addEventListener("drop", drop);
    return () => {
      window.removeEventListener("dragenter", enter);
      window.removeEventListener("dragover", over);
      window.removeEventListener("dragleave", leave);
      window.removeEventListener("drop", drop);
    };
  },
  async onMediaProgress(cb) {
    webProgress.add(cb);
    return () => { webProgress.delete(cb); };
  },
  async mediaGuess(paths) {
    const files = paths.filter((p) => webFiles.has(p)).map((p) => [p, p.slice(p.indexOf("/") + 1), webFiles.get(p)!.size] as [string, string, number]);
    return invoke<MediaItem[]>("media_guess_names", { files });
  },
  async mediaUpload(items) {
    webCancel = false;
    const plan = await invoke<{ tickets: string[]; changed: boolean }>("media_web_plan", { items });
    let ok = 0;
    const failed: string[] = [];
    for (const [index, item] of items.entries()) {
      const emit = (p: Omit<MediaProgress, "index">) => webProgress.forEach((cb) => cb({ index, ...p }));
      const file = webFiles.get(item.path);
      if (webCancel || !file) {
        emit({ percent: 0, state: webCancel ? "skipped" : "failed", message: file ? null : "The file isn't available any more. Pick it again." });
        continue;
      }
      emit({ percent: 0, state: "copying", message: null });
      try {
        await sendFile(file, plan.tickets[index], index);
        ok++;
        webFiles.delete(item.path);
        emit({ percent: 100, state: "done", message: null });
      } catch (e) {
        const msg = errorText(e);
        if (webCancel) emit({ percent: 0, state: "skipped", message: null });
        else {
          failed.push(`${item.title}: ${msg}`);
          emit({ percent: 0, state: "failed", message: msg });
        }
      }
    }
    webXhr = null;
    if (ok === 0 && failed.length === 0) throw "Stopped before anything was copied.";
    return invoke<string>("media_web_finish", { ok, failed, changed: plan.changed });
  },
  async mediaCancel() {
    webCancel = true;
    webXhr?.abort();
  },
  async setWindowTitle(title) { document.title = title; },
  async openMapWindow(url) {
    window.open(url, "_blank", "noopener");
  },
  async appRestart() {},
  mcUploadMod: async (server, file) => {
    await webCall("/api/upload/mc_upload_mod", file, { "Content-Type": "application/java-archive", "x-filename": safeFileName(file.name), "x-server": server });
  },
  async openUrl(url) {
    if (!/^https?:\/\//i.test(url)) throw "Only web links (http/https) can be opened.";
    window.open(url, "_blank", "noopener");
  },
};

export const api: Api = inWeb ? web : inTauri ? real : mock;

/** Mod file names: only plain letters, digits and . _ + - (spaces, accents and brackets become _). */
export const safeFileName = (n: string) => n.replace(/[^A-Za-z0-9._+-]/g, "_");

export function errorText(e: unknown): string {
  if (typeof e === "string") return e;
  if (e instanceof Error) return e.message;
  return String(e);
}
