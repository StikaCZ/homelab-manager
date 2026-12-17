#!/usr/bin/env python3
# homelab-manager status page 2
"""Installed by Homelab Manager: builds the public status page (every 2 minutes).

Writes site/status.json (everything shown) and site/index.html (the page, which
reads status.json and refreshes itself). For Minecraft it also collects: lag
(TPS), in-game day/time, recent deaths with where they happened (death messages
from the server log + each player's LastDeathLocation from their player file),
a playtime leaderboard, the richest players (EconomyCraft) and, if allowed,
where online players are. The map tiles come from squaremap (mounted at /map)."""
import glob, gzip, html, json, os, re, socket, struct, subprocess, time

D = "/opt/homelab/status"
cfg = json.load(open(D + "/config.json"))
EV = "/opt/homelab/players/events.tsv"
MC = "/opt/homelab/minecraft/data"
SHOW_NAMES = bool(cfg.get("showNames"))
NOW = time.time()


def ansi(s):
    return re.sub(r"\x1b\[[0-9;?]*[A-Za-z]", "", s).strip()


def iso_to_unix(s):
    try:
        return time.mktime(time.strptime(s[:19], "%Y-%m-%dT%H:%M:%S"))
    except ValueError:
        return 0


# ---------------------------------------------------------------- player events (joins/leaves)
def events(server):
    out = []
    try:
        for line in open(EV):
            f = line.rstrip("\n").split("\t")
            if len(f) >= 4 and f[1] == server:
                out.append((f[0], f[2], ansi(f[3])))
    except FileNotFoundError:
        return None
    return out


def online_players(evs):
    names = []
    for _, kind, name in evs:
        if kind in ("restart", "stop"):
            names = []
        elif kind == "join" and name not in names:
            names.append(name)
        elif kind == "leave" and name in names:
            names.remove(name)
    return names


def playtime(evs, days=7):
    """Hours played per player in the last `days` days."""
    since = NOW - days * 86400
    start, total = {}, {}
    for t, kind, name in evs:
        ts = iso_to_unix(t)
        if kind == "join":
            start[name] = ts
        elif kind in ("leave",) and name in start:
            a = max(start.pop(name), since)
            if ts > a:
                total[name] = total.get(name, 0) + ts - a
        elif kind in ("restart", "stop"):
            for n, a in list(start.items()):
                a = max(a, since)
                if ts > a:
                    total[n] = total.get(n, 0) + ts - a
            start = {}
    for n, a in start.items():   # still online
        a = max(a, since)
        total[n] = total.get(n, 0) + NOW - a
    return sorted(((n, round(s / 3600, 1)) for n, s in total.items() if s > 60), key=lambda x: -x[1])[:10]


# ---------------------------------------------------------------- Minecraft: RCON
def rcon(cmds):
    props = {}
    try:
        for line in open(MC + "/server.properties"):
            if "=" in line and not line.startswith("#"):
                k, v = line.rstrip("\n").split("=", 1)
                props[k] = v
        if props.get("enable-rcon") != "true":
            return None, props
        s = socket.create_connection(("127.0.0.1", int(props.get("rcon.port", "25575"))), 5)
        s.settimeout(10)

        def send(i, t, body):
            b = body.encode() + b"\0\0"
            s.sendall(struct.pack("<iii", len(b) + 8, i, t) + b)

        def read(n):
            d = b""
            while len(d) < n:
                part = s.recv(n - len(d))
                if not part:
                    raise OSError("closed")
                d += part
            return d

        def recv():
            n = struct.unpack("<i", read(4))[0]
            d = read(n)
            return struct.unpack("<ii", d[:8])[0], re.sub("§.", "", d[8:-2].decode("utf-8", "replace"))

        send(1, 3, props.get("rcon.password", ""))
        if recv()[0] == -1:
            return None, props
        out = []
        for c in cmds:
            send(2, 2, c)
            out.append(recv()[1])
        s.close()
        return out, props
    except (OSError, ValueError, struct.error):
        return None, props


# ---------------------------------------------------------------- Minecraft: NBT (player files)
def nbt(path):
    d = gzip.open(path).read()
    pos = [0]

    def rd(n):
        b = d[pos[0]:pos[0] + n]
        pos[0] += n
        return b

    def name():
        return rd(struct.unpack(">H", rd(2))[0]).decode("utf-8", "replace")

    def payload(t):
        if t == 1: return struct.unpack(">b", rd(1))[0]
        if t == 2: return struct.unpack(">h", rd(2))[0]
        if t == 3: return struct.unpack(">i", rd(4))[0]
        if t == 4: return struct.unpack(">q", rd(8))[0]
        if t == 5: return struct.unpack(">f", rd(4))[0]
        if t == 6: return struct.unpack(">d", rd(8))[0]
        if t == 7: return rd(struct.unpack(">i", rd(4))[0])
        if t == 8: return name()
        if t == 9:
            et, n = rd(1)[0], struct.unpack(">i", rd(4))[0]
            return [payload(et) for _ in range(n)]
        if t == 10:
            out = {}
            while True:
                tt = rd(1)[0]
                if tt == 0:
                    return out
                k = name()
                out[k] = payload(tt)
        if t == 11:
            n = struct.unpack(">i", rd(4))[0]
            return list(struct.unpack(">%di" % n, rd(4 * n)))
        if t == 12:
            n = struct.unpack(">i", rd(4))[0]
            return list(struct.unpack(">%dq" % n, rd(8 * n)))
        raise ValueError(t)

    t = rd(1)[0]
    name()
    return payload(t)


def usercache():
    try:
        return {u["uuid"]: u["name"] for u in json.load(open(MC + "/usercache.json"))}
    except (OSError, ValueError):
        return {}


DEATH = re.compile(
    r"^(\w{1,16}) (was (slain|shot|killed|blown up|fireballed|pummeled|squashed|squished|pricked|poked|impaled|skewered|stung|struck by lightning|roasted|obliterated|doomed|frozen|burnt|burned)|"
    r"drowned|died|fell|hit the ground|blew up|burned to death|went up in flames|went off with a bang|walked into|tried to swim in lava|"
    r"starved|suffocated|froze|experienced kinetic energy|withered away|discovered the floor was lava|didn't want to live|left the confines|"
    r"was squashed|was killed|was slain)"
)


def mc_log(days=8):
    """[(unix time, message)] from the Minecraft server logs of the last `days` days, oldest first.
    Newer servers write chat as "System chat: <message>"; that prefix is removed."""
    since = NOW - days * 86400
    files = [f for f in glob.glob(MC + "/logs/*.log.gz") if os.path.getmtime(f) >= since]
    files = sorted(files, key=os.path.getmtime) + [MC + "/logs/latest.log"]
    out = []
    for f in files:
        try:
            fh = gzip.open(f, "rt", errors="replace") if f.endswith(".gz") else open(f, errors="replace")
            with fh:
                for line in fh:
                    if "MinecraftServer/]: " not in line:
                        continue
                    msg = line.split("MinecraftServer/]: ", 1)[1].strip()
                    if msg.startswith("System chat: "):
                        msg = msg[len("System chat: "):]
                    t = re.match(r"\[(\d\d\w{3}\d{4} \d\d:\d\d:\d\d)", line)
                    ts = time.mktime(time.strptime(t.group(1), "%d%b%Y %H:%M:%S")) if t else os.path.getmtime(f)
                    out.append((ts, msg))
        except (OSError, ValueError, EOFError):
            continue
    return out


def mc_events(lines):
    """Joins, leaves and server stops from the log, in the same shape as events.tsv."""
    out = []
    for ts, msg in lines:
        iso = time.strftime("%Y-%m-%dT%H:%M:%S", time.localtime(ts))
        m = re.match(r"^(\w{1,16}) (joined|left) the game$", msg)
        if m:
            out.append((iso, "join" if m.group(2) == "joined" else "leave", m.group(1)))
        elif msg.startswith("Stopping server") or msg.startswith("Starting minecraft server"):
            out.append((iso, "stop", ""))
    return out


def death_messages(lines, names):
    """[(unix time, name, message)], newest last."""
    out = []
    for ts, msg in lines:
        m = DEATH.match(msg)
        if m and m.group(1) in names:
            out.append((ts, m.group(1), msg))
    return out


def minecraft_info():
    info = {}
    names_by_uuid = usercache()
    names = set(names_by_uuid.values())
    level = "world"
    try:
        for line in open(MC + "/server.properties"):
            if line.startswith("level-name="):
                level = line.split("=", 1)[1].strip()
    except OSError:
        pass

    replies, props = rcon(["neoforge tps", "time query day", "time query gametime", "list", "worldborder get"])
    info["difficulty"] = props.get("difficulty", "")
    info["maxPlayers"] = int(props.get("max-players", "0") or 0)
    info["world"] = level
    if replies:
        t = re.search(r"Overall: ([\d.]+) TPS", replies[0])
        info["tps"] = float(t.group(1)) if t else None
        # Older servers: "The time is 123" (day count, then time of day). 26.x: "Timeline minecraft:day
        # is at N tick(s)" (time within the day) and "The game time is N" (total ticks).
        d = re.search(r"(\d+)", replies[1])
        g = re.search(r"(\d+)", replies[2])
        if "Timeline" in replies[1]:
            info["day"] = int(g.group(1)) // 24000 + 1 if g else None
            ticks = int(d.group(1)) % 24000 if d else None
        else:
            info["day"] = int(d.group(1)) if d else None
            ticks = int(g.group(1)) % 24000 if g else None
        if ticks is not None:
            hours = (ticks / 1000 + 6) % 24
            info["clock"] = "%02d:%02d" % (int(hours), int((hours % 1) * 60))
            info["night"] = 13000 <= ticks <= 23000
        b = re.search(r"currently ([\d.]+)", replies[4])
        if b and float(b.group(1)) < 59000000:
            info["border"] = int(float(b.group(1)))
    try:
        jars = [f for f in os.listdir(MC + "/mods") if f.endswith(".jar")]
        info["mods"] = len(jars)
    except OSError:
        pass
    try:
        neo = re.search(r"neoforge/([\d.]+)/unix_args", open("/opt/homelab/minecraft/compose.yaml").read())
        if neo:
            p = neo.group(1).split(".")
            info["version"] = ("1.%s.%s" % (p[0], p[1]) if p[1] != "0" else "1." + p[0]) if int(p[0]) < 26 else ".".join(p[:3] if p[2] != "0" else p[:2])
    except (OSError, ValueError, IndexError):
        pass

    # Deaths: messages from the log, places from each player's file (their last death).
    places = {}
    for f in glob.glob(MC + "/" + level + "/players/data/*.dat") + glob.glob(MC + "/" + level + "/playerdata/*.dat"):
        uuid = os.path.basename(f)[:-4]
        try:
            ld = nbt(f).get("LastDeathLocation")
        except Exception:
            continue
        if ld and ld.get("pos") and len(ld["pos"]) == 3:
            places[names_by_uuid.get(uuid, uuid[:8])] = {"dim": ld.get("dimension", "minecraft:overworld"), "x": ld["pos"][0], "y": ld["pos"][1], "z": ld["pos"][2]}
    msgs = death_messages(MC_LOG, names)
    deaths, seen_last = [], set()
    for ts, name, msg in reversed(msgs):
        d = {"time": int(ts), "name": name, "message": msg}
        if name not in seen_last and name in places:   # the newest death of each player is where their file says
            d.update(places[name])
            seen_last.add(name)
        deaths.append(d)
        if len(deaths) >= 25:
            break
    info["deaths"] = deaths

    # Richest players (EconomyCraft).
    try:
        bal = json.load(open(MC + "/config/economycraft/data/balances.json"))
        sym = json.load(open(MC + "/config/economycraft/config.json")).get("display", {}).get("currency_symbol", "$")
        top = sorted(((names_by_uuid.get(u, u[:8]), int(v)) for u, v in bal.items()), key=lambda x: -x[1])[:8]
        if any(os.path.basename(j).lower().startswith("economycraft") for j in glob.glob(MC + "/mods/*.jar")):
            info["richest"] = [{"name": n, "balance": b} for n, b in top]
            info["currency"] = sym
    except (OSError, ValueError, AttributeError):
        pass

    # Spawn (for the map) and, if allowed, where online players are (from squaremap).
    try:
        s = json.load(open(MC + "/squaremap/web/tiles/minecraft_overworld/settings.json"))
        info["map"] = {"spawn": s.get("spawn", {"x": 0, "z": 0}), "zoom": s.get("zoom", {"max": 3, "def": 1, "extra": 2})}
    except (OSError, ValueError):
        pass
    if cfg.get("livePlayers") and "map" in info:
        try:
            pl = json.load(open(MC + "/squaremap/web/tiles/players.json")).get("players", [])
            info["positions"] = [{"name": p["name"], "x": p["x"], "z": p["z"]} for p in pl if p.get("world") == "minecraft_overworld"]
        except (OSError, ValueError, KeyError):
            pass
    return info


# ---------------------------------------------------------------- build
servers = []
MC_LOG = []
for s in cfg.get("servers", []):
    p = subprocess.run(["docker", "inspect", "-f", "{{.State.Running}} {{.State.StartedAt}}", s["id"]], capture_output=True, text=True)
    parts = p.stdout.split()
    up = bool(parts) and parts[0] == "true"
    evs = events(s["id"])
    if s["id"] == "minecraft":
        # The player tracker doesn't log Minecraft joins; the server log has them.
        MC_LOG = mc_log()
        if not any(k == "join" for _, k, _ in (evs or [])):
            evs = mc_events(MC_LOG)
    players = online_players(evs) if (up and evs is not None) else ([] if evs is not None else None)
    item = {"id": s["id"], "name": s["name"], "online": up, "players": None if players is None else len(players),
            "address": s.get("address", ""), "how": s.get("how", ""),
            "since": int(iso_to_unix(parts[1])) if up and len(parts) > 1 else None}
    if SHOW_NAMES and players:
        item["playerNames"] = players
    if evs is not None:
        recent = [(t, k, n) for t, k, n in evs if k in ("join", "leave")][-10:]
        item["recent"] = [{"time": int(iso_to_unix(t)), "kind": k, "name": n if SHOW_NAMES else ""} for t, k, n in reversed(recent)]
        if SHOW_NAMES:
            item["playtime"] = [{"name": n, "hours": h} for n, h in playtime(evs)]
    if s["id"] == "minecraft" and up:
        try:
            mc = minecraft_info()
            if not SHOW_NAMES:
                known = sorted({n for _, _, n in (evs or []) if n} | {d.get("name", "") for d in mc.get("deaths", []) if d.get("name")}, key=len, reverse=True)
                for d in mc.get("deaths", []):
                    msg = re.sub(r"^\w+", "A player", d["message"])
                    for n in known:
                        msg = re.sub(r"\b" + re.escape(n) + r"\b", "a player", msg)
                    d["message"] = msg
                    d["name"] = ""
                    for k in ("x", "y", "z"):
                        d.pop(k, None)
                mc.pop("richest", None)
                mc.pop("positions", None)
            if not cfg.get("showDeaths", False):
                mc.pop("deaths", None)
            if not cfg.get("showMap", False):
                mc.pop("map", None)
            item["minecraft"] = mc
        except Exception as e:  # never let one bad file stop the page
            item["minecraft"] = {"error": str(e)[:100]}
    servers.append(item)

ICONS = {"cube": "\U0001F9CA", "server": "\U0001F5A5", "house": "\U0001F3E0", "game": "\U0001F3AE", "rocket": "\U0001F680", "star": "\u2B50", "fire": "\U0001F525", "leaf": "\U0001F343"}
COLORS = {"blue": "#66c0f4", "green": "#3fb950", "purple": "#a371f7", "orange": "#f0883e", "pink": "#f778ba", "red": "#f85149", "teal": "#39c5cf", "yellow": "#e3b341"}
accent = cfg.get("color") or "blue"
accent = accent if accent.startswith("#") else COLORS.get(accent, "#66c0f4")
status = {"title": cfg.get("title") or "Our game servers", "updated": int(NOW), "message": (cfg.get("message") or "").strip(),
          "icon": ICONS.get(cfg.get("icon") or "", "\U0001F3AE"), "accent": accent, "theme": cfg.get("theme") or "dark",
          "background": cfg.get("background") or "glow", "servers": servers}
os.makedirs(D + "/site", exist_ok=True)
json.dump(status, open(D + "/site/status.json.tmp", "w"))
os.replace(D + "/site/status.json.tmp", D + "/site/status.json")



def write_page(page):
    page = page.replace("{{TITLE}}", html.escape(status["title"])).replace("{{ICON}}", status["icon"])
    open(D + "/site/index.html.tmp", "w").write(page)
    os.replace(D + "/site/index.html.tmp", D + "/site/index.html")

# (the page itself is added below when the app installs this script)
