import { useCallback, useEffect, useRef, useState, type ReactNode, Fragment } from "react";
import { ArrowUp, ArrowUpCircle, Archive, Bell, Bug, Menu, Clock, Cpu, HardDrive, Megaphone, Paintbrush, Plus, RefreshCw, Server, Settings as SettingsIcon, ShieldCheck } from "lucide-react";
import { api, errorText, inTauri, inWeb } from "./api";
import { HostStatsBar } from "./HostStatsBar";
import { NightlyBar } from "./NightlyBar";
import { AlertsBar } from "./AlertsBar";
import { AddServerDialog } from "./AddServerDialog";
import { OffsiteCard, OFFSITE_EVERY_SECS } from "./OffsiteCard";
import { SettingsPage } from "./SettingsPage";
import { SchedulesPage } from "./SchedulesPage";
import { DiskPage } from "./DiskPage";
import { SystemPage } from "./SystemPage";
import { setAddresses } from "./appSettings";
import { SetupWizard } from "./SetupWizard";
import { StatusPageSettings } from "./StatusPageSettings";
import { checkStart, type GuardCheck } from "./memory";
import { StartGuard } from "./StartGuard";
import { ServiceCard } from "./ServiceCard";
import { SecurityPage } from "./SecurityPage";
import { WeeklySummaryCard } from "./WeeklySummaryCard";
import { AutoUpdateCard } from "./AutoUpdateCard";
import { JoinNotifyCard } from "./JoinNotifyCard";
import { JellyfinStrip } from "./JellyfinStrip";
import { BeeSwarmStrip } from "./BeeSwarmStrip";
import { BeeSwarmPage } from "./BeeSwarmPage";
import { BrandMark, applyColor, applyTheme, colorHex } from "./brand";
import { CustomiseDialog } from "./CustomiseDialog";
import { GameUpdatesCard } from "./GameUpdatesCard";
import { applyLook, applyTint, arrange, readUi, showWallpaper, type UiPrefs } from "./ui";
import { reducedMotion, startMotion } from "./motion";
import { LiveBackground, VideoBackground } from "./LiveBackground";
import { LIVE, openWallpaper } from "./wallpapers";
import { Welcome } from "./Welcome";
import { HealthStrip } from "./HealthStrip";
import { ServicePanel, type PanelTab } from "./ServicePanel";
import type { Action, AppSettings, ConnectionInfo, Job, Service, Stats } from "./types";

const REFRESH_MS = 5000;
const STATS_MS = 10000;

type Conn =
  | { kind: "checking" }
  | { kind: "ok"; info: ConnectionInfo }
  | { kind: "error"; message: string };

export default function App() {
  const [conn, setConn] = useState<Conn>({ kind: "checking" });
  const [services, setServices] = useState<Service[] | null>(null);
  const [busy, setBusy] = useState<Record<string, Job>>({});
  const [updatedAt, setUpdatedAt] = useState<Date | null>(null);
  const [toast, setToast] = useState<{ text: string; ok: boolean } | null>(null);
  const [panelFor, setPanelFor] = useState<string | null>(null);
  const [panelTab, setPanelTab] = useState<PanelTab>("logs");
  const [stats, setStats] = useState<Stats | null>(null);
  const [guard, setGuard] = useState<{ id: string; check: GuardCheck } | null>(null);
  const [page, setPage] = useState<Page>("servers");
  // Only servers with the Bee Swarm virtual desktop get its page in the sidebar.
  const [hasBss, setHasBss] = useState(false);
  useEffect(() => {
    if (conn.kind === "ok") api.bssStatus().then((s) => setHasBss(!!s.installed)).catch(() => setHasBss(false));
  }, [conn.kind]);
  const [adding, setAdding] = useState(false);
  const [secScore, setSecScore] = useState<number | null>(() => {
    const v = localStorage.getItem("homelab.securityScore");
    return v === null ? null : Number(v);
  });
  const [copying, setCopying] = useState(false);
  const copyingRef = useRef(false);
  const [nav, setNav] = useState<{ nightlyOn: boolean; nightlyFailed: boolean; alertsOn: boolean } | null>(null);
  const closePanel = useCallback(() => setPanelFor(null), []);
  const refreshing = useRef(false);
  const connecting = useRef(false);
  const lastList = useRef("");
  const connRef = useRef(conn);
  connRef.current = conn;

  const failures = useRef(0);
  const refresh = useCallback(async () => {
    if (refreshing.current) return;
    refreshing.current = true;
    try {
      const list = await api.listServices();
      // Only redraw the cards when something actually changed (most refreshes change nothing).
      const key = JSON.stringify(list);
      if (key !== lastList.current) {
        lastList.current = key;
        setServices(list);
      }
      setUpdatedAt(new Date());
      failures.current = 0;
    } catch (e) {
      // One dropped poll is usually a blip: only show "can't connect" (which hides the pages) after 3 in a row.
      failures.current += 1;
      if (failures.current >= 3) setConn({ kind: "error", message: errorText(e) });
    } finally {
      refreshing.current = false;
    }
  }, []);

  /** `quiet` retries keep the error banner up instead of flashing "Connecting…". */
  const connect = useCallback(
    async (quiet = false) => {
      // While disconnected this is retried every few seconds: never pile attempts up.
      if (connecting.current) return;
      connecting.current = true;
      if (!quiet) setConn({ kind: "checking" });
      try {
        const info = await api.checkConnection();
        setConn({ kind: "ok", info });
        await refresh();
      } catch (e) {
        setConn({ kind: "error", message: errorText(e) });
      } finally {
        connecting.current = false;
      }
    },
    [refresh],
  );

  // Connect once, then poll while the window is visible.
  // While disconnected, keep quietly retrying the connection instead.
  useEffect(() => {
    connect();
    const t = setInterval(() => {
      if (document.hidden) return;
      if (connRef.current.kind === "error") connect(true);
      else refresh();
    }, REFRESH_MS);
    return () => clearInterval(t);
  }, [connect, refresh]);

  // Resource stats: a slower loop (each sample takes ~2 s on the server).
  // Failures are ignored here; the main loop already reports connection trouble.
  const connected = conn.kind === "ok";
  useEffect(() => {
    if (!connected) return;
    let stopped = false;
    let timer: ReturnType<typeof setTimeout>;
    const tick = async () => {
      if (!document.hidden) {
        try {
          const s = await api.getStats();
          if (!stopped) setStats(s);
        } catch {
          /* shown by the main loop */
        }
      }
      if (!stopped) timer = setTimeout(tick, STATS_MS);
    };
    tick();
    return () => {
      stopped = true;
      clearTimeout(timer);
    };
  }, [connected]);

  // Settings: server addresses (join boxes etc.) and whether setup has been done.
  const [cfg, setCfg] = useState<AppSettings | null>(null);
  const [wizard, setWizard] = useState(false);
  const loadCfg = useCallback(async () => {
    try {
      const s = await api.settingsGet();
      setCfg(s);
      setAddresses(s);
    } catch {
      /* defaults stay */
    }
  }, []);
  useEffect(() => {
    loadCfg();
  }, [loadCfg]);
  // Look, server cards and dashboard layout (Settings → Look, Servers → Customise).
  const ui = readUi(cfg?.ui);
  const [customising, setCustomising] = useState(false);
  // Phones: the sidebar is a menu that slides in, and closes when you pick a page.
  const [menuOpen, setMenuOpen] = useState(false);
  useEffect(() => setMenuOpen(false), [page]);
  const [showHidden, setShowHidden] = useState(false);
  const saveUi = (next: UiPrefs) => {
    setCfg((c) => (c ? { ...c, ui: next } : c));
    api.uiSet(next).catch((e) => setToast({ text: `Couldn't save: ${errorText(e)}`, ok: false }));
  };
  useEffect(() => {
    applyLook(readUi(cfg?.ui).look);
  }, [cfg?.ui]);

  // Motion effects (Settings → Look → Motion).
  const [mainEl, setMainEl] = useState<HTMLElement | null>(null);
  const motionLook = readUi(cfg?.ui).look;
  useEffect(() => {
    if (!motionLook.motion || !mainEl) return;
    return startMotion(mainEl, { cursor: motionLook.cursor });
  }, [mainEl, motionLook.motion, motionLook.cursor]);

  // Your wallpaper (a picture or video you added), loaded from this PC's storage.
  const [wall, setWall] = useState<{ url: string; kind: "image" | "video"; color: string | null } | null>(null);
  useEffect(() => {
    const look = readUi(cfg?.ui).look;
    if (look.background !== "wallpaper") {
      setWall(null);
      return;
    }
    let cancelled = false;
    const show = (w: typeof wall) => {
      if (cancelled) return;
      setWall(w);
      showWallpaper(w);
    };
    if (!look.wallpaper) show(null);
    else openWallpaper(look.wallpaper).then(show).catch(() => show(null));
    return () => {
      cancelled = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [ui.look.background, ui.look.wallpaper]);

  // Colours: your design and accent, or (Look → Match the background) a hue of the
  // background on the panels, buttons and highlights.
  const bgColor = ui.look.background === "live" ? LIVE.find((l) => l.id === ui.look.live)?.color ?? null : ui.look.background === "wallpaper" ? wall?.color ?? null : null;
  const tint = ui.look.matchColor ? bgColor : null;
  const accent = tint ?? colorHex(cfg?.color);
  useEffect(() => {
    if (cfg) applyTheme(cfg.theme);
    applyColor(accent);
    applyTint(tint);
  }, [accent, tint, cfg?.theme]);

  // Your homelab's name and colour: window title + accent colour everywhere.
  useEffect(() => {
    if (!cfg) return;
    applyTheme(cfg.theme);
    api.setWindowTitle(cfg.name || "Homelab").catch(() => {});
  }, [cfg?.name, cfg?.color, cfg?.theme]);

  // First start: show the setup wizard if we can't connect; if we can, setup isn't needed.
  useEffect(() => {
    if (!cfg || cfg.setupDone) return;
    if (conn.kind === "ok") {
      api.setupMarkDone().catch(() => {});
      setCfg({ ...cfg, setupDone: true });
    } else if (conn.kind === "error") {
      setWizard(true);
    }
  }, [cfg, conn.kind]);

  // After an app update: refresh the scripts the app installed on the server (once per start).
  const refreshedScripts = useRef(false);
  useEffect(() => {
    if (!connected || refreshedScripts.current) return;
    refreshedScripts.current = true;
    api.scriptsRefresh().catch(() => {});
  }, [connected]);

  // Web version: tell you in the sidebar when a newer release is out.
  const [webUpdate, setWebUpdate] = useState<string | null>(null);
  useEffect(() => {
    if (!inWeb || !connected) return;
    api.webUpdateInfo().then((i) => setWebUpdate(i.newer ? i.latest : null)).catch(() => {});
  }, [connected]);

  // Status dots for the sidebar (Backups / Alerts).
  useEffect(() => {
    if (!connected) return;
    const loadNav = async () => {
      try {
        const [n, a] = await Promise.all([api.nightlyStatus(), api.alertsStatus()]);
        setNav({ nightlyOn: n.enabled, nightlyFailed: n.results.some((r) => !r.ok), alertsOn: a.enabled });
      } catch {
        /* sidebar dots are optional */
      }
    };
    loadNav();
    const t = setInterval(loadNav, 60000);
    return () => clearInterval(t);
  }, [connected, page]);

  useEffect(() => {
    if (!toast) return;
    const t = setTimeout(() => setToast(null), toast.ok ? 5000 : 9000);
    return () => clearTimeout(t);
  }, [toast]);

  /** Runs a job on a service, tracks it as busy, and reports the outcome. */
  /** True when it worked. */
  async function run(id: string, job: Job, work: () => Promise<string | null>): Promise<boolean> {
    setBusy((b) => ({ ...b, [id]: job }));
    try {
      const msg = await work();
      if (msg) setToast({ text: msg, ok: true });
      return true;
    } catch (e) {
      setToast({ text: `${labelFor(job)} failed: ${errorText(e)}`, ok: false });
      return false;
    } finally {
      setBusy((b) => {
        const next = { ...b };
        delete next[id];
        return next;
      });
      refresh();
    }
  }

  const nameOf = (id: string) => services?.find((s) => s.id === id)?.name ?? id;

  const runAction = (id: string, action: Action) =>
    run(id, action, async () => {
      await api.serviceAction(id, action);
      return null;
    });

  /** Start goes through the memory guard; everything else runs straight away. */
  const act = (id: string, action: Action) => {
    if (action === "start" && services) {
      const target = services.find((s) => s.id === id);
      const check = target ? checkStart(target, services, stats) : null;
      if (check) {
        setGuard({ id, check });
        return;
      }
    }
    return runAction(id, action);
  };

  async function stopThenStart(id: string, stopIds: string[]) {
    setGuard(null);
    // If one of them didn't stop, don't start: there wouldn't be enough memory.
    for (const s of stopIds) if (!(await runAction(s, "stop"))) return;
    await runAction(id, "start");
  }

  const switchVersion = (id: string, version: string) =>
    run(id, "update", () => api.versionsSwitch(id, version));

  const backup = (id: string) =>
    run(id, "backup", async () => {
      const file = await api.backupService(id);
      return `Backup of ${nameOf(id)} saved: ${file}`;
    });

  const restore = (id: string, file: string) =>
    run(id, "restore", async () => {
      await api.restoreBackup(id, file);
      return `${nameOf(id)} restored from ${file}. A safety copy of the data from just before is in the backup list.`;
    });

  /** Copy backups to this PC. `quiet` = automatic run: only speak up if it fails. */
  const copyToPc = useCallback(async (quiet = false) => {
    if (copyingRef.current) return;
    copyingRef.current = true;
    setCopying(true);
    try {
      const r = await api.offsiteCopy();
      if (!quiet) setToast({ text: r.files ? `Copied ${r.files} new backup${r.files > 1 ? "s" : ""} to this PC.` : "This PC already has every backup.", ok: true });
    } catch (e) {
      setToast({ text: `Copying backups to this PC failed: ${errorText(e)}`, ok: false });
    } finally {
      copyingRef.current = false;
      setCopying(false);
    }
  }, []);

  // Automatic copy: check every 30 minutes; copy when the last one is over 6 hours old.
  useEffect(() => {
    // The web version runs on the server itself: "copy to this PC" would copy the server onto itself.
    if (!connected || inWeb) return;
    const check = async () => {
      try {
        const s = await api.offsiteStatus();
        const age = s.lastCopy ? Date.now() / 1000 - s.lastCopy.time : Infinity;
        if (s.enabled && age > OFFSITE_EVERY_SECS) copyToPc(true);
      } catch {
        /* shown on the Backups page */
      }
    };
    const first = setTimeout(check, 20000); // give the app a moment after start
    const t = setInterval(check, 30 * 60 * 1000);
    return () => {
      clearTimeout(first);
      clearInterval(t);
    };
  }, [connected, copyToPc]);

  async function removeServer(id: string) {
    try {
      const msg = await api.catalogRemove(id);
      setPanelFor(null);
      setToast({ text: msg, ok: true });
    } catch (e) {
      setToast({ text: `Remove failed: ${errorText(e)}`, ok: false });
    } finally {
      refresh();
    }
  }

  const openPanel = (id: string, tab: PanelTab) => {
    setPanelTab(tab);
    setPanelFor(id);
  };

  const running = services?.filter((s) => s.state === "running").length ?? 0;

  const disconnected = conn.kind === "error";
  const title = { servers: "Servers", backups: "Backups", beeswarm: "Bee Swarm", alerts: "Alerts", schedules: "Schedules", disk: "Disk space", system: "PC & updates", status: "Status page", security: "Security", settings: "Settings" }[page];
  const subtitle =
    page === "servers"
      ? services
        ? `${services.length} servers · ${running} running`
        : disconnected
          ? "Not connected"
          : "Loading…"
      : {
          backups: "Nightly automatic backups, a copy on this PC, and each server's saved backups",
          beeswarm: "Roblox and your macro on the server's virtual screen",
          alerts: "Get a push on your phone (and Discord) when something goes wrong",
          schedules: "Restart, start or stop servers automatically",
          disk: "What's using space on the server, and safe clean-ups",
          system: "Debian updates and restarting the server PC",
          status: "A web page for your players: who's online and how to join",
          security: "How safe your server is, and how to fix what isn't",
          settings: "How the app reaches your server",
        }[page];

  if (cfg && !cfg.welcomed) {
    return <Welcome initial={{ name: cfg.name, icon: cfg.icon, color: cfg.color, theme: cfg.theme }} onDone={(b) => setCfg({ ...cfg, ...b, welcomed: true })} />;
  }

  if (wizard) {
    return (
      <SetupWizard
        initialHost={cfg?.sshHost ?? ""}
        onDone={async () => {
          setWizard(false);
          await loadCfg();
          connect();
        }}
        onCancel={cfg?.setupDone ? () => setWizard(false) : undefined}
      />
    );
  }

  /** The server cards, in your order and groups (Servers → Customise). */
  function renderServerCards() {
    if (services === null && !disconnected) return <div className="grid">{[0, 1, 2].map((i) => <div key={i} className="card skeleton" />)}</div>;
    if (!services) return null;
    if (services.length === 0)
      return (
        <div className="empty">
          <h2>No servers yet</h2>
          <p>Stacks in <code>/opt/homelab/&lt;name&gt;/compose.yaml</code> on the server show up here.</p>
        </div>
      );
    const { groups, hidden } = arrange(services, ui.cards);
    const named = groups.some((g) => g.name);
    const card = (s: Service) => (
      <ServiceCard
        key={s.id}
        service={ui.cards.names[s.id] ? { ...s, name: ui.cards.names[s.id] } : s}
        icon={ui.cards.icons[s.id]}
        busy={busy[s.id]}
        usage={usageFor(s, stats)}
        disabled={disconnected}
        onAction={(a) => act(s.id, a)}
        onOpen={() => s.url && api.openUrl(s.url)}
        onManage={() => openPanel(s.id, "overview")}
      />
    );
    return (
      <>
        {groups.map((g, gi) => (
          <div key={g.name || "_other"} className="card-group">
            {named && <h3 className="section-title">{g.name || "Other"}</h3>}
            <div className="grid">
              {g.items.map(card)}
              {gi === groups.length - 1 && (
                <button className="card add-card" onClick={() => setAdding(true)} disabled={disconnected}>
                  <Plus size={26} className="add-plus-icon" />
                  <strong>Add a server</strong>
                  <span className="subtle small">Games and apps, set up for you</span>
                </button>
              )}
            </div>
          </div>
        ))}
        {groups.length === 0 && (
          <div className="grid">
            <button className="card add-card" onClick={() => setAdding(true)} disabled={disconnected}>
              <Plus size={26} className="add-plus-icon" />
              <strong>Add a server</strong>
              <span className="subtle small">Games and apps, set up for you</span>
            </button>
          </div>
        )}
        {hidden.length > 0 && (
          <div className="hidden-cards">
            <button className="link-btn" onClick={() => setShowHidden(!showHidden)}>
              {showHidden ? "Hide" : "Show"} {hidden.length} hidden server{hidden.length === 1 ? "" : "s"}
            </button>
            {showHidden && <div className="grid">{hidden.map(card)}</div>}
          </div>
        )}
      </>
    );
  }

  return (
    <div className="app">
      {menuOpen && <div className="menu-backdrop" onClick={() => setMenuOpen(false)} />}
      <aside className={`sidebar ${menuOpen ? "open" : ""}`}>
        <div className="brand">
          <BrandMark icon={cfg?.icon ?? "server"} color={cfg?.color ?? "blue"} />
          <span className="brand-name">{cfg?.name || "Homelab"}</span>
        </div>
        <nav className="nav">
          <NavItem icon={<Server size={16} />} label="Servers" active={page === "servers"} onClick={() => setPage("servers")}
            badge={services ? `${running}/${services.length}` : undefined} />
          <NavItem icon={<Archive size={16} />} label="Backups" active={page === "backups"} onClick={() => setPage("backups")}
            dot={nav ? (nav.nightlyFailed ? "bad" : nav.nightlyOn ? "ok" : "off") : undefined} />
          {hasBss && <NavItem icon={<Bug size={16} />} label="Bee Swarm" active={page === "beeswarm"} onClick={() => setPage("beeswarm")} />}
          <div className="nav-group">Tools</div>
          <NavItem icon={<Bell size={16} />} label="Alerts" active={page === "alerts"} onClick={() => setPage("alerts")}
            dot={nav ? (nav.alertsOn ? "ok" : "off") : undefined} />
          <NavItem icon={<Clock size={16} />} label="Schedules" active={page === "schedules"} onClick={() => setPage("schedules")} />
          <NavItem icon={<HardDrive size={16} />} label="Disk space" active={page === "disk"} onClick={() => setPage("disk")} />
          <NavItem icon={<Cpu size={16} />} label="PC & updates" active={page === "system"} onClick={() => setPage("system")} />
          <NavItem icon={<Megaphone size={16} />} label="Status page" active={page === "status"} onClick={() => setPage("status")} />
          <NavItem icon={<ShieldCheck size={16} />} label="Security" active={page === "security"} onClick={() => setPage("security")}
            badge={secScore !== null ? `${secScore}/10` : undefined} />
          <div className="nav-sep" />
          <NavItem icon={<SettingsIcon size={16} />} label="Settings" active={page === "settings"} onClick={() => setPage("settings")} />
        </nav>
        <div className="sidebar-foot">
          {webUpdate && (
            <button className="update-note" onClick={() => setPage("settings")}>
              <ArrowUpCircle size={14} /> Version {webUpdate} is out · Update
            </button>
          )}
          <ConnectionBadge conn={conn} />
          {!inTauri && !inWeb && <div className="preview-note">Browser preview · fake data</div>}
        </div>
      </aside>

      <main className="main" ref={setMainEl}>
        {ui.look.background === "live" && <LiveBackground key={`${cfg?.theme ?? "midnight"}-${tint ?? ""}`} kind={ui.look.live} accent={accent} />}
        {ui.look.background === "wallpaper" && wall?.kind === "video" && <VideoBackground src={wall.url} />}
        {ui.look.motion && (
          <button className="back-to-top" aria-label="Back to top" title="Back to top" onClick={() => mainEl?.scrollTo({ top: 0, behavior: reducedMotion() ? "auto" : "smooth" })}>
            <ArrowUp size={18} />
          </button>
        )}
        <header className="topbar">
          <button className="btn ghost icon-btn menu-btn" aria-label="Menu" onClick={() => setMenuOpen(true)}><Menu size={18} /></button>
          <div className="topbar-title">
            <h1>{title}</h1>
            <p className="subtle">{subtitle}</p>
          </div>
          <div className="topbar-right">
            {page === "servers" && updatedAt && <span className="subtle">Updated {updatedAt.toLocaleTimeString()}</span>}
            <button className="btn ghost icon-btn" title="Refresh" aria-label="Refresh" onClick={() => (disconnected ? connect() : refresh())} disabled={conn.kind === "checking"}>
              <RefreshCw size={15} />
            </button>
            {page === "servers" && services && services.length > 0 && (
              <button className="btn ghost" onClick={() => setCustomising(true)} title="Order, names, icons, groups and what the page shows"><Paintbrush size={15} /> Customise</button>
            )}
            {page === "servers" && !disconnected && services && (
              <button className="btn play" onClick={() => setAdding(true)}><Plus size={15} /> Add server</button>
            )}
          </div>
        </header>

        {disconnected && (
          <div className="banner" role="alert">
            <div>
              <strong>Can't talk to the server</strong>
              <p>{conn.message}</p>
            </div>
            <button className="btn" onClick={() => connect()}>Try again</button>
          </div>
        )}

        {page === "servers" && (
          <>
            {ui.dashboard.sections.filter((sec) => sec.on).map((sec) => {
              if (sec.key === "stats") return !disconnected && <HostStatsBar key="stats" host={stats?.host ?? null} />;
              if (sec.key === "health")
                return !disconnected && services && (
                  <HealthStrip
                    key="health"
                    tick={updatedAt?.getTime() ?? 0}
                    knownIds={new Set(services.map((s) => s.id))}
                    onGo={setPage}
                    onLogs={(id) => openPanel(id, "logs")}
                  />
                );
              if (sec.key === "jellyfin")
                return !disconnected && services?.some((s) => s.id === "jellyfin") && (
                  <JellyfinStrip key="jellyfin" tick={updatedAt?.getTime() ?? 0} onAdd={() => openPanel("jellyfin", "media")} onConnect={() => openPanel("jellyfin", "customise")} />
                );
              if (sec.key === "beeswarm") return !disconnected && <BeeSwarmStrip key="beeswarm" tick={updatedAt?.getTime() ?? 0} onManage={() => setPage("beeswarm")} />;
              return <Fragment key="servers">{renderServerCards()}</Fragment>;
            })}
            {!ui.dashboard.sections.some((sec) => sec.key === "servers" && sec.on) && (
              <p className="subtle small">Server cards are switched off. <button className="link-btn" onClick={() => setCustomising(true)}>Customise</button> to show them again.</p>
            )}
          </>
        )}

        {page === "backups" && !disconnected && (
          <>
            <NightlyBar services={services} connected={conn.kind === "ok"} alwaysOpen />
            {!inWeb && <OffsiteCard copying={copying} onCopy={() => copyToPc(false)} />}
            <h3 className="section-title">Each server's backups</h3>
            <ul className="server-rows">
              {(services ?? []).map((s) => (
                <li key={s.id}>
                  <span className="row-name">{s.name}</span>
                  <span className="subtle small">{busy[s.id] === "backup" ? "Backing up…" : busy[s.id] === "restore" ? "Restoring…" : ""}</span>
                  <button className="btn small ghost" disabled={!!busy[s.id]} onClick={() => backup(s.id)}>Back up now</button>
                  <button className="btn small" onClick={() => openPanel(s.id, "maintenance")}>Backups</button>
                </li>
              ))}
            </ul>
          </>
        )}

        {page === "alerts" && !disconnected && (
          <>
            <AlertsBar connected={conn.kind === "ok"} onOpenUrl={(u) => api.openUrl(u)} alwaysOpen />
            <JoinNotifyCard />
            <WeeklySummaryCard homelabName={cfg?.name ?? ""} />
            <GameUpdatesCard />
          </>
        )}
        {page === "schedules" && !disconnected && services && (
          <>
            <SchedulesPage services={services} />
            <AutoUpdateCard services={services} />
          </>
        )}
        {page === "beeswarm" && !disconnected && <BeeSwarmPage />}
        {page === "disk" && !disconnected && <DiskPage />}
        {page === "system" && !disconnected && <SystemPage />}
        {page === "security" && !disconnected && services && (
          <SecurityPage services={services} sshHost={cfg?.sshHost ?? ""} lanIp={cfg?.lanIp ?? ""} onGo={setPage} onOpenPanel={(id, tab) => openPanel(id, tab)} onScore={setSecScore} />
        )}
        {page === "status" && !disconnected && services && <StatusPageSettings services={services} onOpenUrl={(u) => api.openUrl(u)} brand={{ name: cfg?.name ?? "", icon: cfg?.icon ?? "server", color: cfg?.color ?? "blue" }} />}
        {page === "settings" && <SettingsPage onSaved={(s) => { setAddresses(s); setCfg(s); connect(); }} onRunSetup={() => setWizard(true)} onBrand={(b) => cfg && setCfg({ ...cfg, ...b })} ui={ui} onUi={saveUi} />}
      </main>

      {panelFor && services?.some((s) => s.id === panelFor) && (
        <ServicePanel
          service={services.find((s) => s.id === panelFor)!}
          tab={panelTab}
          busy={busy[panelFor]}
          onTab={setPanelTab}
          onClose={closePanel}
          onSwitchVersion={(v) => switchVersion(panelFor, v)}
          onBackup={() => backup(panelFor)}
          onRestore={(file) => restore(panelFor, file)}
          onRestart={() => act(panelFor, "restart")}
          onRemove={() => removeServer(panelFor)}
          onAction={(a) => act(panelFor, a)}
          onOpen={(u) => api.openUrl(u)}
          usage={usageFor(services.find((s) => s.id === panelFor)!, stats)}
        />
      )}

      {adding && services && (
        <AddServerDialog
          services={services}
          stats={stats}
          onClose={() => setAdding(false)}
          onAdded={(msg) => {
            setAdding(false);
            setToast({ text: msg, ok: true });
            refresh();
          }}
        />
      )}

      {customising && services && <CustomiseDialog services={services} ui={ui} onSave={saveUi} onClose={() => setCustomising(false)} />}

      {guard && services?.some((s) => s.id === guard.id) && (
        <StartGuard
          target={services.find((s) => s.id === guard.id)!}
          check={guard.check}
          onCancel={() => setGuard(null)}
          onStartAnyway={() => {
            setGuard(null);
            runAction(guard.id, "start");
          }}
          onConfirm={(stopIds) => stopThenStart(guard.id, stopIds)}
        />
      )}

      {toast && (
        <div className={`toast ${toast.ok ? "ok" : ""}`} role="status" onClick={() => setToast(null)}>
          {toast.ok ? "✓ " : "✕ "}
          {toast.text}
        </div>
      )}
    </div>
  );
}

type Page = "servers" | "backups" | "beeswarm" | "alerts" | "schedules" | "disk" | "system" | "status" | "security" | "settings";

function NavItem(props: { icon: ReactNode; label: string; active: boolean; onClick: () => void; badge?: string; dot?: "ok" | "bad" | "off" }) {
  return (
    <button className={`nav-item ${props.active ? "active" : ""}`} onClick={props.onClick}>
      <span className="nav-icon" aria-hidden>{props.icon}</span>
      <span className="nav-label">{props.label}</span>
      {props.badge && <span className="nav-badge">{props.badge}</span>}
      {props.dot && <span className={`nav-dot ${props.dot}`} title={{ ok: "On", bad: "Problem", off: "Off" }[props.dot]} />}
    </button>
  );
}

function ConnectionBadge({ conn }: { conn: Conn }) {
  if (conn.kind === "ok")
    return (
      <div className="conn ok">
        <span className="dot" /> {conn.info.local ? "This server" : conn.info.host} · Docker {conn.info.dockerVersion}
      </div>
    );
  if (conn.kind === "error")
    return (
      <div className="conn error">
        <span className="dot" /> Disconnected
      </div>
    );
  return (
    <div className="conn">
      <span className="dot" /> Connecting…
    </div>
  );
}

/** Sum a service's containers; CPU is shown as a share of the whole server. */
function usageFor(s: Service, stats: Stats | null) {
  if (!stats || s.state !== "running") return undefined;
  const mine = stats.containers.filter((c) => s.containers.includes(c.name));
  if (mine.length === 0) return undefined;
  const cores = stats.host.cpuCores || 1;
  return {
    cpuPercent: mine.reduce((t, c) => t + c.cpuPercent, 0) / cores,
    memUsed: mine.reduce((t, c) => t + c.memUsed, 0),
  };
}

export function labelFor(j: Job) {
  return { start: "Start", stop: "Stop", restart: "Restart", update: "Update", backup: "Backup", restore: "Restore" }[j];
}
