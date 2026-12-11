#!/bin/sh
# homelab-manager move-disk script 1
# Moves /opt/homelab/minecraft onto another disk (prepared by the app: one ext4
# partition labelled homelab-data), then mounts it at the same place so nothing
# else has to change. Runs as root in the host's namespaces (started by the app
# through Docker). Usage: homelab-move-disk /dev/sdb1
#
# 1. copy everything while the server keeps running (the slow part)
# 2. stop the server, copy what changed since (quick)
# 3. keep the old folder as /opt/homelab/minecraft-old-hdd, mount the new disk
#    at /opt/homelab/minecraft (and add it to /etc/fstab), start the server
# If anything fails, the old folder is put back and the server started again.

PART="$1"
MC=/opt/homelab/minecraft
OLD=/opt/homelab/minecraft-old-hdd
NEW=/mnt/homelab-new
STATE=/opt/homelab/move-disk.json

say() { echo "$(date -Is) $*"; }
stage() {
  printf '{"stage":"%s","note":"%s"}\n' "$1" "$(printf '%s' "$2" | tr -d '"\\' | tr '\n' ' ' | cut -c1-300)" > "$STATE.tmp" && mv -f "$STATE.tmp" "$STATE"
  say "$1 $2"
}

fail() {
  say "FAILED: $1"
  # Put things back the way they were.
  mountpoint -q "$NEW" && umount "$NEW"
  if [ -d "$OLD" ] && ! mountpoint -q "$MC"; then
    rmdir "$MC" 2>/dev/null
    [ -e "$MC" ] || mv "$OLD" "$MC"
  fi
  [ -f /etc/fstab.bak-homelab ] && grep -q "$MC" /etc/fstab && ! mountpoint -q "$MC" && cp -f /etc/fstab.bak-homelab /etc/fstab
  (cd "$MC" && docker compose up -d) >/dev/null 2>&1
  stage failed "$1. Nothing was lost: the server is back on the old disk."
  exit 1
}

say "Moving $MC to $PART"
case "$PART" in /dev/*) ;; *) fail "No disk given" ;; esac
[ -b "$PART" ] || fail "$PART isn't there"
[ "$(blkid -s LABEL -o value "$PART")" = homelab-data ] || fail "$PART wasn't prepared by the app"
UUID=$(blkid -s UUID -o value "$PART")
[ -n "$UUID" ] || fail "Couldn't read the disk's ID"
mountpoint -q "$MC" && fail "Minecraft is already on its own disk"
[ -e "$OLD" ] && fail "An old copy is still at $OLD"
[ -f "$MC/compose.yaml" ] || fail "$MC/compose.yaml is missing"

stage copying "Copying while the server keeps running"
mkdir -p "$NEW"
mount "$PART" "$NEW" || fail "Couldn't mount the new disk"
rsync -aHAX --delete "$MC/" "$NEW/" || fail "Copying failed"

stage stopping "Stopping the server to copy the last changes"
(cd "$MC" && docker compose stop) || fail "Couldn't stop the server"
rsync -aHAX --delete "$MC/" "$NEW/" || fail "The last copy failed"
sync
umount "$NEW" || fail "Couldn't unmount the new disk"
rmdir "$NEW" 2>/dev/null

stage switching "Switching to the new disk"
mv "$MC" "$OLD" || fail "Couldn't move the old folder aside"
mkdir "$MC" || fail "Couldn't make the new folder"
[ -f /etc/fstab.bak-homelab ] || cp -f /etc/fstab /etc/fstab.bak-homelab
grep -v "[[:space:]]$MC[[:space:]]" /etc/fstab > /etc/fstab.new && \
  echo "UUID=$UUID $MC ext4 defaults,noatime,nofail 0 2" >> /etc/fstab.new && \
  mv -f /etc/fstab.new /etc/fstab || fail "Couldn't update /etc/fstab"
systemctl daemon-reload 2>/dev/null
mount "$MC" || fail "Couldn't mount the new disk in place"
[ -f "$MC/compose.yaml" ] || { umount "$MC"; fail "The copy on the new disk looks wrong"; }

stage starting "Starting the server from the new disk"
(cd "$MC" && docker compose up -d) || fail "The server didn't start"
stage done "Minecraft now runs from the new disk. The old copy is kept at $OLD until you remove it."
