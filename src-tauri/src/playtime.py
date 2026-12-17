#!/usr/bin/env python3
# homelab-manager playtime script 6
"""homelab-manager: playtime pay for the Minecraft server.
Runs from cron (every 15 minutes by default, see /opt/homelab/playtime-pay.json).
Every online player who has looked around since the last run (not just been moved by water) gets the set amount
through the shop mod (/eco addmoney), and a short message in chat.
Players standing still (AFK) get the smaller AFK amount (or nothing if it's 0).
If the shop mod isn't loaded, it does nothing."""
import fcntl, json, math, os, re, socket, struct, sys, time

signal_timeout = 50
try:
    import signal
    signal.alarm(signal_timeout)
except Exception:
    pass
_lock = open("/tmp/homelab-playtime.lock", "w")
try:
    fcntl.flock(_lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
except OSError:
    sys.exit(0)

CONF = "/opt/homelab/playtime-pay.json"
STATE = "/opt/homelab/playtime-state.json"
LOG = "/opt/homelab/logs/playtime.log"
PROPS = "/opt/homelab/minecraft/data/server.properties"
MIN_MOVE = 3.0  # blocks: less than this since last time counts as AFK


def log(msg):
    try:
        os.makedirs(os.path.dirname(LOG), exist_ok=True)
        with open(LOG, "a") as f:
            f.write(time.strftime("%Y-%m-%dT%H:%M:%S%z") + " " + msg + "\n")
    except OSError:
        pass


try:
    conf = json.load(open(CONF))
except (OSError, ValueError):
    sys.exit(0)
if not conf.get("enabled"):
    sys.exit(0)
amount = int(conf.get("amount", 25))
afk_amount = max(0, int(conf.get("afkAmount", 0)))  # for players who haven't moved (0 = nothing)
minutes = int(conf.get("minutes", 15))
if amount <= 0:
    sys.exit(0)

props = {}
try:
    for line in open(PROPS):
        if "=" in line and not line.startswith("#"):
            k, v = line.rstrip("\n").split("=", 1)
            props[k] = v
    s = socket.create_connection(("127.0.0.1", int(props.get("rcon.port", "25575"))), 10)
    s.settimeout(20)
except (OSError, ValueError):
    sys.exit(0)  # server off or starting


def send(i, t, body):
    b = body.encode() + b"\0\0"
    s.sendall(struct.pack("<iii", len(b) + 8, i, t) + b)


def read(n):
    d = b""
    while len(d) < n:
        part = s.recv(n - len(d))
        if not part:
            sys.exit(0)
        d += part
    return d


def cmd(c):
    send(2, 2, c)
    n = struct.unpack("<i", read(4))[0]
    d = read(n)
    return re.sub("§.", "", d[8:-2].decode("utf-8", "replace"))


send(1, 3, props.get("rcon.password", ""))
n = struct.unpack("<i", read(4))[0]
if struct.unpack("<ii", read(n)[:8])[0] == -1:
    sys.exit(0)

# Nothing to do until the shop mod is loaded (no /eco command yet).
if "Unknown" in cmd("help eco"):
    sys.exit(0)

m = re.search(r"There are \d+ of a max of \d+ players online:(.*)", cmd("list"))
names = [x.strip() for x in (m.group(1) if m else "").split(",") if re.fullmatch(r"[A-Za-z0-9_]{1,16}", x.strip())]

try:
    state = json.load(open(STATE))
except (OSError, ValueError):
    state = {}
now = time.time()
new_state = {}
paid, afk = [], []
for name in names:
    pos = None
    p = re.search(r"\[([-\d.eE]+)d?, ([-\d.eE]+)d?, ([-\d.eE]+)d?\]", cmd("data get entity %s Pos" % name))
    if p:
        pos = [float(p.group(1)), float(p.group(2)), float(p.group(3))]
    rot = None
    r = re.search(r"\[([-\d.eE]+)f?, ([-\d.eE]+)f?\]", cmd("data get entity %s Rotation" % name))
    if r:
        rot = [float(r.group(1)), float(r.group(2))]
    before = state.get(name)
    new_state[name] = {"pos": pos, "rot": rot, "time": now}
    # Paid only if they were here last time too (a full period online) and have moved since.
    if not before or not pos or not before.get("pos") or now - before.get("time", 0) > minutes * 60 * 2:
        continue
    # AFK pools and minecart loops move people but never turn their camera, so looking
    # around counts as playing (even building in one spot) and moving alone doesn't.
    turned = bool(rot and before.get("rot")) and (
        abs((rot[0] - before["rot"][0] + 180) % 360 - 180) >= 5 or abs(rot[1] - before["rot"][1]) >= 5)
    idle = not turned if (rot and before.get("rot")) else math.dist(pos, before["pos"]) < MIN_MOVE
    pay = afk_amount if idle else amount
    if pay <= 0:
        afk.append(name)
        continue
    reply = cmd("eco addmoney %s %d" % (name, pay))
    if "Unknown" in reply or "Incorrect" in reply:
        log("Shop mod not loaded; nobody paid")
        break
    (afk if idle else paid).append(name)
    note = "while AFK - look around for $%d" % amount if idle else "for playing"
    cmd('tellraw %s {"text":"+$%d %s (every %d minutes)","color":"%s"}' % (name, pay, note, minutes, "gray" if idle else "green"))

# Now and then, a tip about earning and spending money (only with people online).
TIPS = [
    "Tip: get paid for jobs - agree a price in chat, then /pay <player> <amount>.",
    "Tip: post what you want to buy with /orders, and other players can fill it.",
    "Tip: sell gear and rare finds to other players on the auction house: /ah",
    "Tip: you earn money just for playing, every %d minutes (if you're not AFK)." % minutes,
    "Tip: /shop to buy, /sell to sell what you're holding, /daily once a day.",
    "Tip: teleport to a friend with /trigger tpa - they accept, you pay.",
    "Tip: forgot a command? /trigger help lists them all.",
    "Tip: find a rare item once (diamond, netherite ingot, elytra...) to unlock buying it in /trigger rare.",
]
last_tip = state.get("_tip", {}).get("time", 0) if isinstance(state.get("_tip"), dict) else 0
new_state["_tip"] = state.get("_tip", {"time": 0, "n": 0}) if isinstance(state.get("_tip"), dict) else {"time": 0, "n": 0}
if conf.get("tips", True) and names and now - last_tip > 3600:
    i = new_state["_tip"].get("n", 0) % len(TIPS)
    cmd('tellraw @a {"text":"%s","color":"yellow"}' % TIPS[i].replace('"', "'"))
    new_state["_tip"] = {"time": now, "n": i + 1}

json.dump(new_state, open(STATE + ".tmp", "w"))
os.replace(STATE + ".tmp", STATE)
if paid or afk:
    log("Paid $%d to %s%s" % (amount, ", ".join(paid) or "nobody",
        ("; AFK ($%d): %s" % (afk_amount, ", ".join(afk))) if afk else ""))
