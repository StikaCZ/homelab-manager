#!/bin/sh
# homelab-manager system helper setup 1
# One-time setup so Homelab Manager can install Debian updates and restart the PC.
# Run with:  sudo sh /opt/homelab/bin/homelab-system-setup.sh
# It copies the helper to /usr/local/sbin (owned by root, so nothing else can change it) and adds
# one sudo rule: USER may run that helper - and nothing else - without a password.
# Undo:  sudo rm /etc/sudoers.d/homelab-manager /usr/local/sbin/homelab-system
set -e
[ "$(id -u)" = 0 ] || { echo "Run with sudo"; exit 1; }
USER_NAME="${SUDO_USER:-}"
[ -n "$USER_NAME" ] && [ "$USER_NAME" != root ] || { echo "Run it with sudo from your own account (not as root)"; exit 1; }
SRC=/opt/homelab/bin/homelab-system
[ -f "$SRC" ] || { echo "$SRC is missing - open the PC & updates page in Homelab Manager first"; exit 1; }
head -2 "$SRC" | grep -q "homelab-manager system helper" || { echo "$SRC doesn't look like the Homelab Manager helper"; exit 1; }

install -o root -g root -m 0755 "$SRC" /usr/local/sbin/homelab-system
RULE=$(mktemp)
echo "$USER_NAME ALL=(root) NOPASSWD: /usr/local/sbin/homelab-system" > "$RULE"
visudo -cqf "$RULE" || { rm -f "$RULE"; echo "The sudo rule didn't check out; nothing changed"; exit 1; }
install -o root -g root -m 0440 "$RULE" /etc/sudoers.d/homelab-manager
rm -f "$RULE"
echo "OK  Homelab Manager can now update Debian and restart the PC (helper version $(/usr/local/sbin/homelab-system version))."
