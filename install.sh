#!/usr/bin/env bash
# Build Homelab Manager in release mode and add it to your app launcher.
# Re-run it any time to install a newer version. Nothing here needs sudo.
#   ~/Projects/homelab-manager-v2/install.sh            install / update
#   ~/Projects/homelab-manager-v2/install.sh --remove   uninstall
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
ICON="$HOME/.local/share/icons/hicolor/512x512/apps/homelab-manager.png"
DESKTOP="$HOME/.local/share/applications/homelab-manager.desktop"

if [[ "${1:-}" == "--remove" ]]; then
  rm -f "$BIN" "$ICON" "$DESKTOP"
  echo "Removed Homelab Manager from your launcher."
  exit 0
fi

npm install --no-audit --no-fund --loglevel=error   # quick when nothing changed
echo "Building (a few minutes the first time)…"
npx tauri build --no-bundle

# Copy then rename, so it also works while the old version is running.
install -Dm755 src-tauri/target/release/homelab-manager "$BIN.new"
mv -f "$BIN.new" "$BIN"
install -Dm644 src-tauri/icons/icon.png "$ICON"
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
