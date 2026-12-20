#!/usr/bin/env bash
# Build Homelab Manager in release mode and add it to your app launcher.
# Re-run it any time to install a newer version. Nothing here needs sudo.
#   ~/Projects/homelab-manager-v2/install.sh            install / update
#   ~/Projects/homelab-manager-v2/install.sh --remove   uninstall
#   ~/Projects/homelab-manager-v2/install.sh --icons    only (re)install the launcher icon
set -euo pipefail
cd "$(dirname "$0")"

# Started from the app (or a launcher) the shell may not have npm/cargo on PATH yet.
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
if ! command -v npm >/dev/null; then
  export NVM_DIR="${NVM_DIR:-$HOME/.nvm}"
  [ -s "$NVM_DIR/nvm.sh" ] && { set +u; . "$NVM_DIR/nvm.sh"; set -u; }
fi
if ! command -v npm >/dev/null && command -v fnm >/dev/null; then eval "$(fnm env)"; fi
command -v npm >/dev/null || { echo "npm wasn't found. Install Node.js (or open a terminal and run this script there)." >&2; exit 1; }

BIN="$HOME/.local/bin/homelab-manager"
DESKTOP="$HOME/.local/share/applications/homelab-manager.desktop"
ICONS="$HOME/.local/share/icons/hicolor"
# Every size, so the launcher, taskbar and Alt-Tab all find a sharp one.
ICON_SIZES="32x32:32x32.png 128x128:128x128.png 256x256:128x128@2x.png 512x512:icon.png"

install_icons() {
  for s in $ICON_SIZES; do
    install -Dm644 "src-tauri/icons/${s#*:}" "$ICONS/${s%%:*}/apps/homelab-manager.png"
  done
  install -Dm644 src-tauri/icons/icon.png "$HOME/.local/share/pixmaps/homelab-manager.png"   # fallback
  gtk-update-icon-cache -q "$ICONS" 2>/dev/null || true
  command -v kbuildsycoca6 >/dev/null && kbuildsycoca6 >/dev/null 2>&1 || true            # KDE re-reads icons
}

if [[ "${1:-}" == "--remove" ]]; then
  rm -f "$BIN" "$DESKTOP" "$HOME/.local/share/pixmaps/homelab-manager.png"
  for s in $ICON_SIZES; do rm -f "$ICONS/${s%%:*}/apps/homelab-manager.png"; done
  echo "Removed Homelab Manager from your launcher."
  exit 0
fi

if [[ "${1:-}" == "--icons" ]]; then
  install_icons
  echo "Icons installed."
  exit 0
fi

npm install --no-audit --no-fund --loglevel=error   # quick when nothing changed
echo "Building (a few minutes the first time)…"
npx tauri build --no-bundle

# Copy then rename, so it also works while the old version is running.
install -Dm755 src-tauri/target/release/homelab-manager "$BIN.new"
mv -f "$BIN.new" "$BIN"
install_icons
mkdir -p "$(dirname "$DESKTOP")"
cat > "$DESKTOP" <<EOF
[Desktop Entry]
Type=Application
Name=Homelab Manager
Comment=Run your home server: game servers, media and backups
Exec=$BIN
Icon=homelab-manager
Terminal=false
Categories=System;Utility;
Keywords=homelab;docker;server;minecraft;jellyfin;
EOF
command -v update-desktop-database >/dev/null && update-desktop-database "$(dirname "$DESKTOP")" || true
gtk-update-icon-cache -q "$HOME/.local/share/icons/hicolor" 2>/dev/null || true

echo
echo "Installed. Open \"Homelab Manager\" from your app launcher."
echo "If it says your SSH key isn't unlocked, it shows the one command to run."
