//! Drives: health (SMART) of every disk in the server, and moving the Minecraft
//! server onto another disk (an SSD) so the world loads faster.
//!
//! Reading SMART and formatting/mounting disks need root. The app has no sudo
//! password, so (like the disk clean-up) it uses Docker, which already has root:
//! - health: a small image with smartmontools (`homelab/smart`, built once),
//! - formatting: an alpine container with the disk passed in,
//! - moving: a script run in the host's own namespaces (nsenter), so the new mount
//!   and its /etc/fstab line are real and survive restarts.
//!
//! Safety: the system disk, disks with anything mounted, and swap are never
//! offered; formatting needs the disk's name typed in; the old copy of Minecraft
//! is kept (/opt/homelab/minecraft-old-hdd) until you remove it.

use serde::Serialize;
use serde_json::Value;

use crate::activity;
use crate::players::section;
use crate::ssh;

const SMART_IMAGE: &str = "homelab/smart:1";
const MOVE_SCRIPT: &str = include_str!("move_disk.sh");
const MOVE_PATH: &str = "/opt/homelab/bin/homelab-move-disk";
const MOVE_STATE: &str = "/opt/homelab/move-disk.json";
const OLD_COPY: &str = "/opt/homelab/minecraft-old-hdd";
const LABEL: &str = "homelab-data";

#[derive(Serialize, Debug, Default, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Drive {
    /// "sda"
    name: String,
    model: String,
    size: u64,
    ssd: bool,
    /// "sata", "nvme", "usb"…
    transport: String,
    /// Holds / (Debian itself).
    system: bool,
    /// Something on it is mounted or used as swap.
    in_use: bool,
    /// Where its partitions are mounted.
    mounts: Vec<String>,
    /// Already prepared by the app (one ext4 partition labelled homelab-data).
    prepared: bool,
    /// Its first partition, e.g. "/dev/sdb1".
    partition: Option<String>,
    health: Option<Health>,
}

#[derive(Serialize, Debug, Default, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Health {
    /// "good", "watch" or "bad".
    verdict: String,
    /// The drive's own pass/fail test.
    passed: Option<bool>,
    hours: Option<u64>,
    temperature: Option<i64>,
    /// Bad spots it has already swapped for spare ones.
    reallocated: Option<u64>,
    /// Spots it can't read right now (waiting to be swapped).
    pending: Option<u64>,
    uncorrectable: Option<u64>,
    /// Cable errors (usually a loose or bad SATA cable, not the disk).
    cable_errors: Option<u64>,
    /// SSD life left, percent.
    life_left: Option<u64>,
    notes: Vec<String>,
}

#[derive(Serialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct DrivesReport {
    drives: Vec<Drive>,
    /// SMART couldn't be read (the note says why).
    note: Option<String>,
    /// The Minecraft folder's size, bytes.
    minecraft_size: u64,
    /// Which disk the Minecraft folder is on now ("sda").
    minecraft_on: Option<String>,
    /// The copy left behind on the old disk after a move.
    old_copy: bool,
    moving: Option<MoveStatus>,
}

#[derive(Serialize, Debug, Default, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MoveStatus {
    /// "copying", "stopping", "switching", "starting", "done", "failed"
    stage: String,
    note: Option<String>,
    /// The mover is still running.
    active: bool,
}

const REPORT: &str = r###"
echo @@LSBLK@@; lsblk -J -b -o NAME,SIZE,TYPE,MOUNTPOINTS,MODEL,ROTA,TRAN,FSTYPE,LABEL,PATH 2>/dev/null
echo @@MCDEV@@; findmnt -n -o SOURCE -T /opt/homelab/minecraft 2>/dev/null
echo @@MCSIZE@@; du -sb /opt/homelab/minecraft 2>/dev/null | cut -f1
echo @@OLD@@; [ -d __OLD__ ] && echo yes
echo @@MOVE@@; cat __STATE__ 2>/dev/null; echo
echo @@MOVING@@; docker ps -q -f name=^homelab-move$ 2>/dev/null
echo @@SMART@@
if docker image inspect __IMAGE__ >/dev/null 2>&1 || printf 'FROM alpine:3\nRUN apk add --no-cache smartmontools\n' | timeout 120 docker build -q -t __IMAGE__ - >/dev/null 2>&1; then
  for d in $(lsblk -dn -o NAME,TYPE 2>/dev/null | awk '$2=="disk"{print $1}'); do
    echo "##DISK## $d"
    timeout 30 docker run --rm --privileged __IMAGE__ smartctl -j -a "/dev/$d" 2>/dev/null
  done
else
  echo NOIMAGE
fi
echo @@END@@
true
"###;

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn drives_report() -> Result<DrivesReport, String> {
    let script = REPORT.replace("__OLD__", OLD_COPY).replace("__STATE__", MOVE_STATE).replace("__IMAGE__", SMART_IMAGE);
    let out = ssh::run_script(script).await?;
    Ok(parse_report(&out))
}

fn parse_report(out: &str) -> DrivesReport {
    let mut r = DrivesReport::default();
    let tree: Value = serde_json::from_str(section(out, "LSBLK").trim()).unwrap_or_default();
    let mc_dev = section(out, "MCDEV").trim().to_string();
    r.minecraft_size = section(out, "MCSIZE").trim().parse().unwrap_or(0);
    r.old_copy = section(out, "OLD").trim() == "yes";

    for d in tree["blockdevices"].as_array().into_iter().flatten().filter(|d| d["type"] == "disk") {
        let name = d["name"].as_str().unwrap_or("").to_string();
        let mut drive = Drive {
            model: d["model"].as_str().unwrap_or("").trim().to_string(),
            size: d["size"].as_u64().unwrap_or(0),
            ssd: d["rota"].as_bool() == Some(false) || d["rota"].as_str() == Some("0") || d["rota"].as_u64() == Some(0),
            transport: d["tran"].as_str().unwrap_or("").to_string(),
            ..Default::default()
        };
        let parts: Vec<&Value> = d["children"].as_array().map(|c| c.iter().collect()).unwrap_or_default();
        // Everything on the disk, however deep (partitions, then LVM / encrypted / RAID volumes inside them).
        fn all<'a>(v: &'a Value, out: &mut Vec<&'a Value>) {
            out.push(v);
            for c in v["children"].as_array().into_iter().flatten() {
                all(c, out);
            }
        }
        let mut everything = Vec::new();
        all(d, &mut everything);
        for p in everything {
            // Part of an LVM group, RAID set, ZFS pool or encrypted volume: never a "spare" disk.
            if matches!(p["fstype"].as_str(), Some("LVM2_member" | "linux_raid_member" | "zfs_member" | "crypto_LUKS")) {
                drive.in_use = true;
            }
            for m in p["mountpoints"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                drive.in_use = true;
                if m == "/" {
                    drive.system = true;
                }
                drive.mounts.push(m.to_string());
            }
            if p["fstype"].as_str() == Some("swap") {
                drive.in_use = true;
            }
            if p["path"].as_str() == Some(mc_dev.as_str()) && !mc_dev.is_empty() {
                r.minecraft_on = Some(name.clone());
            }
        }
        if let Some(first) = parts.first() {
            drive.partition = first["path"].as_str().map(str::to_string);
            drive.prepared = parts.len() == 1 && first["label"].as_str() == Some(LABEL) && first["fstype"].as_str() == Some("ext4");
        }
        drive.name = name;
        r.drives.push(drive);
    }

    let smart = section(out, "SMART");
    if smart.trim() == "NOIMAGE" {
        r.note = Some("Couldn't set up the disk health checker (it downloads smartmontools once). Check the server is online and try again.".into());
    }
    for block in smart.split("##DISK## ").skip(1) {
        let (name, json) = block.split_once('\n').unwrap_or((block, ""));
        if let Some(d) = r.drives.iter_mut().find(|d| d.name == name.trim()) {
            d.health = parse_smart(json);
        }
    }

    let mv: Value = serde_json::from_str(section(out, "MOVE").trim()).unwrap_or_default();
    if let Some(stage) = mv["stage"].as_str() {
        r.moving = Some(MoveStatus { stage: stage.into(), note: mv["note"].as_str().map(str::to_string), active: !section(out, "MOVING").trim().is_empty() });
    }
    r
}

fn attr(v: &Value, id: u64) -> Option<u64> {
    v["ata_smart_attributes"]["table"].as_array()?.iter().find(|a| a["id"].as_u64() == Some(id)).and_then(|a| a["raw"]["value"].as_u64())
}

fn attr_norm(v: &Value, id: u64) -> Option<u64> {
    v["ata_smart_attributes"]["table"].as_array()?.iter().find(|a| a["id"].as_u64() == Some(id)).and_then(|a| a["value"].as_u64())
}

/// smartctl -j -a output -> what matters, in plain words.
fn parse_smart(json: &str) -> Option<Health> {
    let v: Value = serde_json::from_str(json.trim()).ok()?;
    if v["smart_status"].is_null() && v["ata_smart_attributes"].is_null() && v["nvme_smart_health_information_log"].is_null() {
        return None; // a DVD drive, a USB stick without SMART…
    }
    let nvme = &v["nvme_smart_health_information_log"];
    let mut h = Health {
        passed: v["smart_status"]["passed"].as_bool(),
        hours: v["power_on_time"]["hours"].as_u64().or_else(|| attr(&v, 9)),
        temperature: v["temperature"]["current"].as_i64(),
        reallocated: attr(&v, 5),
        pending: attr(&v, 197),
        uncorrectable: attr(&v, 198),
        cable_errors: attr(&v, 199),
        ..Default::default()
    };
    // SSD wear: NVMe says "percentage used"; SATA SSDs use one of a few attributes (normalised value = % left).
    h.life_left = nvme["percentage_used"].as_u64().map(|u| 100u64.saturating_sub(u)).or_else(|| [177u64, 231, 233, 202].iter().find_map(|id| attr_norm(&v, *id)).filter(|_| v["rotation_rate"].as_u64() == Some(0)));
    if let Some(e) = nvme["media_errors"].as_u64() {
        h.uncorrectable = Some(e);
    }

    let mut bad = false;
    let mut watch = false;
    if h.passed == Some(false) {
        bad = true;
        h.notes.push("The drive's own health test FAILED. Copy anything important off it now and replace it.".into());
    }
    match h.pending.unwrap_or(0) + h.uncorrectable.unwrap_or(0) {
        0 => {}
        n if n >= 10 => {
            bad = true;
            h.notes.push(format!("{n} spots can't be read. It's starting to fail: plan to replace it soon, and keep backups on."));
        }
        n => {
            watch = true;
            h.notes.push(format!("{n} spot{} can't be read right now. Keep an eye on it; if the number grows, replace the drive.", if n == 1 { "" } else { "s" }));
        }
    }
    match h.reallocated.unwrap_or(0) {
        0 => {}
        n if n >= 100 => {
            bad = true;
            h.notes.push(format!("It has already replaced {n} bad spots with spare ones. That's a lot: replace it soon."));
        }
        n => {
            watch = true;
            h.notes.push(format!("It has replaced {n} bad spot{} with spare ones. Fine for now, but watch it.", if n == 1 { "" } else { "s" }));
        }
    }
    if h.cable_errors.unwrap_or(0) > 0 {
        h.notes.push("Some cable errors were recorded. If the number keeps going up, reseat or swap the SATA cable.".into());
    }
    if let Some(l) = h.life_left {
        if l <= 10 {
            bad = true;
            h.notes.push(format!("Only {l}% of its life is left."));
        } else if l <= 30 {
            watch = true;
            h.notes.push(format!("{l}% of its life is left."));
        }
    }
    if let Some(t) = h.temperature {
        if t >= 55 {
            watch = true;
            h.notes.push(format!("It's hot ({t}°C). Check the fans and airflow."));
        }
    }
    if let Some(hours) = h.hours {
        let years = hours as f64 / 8766.0;
        if years >= 5.0 && h.life_left.is_none() {
            h.notes.push(format!("It has been running for about {years:.0} years in total. Old hard drives can fail without warning, so keep backups on."));
        }
    }
    h.verdict = if bad { "bad" } else if watch { "watch" } else { "good" }.into();
    Some(h)
}

/// The drive to use, checked again on the server right now: not the system
/// disk, nothing mounted, not swap.
async fn spare_drive(name: &str) -> Result<Drive, String> {
    if name.is_empty() || name.len() > 32 || !name.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err("That isn't a disk name.".into());
    }
    let out = ssh::run_script(REPORT.replace("__OLD__", OLD_COPY).replace("__STATE__", MOVE_STATE).replace("__IMAGE__", SMART_IMAGE)).await?;
    let r = parse_report(&out);
    let d = r.drives.into_iter().find(|d| d.name == name).ok_or("That disk isn't in the server any more.")?;
    if d.system {
        return Err("That's the disk Debian runs from. The app never formats it.".into());
    }
    Ok(d)
}

/// Erase a spare disk and make one ext4 partition on it, labelled homelab-data.
/// `confirm` must be the disk's name (e.g. "sdb").
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn drive_prepare(name: String, confirm: String) -> Result<String, String> {
    if confirm.trim() != name {
        return Err(format!("Type {name} to confirm. Everything on it will be erased."));
    }
    let d = spare_drive(&name).await?;
    if d.in_use {
        return Err(format!("Something on {name} is in use ({}). Unmount it first.", if d.mounts.is_empty() { "swap".to_string() } else { d.mounts.join(", ") }));
    }
    let dev = format!("/dev/{name}");
    let part = if name.ends_with(|c: char| c.is_ascii_digit()) { format!("{dev}p1") } else { format!("{dev}1") };
    // Two containers: the new partition only shows up in /dev for containers started after it exists.
    let out = ssh::run_script(format!(
        "timeout 300 docker run --rm --privileged alpine:3 sh -c 'set -e\n\
         apk add --no-cache -q sfdisk wipefs >/dev/null\n\
         wipefs -a -q {dev}\n\
         printf \"label: gpt\\ntype=linux\\n\" | sfdisk -q {dev}\n\
         echo PARTED' 2>&1\n\
         sleep 3\n\
         timeout 300 docker run --rm --privileged alpine:3 sh -c 'set -e\n\
         apk add --no-cache -q e2fsprogs >/dev/null\n\
         mkfs.ext4 -q -F -L {LABEL} -m 1 {part}\n\
         echo PREPARED' 2>&1\ntrue\n"
    ))
    .await?;
    if !out.contains("PREPARED") {
        return Err(format!("Formatting didn't finish: {}", out.trim().lines().last().unwrap_or("no reply")));
    }
    activity::log("server", &format!("Formatted {name} ({}) for Homelab Manager", d.model)).await;
    Ok(format!("{name} is ready. Now move Minecraft onto it."))
}

/// Copy the Minecraft server onto a prepared disk and switch to it.
/// Runs in the background; `drives_report` shows how it's going.
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn mc_move_to(name: String) -> Result<String, String> {
    let d = spare_drive(&name).await?;
    if !d.prepared {
        return Err(format!("Prepare {name} first (it erases it and sets it up)."));
    }
    if d.in_use {
        return Err(format!("{name} is already in use ({}).", d.mounts.join(", ")));
    }
    let part = d.partition.ok_or("No partition found on that disk.")?;
    if !part.starts_with("/dev/") || !part[5..].chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err("Unexpected partition name.".into());
    }
    let size = ssh::run("du -sb /opt/homelab/minecraft 2>/dev/null | cut -f1".into()).await?.trim().parse::<u64>().unwrap_or(0);
    if size > 0 && d.size < size + size / 5 {
        return Err("That disk is too small for the Minecraft folder (with some room to grow).".into());
    }
    if ssh::run(format!("[ -e {OLD_COPY} ] && echo yes; true")).await?.trim() == "yes" {
        return Err(format!("An old copy is still at {OLD_COPY}. Remove it first (it's from an earlier move)."));
    }
    ssh::run_with_input(
        format!("mkdir -p /opt/homelab/bin /opt/homelab/logs && cat > {MOVE_PATH}.tmp && chmod 755 {MOVE_PATH}.tmp && mv -f {MOVE_PATH}.tmp {MOVE_PATH}"),
        MOVE_SCRIPT.as_bytes().to_vec(),
    )
    .await?;
    // Runs as root in the host's namespaces, so the mount and /etc/fstab are the real ones.
    ssh::run(format!(
        "docker rm -f homelab-move >/dev/null 2>&1; echo '{{\"stage\":\"copying\"}}' > {MOVE_STATE}; \
         docker run -d --name homelab-move --privileged --pid=host alpine:3 nsenter -t 1 -m -u -n -i sh -c 'sh {MOVE_PATH} {part} >> /opt/homelab/logs/move-disk.log 2>&1' >/dev/null"
    ))
    .await?;
    activity::log("minecraft", &format!("Started moving the Minecraft server to {name} ({})", d.model)).await;
    Ok("Moving… The server keeps running while most of it is copied, then stops for a minute to switch over.".into())
}

/// After a move has worked: delete the copy left on the old disk.
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn mc_move_cleanup() -> Result<String, String> {
    let out = ssh::run("findmnt -n -o SOURCE /opt/homelab/minecraft 2>/dev/null; true".into()).await?;
    if out.trim().is_empty() {
        return Err("Minecraft isn't on its own disk, so the old copy is still needed.".into());
    }
    ssh::run(format!("[ -d {OLD_COPY} ] && docker run --rm -v /opt/homelab:/h alpine:3 rm -rf /h/minecraft-old-hdd; docker rm -f homelab-move >/dev/null 2>&1; true")).await?;
    activity::log("minecraft", "Deleted the old copy left on the hard drive after the move").await;
    Ok("Deleted the old copy. That space is free again.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    const LSBLK: &str = r#"{"blockdevices":[
      {"name":"sda","size":500107862016,"type":"disk","mountpoints":[null],"model":"WDC WD5000AAKX-75U6AA0","rota":true,"tran":"sata","fstype":null,"label":null,"path":"/dev/sda","children":[
        {"name":"sda1","size":487260160000,"type":"part","mountpoints":["/"],"model":null,"rota":true,"tran":null,"fstype":"ext4","label":null,"path":"/dev/sda1"},
        {"name":"sda5","size":12000000000,"type":"part","mountpoints":["[SWAP]"],"model":null,"rota":true,"tran":null,"fstype":"swap","label":null,"path":"/dev/sda5"}]},
      {"name":"sdb","size":128035676160,"type":"disk","mountpoints":[null],"model":"SAMSUNG MZ7LN128","rota":false,"tran":"sata","fstype":null,"label":null,"path":"/dev/sdb","children":[
        {"name":"sdb1","size":128000000000,"type":"part","mountpoints":["/opt/homelab/minecraft"],"model":null,"rota":false,"tran":null,"fstype":"ext4","label":"homelab-data","path":"/dev/sdb1"}]},
      {"name":"sr0","size":1073741312,"type":"rom","mountpoints":[null],"model":"TSSTcorp","rota":false,"tran":"sata","fstype":null,"label":null,"path":"/dev/sr0"}]}"#;

    const SMART_HDD: &str = r#"{"smart_status":{"passed":true},"power_on_time":{"hours":61000},"temperature":{"current":38},"rotation_rate":7200,
      "ata_smart_attributes":{"table":[{"id":5,"value":200,"raw":{"value":3}},{"id":197,"value":200,"raw":{"value":0}},{"id":198,"value":200,"raw":{"value":0}},{"id":199,"value":200,"raw":{"value":0}}]}}"#;

    #[test]
    fn report() {
        let out = format!("@@LSBLK@@\n{LSBLK}\n@@MCDEV@@\n/dev/sdb1\n@@MCSIZE@@\n5300000000\n@@OLD@@\nyes\n@@MOVE@@\n{{\"stage\":\"done\"}}\n@@MOVING@@\n\n@@SMART@@\n##DISK## sda\n{SMART_HDD}\n##DISK## sdb\n\n@@END@@\n");
        let r = parse_report(&out);
        assert_eq!(r.drives.len(), 2);
        let a = &r.drives[0];
        assert!(a.system && a.in_use && !a.ssd && !a.prepared);
        assert_eq!(a.mounts, vec!["/", "[SWAP]"]);
        let h = a.health.as_ref().unwrap();
        assert_eq!(h.verdict, "watch");
        assert_eq!(h.reallocated, Some(3));
        assert!(h.notes.iter().any(|n| n.contains("about 7 years")));
        let b = &r.drives[1];
        assert!(b.ssd && b.prepared && !b.system);
        assert_eq!(b.partition.as_deref(), Some("/dev/sdb1"));
        assert!(b.health.is_none());
        assert_eq!(r.minecraft_on.as_deref(), Some("sdb"));
        assert_eq!(r.minecraft_size, 5_300_000_000);
        assert!(r.old_copy);
        assert_eq!(r.moving, Some(MoveStatus { stage: "done".into(), note: None, active: false }));
    }

    #[test]
    fn failing_disk() {
        let h = parse_smart(r#"{"smart_status":{"passed":true},"rotation_rate":7200,"ata_smart_attributes":{"table":[{"id":197,"value":100,"raw":{"value":24}}]}}"#).unwrap();
        assert_eq!(h.verdict, "bad");
        let h = parse_smart(r#"{"smart_status":{"passed":true},"rotation_rate":0,"ata_smart_attributes":{"table":[{"id":177,"value":96,"raw":{"value":40}}]}}"#).unwrap();
        assert_eq!(h.verdict, "good");
        assert_eq!(h.life_left, Some(96));
        assert!(parse_smart("{}").is_none());
        assert!(parse_smart("").is_none());
    }

    #[test]
    fn move_script_is_shell() {
        assert!(MOVE_SCRIPT.starts_with("#!/bin/sh"));
    }
}
