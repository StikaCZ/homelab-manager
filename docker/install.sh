#!/usr/bin/env bash
# Homelab Manager, web version: one-command install on the server itself.
#
#   curl -fsSL https://raw.githubusercontent.com/StikaCZ/homelab-manager/main/docker/install.sh | bash
#
# Run it on the server (PC, mini PC, Raspberry Pi…) as your normal user, not root.
# The app runs in Docker on this machine and works on it directly ("local mode"):
# no SSH server, keys or network setup needed. Then open the address it prints and
# choose a password. Safe to run again: it keeps your settings, password and port.
set -euo pipefail

IMAGE="ghcr.io/stikacz/homelab-manager:latest"
DIR="$HOME/homelab-manager"
say() { printf '\033[1;34m==>\033[0m %s\n' "$*"; }
ok() { printf '\033[1;32m ✓\033[0m %s\n' "$*"; }
die() { printf '\033[1;31m ✗ %s\033[0m\n' "$*" >&2; exit 1; }

[ "$(id -u)" -ne 0 ] || die "Run this as your normal user (not root or sudo). It asks for your password when it needs it."
command -v sudo >/dev/null || die "sudo is needed. Install it first (as root: apt install sudo, then add yourself to the sudo group)."
ME="$(id -un)"

# Which package manager, for anything missing.
if command -v apt-get >/dev/null; then PM=apt; elif command -v dnf >/dev/null; then PM=dnf
elif command -v pacman >/dev/null; then PM=pacman; elif command -v zypper >/dev/null; then PM=zypper
elif command -v apk >/dev/null; then PM=apk; else PM=other; fi
pkg() { # pkg <apt name> <dnf> <pacman> <zypper> <apk>
  case $PM in
    apt) sudo apt-get update -qq && sudo apt-get install -y -qq "$1" ;;
    dnf) sudo dnf install -y -q "$2" ;;
    pacman) sudo pacman -S --needed --noconfirm "$3" ;;
    zypper) sudo zypper install -y "$4" ;;
    apk) sudo apk add "$5" ;;
    *) die "Please install $1 yourself, then run this again." ;;
  esac
}

say "Checking what's needed (you may be asked for your password once)"

# 1. Docker
if ! command -v docker >/dev/null; then
  say "Installing Docker"
  case $PM in
    pacman) sudo pacman -S --needed --noconfirm docker docker-compose && sudo systemctl enable --now docker ;;
    zypper) sudo zypper install -y docker docker-compose && sudo systemctl enable --now docker ;;
    apk) sudo apk add docker docker-cli-compose && sudo rc-update add docker default && sudo service docker start ;;
    *) curl -fsSL https://get.docker.com | sudo sh && { sudo systemctl enable --now docker 2>/dev/null || true; } ;;
  esac
fi
if ! sudo docker info >/dev/null 2>&1; then
  sudo systemctl enable --now docker 2>/dev/null || sudo service docker start 2>/dev/null || true
fi
# Your user runs the servers the app makes, so it needs Docker access too.
id -nG "$ME" | grep -qw docker || sudo usermod -aG docker "$ME" 2>/dev/null || sudo addgroup "$ME" docker 2>/dev/null || true
ok "Docker"

# 2. Tools the app's helpers use on this machine
command -v bash >/dev/null || pkg bash bash bash bash bash
command -v python3 >/dev/null || pkg python3 python3 python python3 python3
command -v crontab >/dev/null || pkg cron cronie cronie cron dcron
if command -v systemctl >/dev/null; then sudo systemctl enable --now cron 2>/dev/null || sudo systemctl enable --now crond 2>/dev/null || sudo systemctl enable --now cronie 2>/dev/null || true; fi
ok "Python and cron"

# 3. The servers folder
if [ ! -w /opt/homelab ]; then
  sudo mkdir -p /opt/homelab/backups && sudo chown -R "$ME": /opt/homelab
fi
ok "/opt/homelab"

# 4. The app's folder and settings (kept if you run this again)
LAN_IP="$(ip -4 route get 1.1.1.1 2>/dev/null | awk '{for (i=1;i<NF;i++) if ($i=="src") {print $(i+1); exit}}')"
[ -n "$LAN_IP" ] || LAN_IP="$(hostname -I 2>/dev/null | awk '{print $1}')"
[ -n "$LAN_IP" ] || LAN_IP="127.0.0.1"
TS_IP="$(tailscale ip -4 2>/dev/null | head -1 || true)"

mkdir -p "$DIR"
cd "$DIR"
sudo mkdir -p data/.config/homelab-manager
sudo chown -R "$(id -u):$(id -g)" data
python3 - data/.config/homelab-manager/settings.json "$ME" "$LAN_IP" "$TS_IP" "$HOME" "$(hostname)" <<'PY'
import json, sys
path, me, lan, ts, home, host = sys.argv[1:7]
try:
    s = json.load(open(path))
except Exception:
    s = {}
# Local mode: commands run on this machine directly, so sshHost is only a label.
s.update({"sshHost": me + "@" + host, "useAppKey": False, "serverHome": home, "setupDone": True})
s.setdefault("lanIp", lan)
if ts:
    s.setdefault("tailscaleIp", ts)
json.dump(s, open(path, "w"), indent=2)
PY
ok "Settings (this machine: $LAN_IP)"

# 5. compose.yaml (the port chosen the first time is kept)
OLD_PORT=""
if [ -f compose.yaml ]; then
  OLD_PORT="$(sed -n -e 's/^ *- "\([0-9]*\):8080".*/\1/p' -e 's/^ *HM_PORT: *"\{0,1\}\([0-9]*\)"\{0,1\}.*/\1/p' compose.yaml | head -1)"
fi
PORT="${OLD_PORT:-8080}"
if [ -z "$OLD_PORT" ] && command -v ss >/dev/null; then
  for p in 8080 8081 8082 8090 8180 8880; do ss -ltnH "sport = :$p" | grep -q . || { PORT=$p; break; }; done
fi
[ -f compose.yaml ] && sudo docker compose down 2>/dev/null || true
cat > compose.yaml <<YAML
# Homelab Manager, web version. Update: run the install command again,
# or: docker compose pull && docker compose up -d
services:
  homelab-manager:
    image: $IMAGE
    container_name: homelab-manager
    # Local mode: the app manages this machine directly (as $ME), so it needs
    # the machine's own processes and network. Web page on port $PORT.
    user: "0:0"
    privileged: true
    pid: host
    network_mode: host
    environment:
      HM_PORT: "$PORT"
      HM_LOCAL_USER: "$ME"
    volumes:
      - ./data:/data
    restart: unless-stopped
YAML

say "Downloading and starting the app"
# An older copy set up elsewhere would clash on the name: replace it.
OLD_DIR="$(sudo docker inspect -f '{{index .Config.Labels "com.docker.compose.project.working_dir"}}' homelab-manager 2>/dev/null || true)"
if [ -n "$OLD_DIR" ] && [ "$OLD_DIR" != "$DIR" ]; then
  say "Replacing the older copy from $OLD_DIR"
  sudo docker rm -f homelab-manager >/dev/null
fi
sudo docker compose pull -q
sudo docker compose up -d

# 6. Test what the app does: run a command on this machine as you, and use Docker.
say "Checking the app can manage this machine"
for _ in $(seq 1 15); do sudo docker exec homelab-manager true 2>/dev/null && break; sleep 1; done
OUT="$(sudo docker exec homelab-manager nsenter -t 1 -m -u -i -n -p -- su - "$ME" -s /bin/bash -c 'docker ps >/dev/null && python3 -c "print(\"MANAGE-OK\")"' 2>&1 || true)"
if grep -q MANAGE-OK <<<"$OUT"; then
  ok "The app can manage this machine"
else
  printf '\033[1;31m ✗ The app couldn'"'"'t manage this machine yet.\033[0m\n'
  case "$OUT" in
    *[Dd]ocker*"permission denied"*|*"docker.sock"*) echo "   Your user can't use Docker yet. Restart this machine once, then it works." ;;
    *"python3"*) echo "   Python 3 is missing. Install it and run this again." ;;
    *) echo "   What it said:"; grep '[[:alnum:]]' <<<"$OUT" | tail -5 | sed 's/^/     /' ;;
  esac
  echo "   Send that message to whoever is helping you."
fi

echo
ok "Done! Open  http://$LAN_IP:$PORT  in a browser and choose a password."
echo "   Keep port $PORT to your home network or Tailscale; don't put it on the internet."
