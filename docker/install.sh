#!/usr/bin/env bash
# Homelab Manager, web version: one-command install on the server itself.
#
#   curl -fsSL https://raw.githubusercontent.com/StikaCZ/homelab-manager/main/docker/install.sh | bash
#
# Run it on the server (PC, mini PC, Raspberry Pi…) as your normal user, not root.
# It sets up everything the setup wizard would ask you to do by hand:
#   - Docker (if missing), SSH switched on, the /opt/homelab folder,
#   - the app's own SSH key, added to your ~/.ssh/authorized_keys,
#   - the server's address filled in,
# then starts the app in ~/homelab-manager. Open the address it prints and choose a password.
# Safe to run again (it keeps your settings and key).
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
    *) curl -fsSL https://get.docker.com | sudo sh && sudo systemctl enable --now docker 2>/dev/null || true ;;
  esac
fi
ok "Docker"
DOCKER="docker"
if ! docker ps >/dev/null 2>&1; then
  sudo usermod -aG docker "$ME" 2>/dev/null || sudo addgroup "$ME" docker 2>/dev/null || true
  DOCKER="sudo docker"   # the new group only counts from your next login
fi

# 2. Tools the app's helpers use on the server
command -v python3 >/dev/null || pkg python3 python3 python python3 python3
command -v ssh-keygen >/dev/null || pkg openssh-client openssh-clients openssh openssh openssh-client
command -v crontab >/dev/null || pkg cron cronie cronie cron dcron
ok "Python, cron and SSH tools"

# 3. SSH server switched on (the app logs in to this machine over SSH)
if ! command -v sshd >/dev/null && [ ! -x /usr/sbin/sshd ]; then
  pkg openssh-server openssh-server openssh openssh openssh-server
fi
if command -v systemctl >/dev/null; then
  sudo systemctl enable --now ssh 2>/dev/null || sudo systemctl enable --now sshd 2>/dev/null || true
elif command -v rc-service >/dev/null; then
  sudo rc-update add sshd default 2>/dev/null || true; sudo rc-service sshd start 2>/dev/null || true
fi
ok "SSH is on"

# 4. The servers folder
if [ ! -w /opt/homelab ]; then
  sudo mkdir -p /opt/homelab/backups && sudo chown -R "$ME": /opt/homelab
fi
ok "/opt/homelab"

# 5. The app's folder, key and settings (kept if you run this again)
LAN_IP="$(ip -4 route get 1.1.1.1 2>/dev/null | awk '{for (i=1;i<NF;i++) if ($i=="src") {print $(i+1); exit}}')"
[ -n "$LAN_IP" ] || LAN_IP="$(hostname -I 2>/dev/null | awk '{print $1}')"
[ -n "$LAN_IP" ] || die "Couldn't find this machine's network address."
TS_IP="$(tailscale ip -4 2>/dev/null | head -1 || true)"

mkdir -p "$DIR"
cd "$DIR"
sudo mkdir -p data/.ssh data/.config/homelab-manager
sudo chown -R "$(id -u):$(id -g)" data
KEY=data/.ssh/homelab_manager_ed25519
[ -f "$KEY" ] || ssh-keygen -q -t ed25519 -N "" -C "homelab-manager-web@$(hostname)" -f "$KEY"
mkdir -p "$HOME/.ssh" && chmod 700 "$HOME/.ssh"
touch "$HOME/.ssh/authorized_keys" && chmod 600 "$HOME/.ssh/authorized_keys"
grep -qF "$(cut -d' ' -f2 "$KEY.pub")" "$HOME/.ssh/authorized_keys" || cat "$KEY.pub" >> "$HOME/.ssh/authorized_keys"
ok "The app's key is allowed to log in as $ME"

# The app shares this machine's network and logs in to itself at 127.0.0.1, so a
# changed IP address or a firewall can't get in the way. (lanIp is what friends use.)
SETTINGS=data/.config/homelab-manager/settings.json
python3 - "$SETTINGS" "$ME" "$LAN_IP" "$TS_IP" "$HOME" <<'PY'
import json, os, sys
path, me, lan, ts, home = sys.argv[1:6]
try:
    s = json.load(open(path))
except Exception:
    s = {}
s.update({"sshHost": me + "@127.0.0.1", "useAppKey": True, "serverHome": home, "setupDone": True})
s.setdefault("lanIp", lan)
if ts:
    s.setdefault("tailscaleIp", ts)
json.dump(s, open(path, "w"), indent=2)
PY
# The app in the container runs as user 1000.
sudo chown -R 1000:1000 data
sudo chmod 700 data/.ssh
sudo chmod 600 "$KEY"
ok "Settings saved (this machine: $LAN_IP)"

# 6. compose.yaml (the port chosen the first time is kept)
OLD_PORT=""
if [ -f compose.yaml ]; then
  OLD_PORT="$(sed -n -e 's/^ *- "\([0-9]*\):8080".*/\1/p' -e 's/^ *HM_PORT: *"\{0,1\}\([0-9]*\)"\{0,1\}.*/\1/p' compose.yaml | head -1)"
fi
PORT="${OLD_PORT:-8080}"
if [ -z "$OLD_PORT" ] && command -v ss >/dev/null; then
  for p in 8080 8081 8082 8090 8180 8880; do ss -ltnH "sport = :$p" | grep -q . || { PORT=$p; break; }; done
fi
[ -f compose.yaml ] && $DOCKER compose down 2>/dev/null || true
cat > compose.yaml <<YAML
# Homelab Manager, web version. Update: run the install command again,
# or: docker compose pull && docker compose up -d
services:
  homelab-manager:
    image: $IMAGE
    container_name: homelab-manager
    network_mode: host      # logs in to this machine at 127.0.0.1; web page on port $PORT
    environment:
      HM_PORT: "$PORT"
    volumes:
      - ./data:/data
    restart: unless-stopped
YAML

say "Downloading and starting the app"
# An older copy set up by hand elsewhere would clash on the name: replace it.
OLD_DIR="$($DOCKER inspect -f '{{index .Config.Labels "com.docker.compose.project.working_dir"}}' homelab-manager 2>/dev/null || true)"
if [ -n "$OLD_DIR" ] && [ "$OLD_DIR" != "$DIR" ]; then
  say "Replacing the older copy from $OLD_DIR"
  $DOCKER rm -f homelab-manager >/dev/null
fi
$DOCKER compose pull -q
$DOCKER compose up -d

# 7. Test the exact login the app uses, and fix the usual problems by itself.
say "Checking the app can log in to this machine"
test_login() {
  $DOCKER exec homelab-manager ssh -i /data/.ssh/homelab_manager_ed25519 -o IdentitiesOnly=yes -o BatchMode=yes \
    -o StrictHostKeyChecking=accept-new -o ConnectTimeout=8 "$ME@127.0.0.1" 'docker ps >/dev/null && python3 -c "print(\"LOGIN-OK\")"' 2>&1 || true
}
for _ in 1 2 3 4 5 6 7 8 9 10; do $DOCKER exec homelab-manager true 2>/dev/null && break; sleep 1; done
OUT="$(test_login)"
if ! grep -q LOGIN-OK <<<"$OUT"; then
  # Usual fixes: sshd refuses keys in a home folder others can write to; the docker group.
  chmod go-w "$HOME" "$HOME/.ssh" 2>/dev/null || true
  chmod 600 "$HOME/.ssh/authorized_keys" 2>/dev/null || true
  sudo usermod -aG docker "$ME" 2>/dev/null || true
  if command -v systemctl >/dev/null; then sudo systemctl restart ssh 2>/dev/null || sudo systemctl restart sshd 2>/dev/null || true; fi
  sleep 2
  OUT="$(test_login)"
fi
if grep -q LOGIN-OK <<<"$OUT"; then
  ok "The app can log in and use Docker"
else
  printf '\033[1;31m ✗ The app couldn'"'"'t log in to this machine yet.\033[0m\n'
  case "$OUT" in
    *"Connection refused"*) echo "   SSH isn't running. Start it with: sudo systemctl enable --now ssh   (then run this installer again)" ;;
    *"Permission denied (publickey"*) echo "   SSH refused the app's key. Check /etc/ssh/sshd_config doesn't say 'PubkeyAuthentication no', then run this installer again." ;;
    *[Dd]ocker*"permission denied"*|*"docker.sock"*) echo "   Your user can't use Docker yet. Restart this machine once (the docker group then applies), and it will work." ;;
    *"python3"*"not found"*) echo "   Python 3 is missing. Install it and run this installer again." ;;
    *) echo "   What SSH said:"; grep -v '^ *$' <<<"$OUT" | grep '[[:alnum:]]' | tail -5 | sed 's/^/     /' ;;
  esac
  echo "   Send that message to whoever is helping you."
fi

echo
ok "Done! Open  http://$LAN_IP:$PORT  in a browser and choose a password."
[ "$DOCKER" = "docker" ] || echo "   (You were added to the docker group: log out and back in once to use docker without sudo.)"
echo "   Keep port $PORT to your home network or Tailscale; don't put it on the internet."
