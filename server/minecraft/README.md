# Minecraft extras (server side)

Everything that runs on the server for the Minecraft economy, kept here so it can be restored
or re-installed. Live copies are on the server; this folder is the source of truth.

| Here | On the server | What it is |
|---|---|---|
| `datapack/homelab/` | `/opt/homelab/minecraft/data/minecraft2/datapacks/homelab/` | `/trigger` commands: tpa, tphere, blackmarket, unlocks, help; unlock checks |
| `bin/homelab-bank` | `/opt/homelab/bin/homelab-bank` (cron every minute) | money side: balance checks, Black Market, paid teleports, refunds for locked buys, daily gear sell limit, unlocks from saved stats |
| `bin/homelab-market` | `/opt/homelab/bin/homelab-market` | supply-and-demand prices (currently switched off) |
| `rare-shop.json` | `/opt/homelab/rare-shop.json` | rare items, their groups, base prices and unlock rules (read by the bank helper) |
| `extras.json` | `/opt/homelab/extras.json` | teleport prices, Black Market multiplier and stock (the app's sliders) |
| `unlock-rules.json` + `build_unlocks.py` | `/opt/homelab/unlocks/` | **the one place to change what unlocks what** |

Also on the server (not here, holds player names): `/opt/homelab/rare-grants.json`, unlocks given by hand.

## Change an unlock rule
1. Edit `unlock-rules.json` (each group: `how` text and `need` options; any one option unlocks).
2. Copy it to the server: `scp unlock-rules.json build_unlocks.py debian:/opt/homelab/unlocks/`
3. On the server: `cd /opt/homelab/unlocks && python3 build_unlocks.py` (preview), then `python3 build_unlocks.py apply`
4. In game (or RCON): `/reload`. Players who already did the new thing are unlocked within a minute (from their saved stats).

## Restore everything
```
scp -r datapack/homelab debian:/opt/homelab/minecraft/data/minecraft2/datapacks/
scp bin/homelab-bank bin/homelab-market debian:/opt/homelab/bin/
scp rare-shop.json extras.json debian:/opt/homelab/
```
then `/reload` in game. The bank helper runs from cron: `* * * * * flock -n /tmp/homelab-bank.lock /opt/homelab/bin/homelab-bank # homelab-manager bank`.
