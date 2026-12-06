# Homelab app: getting started

Runs your home server from your PC: game servers, Jellyfin, backups, alerts and
more, without typing commands.

## What you need

- **Your PC:** Linux, with `ssh` and `rsync` installed. Most have both; if not,
  install them with your package manager (for example `sudo apt install openssh-client rsync`).
- **A server:** any always-on Linux machine on your home network (an old PC works).
  Debian or Ubuntu is easiest. It needs:
  - SSH turned on (`sudo apt install openssh-server`)
  - Docker (the app gives you the one command to install it if it's missing)
  - `python3` and `cron` (already there on Debian/Ubuntu)

## Install

**AppImage** (any Linux):

1. Save the `.AppImage` file somewhere, for example in your home folder.
2. Right-click it → Properties → allow running as a program.
   Or run `chmod +x Homelab*.AppImage` in a terminal.
3. Double-click it.

**.deb** (Debian, Ubuntu, Mint, Pop!_OS):

```
sudo apt install ./Homelab*.deb
```

Then open it from your app menu.

**Or in a browser (Docker):** works from any computer or phone, Windows and Mac too.
On your server, save
[this compose file](https://raw.githubusercontent.com/StikaCZ/homelab-manager/main/docker/compose.yaml)
as `compose.yaml`, run `docker compose up -d` and open `http://your-server:8080`.
Choose a password, then follow the same steps below (enter the server as
`yourname@its-address`, and run the key command it shows on the server).

## First start

1. **Welcome:** name your homelab, pick an icon, colour and design.
2. **Connect to your server:** enter it as `user@address` (for example `you@192.168.1.50`).
   - Pick **A key just for this app**, press **Create the app's key**, then run the
     one command it shows in a terminal (it asks for the server password once).
   - Press **Connect & check**. If Docker or the servers folder is missing, it shows
     the command to fix it; run it, then check again.
3. **Finish setup.** Then press **Add server** and pick a game or app.

## Good first things to do

- **Backups:** turn on nightly backups.
- **Alerts:** phone alerts, so you hear about crashes.
- **Security:** check your score and fix what's red.

Everything stays between your PC and your server: no account and no cloud.
