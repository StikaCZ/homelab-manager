# Fix-it guide

What to do when something breaks, in plain steps. You don't need any AI or special help for any of this.

---

## First: what looks after itself

You don't have to do anything for these. They keep working even if you never open the app.

- **Crashes and power cuts:** every server restarts by itself when the server PC comes back on.
- **Backups:** every night at 4am, each server is backed up on the server (`/opt/homelab/backups`).
  They are **only on the server** (copying them to your PC is switched off to save space; turn it back on in the app's Backups page if you want a second copy).
- **Updates:** switched on in the app's **Schedules** page; runs at 3:30am, with a backup first.
- **Alerts:** if a server crashes or the disk fills up, you get a message (if you set alerts up).

---

## The 3 tools you fix things with

1. **The app.** The **Servers** page shows "All good" or what's wrong, with a button to fix it.
   Each server has an **Overview**, **Logs** and **Backups & updates** tab.
2. **The web version.** The same app in any browser, even on your phone:
   `http://YOUR-SERVER-ADDRESS:8080`.
3. **SSH** (a terminal into the server), only for when the app can't reach the server at all:
   ```bash
   ssh YOUR-SERVER-ADDRESS
   ```

---

## Problem → fix

### The app says it can't connect to the server
1. Is the server PC switched on? Is its network cable plugged in? Turn it on and wait 2 minutes.
2. Did your router give it a new address? In the app: **Settings → Check the server's addresses**, then fix the **Home-network address**.
3. Still no? From a terminal: `ping YOUR-SERVER-ADDRESS`. No reply means it's a network or power problem, not the app.

### A game server won't start, or keeps crashing
1. Open it → **Logs**. The last red lines say why (often a mod, or "out of memory").
2. **Not enough memory:** stop a server you're not using (Rust, Terraria), then start it again.
3. **After adding or updating a mod:** **Mods** tab → switch off the newest mod → start again.
4. **Still broken:** **Backups & updates → Restore** the backup from before it broke.
   The app keeps a safety copy of the current data first, so a restore can't make things worse.

### Minecraft is laggy
- Open Minecraft → **Overview → Health & lag**. It says what's slow.
- If **Chunky** (world pre-generation) is running, pause it: Minecraft → **World** tab → **Chunky** → **Pause**.
- Restart Minecraft from the app (players get a 10-second warning in chat).

### Players can't join
- Check the address you gave them (the app's **Join** box shows the right one).
- From outside your home, they need the **public address** from the Join box (playit), not the `192.168…` one.
- Their game version and mods must match the server's. **Mods → Modpack for players → Save modpack** gives them a file to import.

### The shop prices went wrong
- Economy → **Edit shop → History & profiles → Restore** a version from before.
- Then in Minecraft, as an op: `/eco admin` → **Reload** (no restart needed).

### The disk is full
- **Disk space** page: shows what's big, with safe clean-up buttons.

### "Update the app" fails
- Nothing is lost: the version you're already running stays installed. Just keep using it.
- The message shows the last lines of the error and where the full log is.
  To go back to the last version that worked, run these in the project folder:
  ```bash
  git log --oneline -5
  ```
  ```bash
  git checkout <the code of the last good version>
  ```
  Then click **Update the app** again.

### The server PC died (broken disk, won't boot)
Backups are only kept on the server's disk, so if that disk died they're gone too. If you switched copying to your PC back on (Backups page), they're in `~/HomelabBackups`.
1. Install Linux (Debian) and Docker on the new or repaired server, following the README's **Install** section.
2. Open the app, connect it to the new server, and add the same servers again.
3. For each server: **Backups & updates → Restore** and pick the newest backup.
   Restore only works from backups on the server, so copy the files from `~/HomelabBackups/<server>/`
   to `/opt/homelab/backups/<server>/` on the new server first.

---

## Handy commands (only if the app can't do it)

Run these after `ssh YOUR-SERVER-ADDRESS`. Each one is safe on its own.

What's running and what's stopped:
```bash
docker ps -a
```
Restart one server (here: Minecraft):
```bash
docker restart minecraft
```
The last 100 lines of a server's log:
```bash
docker logs --tail 100 minecraft
```
Free disk space:
```bash
df -h /
```
Start the web app again if it's stopped:
```bash
docker start homelab-manager
```
Restart the whole server PC:
```bash
sudo reboot
```

---

## Where things are

| What | Where |
|---|---|
| Each server's files | `/opt/homelab/<server>/` on the server |
| Backups (on the server) | `/opt/homelab/backups/<server>/` |
| Minecraft world, mods, configs | `/opt/homelab/minecraft/data/` |
| Shop prices (EconomyCraft) | `/opt/homelab/minecraft/data/config/economycraft/prices.json` (old versions sit next to it) |
| Logs of the app's background jobs | `/opt/homelab/logs/` |
| The app's own code | the project folder on your PC, and on GitHub |

---

## Getting help from people

When you ask someone (a friend, a Discord, Reddit), send:
1. **What you did** just before it broke.
2. **A screenshot of the error**, or the last 30 lines from the server's **Logs** tab.
3. **Which server and version** (it's on the server's **Overview**).

Good places: the Discord of the mod that's failing (its Modrinth page links to it), r/admincraft
(Minecraft servers), r/selfhosted and r/homelab (Docker and Linux).
