# Homelab Manager: getting started

Runs your home server from your PC: game servers, Jellyfin, backups, alerts and more,
without typing commands.

## You need

- **A server:** an always-on Linux computer at home (an old PC is fine). Debian or Ubuntu is easiest.
- **Your PC:** Linux.

## Install

- **Ubuntu, Debian, Mint, Pop!_OS:** `sudo apt install ./Homelab*.deb`, then open it from your app menu.
- **Any other Linux:** right-click the `.AppImage` → Properties → allow running as a program, then double-click it.

Not on Linux, or want it in a browser? On your server, run this one command, then open the
address it prints:

    curl -fsSL https://raw.githubusercontent.com/StikaCZ/homelab-manager/main/docker/install.sh | bash

## First start

1. **Welcome:** name your homelab and pick a look.
2. **Connect:** enter your server as `you@192.168.1.50`. Pick **A key just for this app**,
   press **Create**, and run the one command it shows.
3. **Connect & check:** if something's missing, it shows the command to fix it.

Then press **Add server** and pick a game or app. Good first steps: **nightly backups**,
**alerts**, and the **Security** page.
