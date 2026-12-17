#!/usr/bin/env python3
# homelab-manager chunky script 7
"""homelab-manager: pre-generate the Minecraft world only while nobody is playing.
Runs every minute from cron while "Pause while people play" is on.

1. Chunky (real land): /opt/homelab/chunky-auto.want says "on" after you start or
   continue Chunky in the app, and "off" after you pause or cancel it there (or
   when the job is finished).
2. Distant Horizons (the far-away view): /opt/homelab/dh-pregen.json holds the job
   you started in the app. It runs after Chunky is done, because the two share
   the world generator and Distant Horizons stalls while Chunky works. Distant
   Horizons can't pause, so it's stopped while people play and started again
   afterwards (land it already made is skipped quickly).
3. Distant Horizons also turns every new chunk into far-view data, which takes
   CPU from Chunky. So while a Chunky job has work to do (and nobody is online)
   Distant Horizons is turned down to 1 thread, remembering the old number in
   /opt/homelab/dh-threads-after-chunky; once Chunky is done, the old number is
   put back. Each switch needs one quick Minecraft restart, only while nobody
   is online; Chunky carries on by itself afterwards."""
import datetime, fcntl, glob, json, os, re, signal, socket, struct, subprocess, sys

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
LOG = "/opt/homelab/logs/chunky.log"
AFTER = "/opt/homelab/dh-threads-after-chunky"
DH_CONFIG = DATA + "/config/DistantHorizons.toml"


def log(msg):
    """What it did, for the Logs tab (only changes are written, not every minute)."""
    try:
        os.makedirs(os.path.dirname(LOG), exist_ok=True)
        if os.path.exists(LOG) and os.path.getsize(LOG) > 1_000_000:
            os.replace(LOG, LOG + ".1")
        with open(LOG, "a") as f:
            f.write(datetime.datetime.now().astimezone().isoformat(timespec="seconds") + " " + msg + "\n")
    except OSError:
        pass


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
# Keep running while Distant Horizons' threads still need putting back (after Cancel or turning auto off).
if not want_chunky and not dh and not os.path.exists(AFTER):
    sys.exit(0)

state = subprocess.run(["docker", "inspect", "-f", "{{.State.Running}} {{.State.StartedAt}}", "minecraft"], capture_output=True, text=True).stdout.split()
if not state or state[0] != "true":
    sys.exit(0)

# The app is stopping or restarting the server (it pauses Chunky first): hands off
# until the server has started again, or Chunky would keep the final save from finishing.
HOLD = "/opt/homelab/chunky-hold"
if os.path.exists(HOLD):
    try:
        started = datetime.datetime.fromisoformat(re.sub(r"(\.\d{6})\d+", r"\1", state[1]).replace("Z", "+00:00")).timestamp()
    except (IndexError, ValueError):
        started = 0
    if started <= os.path.getmtime(HOLD):
        sys.exit(0)
    os.remove(HOLD)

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
        log("Chunky paused: %d player%s online" % (players, "" if players == 1 else "s"))
    elif players == 0 and not chunky_active:
        if unfinished():
            cmd("chunky continue")
            chunky_active = True
            log("Chunky carrying on: nobody is online")
        else:
            open(WANT, "w").write("off\n")  # all done
            want_chunky = False
            log("Chunky has finished every job")

# --- Distant Horizons threads: 1 while Chunky works, the old number again afterwards.
def dh_threads():
    try:
        m = re.search(r"(?m)^\s*numberOfThreads\s*=\s*(\d+)", open(DH_CONFIG).read())
        return int(m.group(1)) if m else None
    except OSError:
        return None


def set_dh_threads_and_restart(threads, why):
    text = open(DH_CONFIG).read()
    new = re.sub(r"(?m)^(\s*numberOfThreads\s*=\s*)\d+", lambda m: m.group(1) + str(threads), text)
    with open(DH_CONFIG + ".tmp", "w") as f:
        f.write(new)
    os.replace(DH_CONFIG + ".tmp", DH_CONFIG)
    log("%s: Distant Horizons set to %d thread%s, restarting Minecraft" % (why, threads, "" if threads == 1 else "s"))
    cmd("save-all")
    s.close()
    # Detached, so this script's time limit doesn't stop the restart.
    subprocess.Popen(["docker", "compose", "restart"], cwd="/opt/homelab/minecraft", start_new_session=True,
                     stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    sys.exit(0)


if players == 0:
    try:
        # Put DH's threads back once Chunky is done, cancelled, or no longer wanted (a paused job counts as done
        # unless auto-pause is going to continue it).
        if os.path.exists(AFTER) and not chunky_active and not (want_chunky and unfinished()):
            old = max(1, min(8, int(open(AFTER).read().strip() or "2")))
            os.remove(AFTER)
            if dh_threads() not in (None, old):
                set_dh_threads_and_restart(old, "Chunky finished")
        elif want_chunky and (chunky_active or unfinished()) and not os.path.exists(AFTER):
            now = dh_threads()
            if now is not None and now > 1:
                open(AFTER, "w").write("%d\n" % now)
                set_dh_threads_and_restart(1, "Chunky has work to do")
    except (OSError, ValueError) as e:
        log("Couldn't change Distant Horizons' threads: %s" % e)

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
        log("Distant Horizons far view finished")
    elif players > 0 or chunky_busy:
        if running:
            cmd("dh pregen stop")
            log("Distant Horizons stopped: " + ("people are playing" if players > 0 else "waiting for Chunky"))
        dh["stopped"] = True
    elif not running:
        cmd("dh pregen start %s %d %d %d" % (dh["dimension"], dh["x"], dh["z"], dh["radius"]))
        dh["stopped"] = False
        log("Distant Horizons far view started (%s, %d chunks out)" % (dh["dimension"], dh["radius"]))
        dh.pop("done", None)
        dh.pop("total", None)
    save_dh(dh)
