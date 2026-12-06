#!/usr/bin/env bash
# Build installer files you can send to a friend:
#   an AppImage (runs on most Linux PCs) and a .deb (Debian, Ubuntu, Mint, Pop!_OS).
# They end up in ~/Projects/homelab-manager-v2/installers/.
set -euo pipefail
cd "$(dirname "$0")"

# Started from a launcher the shell may not have npm/cargo on PATH yet.
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
if ! command -v npm >/dev/null; then
  export NVM_DIR="${NVM_DIR:-$HOME/.nvm}"
  [ -s "$NVM_DIR/nvm.sh" ] && { set +u; . "$NVM_DIR/nvm.sh"; set -u; }
fi
command -v npm >/dev/null || { echo "npm wasn't found. Run this in your normal terminal." >&2; exit 1; }

npm install --no-audit --no-fund --loglevel=error
echo "Building installers (several minutes; the AppImage step downloads its tools the first time)…"
# Old versions stay in the bundle folders, so clear them first.
rm -f src-tauri/target/release/bundle/appimage/*.AppImage src-tauri/target/release/bundle/deb/*.deb
# NO_STRIP: the AppImage tool's 'strip' is too old for Arch/CachyOS libraries and would fail.
NO_STRIP=true npx tauri build --bundles appimage,deb

out=installers
mkdir -p "$out"
rm -f "$out"/*.AppImage "$out"/*.deb
cp src-tauri/target/release/bundle/appimage/*.AppImage "$out"/ 2>/dev/null || echo "(No AppImage was made; see the messages above.)"
cp src-tauri/target/release/bundle/deb/*.deb "$out"/ 2>/dev/null || echo "(No .deb was made; see the messages above.)"
cp FOR-FRIENDS.md "$out"/README.md
echo
echo "Done. Send your friend one of these (plus README.md):"
ls -lh "$out"
