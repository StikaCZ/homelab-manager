#!/bin/sh
# homelab-manager system helper 1
# Runs as root through one sudo rule (/etc/sudoers.d/homelab-manager), so Homelab Manager can
# keep Debian up to date and restart the PC without a password. It does only these things:
#   version              print this helper's version
#   check                refresh the package lists, list waiting updates, say if a restart is needed
#   upgrade              install all waiting updates (in the background, logged)
#   status               progress / result of the last upgrade
#   reboot [minutes]     restart the PC (default 1 minute, 0-60)
#   cancel-reboot        cancel a planned restart
# Root owns this file; the app can't change it. Installed by homelab-system-setup.sh.
set -u
PATH=/usr/sbin:/usr/bin:/sbin:/bin
VERSION=1
LOG=/var/log/homelab-system-update.log
STATE=/var/lib/homelab-system
mkdir -p "$STATE"

running() {
    [ -f "$STATE/pid" ] && kill -0 "$(cat "$STATE/pid")" 2>/dev/null
}

case "${1:-}" in
version)
    echo "$VERSION"
    ;;
check)
    if ! running; then
        apt-get update -qq >/dev/null 2>&1 || echo "@@warn The package lists couldn't be refreshed (no internet?)."
    fi
    [ -f /var/run/reboot-required ] && echo "@@reboot yes" || echo "@@reboot no"
    running && echo "@@running yes" || echo "@@running no"
    echo "@@kernel $(uname -r)"
    echo "@@os $(. /etc/os-release && echo "$PRETTY_NAME")"
    [ -f "$STATE/last" ] && echo "@@last $(cat "$STATE/last")"
    # name/suite version arch [upgradable from: old]
    apt list --upgradable 2>/dev/null | tail -n +2 | sed 's/^/@@pkg /'
    ;;
upgrade)
    if running; then
        echo "Already installing updates."
        exit 0
    fi
    : > "$LOG"
    setsid sh -c '
        echo $$ > '"$STATE"'/pid
        export DEBIAN_FRONTEND=noninteractive
        {
            echo "Started $(date)"
            apt-get update && \
            apt-get -y -o Dpkg::Options::=--force-confdef -o Dpkg::Options::=--force-confold full-upgrade && \
            apt-get -y autoremove --purge && apt-get clean
            code=$?
            echo "@@exit $code"
            echo "Finished $(date)"
        } >> '"$LOG"' 2>&1
        echo "$(date +%s) $code" > '"$STATE"'/last
        rm -f '"$STATE"'/pid
    ' < /dev/null > /dev/null 2>&1 &
    echo "Installing updates in the background."
    ;;
status)
    running && echo "@@running yes" || echo "@@running no"
    [ -f "$STATE/last" ] && echo "@@last $(cat "$STATE/last")"
    [ -f /var/run/reboot-required ] && echo "@@reboot yes" || echo "@@reboot no"
    [ -f "$LOG" ] && tail -n 40 "$LOG" | sed 's/^/@@log /'
    ;;
reboot)
    m="${2:-1}"
    case "$m" in ''|*[!0-9]*) echo "Minutes must be a number"; exit 2 ;; esac
    [ "$m" -le 60 ] || { echo "At most 60 minutes"; exit 2; }
    shutdown -r "+$m" "Restart from Homelab Manager" 2>&1
    echo "Restarting in $m minute(s)."
    ;;
cancel-reboot)
    shutdown -c 2>&1
    echo "Restart cancelled."
    ;;
*)
    echo "usage: homelab-system version|check|upgrade|status|reboot [minutes]|cancel-reboot"
    exit 2
    ;;
esac
