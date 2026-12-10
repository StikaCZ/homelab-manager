#!/usr/bin/env python3
"""homelab-manager: keep Chunky (Minecraft world pre-generation) going only while
nobody is playing. Runs every minute from cron while "Pause while people play" is on.

/opt/homelab/chunky-auto.want says "on" after you start or continue Chunky in the
app, and "off" after you pause or cancel it there (or when the job is finished)."""
import glob, re, socket, struct, subprocess, sys

DATA = "/opt/homelab/minecraft/data"
WANT = "/opt/homelab/chunky-auto.want"

try:
    if open(WANT).read().strip() != "on":
        sys.exit(0)
except OSError:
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


def recv():
    hdr = b""
    while len(hdr) < 4:
        hdr += s.recv(4 - len(hdr))
    n = struct.unpack("<i", hdr)[0]
    d = b""
    while len(d) < n:
        d += s.recv(n - len(d))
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
active = "Task running" in cmd("chunky progress")


def unfinished():
    for f in glob.glob(DATA + "/config/chunky/tasks/**/*.properties", recursive=True):
        try:
            text = open(f).read()
        except OSError:
            continue
        if "complete=true" not in text and "cancelled=true" not in text:
            return True
    return False


if players > 0 and active:
    cmd("chunky pause")
elif players == 0 and not active:
    if unfinished():
        cmd("chunky continue")
    else:
        open(WANT, "w").write("off\n")  # all done
