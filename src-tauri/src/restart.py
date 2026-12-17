#!/usr/bin/env python3
# homelab-manager restart script 1
"""homelab-manager: restart the Minecraft server nicely.
Warns players in chat, counting down, then saves the world and restarts.
If everyone leaves it restarts straight away. SIGUSR1 cancels the countdown.
Arguments: a JSON file with {"seconds": 300, "reason": "..."}.
Progress goes to /opt/homelab/restart.json (the app reads it)."""
import datetime, json, os, signal, socket, struct, subprocess, sys, time

DIR = "/opt/homelab/minecraft"
PROPS = DIR + "/data/server.properties"
STATE = "/opt/homelab/restart.json"
PID = "/opt/homelab/restart.pid"

args = json.load(open(sys.argv[1]))
seconds = max(0, min(int(args.get("seconds", 0)), 1800))
reason = str(args.get("reason", ""))[:80].replace("\n", " ")
at = int(time.time()) + seconds
cancelled = False


def log(msg):
    print(datetime.datetime.now().astimezone().isoformat(timespec="seconds"), msg, flush=True)


def state(stage, note=None):
    with open(STATE + ".tmp", "w") as f:
        json.dump({"stage": stage, "at": at, "note": note}, f)
    os.replace(STATE + ".tmp", STATE)


def on_cancel(*_):
    global cancelled
    cancelled = True


signal.signal(signal.SIGUSR1, on_cancel)
open(PID, "w").write(str(os.getpid()))


def rcon(cmds):
    """Run commands over RCON; returns the replies, or None if the server isn't answering."""
    try:
        props = {}
        for line in open(PROPS):
            if "=" in line and not line.startswith("#"):
                k, v = line.rstrip("\n").split("=", 1)
                props[k] = v
        if props.get("enable-rcon") != "true":
            return None
        s = socket.create_connection(("127.0.0.1", int(props.get("rcon.port", "25575"))), 10)
        s.settimeout(60)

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
            i, _ = struct.unpack("<ii", d[:8])
            return i, d[8:-2].decode("utf-8", "replace")

        send(1, 3, props.get("rcon.password", ""))
        if recv()[0] == -1:
            return None
        out = []
        for n, c in enumerate(cmds):
            send(10 + n, 2, c)
            out.append(recv()[1])
        s.close()
        return out
    except (OSError, ValueError, struct.error):
        return None


def players():
    r = rcon(["list"])
    if not r or "There are " not in r[0]:
        return None
    try:
        return int(r[0].split("There are ")[1].split(" ")[0])
    except ValueError:
        return None


def say(text):
    rcon(["say " + text])


def when(left):
    if left >= 60:
        m = round(left / 60)
        return "%d minute%s" % (m, "" if m == 1 else "s")
    return "%d second%s" % (left, "" if left == 1 else "s")


suffix = (": " + reason) if reason else "."
log("Restart in %ds%s" % (seconds, suffix))
state("counting")
warn_at = {1800, 1200, 900, 600, 300, 180, 120, 60, 30, 10, 5, 4, 3, 2, 1}
if seconds > 0:
    say("The server restarts in %s%s" % (when(seconds), suffix))
warned = {seconds}
while not cancelled:
    left = at - int(time.time())
    if left <= 0:
        break
    for w in sorted(warn_at, reverse=True):
        if left <= w and w not in warned and w < seconds:
            warned.add(w)
            say("The server restarts in %s." % when(w))
            break
    # Nobody left to warn: no need to wait.
    if left > 5 and int(time.time()) % 10 == 0 and players() == 0:
        log("Everyone left; restarting now")
        break
    time.sleep(1)

if cancelled:
    say("The restart is cancelled. Carry on!")
    log("Cancelled")
    state("cancelled")
    sys.exit(0)

state("saving")
say("Restarting now. Back in a minute or two!")
log("Saving the world")
# Chunky keeps asking for new land, which stops the final save from ever finishing:
# pause it (the background job carries on after the restart).
open("/opt/homelab/chunky-hold", "w").write("restart\n")
rcon(["chunky pause"])
rcon(["save-all flush"])
time.sleep(3)
state("restarting")
log("Restarting")
# Everything is saved above, so 90 seconds is plenty (instead of the 5-minute stop time).
r = subprocess.run(["docker", "compose", "restart", "-t", "90"], cwd=DIR, capture_output=True, text=True)
if r.returncode != 0:
    log("Restart failed: " + (r.stderr or r.stdout).strip()[-300:])
    state("failed", (r.stderr or r.stdout).strip()[-300:])
    sys.exit(1)
log("Restarted")
state("done")
