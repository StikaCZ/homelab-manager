# Homelab Manager

**Run your home server without the terminal.** Game servers, Jellyfin, backups and more,
all from one app on your PC, or from any browser.

No account, no cloud: the app talks straight to your server.

---

## What you need

- **A server:** any always-on Linux computer at home: an old PC, a mini PC, a NAS that runs Docker or a Raspberry Pi 4/5.
- **Your PC:** Linux, to use the desktop app. **Or** any computer or phone, to use the web version.

### Works on

| | Supported |
|---|---|
| **Server processor** | Intel/AMD (x86-64), ARM64 (Raspberry Pi 4/5, ARM mini PCs and cloud servers), 32-bit ARM (older Pis, web version only) |
| **Server Linux** | Debian, Ubuntu, Raspberry Pi OS, Mint, Fedora, Rocky/Alma/RHEL, Arch, openSUSE, Alpine. The setup shows the right install commands for yours. |
| **Desktop app** | Linux on x64 or ARM64: `.deb` (Ubuntu, Debian, Mint, Pop!_OS), `.rpm` (Fedora, openSUSE), `.AppImage` (anything else) |
| **Web version** | Any browser: Windows, Mac, Linux, phones and tablets |

A few game servers (Valheim, Satisfactory, CS2, Project Zomboid, Enshrouded, V Rising, Core Keeper,
7 Days to Die) only exist for Intel/AMD processors, so they're greyed out on ARM servers. Minecraft,
Terraria, Palworld and all the apps run on ARM too.

---

## Install

Pick **one**.

### Option A: Desktop app (Linux)

1. Go to **[Releases](https://github.com/StikaCZ/homelab-manager/releases/latest)**.
2. Download the file for your system: `amd64`/`x86_64` for most PCs, `arm64`/`aarch64` for ARM (like a Raspberry Pi).

   | Your Linux | Download | Then |
   |---|---|---|
   | Ubuntu, Debian, Mint, Pop!_OS | the `.deb` | `sudo apt install ./Homelab*.deb` |
   | Fedora, openSUSE | the `.rpm` | `sudo dnf install ./Homelab*.rpm` (openSUSE: `sudo zypper install ./Homelab*.rpm`) |
   | Anything else | the `.AppImage` | right-click → Properties → allow running as a program, then double-click it |

3. Open **Homelab Manager** from your app menu.

### Option B: Web version (any computer or phone)

Runs in Docker on your server (Intel/AMD or ARM), and you open it in a browser.
**On the server**, logged in as your normal user, run this one command:

```bash
curl -fsSL https://raw.githubusercontent.com/StikaCZ/homelab-manager/main/docker/install.sh | bash
```

It sets up everything for you (Docker if it's missing, SSH, the app's own login key), then prints the
address to open, like `http://192.168.1.30:8080`. Open it and choose a password. That's it: no setup steps.

> Keep that port to your home network (or Tailscale). Don't put it on the internet: this page controls your server.

<details>
<summary>Or set it up by hand</summary>

Save [this compose file](https://raw.githubusercontent.com/StikaCZ/homelab-manager/main/docker/compose.yaml)
on the server, run `docker compose up -d`, open `http://<server>:8080`, choose a password, and follow
the setup: pick **A key just for this app** and run the command it shows **on the server**.
</details>

---

## First start

The app walks you through it:

1. **Welcome:** give your homelab a name and pick a look.
2. **Connect:** enter your server as `you@192.168.1.50` (your username and the server's address).
   Pick **A key just for this app**, press **Create**, then run the one command it shows.
3. **Connect & check:** it checks Docker and everything else, and shows a copy-paste fix for anything missing.

Then press **Add server** and pick something. Good first steps: turn on **nightly backups**
and **alerts**, and open the **Security** page.

The app never asks for your server password. Anything that needs `sudo` is shown as a command for you to run.

---

## What it does

| Feature | What you get |
|---|---|
| **Servers at a glance** | Start, stop, restart. Live CPU, memory and disk. A warning when something crashes or the disk fills up. |
| **Add a server in a minute** | Games: Minecraft, Terraria, Rust, Valheim, Palworld, Satisfactory, CS2, Project Zomboid and more. Apps: Jellyfin, Pi-hole, Immich, Nextcloud, Home Assistant, Paperless-ngx, Vaultwarden and more. Or paste your own compose file. |
| **Friends can join** | Each game shows its address for home, Tailscale and the internet: **Open on my router** (automatic port forwarding) or **Make it public** (a free playit.gg tunnel). |
| **Players** | Who's online, kick, ban, whitelist, play history, and a ping when someone joins. |
| **Mods** | Search and install for Minecraft, Terraria (tModLoader) and Rust. |
| **Backups** | One click or every night, a copy on your PC, restore in two clicks. Automatic updates make a backup first. |
| **Jellyfin** | Drop films and shows onto the app and they're named and filed for you. |
| **Alerts** | To your phone or Discord, plus a weekly summary. |
| **Make it yours** | Your name, icon and colour, 18 designs, fonts, your own wallpaper (pictures or videos) and live backgrounds. |

Already have servers made with Docker Compose (Dockge, Portainer…)? **Add server → Servers you already have** moves them in, data and all.

---

## Updating

- **Desktop app:** download the new version from [Releases](https://github.com/StikaCZ/homelab-manager/releases/latest) and install it the same way.
- **Web version:** when there's a new version, the sidebar says so. Press **Update** and it restarts by itself.
  (Running the install command again also updates it, and keeps your settings.)

---

## Help

<details>
<summary><b>"Can't talk to the server"</b></summary>

Check the server is on, and try `ssh you@your-server` in a terminal. If that asks for a password,
run the setup again (**Settings → Run the setup wizard**) and use **A key just for this app**.
</details>

<details>
<summary><b>My friends can't join a game</b></summary>

At home, use the **At home** address. From outside, open the game's card → **How to join**, then press
**Open on my router** (your router needs UPnP switched on) or **Make it public** (free playit.gg account).
</details>

<details>
<summary><b>Where are my servers' files?</b></summary>

On the server, in `/opt/homelab/<name>/`. Each one is a normal Docker Compose folder.
</details>

---

## Advanced

<details>
<summary>Labels for servers you add yourself</summary>

A server shows up in the app when it's started by `docker compose` from `/opt/homelab/<name>/compose.yaml`.
Optional labels:

```yaml
labels:
  homelab.name: "Jellyfin"                  # name on the card
  homelab.url: "http://192.168.1.50:8096"   # adds an "Open" button
  homelab.backup: "/config"                 # what to back up (inside the container); "skip" for none
```
</details>

<details>
<summary>Minecraft and Terraria player lists</summary>

**Minecraft** (`itzg/minecraft-server`): turn on RCON in `data/server.properties`
(`enable-rcon=true` and an `rcon.password`) for the live player list and kick/ban.

**Terraria** (tModLoader, folder `terraria`): the app sends commands through a pipe. In its compose file:

```yaml
    entrypoint: ["bash", "-c"]
    command:
      - >-
        rm -f /tmp/console; mkfifo /tmp/console; exec 3<>/tmp/console;
        exec bash ./start-tModLoaderServer.sh -nosteam -config /path/to/serverconfig.txt <&3
    tty: true
    stdin_open: true
```
</details>

<details>
<summary>Build it yourself</summary>

Needs Node.js, Rust and the Tauri build tools (`webkit2gtk-4.1`).

```bash
./run.sh                              # try it with live reload
./install.sh                          # build and add to your app menu (--remove to uninstall)
./make-installer.sh                   # .AppImage and .deb into installers/
docker build -t homelab-manager .     # the web version
npm run dev                           # just the pages, in a browser, with sample data
cd src-tauri && cargo test
```
</details>
