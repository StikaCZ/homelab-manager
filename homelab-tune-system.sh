#!/bin/sh
# Homelab Manager: system tuning for a home server with a hard disk (game servers + media).
# Run once with:  sudo sh /opt/homelab/bin/homelab-tune-system.sh
# Safe to run again. Every change is listed; undo notes at the bottom.
set -e
[ "$(id -u)" = 0 ] || { echo "Run with sudo"; exit 1; }

# 1) Memory: keep Minecraft/Java in RAM instead of swapping it to the slow disk; smoother disk writes.
cat > /etc/sysctl.d/90-homelab.conf <<CONF
vm.swappiness = 10
vm.dirty_background_ratio = 5
vm.dirty_ratio = 10
CONF
sysctl -q --system && echo "OK  swappiness 10, smaller write bursts"

# 2) System logs: cap at 200 MB (were 650 MB).
mkdir -p /etc/systemd/journald.conf.d
printf "[Journal]\nSystemMaxUse=200M\n" > /etc/systemd/journald.conf.d/homelab.conf
systemctl restart systemd-journald && journalctl --vacuum-size=200M -q && echo "OK  system logs capped at 200 MB"

# 3) Disk: stop writing "last read" times on every file read (noatime) - fewer writes on the HDD.
if ! awk '$2=="/" {print $4}' /etc/fstab | grep -q noatime; then
  cp -p /etc/fstab /etc/fstab.before-homelab
  awk '$2=="/" && $1!~/^#/ {sub(/errors=remount-ro/, "noatime,errors=remount-ro")} {print}' /etc/fstab.before-homelab > /etc/fstab
fi
systemctl daemon-reload
mount -o remount,noatime / && echo "OK  noatime on /"

# 4) Disk: read ahead more on the spinning disk (faster world/chunk loading).
echo 'ACTION=="add|change", KERNEL=="sd[a-z]", ATTR{queue/rotational}=="1", ATTR{queue/read_ahead_kb}="1024"' > /etc/udev/rules.d/60-homelab-readahead.rules
for d in /sys/block/sd*; do [ "$(cat $d/queue/rotational)" = 1 ] && echo 1024 > $d/queue/read_ahead_kb; done
echo "OK  disk read-ahead 1 MB"

# 4b) Disk: BFQ scheduler on the spinning disk - shares it fairly, so a big download or backup
#     doesn't make Minecraft chunk loading or Jellyfin playback stutter.
modprobe bfq 2>/dev/null || true
echo bfq > /etc/modules-load.d/homelab-bfq.conf
echo 'ACTION=="add|change", KERNEL=="sd[a-z]", ATTR{queue/rotational}=="1", ATTR{queue/scheduler}="bfq"' > /etc/udev/rules.d/61-homelab-bfq.rules
for d in /sys/block/sd*; do [ "$(cat $d/queue/rotational)" = 1 ] && echo bfq > $d/queue/scheduler 2>/dev/null || true; done
echo "OK  BFQ disk scheduler on hard disks"

# 5) Docker: keep container logs small (applies to containers created from now on).
if [ ! -f /etc/docker/daemon.json ]; then
  printf "{\n  \"log-driver\": \"json-file\",\n  \"log-opts\": {\"max-size\": \"20m\", \"max-file\": \"3\"}\n}\n" > /etc/docker/daemon.json
  echo "OK  Docker log size limit (takes effect for each container when it is next recreated)"
fi

# 6) Services a headless server doesn't need (printing, modems, bluetooth, laptop power/GPU
#    switching, desktop disk automount). Each one costs RAM and wakes up now and then.
for u in cups.service cups-browsed.service cups.socket cups.path ModemManager.service bluetooth.service \
         switcheroo-control.service power-profiles-daemon.service udisks2.service accounts-daemon.service; do
  if systemctl list-unit-files "$u" >/dev/null 2>&1 && systemctl is-enabled -q "$u" 2>/dev/null; then
    systemctl disable --now "$u" >/dev/null 2>&1 && echo "OK  turned off $u"
  fi
done

# 7) Old backup timers you want off: list them in OLD_TIMERS (e.g. OLD_TIMERS="mc-backup.timer"). Files are kept.
for t in ${OLD_TIMERS:-}; do
  if systemctl is-enabled -q "$t" 2>/dev/null || systemctl is-active -q "$t" 2>/dev/null; then
    systemctl disable --now "$t" >/dev/null 2>&1; echo "OK  turned off old $t (files kept)"
  fi
done
systemctl reset-failed >/dev/null 2>&1 || true

# 8) Let the user who ran sudo read system logs (so Homelab Manager can show disk and kernel errors).
U="${SUDO_USER:-}"
if [ -n "$U" ] && [ "$U" != root ]; then
  id -nG "$U" | grep -qw adm || { usermod -aG adm,systemd-journal "$U" && echo "OK  $U can read system logs"; }
fi

# 9) Disk health report for the system disk.
SYSDISK="/dev/$(lsblk -no PKNAME "$(findmnt -no SOURCE /)" 2>/dev/null | head -1)"
if command -v smartctl >/dev/null && [ -b "$SYSDISK" ]; then
  echo "--- Disk health ($SYSDISK) ---"
  smartctl -H "$SYSDISK" | grep -i "overall-health"
  smartctl -A "$SYSDISK" | awk '$2 ~ /Reallocated_Sector_Ct|Current_Pending_Sector|Offline_Uncorrectable|Power_On_Hours|Reallocated_Event_Count|UDMA_CRC_Error_Count/ {printf "    %-24s %s\n", $2, $10}'
fi
echo "--- Updates waiting (install with: sudo apt upgrade - restarts Docker, so all apps restart once) ---"
apt list --upgradable 2>/dev/null | tail -n +2 | cut -d/ -f1 | tr "\n" " "; echo

echo "Done. Undo: delete /etc/sysctl.d/90-homelab.conf, /etc/systemd/journald.conf.d/homelab.conf,"
echo "/etc/udev/rules.d/60-homelab-readahead.rules, /etc/udev/rules.d/61-homelab-bfq.rules, /etc/modules-load.d/homelab-bfq.conf,"
echo "/etc/docker/daemon.json; restore /etc/fstab.before-homelab. Services: sudo systemctl enable --now <name>."
