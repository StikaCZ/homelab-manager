#!/usr/bin/env bash
# Start Homelab Manager. First run installs and builds (a few minutes).
set -e
cd "$(dirname "$0")"

# Started from the app (or a launcher) the shell may not have npm/cargo on PATH yet.
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
if ! command -v npm >/dev/null; then
  export NVM_DIR="${NVM_DIR:-$HOME/.nvm}"
  [ -s "$NVM_DIR/nvm.sh" ] && . "$NVM_DIR/nvm.sh"
fi
if ! command -v npm >/dev/null && command -v fnm >/dev/null; then eval "$(fnm env)"; fi
command -v npm >/dev/null || { echo "npm wasn't found. Install Node.js (or open a terminal and run this script there)." >&2; exit 1; }
npm install --no-audit --no-fund --loglevel=error   # quick when nothing changed
npm run app
