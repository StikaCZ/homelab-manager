#!/usr/bin/env python3
"""bss-ctl: the Bee Swarm virtual desktop on this server (deployed by Homelab Manager).

Roblox (Sober) and a macro app (a Flatpak, Revolution Macro by default) run on a
headless X desktop (:1, the bss-desktop / bss-openbox user units). This script is
the only thing the app runs here: it starts and stops them, installs macro apps,
edits Revolution's settings, sets the screen size and schedule, and sends clicks
and key presses to the desktop.

Usage: bss-ctl <command>   (arguments, when any, as a JSON object on stdin)
Prints JSON on success; a plain message on stderr and exit 1 on failure.
"""
BSS_CTL_VERSION = 2

import ctypes
import ctypes.util
import glob
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
import urllib.request

HOME = os.path.expanduser("~")
os.environ.setdefault("XDG_RUNTIME_DIR", f"/run/user/{os.getuid()}")
os.environ["DISPLAY"] = ":1"

CFG_DIR = f"{HOME}/.config/bss"
CFG = f"{CFG_DIR}/config.json"
STATE = f"{CFG_DIR}/state.json"   # {"macroing": bool}: was the macro running (for resuming after a restart)
UNITS = f"{HOME}/.config/systemd/user"
BIN = f"{HOME}/.local/bin"
SOBER = "org.vinegarhq.Sober"
REV = "com.revolutionmacro.RevolutionMacro"
REV_SETTINGS = f"{HOME}/.config/RevolutionMacro/settings.yaml"
REV_LOGS = f"{HOME}/.var/app/{REV}/.local/state/RevolutionMacro/logs"
MACRO_UNIT = "bss-revolution"  # the macro slot (named after the first macro it ran)
MACRO_OUT = "/tmp/rev.out"      # stdout/stderr of whichever macro runs
RESOLUTIONS = ["1366x768", "1600x900", "1920x1080"]
DEFAULTS = {"activeMacro": REV, "resolution": "1366x768", "autostart": False, "autoMacro": False, "resume": True,
            "restartHours": 0, "runFrom": "", "runUntil": ""}


class Fail(Exception):
    pass


def sh(args, **kw):
    return subprocess.run(args, capture_output=True, text=True, **kw)


def sctl(*a):
    return sh(["systemctl", "--user", *a])


def active(unit):
    return sctl("is-active", "-q", unit).returncode == 0


def roblox_running():
    """Roblox is open: our unit, or a copy the macro launched itself (when it rejoins
    the game it closes Roblox and opens it again outside our unit)."""
    if active("bss-sober"):
        return True
    return SOBER in sh(["flatpak", "ps", "--columns=application"]).stdout.split()


def write_atomic(path, text, mode=0o644):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    fd, tmp = tempfile.mkstemp(dir=os.path.dirname(path), prefix=".bss-")
    with os.fdopen(fd, "w") as f:
        f.write(text)
    os.chmod(tmp, mode)
    os.replace(tmp, path)


def load_cfg():
    c = dict(DEFAULTS)
    try:
        c.update({k: v for k, v in json.load(open(CFG)).items() if k in DEFAULTS})
    except (OSError, ValueError):
        pass
    return c


def save_cfg(c):
    write_atomic(CFG, json.dumps(c, indent=2) + "\n")


def load_state():
    try:
        return json.load(open(STATE))
    except (OSError, ValueError):
        return {}


def set_macroing(on):
    if load_state().get("macroing") != on:
        write_atomic(STATE, json.dumps({"macroing": on, "at": int(time.time())}) + "\n")


def args():
    data = sys.stdin.read() if not sys.stdin.isatty() else ""
    try:
        a = json.loads(data) if data.strip() else {}
    except ValueError:
        raise Fail("The settings sent weren't valid.")
    if a is None:  # commands without arguments
        a = {}
    if not isinstance(a, dict):
        raise Fail("The settings sent weren't valid.")
    return a


# ---------------------------------------------------------------- windows and input

def windows():
    """Top-level windows on :1 as {title: id} (tiny helper windows left out)."""
    found = {}
    for line in sh(["xwininfo", "-root", "-tree"]).stdout.splitlines():
        m = re.match(r'\s+(0x[0-9a-f]+) "([^"]+)": .*?\s(\d+)x(\d+)[+-]', line)
        if m and int(m.group(3)) > 50 and m.group(2) not in found:
            found[m.group(2)] = int(m.group(1), 16)
    return found


def geometry(wid):
    """(x, y, width, height) of a window on the screen."""
    out = sh(["xwininfo", "-id", str(wid)]).stdout
    v = {k: int(n) for k, n in re.findall(r"(Absolute upper-left [XY]|Width|Height):\s+(-?\d+)", out)}
    return v.get("Absolute upper-left X", 0), v.get("Absolute upper-left Y", 0), v.get("Width", 0), v.get("Height", 0)


class X:
    """Just enough Xlib + XTest to click, type and raise windows."""

    def __init__(self):
        self.x = ctypes.cdll.LoadLibrary(ctypes.util.find_library("X11") or "libX11.so.6")
        self.t = ctypes.cdll.LoadLibrary("libXtst.so.6")
        self.x.XOpenDisplay.restype = ctypes.c_void_p
        self.x.XDefaultRootWindow.restype = ctypes.c_ulong
        self.x.XDefaultRootWindow.argtypes = [ctypes.c_void_p]
        self.x.XInternAtom.restype = ctypes.c_ulong
        self.x.XInternAtom.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_int]
        self.x.XStringToKeysym.restype = ctypes.c_ulong
        self.x.XStringToKeysym.argtypes = [ctypes.c_char_p]
        self.x.XKeysymToKeycode.argtypes = [ctypes.c_void_p, ctypes.c_ulong]
        self.x.XKeysymToKeycode.restype = ctypes.c_ubyte
        self.x.XkbKeycodeToKeysym.argtypes = [ctypes.c_void_p, ctypes.c_ubyte, ctypes.c_int, ctypes.c_int]
        self.x.XkbKeycodeToKeysym.restype = ctypes.c_ulong
        self.x.XFlush.argtypes = [ctypes.c_void_p]
        self.x.XSendEvent.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.c_int, ctypes.c_long, ctypes.c_void_p]
        for f in ("XTestFakeMotionEvent", "XTestFakeButtonEvent", "XTestFakeKeyEvent"):
            getattr(self.t, f).argtypes = None
        self.d = self.x.XOpenDisplay(None)
        if not self.d:
            raise Fail("The virtual screen isn't running.")
        self.dp = ctypes.c_void_p(self.d)

    def flush(self, pause=0.03):
        self.x.XFlush(self.d)
        time.sleep(pause)

    def move(self, x, y):
        self.t.XTestFakeMotionEvent(self.dp, -1, int(x), int(y), 0)
        self.flush()

    def button(self, b, times=1):
        for _ in range(times):
            self.t.XTestFakeButtonEvent(self.dp, b, 1, 0)
            self.flush(0.04)
            self.t.XTestFakeButtonEvent(self.dp, b, 0, 0)
            self.flush(0.06)

    def keycode(self, keysym):
        return self.x.XKeysymToKeycode(self.d, keysym)

    def press(self, codes):
        for c in codes:
            self.t.XTestFakeKeyEvent(self.dp, c, 1, 0)
        for c in reversed(codes):
            self.t.XTestFakeKeyEvent(self.dp, c, 0, 0)
        self.flush()

    def combo(self, name):
        mods = {"ctrl": "Control_L", "shift": "Shift_L", "alt": "Alt_L", "super": "Super_L"}
        parts = name.split("+")
        codes = []
        for p in parts[:-1]:
            if p.lower() not in mods:
                raise Fail(f"Unknown key '{p}'.")
            codes.append(self.keycode(self.x.XStringToKeysym(mods[p.lower()].encode())))
        ks = self.x.XStringToKeysym(parts[-1].encode())
        if not ks or not self.keycode(ks):
            raise Fail(f"Unknown key '{parts[-1]}'.")
        self.press(codes + [self.keycode(ks)])

    def text(self, s):
        shift = self.keycode(self.x.XStringToKeysym(b"Shift_L"))
        for ch in s:
            o = ord(ch)
            ks = 0xFF0D if ch == "\n" else o if 0x20 <= o <= 0xFF else 0x01000000 + o
            kc = self.keycode(ks)
            if not kc:
                continue  # not on this keyboard layout
            need_shift = self.x.XkbKeycodeToKeysym(self.d, kc, 0, 0) != ks and self.x.XkbKeycodeToKeysym(self.d, kc, 0, 1) == ks
            self.press([shift, kc] if need_shift else [kc])

    def raise_window(self, wid, above=False):
        class CM(ctypes.Structure):
            _fields_ = [("type", ctypes.c_int), ("serial", ctypes.c_ulong), ("send_event", ctypes.c_int), ("display", ctypes.c_void_p),
                        ("window", ctypes.c_ulong), ("message_type", ctypes.c_ulong), ("format", ctypes.c_int), ("l", ctypes.c_long * 5)]

        class EV(ctypes.Union):
            _fields_ = [("cm", CM), ("pad", ctypes.c_long * 24)]

        root = self.x.XDefaultRootWindow(self.d)

        def send(atom, l0, l1=0, l3=0):
            e = EV()
            e.cm.type, e.cm.send_event, e.cm.display, e.cm.window = 33, 1, self.d, wid
            e.cm.message_type, e.cm.format = self.x.XInternAtom(self.d, atom, 0), 32
            e.cm.l[0], e.cm.l[1], e.cm.l[3] = l0, l1, l3
            self.x.XSendEvent(self.d, root, 0, (1 << 19) | (1 << 20), ctypes.byref(e))

        self._send = send
        send(b"_NET_ACTIVE_WINDOW", 2)
        if above:
            send(b"_NET_WM_STATE", 1, self.x.XInternAtom(self.d, b"_NET_WM_STATE_ABOVE", 0), 2)
        self.flush()


def move_window(wid, x, y):
    """Move a window (its frame's top-left) to x, y, even partly off the screen."""
    xs = X()
    xs.raise_window(wid)  # sets up the message sender; also brings it forward
    # _NET_MOVERESIZE_WINDOW: gravity NorthWest (1) + x and y given (bits 8, 9), source = pager (2).
    class CM(ctypes.Structure):
        _fields_ = [("type", ctypes.c_int), ("serial", ctypes.c_ulong), ("send_event", ctypes.c_int), ("display", ctypes.c_void_p),
                    ("window", ctypes.c_ulong), ("message_type", ctypes.c_ulong), ("format", ctypes.c_int), ("l", ctypes.c_long * 5)]

    class EV(ctypes.Union):
        _fields_ = [("cm", CM), ("pad", ctypes.c_long * 24)]

    e = EV()
    e.cm.type, e.cm.send_event, e.cm.display, e.cm.window = 33, 1, xs.d, wid
    e.cm.message_type, e.cm.format = xs.x.XInternAtom(xs.d, b"_NET_MOVERESIZE_WINDOW", 0), 32
    e.cm.l[0], e.cm.l[1], e.cm.l[2] = 1 | (1 << 8) | (1 << 9) | (2 << 12), x, y
    xs.x.XSendEvent(xs.d, xs.x.XDefaultRootWindow(xs.d), 0, (1 << 19) | (1 << 20), ctypes.byref(e))
    xs.flush(0.3)


def focus_game():
    """Give Roblox the keyboard and pointer. Sober ignores the macro's mouse moves
    until the pointer has entered its window and it has focus; until now that took
    you moving the mouse over it."""
    wid = windows().get("Sober")
    if not wid:
        return False
    x, y, w, h = geometry(wid)
    xs = X()
    xs.raise_window(wid)
    time.sleep(0.5)
    # Into the game (left half, clear of the macro window) and a little wiggle. No
    # click: on Roblox's home screen that could open another game.
    cx, cy = x + w // 3, y + h // 2
    for dx in (0, 40, -40, 20, 0):
        xs.move(cx + dx, cy)
        time.sleep(0.15)
    return wid


def follow_game(secs=300):
    """After Start the macro often closes Roblox and opens it again to join the game:
    focus each new Roblox window as it appears."""
    seen = None
    end = time.time() + secs
    while time.time() < end:
        wid = windows().get("Sober")
        if wid and wid != seen:
            time.sleep(3)
            seen = focus_game() or seen
            park_macro()
        time.sleep(3)


def park_macro():
    """Put Revolution's window half off the right edge of the screen: its Start
    button and status stay visible, and it covers less of the game."""
    wid = windows().get("Revolution Macro")
    if not wid:
        return
    sw, _ = screen_size()
    x, y, w, h = geometry(wid)
    if sw and w:
        move_window(wid, sw - w // 2, y - 22 if y >= 22 else 0)


def screen_size():
    m = re.search(r"dimensions:\s+(\d+)x(\d+)", sh(["xdpyinfo"]).stdout)
    return (int(m.group(1)), int(m.group(2))) if m else (0, 0)


def cmd_input(a):
    kind = a.get("kind")
    x = X()
    w, h = screen_size()
    if kind in ("click", "double", "right", "scroll", "move"):
        px, py = a.get("x"), a.get("y")
        if not all(isinstance(v, (int, float)) for v in (px, py)) or not (0 <= px < w and 0 <= py < h):
            raise Fail("That spot is outside the screen.")
        x.move(px, py)
        if kind == "click":
            x.button(1)
        elif kind == "double":
            x.button(1, 2)
        elif kind == "right":
            x.button(3)
        elif kind == "scroll":
            x.button(4 if a.get("dir") == "up" else 5, max(1, min(10, int(a.get("amount", 3)))))
    elif kind == "key":
        k = str(a.get("key", ""))
        if not re.fullmatch(r"[A-Za-z0-9_+]{1,40}", k):
            raise Fail("Unknown key.")
        x.combo(k)
    elif kind == "text":
        t = str(a.get("text", ""))
        if len(t) > 500:
            raise Fail("That's too much text to type at once.")
        x.text(t)
    else:
        raise Fail("Unknown input.")
    return {}


# ---------------------------------------------------------------- macro apps

def apps():
    r = sh(["flatpak", "list", "--user", "--app", "--columns=application,name,version"])
    out = []
    for line in r.stdout.splitlines():
        f = (line.split("\t") + ["", "", ""])[:3]
        if f[0] and f[0] != SOBER:
            out.append({"id": f[0], "name": f[1] or f[0], "version": f[2]})
    return out


def macro_window(c):
    """The macro's main window title, if we know it."""
    return "Revolution Macro" if c["activeMacro"] == REV else None


def open_roblox():
    """Open Roblox, retrying: right after the server boots Flatpak sometimes refuses
    ("Extension ... GL.default has invalid merge-dirs") and works a few seconds later."""
    for attempt in range(8):
        if roblox_running():
            return True
        sctl("reset-failed", "bss-sober")
        sh(["systemd-run", "--user", "--unit=bss-sober", "--setenv=DISPLAY=:1", "flatpak", "run", SOBER])
        for _ in range(15):
            time.sleep(1)
            if not active("bss-sober"):
                break  # it quit straight away: try again
        else:
            return True
        time.sleep(10)
    print("Roblox wouldn't open.", file=sys.stderr)
    return False


def dismiss_errors():
    """Close the macro's error popups (at boot it can show a harmless 'failed to save
    analytics.yaml'); they sit over its Start button."""
    for _ in range(3):
        wid = windows().get("Error")
        if not wid:
            return
        X().raise_window(wid)
        time.sleep(0.5)
        X().combo("Return")
        time.sleep(1)


def start(c=None, press=False):
    c = c or load_cfg()
    sctl("start", "bss-desktop", "bss-openbox")
    for _ in range(20):
        if os.path.exists(f"{os.environ['XDG_RUNTIME_DIR']}/bss-vnc.sock"):
            break
        time.sleep(0.5)
    open_roblox()
    started = False
    if not active(MACRO_UNIT) and c["activeMacro"] in [x["id"] for x in apps()]:
        sctl("reset-failed", MACRO_UNIT)
        sh(["systemd-run", "--user", f"--unit={MACRO_UNIT}", "--setenv=DISPLAY=:1",
            "-p", f"StandardOutput=file:{MACRO_OUT}", "-p", f"StandardError=file:{MACRO_OUT}",
            "flatpak", "run", c["activeMacro"]])
        started = True
    title = macro_window(c)
    if title:
        for _ in range(90):
            if title in windows():
                break
            time.sleep(1)
        wid = windows().get(title)
        if wid:
            # Bring it forward, but don't pin it on top: while it runs the macro
            # parks its window in a corner, and a window over the game breaks
            # its screen reading (hive claim, menus).
            X().raise_window(wid)
            park_macro()
    if press or (started and c["autoMacro"]):
        press_start(c)
    return {}


def log_size():
    log = last_log()
    return (log, os.path.getsize(log)) if log else (None, 0)


def macroing_now(c=None):
    """The macro is open and has written to its log in the last 3 minutes (it logs
    constantly while it runs, and goes quiet when stopped or paused)."""
    c = c or load_cfg()
    if not (roblox_running() and active(MACRO_UNIT)):
        return False
    log = last_log() if c["activeMacro"] == REV else (MACRO_OUT if os.path.exists(MACRO_OUT) else None)
    return bool(log) and time.time() - os.path.getmtime(log) < 180


def press_start(c):
    """Press the macro's Start button. Its F1 hotkey ignores simulated keys, so click
    the button (bottom-left of Revolution's window), and check that it took."""
    if c["activeMacro"] != REV:
        X().combo("F1")
        return
    for _ in range(120):  # wait until its page has loaded
        if os.path.exists(MACRO_OUT) and "AckPreloadFromUI" in open(MACRO_OUT, errors="replace").read():
            break
        time.sleep(1)
    time.sleep(10)
    for attempt in range(3):
        dismiss_errors()
        if not roblox_running():
            open_roblox()
            time.sleep(20)
        wid = windows().get("Revolution Macro")
        if not wid:
            time.sleep(10)
            continue
        X().raise_window(wid)
        time.sleep(1)
        x, y, w, h = geometry(wid)
        before = log_size()
        xs = X()
        xs.move(x + 45, y + h - 20)
        xs.button(1)
        for _ in range(45):
            time.sleep(2)
            now = log_size()
            if now[0] != before[0] or now[1] - before[1] > 2000:
                set_macroing(True)
                # In the background, so the app's Restart button doesn't wait 5 minutes.
                sctl("stop", "bss-follow")
                sctl("reset-failed", "bss-follow")
                sh(["systemd-run", "--user", "--unit=bss-follow", f"{BIN}/bss-ctl", "follow"])
                return
        time.sleep(5)
    print("Pressed Start but the macro didn't begin; press it yourself.", file=sys.stderr)


def stop(_c=None):
    c = load_cfg()
    set_macroing(False)  # stopped on purpose: don't resume it after a restart
    sctl("stop", MACRO_UNIT, "bss-sober")
    for app in (c["activeMacro"], SOBER):
        sh(["flatpak", "kill", app])
    return {}


def restart():
    was = macroing_now()
    stop()
    time.sleep(3)
    return start(press=was)


def cmd_boot(_a=None):
    """After the server starts: reopen everything and press Start if the macro was
    running when it went down (resume), or just open it (autostart)."""
    c = load_cfg()
    if c["resume"] and load_state().get("macroing"):
        return start(c, press=True)
    if c["autostart"]:
        return start(c)
    return {}


def cmd_heartbeat(_a=None):
    """Every few minutes: remember whether the macro is running. Only a running-but-
    idle macro counts as stopped; everything being closed (a shutdown, a crash) keeps
    the last answer, so a restart can bring it back."""
    if roblox_running() and active(MACRO_UNIT):
        set_macroing(macroing_now())
    return load_state()


def install_bundle(path):
    before = {x["id"] for x in apps()}
    r = sh(["flatpak", "install", "--user", "-y", "--noninteractive", "--bundle", path], timeout=1800)
    if r.returncode != 0:
        msg = (r.stderr or r.stdout).strip().splitlines()
        raise Fail("Flatpak couldn't install that file: " + (msg[-1] if msg else "unknown error"))
    now = apps()
    new = [x for x in now if x["id"] not in before]
    if not new:
        # A reinstall/update of one we already had: name it from flatpak's message.
        m = re.search(r"([A-Za-z0-9_.-]+\.[A-Za-z0-9_.-]+)", r.stdout + r.stderr)
        new = [x for x in now if m and x["id"] == m.group(1)] or now[:1]
    return new[0] if new else {}


def cmd_install_file(a):
    name = os.path.basename(str(a.get("file", "")))
    if not name.endswith(".flatpak"):
        raise Fail("Only .flatpak files can be installed as macro apps.")
    path = str(a.get("path", ""))
    if not path.startswith("/tmp/bss-upload-") or not os.path.isfile(path):
        raise Fail("The uploaded file wasn't found.")
    try:
        return {"app": install_bundle(path)}
    finally:
        os.remove(path)


def cmd_install_url(a):
    url = str(a.get("url", "")).strip()
    if not re.fullmatch(r"https://[^\s]+", url):
        raise Fail("Use an https:// link to a .flatpak file.")
    fd, path = tempfile.mkstemp(suffix=".flatpak", prefix="bss-dl-")
    try:
        req = urllib.request.Request(url, headers={"User-Agent": "homelab-manager"})
        with urllib.request.urlopen(req, timeout=60) as r, os.fdopen(fd, "wb") as f:
            got = 0
            while chunk := r.read(1 << 20):
                got += len(chunk)
                if got > 1 << 30:
                    raise Fail("That file is over 1 GB, too big for a macro app.")
                f.write(chunk)
        return {"app": install_bundle(path)}
    except OSError as e:
        raise Fail(f"Couldn't download that link: {e}")
    finally:
        if os.path.exists(path):
            os.remove(path)


def cmd_remove(a):
    app = str(a.get("id", ""))
    if app not in [x["id"] for x in apps()]:
        raise Fail("That macro app isn't installed.")
    c = load_cfg()
    if c["activeMacro"] == app:
        sctl("stop", MACRO_UNIT)
    r = sh(["flatpak", "uninstall", "--user", "-y", "--noninteractive", app], timeout=600)
    if r.returncode != 0:
        raise Fail("Flatpak couldn't remove it: " + r.stderr.strip()[-200:])
    if c["activeMacro"] == app:
        rest = apps()
        c["activeMacro"] = rest[0]["id"] if rest else REV
        save_cfg(c)
    return {}


def cmd_set_active(a):
    app = str(a.get("id", ""))
    if app not in [x["id"] for x in apps()]:
        raise Fail("That macro app isn't installed.")
    c = load_cfg()
    was = active(MACRO_UNIT)
    if was and c["activeMacro"] != app:
        sctl("stop", MACRO_UNIT)
        sh(["flatpak", "kill", c["activeMacro"]])
    c["activeMacro"] = app
    save_cfg(c)
    if was:
        start(c)
    return {}


# ---------------------------------------------------------------- desktop and schedule

SCHED_SERVICE = """[Unit]
Description=Bee Swarm: %i (Homelab Manager schedule)

[Service]
Type=oneshot
ExecStart=%h/.local/bin/bss-ctl %i
TimeoutStartSec=300
"""

AUTOSTART = """[Unit]
Description=Bee Swarm: open Roblox and the macro after a restart
After=bss-openbox.service
Wants=bss-openbox.service

[Service]
Type=oneshot
ExecStartPre=/bin/sleep 20
ExecStart=%h/.local/bin/bss-ctl boot
TimeoutStartSec=900

[Install]
WantedBy=default.target
"""


def timer(name, body):
    path = f"{UNITS}/{name}.timer"
    if body is None:
        sctl("disable", "--now", f"{name}.timer")
        if os.path.exists(path):
            os.remove(path)
        return
    write_atomic(path, f"[Unit]\nDescription=Bee Swarm schedule ({name})\n\n[Timer]\n{body}\n\n[Install]\nWantedBy=timers.target\n")
    sctl("daemon-reload")
    sctl("enable", f"{name}.timer")
    sctl("restart", f"{name}.timer")


def cmd_config_set(a):
    c = load_cfg()
    old = dict(c)
    if "resolution" in a:
        if a["resolution"] not in RESOLUTIONS:
            raise Fail("Pick one of: " + ", ".join(RESOLUTIONS))
        c["resolution"] = a["resolution"]
    for k in ("autostart", "autoMacro", "resume"):
        if k in a:
            c[k] = bool(a[k])
    if "restartHours" in a:
        h = a["restartHours"]
        if not isinstance(h, int) or not 0 <= h <= 168:
            raise Fail("Restart every 0 (off) to 168 hours.")
        c["restartHours"] = h
    for k in ("runFrom", "runUntil"):
        if k in a:
            v = str(a[k] or "")
            if v and not re.fullmatch(r"([01]\d|2[0-3]):[0-5]\d", v):
                raise Fail("Times look like 08:00 or 23:30.")
            c[k] = v
    if bool(c["runFrom"]) != bool(c["runUntil"]):
        raise Fail("Set both a start and a stop time, or neither.")
    save_cfg(c)

    write_atomic(f"{UNITS}/bss-sched@.service", SCHED_SERVICE)
    # Screen size: rewrite the desktop unit, then bring everything back up.
    if c["resolution"] != old["resolution"] or not geometry_matches(c["resolution"]):
        unit = f"{UNITS}/bss-desktop.service"
        text = open(unit).read()
        write_atomic(unit, re.sub(r"-geometry \d+x\d+", f"-geometry {c['resolution']}", text))
        sctl("daemon-reload")
        was = roblox_running() or active(MACRO_UNIT)
        stop()
        sctl("restart", "bss-desktop", "bss-openbox")
        if was:
            start(c)
    # After a server restart.
    timer("bss-heartbeat", "OnActiveSec=2min\nOnUnitActiveSec=2min\nUnit=bss-sched@heartbeat.service" if c["resume"] else None)
    if c["autostart"] or c["resume"]:
        write_atomic(f"{UNITS}/bss-autostart.service", AUTOSTART)
        sctl("daemon-reload")
        sctl("enable", "bss-autostart.service")
    else:
        sctl("disable", "bss-autostart.service")
    # Every N hours, close and reopen everything (clears Roblox's memory creep).
    timer("bss-restart", f"OnActiveSec={c['restartHours']}h\nOnUnitActiveSec={c['restartHours']}h\nUnit=bss-sched@restart.service" if c["restartHours"] else None)
    # Daily hours.
    if c["runFrom"]:
        timer("bss-run-from", f"OnCalendar=*-*-* {c['runFrom']}:00\nUnit=bss-sched@start.service")
        timer("bss-run-until", f"OnCalendar=*-*-* {c['runUntil']}:00\nUnit=bss-sched@stop.service")
    else:
        timer("bss-run-from", None)
        timer("bss-run-until", None)
    sctl("daemon-reload")
    return {"config": c}


def geometry_matches(res):
    try:
        return f"-geometry {res}" in open(f"{UNITS}/bss-desktop.service").read()
    except OSError:
        return False


# ---------------------------------------------------------------- Revolution settings

FIELDS = ["pinetree", "blueflower", "bamboo", "stump", "mountain", "rose", "pepper", "coconut", "strawberry",
          "pumpkin", "cactus", "pineapple", "spider", "mushroom", "clover", "sunflower", "dandelion"]
PATTERNS = ["AI Gather", "Kettle", "CornerXSnake", "e_lol", "BlueFlower", "Bamboo"]
# key -> (section start, section end) inside the preset; all booleans unless listed in NUMS
BOOLS = {
    **{f"dispensers.{k}": ("      dispensers:\n", "        honeystorm:", k) for k in
       ["blueberry", "strawberry", "coconut", "treat", "honey", "wealthClock", "antPass", "roboPass", "royalJelly", "glue"]},
    **{f"beesmas.{k}": ("        beesmas:\n", "        memoryMatch:", k) for k in
       ["stockings", "honeyWreath", "beesmasFeast", "gingerbreadHouse", "snowMachine", "candles", "samovar", "lidArt"]},
    **{f"quest.{q}": (f"        {q}:\n", nxt, "enabled") for q, nxt in
       [("polarBear", "        blackBear:"), ("blackBear", "        brownBear:"), ("brownBear", "        rileyBee:"),
        ("rileyBee", "        buckoBee:"), ("buckoBee", "        mainline:")]},
    "boost.blueBooster": ("        hqBooster:\n", "        windShrine:", "blueBooster"),
    "boost.redBooster": ("        hqBooster:\n", "        windShrine:", "redBooster"),
    "boost.mountainBooster": ("        hqBooster:\n", "        windShrine:", "mountainBooster"),
    "planters.auto": ("        autoPlanters:\n", "            harvestAutomatically:", "enabled"),
    "discord.enabled": ("      discord:\n", "      join:", "enabled"),
    **{f"discord.{k}": ("        pings:\n", "      join:", k) for k in
       ["disconnectEnabled", "reconnectErrorEnabled", "unexpectedDeathEnabled", "planterMissingEnabled"]},
}
NUMS = {
    "join.reconnectAfterHours": ("      join:\n", "      window:", "reconnectAfterHours", 0, 48),
    "join.preferredHiveSlot": ("      join:\n", "      window:", "preferredHiveSlot", 1, 6),
    "player.moveSpeed": ("      player:\n", "      patterns:", "moveSpeed", 0, 60),
}


def seg(text, start, end):
    i = text.index(start)
    j = text.index(end, i + len(start))
    return i, j


def get_val(text, start, end, key):
    try:
        i, j = seg(text, start, end)
    except ValueError:
        return None
    m = re.search(r"\n\s*" + re.escape(key) + r": ([^\n]*)", text[i:j])
    return m.group(1).strip() if m else None


def set_val(text, start, end, key, val):
    i, j = seg(text, start, end)
    part, n = re.subn(r"(\n\s*" + re.escape(key) + r": )[^\n]*", lambda m: m.group(1) + val, text[i:j], count=1)
    if n == 0:
        # Not written yet (e.g. webhookUrl): add it right under the section line.
        indent = re.match(r" *", start).group(0) + "  "
        part = start + f"{indent}{key}: {val}\n" + text[i + len(start):j]
    return text[:i] + part + text[j:]


def rev_text():
    try:
        return open(REV_SETTINGS).read()
    except OSError:
        raise Fail("Revolution Macro's settings weren't found. Open it once first.")


def active_block(text):
    i, j = seg(text, "        active:\n", "        alignmentLevel:")
    return i, j, text[i:j]


def cmd_rev_get(_a=None):
    t = rev_text()
    _, _, blk = active_block(t)
    gv = lambda k: (re.search(r"\n\s*" + k + r": ([^\n]*)", blk) or [None, None])[1]
    out = {
        "field": gv("field"), "pattern": gv("gatherPattern"),
        "minutes": round(int(gv("seconds") or 600) / 60), "backpack": int(gv("backpackPercent") or 95),
        "fields": FIELDS, "patterns": PATTERNS,
        "webhookUrl": get_val(t, "      discord:\n", "      join:", "webhookUrl") or "",
        "values": {},
    }
    for k, (s, e, key) in BOOLS.items():
        out["values"][k] = get_val(t, s, e, key) == "true"
    for k, (s, e, key, *_r) in NUMS.items():
        v = get_val(t, s, e, key)
        out["values"][k] = int(v) if v and v.lstrip("-").isdigit() else 0
    return out


def field_default(text, field):
    """The field's default pattern config from Revolution's own list."""
    m = re.search(r"            - config:\n((?:                [^\n]*\n)+)              field: " + re.escape(field) + r"\n", text)
    return m.group(1) if m else "                position: center\n                gatherPattern: e_lol\n                settings: []\n"


def cmd_rev_set(a):
    t = rev_text()
    vals = a.get("values", {})
    if not isinstance(vals, dict):
        raise Fail("The settings sent weren't valid.")
    for k, v in vals.items():
        if k in BOOLS:
            s, e, key = BOOLS[k]
            t = set_val(t, s, e, key, "true" if v else "false")
        elif k in NUMS:
            s, e, key, lo, hi = NUMS[k]
            if not isinstance(v, int) or not lo <= v <= hi:
                raise Fail(f"{key} must be {lo} to {hi}.")
            t = set_val(t, s, e, key, str(v))
        else:
            raise Fail(f"Unknown setting '{k}'.")
    if "webhookUrl" in a:
        url = str(a["webhookUrl"]).strip()
        if url and not re.fullmatch(r"https://(discord\.com|discordapp\.com|ptb\.discord\.com|canary\.discord\.com)/api/webhooks/\d+/[\w-]+", url):
            raise Fail("That isn't a Discord webhook link (https://discord.com/api/webhooks/…).")
        t = set_val(t, "      discord:\n", "      join:", "webhookUrl", url if url else '""')
    if "field" in a:
        field, pattern = a.get("field"), a.get("pattern")
        minutes, backpack = a.get("minutes", 10), a.get("backpack", 95)
        if field not in FIELDS or pattern not in PATTERNS:
            raise Fail("Pick a field and pattern from the list.")
        if not isinstance(minutes, int) or not 1 <= minutes <= 60 or not isinstance(backpack, int) or not 50 <= backpack <= 100:
            raise Fail("Gather time is 1-60 minutes; backpack 50-100%.")
        if field == "pinetree" and pattern == "AI Gather":
            # Revolution's documented blue-hive AI Gather setup.
            cfg = "                position: top-left\n                length: 4\n                width: 4\n                distance: 4\n                yaw: 3\n                walkReturn: true\n                driftComp: true\n"
        else:
            cfg = "".join(l + "\n" for l in field_default(t, field).splitlines()
                          if not re.match(r"\s+(seconds|backpackPercent|gatherPattern|settings):", l))
        block = ("        active:\n            - config:\n" + cfg +
                 f"                backpackPercent: {backpack}\n                seconds: {minutes * 60}\n"
                 f"                gatherPattern: {pattern}\n                settings: []\n"
                 f"              id: {field}-1\n              field: {field}\n              order: 1\n")
        i, j, _ = active_block(t)
        t = t[:i] + block + t[j:]
    # Revolution keeps its settings in memory and writes them back, so it must
    # be closed while the file changes.
    c = load_cfg()
    was = active(MACRO_UNIT) and c["activeMacro"] == REV
    if was:
        sctl("stop", MACRO_UNIT)
        sh(["flatpak", "kill", REV])
        time.sleep(2)
    stamp = time.strftime("%Y%m%d-%H%M%S")
    shutil.copy2(REV_SETTINGS, f"{REV_SETTINGS}.bak-{stamp}")
    for old in sorted(glob.glob(f"{REV_SETTINGS}.bak-*"))[:-5]:
        os.remove(old)
    write_atomic(REV_SETTINGS, t)
    if was:
        start(c)
    return {"restarted": was}


# ---------------------------------------------------------------- status and logs

def last_log():
    logs = sorted(glob.glob(f"{REV_LOGS}/*.log"), key=os.path.getmtime)
    return logs[-1] if logs else None


def cmd_status(_a=None):
    c = load_cfg()
    st = {"version": BSS_CTL_VERSION, "installed": True, "desktop": active("bss-desktop"), "roblox": roblox_running(),
          "macroApp": active(MACRO_UNIT), "honey": None, "session": None, "logAgeSecs": None, "last": None,
          "apps": apps(), "config": c, "screen": None}
    w, h = screen_size() if st["desktop"] else (0, 0)
    st["screen"] = {"width": w, "height": h} if w else None
    if c["activeMacro"] == REV and (log := last_log()):
        text = open(log, errors="replace").read()[-400_000:]
        if m := re.findall(r"Detected Honey: (\d+)", text):
            st["honey"] = int(m[-1])
        if m := re.findall(r"session=(\d+)", text):
            st["session"] = int(m[-1])
        st["logAgeSecs"] = int(time.time() - os.path.getmtime(log))
        if m := re.findall(r"^(\[[^\]]+\] (?:INFO|WARNING|ERROR):[^\n]*)", text, re.M):
            st["last"] = m[-1][:200]
    elif os.path.exists(MACRO_OUT):
        st["logAgeSecs"] = int(time.time() - os.path.getmtime(MACRO_OUT))
    return st


def cmd_logs(a):
    n = max(20, min(2000, int(a.get("lines", 200))))
    c = load_cfg()
    log = last_log() if c["activeMacro"] == REV else (MACRO_OUT if os.path.exists(MACRO_OUT) else None)
    if not log:
        return {"text": ""}
    lines = [l for l in open(log, errors="replace").read().splitlines() if "] DEBUG:" not in l]
    return {"text": "\n".join(lines[-n:])}


COMMANDS = {
    "status": cmd_status, "start": lambda a: start(), "stop": lambda a: stop(), "restart": lambda a: restart(),
    "input": cmd_input, "install-file": cmd_install_file, "install-url": cmd_install_url, "remove": cmd_remove,
    "set-active": cmd_set_active, "config-set": cmd_config_set, "rev-get": cmd_rev_get, "rev-set": cmd_rev_set,
    "logs": cmd_logs, "boot": cmd_boot, "heartbeat": cmd_heartbeat,
    "follow": lambda a: follow_game() or {},
}

if __name__ == "__main__":
    name = sys.argv[1] if len(sys.argv) > 1 else ""
    if name not in COMMANDS:
        print("Usage: bss-ctl " + "|".join(COMMANDS), file=sys.stderr)
        sys.exit(2)
    try:
        # Timers and the autostart unit run with an empty stdin, which reads as {}.
        print(json.dumps(COMMANDS[name](args())))
    except Fail as e:
        print(str(e), file=sys.stderr)
        sys.exit(1)
