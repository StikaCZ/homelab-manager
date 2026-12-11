#!/usr/bin/env python3
# homelab-manager chunky script 3
"""homelab-manager: pre-generate the Minecraft world only while nobody is playing.
Runs every minute from cron while "Pause while people play" is on.

1. Chunky (real land): /opt/homelab/chunky-auto.want says "on" after you start or
   continue Chunky in the app, and "off" after you pause or cancel it there (or
   when the job is finished).
2. Distant Horizons (the far-away view): /opt/homelab/dh-pregen.json holds the job
   you started in the app. It runs after Chunky is done, because the two share
   the world generator and Distant Horizons stalls while Chunky works. Distant
   Horizons can't pause, so it's stopped while people play and started again
   afterwards (land it already made is skipped quickly)."""
import fcntl, glob, json, os, re, signal, socket, struct, subprocess, sys

# Never run long, and never two at once (it runs every minute).
signal.alarm(50)
_lock = open("/tmp/homelab-chunky.lock", "w")
try:
    fcntl.flock(_lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
except OSError:
    sys.exit(0)

DATA = "/opt/homelab/minecraft/data"
WANT = "/opt/homelab/chunky-auto.want"
DH = "/opt/homelab/dh-pregen.json"


def read_want():
    try:
        return open(WANT).read().strip() == "on"
    except OSError:
        return False


def read_dh():
    try:
        job = json.load(open(DH))
        return job if job.get("want") else None
    except (OSError, ValueError):
        return None


def save_dh(job):
    with open(DH + ".tmp", "w") as f:
        json.dump(job, f)
    os.replace(DH + ".tmp", DH)


want_chunky = read_want()
dh = read_dh()
if not want_chunky and not dh:
    sys.exit(0)

state = subprocess.run(["docker", "inspect", "-f", "{{.State.Running}}", "minecraft"], capture_output=True, text=True).stdout
if state.strip() != "true":
    sys.exit(0)

props = {}
for line in open(DATA + "/server.properties"):
    if "=" in line and not line.startswith("#"):
        k, v = line.rstrip("\n").split("=", 1)
        props[k] = v
if props.get("enable-rcon") != "true":
    sys.exit(0)

try:
    s = socket.create_connection(("127.0.0.1", int(props.get("rcon.port", "25575"))), 10)
except OSError:
    sys.exit(0)  # still starting


def send(i, t, body):
    b = body.encode() + b"\0\0"
    s.sendall(struct.pack("<iii", len(b) + 8, i, t) + b)


def read(n):
    d = b""
    while len(d) < n:
        part = s.recv(n - len(d))
        if not part:  # the server closed the connection (restarting)
            sys.exit(0)
        d += part
    return d


def recv():
    n = struct.unpack("<i", read(4))[0]
    d = read(n)
    i, _ = struct.unpack("<ii", d[:8])
    return i, re.sub("§.", "", d[8:-2].decode("utf-8", "replace"))


def cmd(c):
    send(2, 2, c)
    return recv()[1]


send(1, 3, props.get("rcon.password", ""))
if recv()[0] == -1:
    sys.exit(0)

m = re.search(r"There are (\d+)", cmd("list"))
if not m:
    sys.exit(0)
players = int(m.group(1))
chunky_active = "Task running" in cmd("chunky progress")


def unfinished():
    for f in glob.glob(DATA + "/config/chunky/tasks/**/*.properties", recursive=True):
        try:
            text = open(f).read()
        except OSError:
            continue
        if "complete=true" not in text and "cancelled=true" not in text:
            return True
    return False


# --- 1. Chunky
if want_chunky:
    if players > 0 and chunky_active:
        cmd("chunky pause")
        chunky_active = False
    elif players == 0 and not chunky_active:
        if unfinished():
            cmd("chunky continue")
            chunky_active = True
        else:
            open(WANT, "w").write("off\n")  # all done
            want_chunky = False

# --- 2. Distant Horizons, once Chunky is done
if dh:
    status = cmd("dh pregen status")
    running = "Generated radius" in status
    p = re.search(r"Generated radius: ([\d.]+) / ([\d.]+)", status)
    if p:
        dh["done"], dh["total"] = float(p.group(1)), float(p.group(2))
    # It stops by itself when done; the last progress seen (up to a minute old) is then near the end.
    ran_out = not running and not dh.get("stopped") and dh.get("total") and dh.get("done", 0) >= dh["total"] * 0.97
    chunky_busy = chunky_active or (want_chunky and unfinished())
    if "complete" in status.lower() or ran_out:
        dh["want"] = False
        dh["finished"] = True
    elif players > 0 or chunky_busy:
        if running:
            cmd("dh pregen stop")
        dh["stopped"] = True
    elif not running:
        cmd("dh pregen start %s %d %d %d" % (dh["dimension"], dh["x"], dh["z"], dh["radius"]))
        dh["stopped"] = False
        dh.pop("done", None)
        dh.pop("total", None)
    save_dh(dh)
