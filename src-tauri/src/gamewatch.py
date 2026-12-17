#!/usr/bin/env python3
# Installed by Homelab Manager: tells your phone / Discord when a game server
# has an update, and on Rust's forced-wipe day. Runs every few hours from cron.
#   homelab-gamewatch          check and send what's new (once per update)
#   homelab-gamewatch --print  just show what it finds (sends nothing)
import datetime, json, os, re, subprocess, sys, urllib.error, urllib.request

CONF = "/opt/homelab/gamewatch.json"
STATE = "/opt/homelab/.cache/gamewatch-state.json"
DRY = "--print" in sys.argv
HOME = os.path.expanduser("~")


def load(path, default):
    try:
        return json.load(open(path))
    except Exception:
        return default


cfg = load(CONF, {})
state = load(STATE, {})
found = []  # (key, title, body)


def http(url, headers=None, method="GET"):
    req = urllib.request.Request(url, headers={"User-Agent": "homelab-manager", **(headers or {})}, method=method)
    return urllib.request.urlopen(req, timeout=20)


def get_json(url):
    with http(url) as r:
        return json.load(r)


def sh(args):
    try:
        return subprocess.run(args, capture_output=True, text=True, timeout=60).stdout
    except Exception:
        return ""


def ver_key(v):
    return [int(x) for x in re.findall(r"\d+", v)]


def tell(key, value, title, body):
    """Report once per new value (e.g. once per version)."""
    if state.get(key) != value:
        found.append((key, value, title, body))


# --- tModLoader (Terraria) -----------------------------------------------------
if os.path.isdir("/opt/homelab/terraria"):
    try:
        cur = ""
        try:
            cur = open(HOME + "/tModLoaderServer/server/.homelab-version").read().strip()
        except OSError:
            m = re.findall(r"tModLoader v([0-9.]+)", sh(["docker", "logs", "terraria"]) + "")
            cur = "v" + m[-1] if m else ""
        rels = get_json("https://api.github.com/repos/tModLoader/tModLoader/releases?per_page=20")
        tags = [r["tag_name"] for r in rels if not r.get("prerelease") and not r.get("draft")
                and any(a.get("name") == "tModLoader.zip" for a in r.get("assets", []))]
        latest = max(tags, key=ver_key) if tags else ""
        if latest and cur and ver_key(latest) > ver_key(cur):
            tell("tml", latest, "Terraria: tModLoader %s is out" % latest,
                 "You have %s. Steam updates players' tModLoader by itself, so update the server too: "
                 "Terraria → Backups & updates in the app." % cur)
    except Exception as e:
        print("tModLoader check failed:", e, file=sys.stderr)

# --- NeoForge (modded Minecraft) -----------------------------------------------
try:
    compose = open("/opt/homelab/minecraft/compose.yaml").read()
except OSError:
    compose = ""
m = re.search(r"neoforge/([0-9][0-9.]*)/unix_args", compose)
if m:
    try:
        cur = m.group(1)
        prefix = cur.rsplit(".", 1)[0] + "."
        with http("https://maven.neoforged.net/releases/net/neoforged/neoforge/maven-metadata.xml") as r:
            meta = r.read().decode()
        allv = re.findall(r"<version>([0-9.]+)</version>", meta)
        vers = [v for v in allv if v.startswith(prefix) and v.count(".") == cur.count(".")]
        latest = max(vers, key=ver_key) if vers else ""
        if latest and ver_key(latest) > ver_key(cur):
            tell("neoforge", latest, "Minecraft: NeoForge %s is out" % latest,
                 "You have %s (same Minecraft version, so mods keep working). Update it in Minecraft → "
                 "Backups & updates; players need the matching NeoForge." % cur)
        # A newer Minecraft that NeoForge supports (26.x builds have 4 parts: 26.3.0.119).
        def mc_of(v):
            p = v.split(".")
            if len(p) == 3 and int(p[0]) < 26:
                return "1.%s" % p[0] if p[1] == "0" else "1.%s.%s" % (p[0], p[1])
            if len(p) == 4 and int(p[0]) >= 26:
                return "%s.%s" % (p[0], p[1]) if p[2] == "0" else "%s.%s.%s" % (p[0], p[1], p[2])
            return None
        cur_mc = mc_of(cur)
        newest_mc = max((m for m in map(mc_of, allv) if m), key=ver_key, default=None)
        if cur_mc and newest_mc and ver_key(newest_mc) > ver_key(cur_mc):
            tell("minecraft-upgrade", newest_mc, "Minecraft %s can run on your server" % newest_mc,
                 "You're on Minecraft %s. Upgrade in Minecraft → Backups & updates → Version (a backup is made first; "
                 "mods need their %s versions)." % (cur_mc, newest_mc))
    except Exception as e:
        print("NeoForge check failed:", e, file=sys.stderr)

# --- Rust (Steam build) and forced-wipe day --------------------------------------
rust_running = sh(["docker", "inspect", "-f", "{{.State.Running}}", "rust"]).strip()
if rust_running == "true":
    try:
        acf = sh(["docker", "exec", "rust", "sh", "-c", "cat /steamcmd/rust/steamapps/appmanifest_258550.acf 2>/dev/null"])
        local = re.search(r'"buildid"\s+"(\d+)"', acf)
        info = get_json("https://api.steamcmd.net/v1/info/258550")
        remote = info["data"]["258550"]["depots"]["branches"]["public"]["buildid"]
        if local and int(remote) > int(local.group(1)):
            tell("rust-build", remote, "Rust: a new update is out",
                 "Restart the Rust server to install it (it updates itself when it starts). "
                 "Players can't join an out-of-date server once their game has updated.")
    except Exception as e:
        print("Rust check failed:", e, file=sys.stderr)
    if cfg.get("wipe", True):
        today = datetime.date.today()
        first_thursday = 1 + (3 - datetime.date(today.year, today.month, 1).weekday()) % 7
        if today.day == first_thursday and datetime.datetime.now().hour >= 8:
            tell("rust-wipe", today.isoformat(), "Rust: forced wipe today",
                 "Facepunch's monthly update comes out today at 7pm UK time. Restart the Rust server "
                 "after that to update it (a fresh map comes with it).")

# --- Docker images with a newer version (skips ones auto updates already handle) -
def registry_digest(ref):
    name, _, tag = ref.partition("@")[0].rpartition(":") if ":" in ref.split("/")[-1] else (ref, "", "latest")
    tag = tag or "latest"
    parts = name.split("/")
    if len(parts) > 1 and ("." in parts[0] or ":" in parts[0] or parts[0] == "localhost"):
        host, repo = parts[0], "/".join(parts[1:])
    else:
        host, repo = "registry-1.docker.io", name if "/" in name else "library/" + name
    if host == "docker.io":
        host = "registry-1.docker.io"
    if host == "lscr.io":
        host = "ghcr.io"
    url = "https://%s/v2/%s/manifests/%s" % (host, repo, tag)
    accept = ", ".join([
        "application/vnd.oci.image.index.v1+json", "application/vnd.docker.distribution.manifest.list.v2+json",
        "application/vnd.docker.distribution.manifest.v2+json", "application/vnd.oci.image.manifest.v1+json"])
    try:
        with http(url, {"Accept": accept}, "HEAD") as r:
            return r.headers.get("Docker-Content-Digest")
    except urllib.error.HTTPError as e:
        if e.code != 401:
            return None
        auth = e.headers.get("WWW-Authenticate", "")
        fields = dict(re.findall(r'(\w+)="([^"]*)"', auth))
        if "realm" not in fields:
            return None
        q = "service=%s&scope=%s" % (fields.get("service", ""), fields.get("scope", "repository:%s:pull" % repo))
        with http(fields["realm"] + "?" + q) as t:
            token = json.load(t).get("token")
        with http(url, {"Accept": accept, "Authorization": "Bearer " + str(token)}, "HEAD") as r:
            return r.headers.get("Docker-Content-Digest")


auto = set()
try:
    m = re.search(r'^SERVERS="([^"]*)"', open("/opt/homelab/autoupdate.conf").read(), re.M)
    auto = set(m.group(1).split()) if m else set()
except OSError:
    pass
SKIP = {"terraria", "minecraft"}  # their versions are watched above
seen = set()
for line in sh(["docker", "ps", "--format", '{{.Label "com.docker.compose.project"}}\t{{.Label "com.docker.compose.project.working_dir"}}\t{{.Image}}\t{{.Label "homelab.name"}}']).splitlines():
    f = line.split("\t")
    if len(f) < 4 or not f[0] or not f[1].startswith("/"):
        continue
    sid, image, label = f[0], f[2], f[3] or f[0]
    if sid in auto or sid in SKIP or (sid, image) in seen or "homelab-manager" in image:
        continue
    seen.add((sid, image))
    try:
        local = json.loads(sh(["docker", "image", "inspect", "--format", "{{json .RepoDigests}}", image]) or "[]")
        local_digests = {d.split("@", 1)[1] for d in local or [] if "@" in d}
        remote = registry_digest(image)
        if remote and local_digests and remote not in local_digests:
            tell("image:" + sid, remote, "%s has an update" % label,
                 "A newer version is available. Update it in the app: %s → Backups & updates → Update "
                 "(a backup is made first), or turn on automatic updates for it." % label)
    except Exception as e:
        print("%s check failed: %s" % (sid, e), file=sys.stderr)

# --- Send ---------------------------------------------------------------------
if DRY:
    for _, _, title, body in found:
        print("%s\n   %s" % (title, body))
    if not found:
        print("Everything is up to date.")
    sys.exit(0)
if not found:
    sys.exit(0)
conf = {}
try:
    for line in open("/opt/homelab/alerts.conf"):
        k, _, v = line.strip().partition("=")
        conf[k] = v
except OSError:
    pass


def post(url, data, headers):
    urllib.request.urlopen(urllib.request.Request(url, data=data, headers=headers, method="POST"), timeout=15).close()


for key, value, title, body in found:
    sent = False
    try:
        if cfg.get("phone", True) and conf.get("TOPIC"):
            post(conf.get("NTFY_URL", "https://ntfy.sh") + "/" + conf["TOPIC"], body.encode(),
                 {"Title": title.encode("ascii", "replace").decode(), "Tags": "arrow_up"})
            sent = True
        if cfg.get("discord") and conf.get("DISCORD_WEBHOOK", "").startswith("https://"):
            post(conf["DISCORD_WEBHOOK"], json.dumps({"content": "**%s**\n%s" % (title, body)}).encode(),
                 {"Content-Type": "application/json"})
            sent = True
    except Exception as e:
        print("Sending failed:", e, file=sys.stderr)
    if sent:
        state[key] = value
os.makedirs(os.path.dirname(STATE), exist_ok=True)
json.dump(state, open(STATE + ".tmp", "w"))
os.replace(STATE + ".tmp", STATE)
