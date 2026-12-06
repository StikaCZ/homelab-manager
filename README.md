# Homelab Manager

A desktop app for running a home server without the terminal. Game servers,
Jellyfin, backups and more, in Docker on a Linux server, managed from your PC.

It connects to your server over SSH (with your own key, or one it makes just for
itself). No account, no cloud: everything stays between your PC and your server.

## What it does

- **Servers at a glance:** start, stop and restart everything; live CPU, memory and disk.
  A health strip tells you when something crashed or the disk is filling up.
- **Add a server in a minute:** a catalog of games (Valheim, Palworld, Satisfactory,
  Project Zomboid, Enshrouded, V Rising, Core Keeper, 7 Days to Die, CS2, Minecraft
  Paper/Bedrock/Modrinth modpacks…) and apps (Vaultwarden, Immich, Nextcloud,
  Pi-hole, AdGuard Home, Home Assistant, Paperless-ngx, Gitea, Navidrome, Homepage, VS Code…). You can also paste your own compose file.
- **Players:** who's online, kick/ban/whitelist, play history with playtime, IP bans,
  join notifications to your phone or Discord.
- **Friends can join:** each game shows how to join at home, over Tailscale, or from
  anywhere with one click on **Make it public** (a free [playit.gg](https://playit.gg) tunnel).
- **Mods:** Minecraft (Modrinth), Terraria/tModLoader (Steam Workshop) and Rust (uMod) search and install.
- **Backups:** one click, nightly, a copy on your PC, restore in two clicks;
  automatic updates with a backup first.
- **Jellyfin:** drop films and shows onto the app and they're named and filed
  for Jellyfin; recently added and who's watching on the dashboard.
- **Alerts and a weekly summary** to your phone ([ntfy](https://ntfy.sh)) and/or Discord.
- **Status page** for your players, **schedules**, **disk clean-up**, and a
  **security check** with a score and fixes.
- Make it yours: name your homelab, pick an icon, a colour and one of 8 designs.

## Install

Download from **Releases**:

- **`.deb`** for Debian, Ubuntu, Mint or Pop!_OS: `sudo apt install ./Homelab*.deb`
- **`.AppImage`** for any Linux: make it executable (`chmod +x Homelab*.AppImage`) and run it.

### What you need

- **Your PC:** Linux with `ssh` and `rsync`.
- **A server:** an always-on Linux machine on your network (an old PC is fine), with SSH,
  Docker, `python3` and `cron`. Debian or Ubuntu is easiest. Everything the app adds runs
  in Docker under `/opt/homelab/<name>/`.

## Web version (Docker)

The same app in a browser, from any computer or phone (Windows and Mac too). Run it
on your server, or any always-on machine:

```yaml
# compose.yaml
services:
  homelab-manager:
    image: ghcr.io/stikacz/homelab-manager:latest
    container_name: homelab-manager
    ports:
      - "8080:8080"
    volumes:
      - data:/data
    restart: unless-stopped
volumes:
  data:
```

`docker compose up -d`, then open `http://<server>:8080`:

1. **Choose a password.** The page controls your server, so it always asks for one.
2. In the setup, pick **A key just for this app**, create it, and run the one command it
   shows **on the server** (it adds the key to `~/.ssh/authorized_keys`).
3. Enter the server as `user@address` (its home network address, not `localhost`).

When a new version is released, the web version says so in its sidebar: **Settings → Update** pulls it and restarts by itself (or run `docker compose pull && docker compose up -d`). Keep port 8080 to your home
network or Tailscale; don't make it public. Not in the web version yet: dragging films
onto the app (use Jellyfin's own upload or a shared folder) and the "Update the app" button.

## First start

1. **Welcome:** name your homelab and pick a look.
2. **Connect:** enter the server as `user@address`. Choose **A key just for this app**,
   create it, and run the one `ssh-copy-id` command it shows (asks for the server password once).
3. **Connect & check** tests Docker, your Docker access and `/opt/homelab`, with a
   copy-paste fix for anything missing.

Then press **Add server**. Good first steps: turn on **nightly backups**, **alerts**,
and look at the **Security** page.

The app never asks for or stores your server password. Things that need `sudo` are shown
as a command for you to run yourself.

## Servers you already have

Already running servers with Docker Compose elsewhere (Dockge's `/opt/stacks`, Portainer,
a folder in your home)? **Add server → Servers you already have** finds them and moves each
into `/opt/homelab/<name>/` with its data: it's stopped for a few seconds, moved, and started
again. Folders owned by root get a one-line `sudo` command to run instead.

A stack appears when its containers were started by `docker compose` from
`/opt/homelab/<name>/compose.yaml`. Optional labels on a service:

```yaml
labels:
  homelab.name: "Jellyfin"                  # display name
  homelab.url: "http://192.168.1.50:8096"   # adds an "Open" button
  homelab.backup: "/config"                 # what to back up (paths inside the container); "skip" for none
```

**Minecraft** (folder `minecraft`, `itzg/minecraft-server`): for the Players tab's live list
and kick/ban, turn on RCON in `data/server.properties`: `enable-rcon=true` and an `rcon.password`.

### Terraria console

For the Players tab on a tModLoader server (folder `terraria`), the server reads its
console from a pipe so the app can send `playing`, `kick` and `ban`. In its compose file:

```yaml
    entrypoint: ["bash", "-c"]
    command:
      - >-
        rm -f /tmp/console; mkfifo /tmp/console; exec 3<>/tmp/console;
        exec bash ./start-tModLoaderServer.sh -nosteam -config /path/to/serverconfig.txt <&3
    tty: true
    stdin_open: true
```

## Build from source

Needs Node.js, Rust and the Tauri build tools (`webkit2gtk-4.1`).

```bash
./run.sh               # dev mode with live reload
./install.sh           # release build + app launcher entry (./install.sh --remove to uninstall)
./make-installer.sh    # AppImage + .deb into installers/
docker build -t homelab-manager .   # the web version
npm run dev            # UI only in a browser at http://127.0.0.1:1420, with sample data
cd src-tauri && cargo test
```

Optional: list old folders you'd like offered for deletion on the Disk page in
`~/.config/homelab-manager/leftovers.txt`, one per line as `path<TAB>description`.
