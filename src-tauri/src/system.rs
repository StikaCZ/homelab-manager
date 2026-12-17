//! PC & updates: Debian updates and restarting the server PC from the app.
//!
//! Updating needs root, and the app connects as a normal user. So a small helper
//! (homelab-system.sh) is installed once, owned by root, plus one sudo rule that lets
//! this user run that helper (and nothing else) without a password. The app writes the
//! helper and its setup script to /opt/homelab/bin; the owner runs the setup once
//! with sudo. Without it the page shows that one command.

use serde::Serialize;

use crate::ssh;

const HELPER: &str = include_str!("homelab-system.sh");
const SETUP: &str = include_str!("homelab-system-setup.sh");
/// Must match VERSION in homelab-system.sh.
const HELPER_VERSION: &str = "1";
const STAGED: &str = "/opt/homelab/bin/homelab-system";
const SETUP_PATH: &str = "/opt/homelab/bin/homelab-system-setup.sh";
const ROOT_HELPER: &str = "/usr/local/sbin/homelab-system";

#[derive(Serialize, Debug, Clone, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct SystemPackage {
    name: String,
    from: String,
    to: String,
    /// From the Debian security archive.
    security: bool,
}

#[derive(Serialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct SystemUpdates {
    /// The helper is installed and the sudo rule works.
    ready: bool,
    /// Installed, but an older helper than this app ships (re-run the setup).
    outdated: bool,
    /// The one command to run (with sudo) when not ready.
    setup_command: String,
    packages: Vec<SystemPackage>,
    reboot_required: bool,
    /// Updates are being installed right now.
    running: bool,
    /// Last install: (unix time, exit code).
    last_time: Option<i64>,
    last_ok: Option<bool>,
    /// The end of the install log.
    log: Vec<String>,
    os: String,
    kernel: String,
    warning: Option<String>,
}

/// Write the helper and setup script where the owner can find them (user-owned copies;
/// the setup copies the helper to a root-owned place).
async fn stage() -> Result<(), String> {
    ssh::run_with_input(format!("mkdir -p /opt/homelab/bin && cat > {STAGED}.tmp && mv -f {STAGED}.tmp {STAGED} && chmod 755 {STAGED}"), HELPER.as_bytes().to_vec()).await?;
    ssh::run_with_input(format!("cat > {SETUP_PATH}.tmp && mv -f {SETUP_PATH}.tmp {SETUP_PATH} && chmod 755 {SETUP_PATH}"), SETUP.as_bytes().to_vec()).await?;
    Ok(())
}

async fn helper(args: &str) -> Result<String, String> {
    ssh::run(format!("sudo -n {ROOT_HELPER} {args} 2>&1")).await
}

fn parse(out: &str, u: &mut SystemUpdates) {
    for line in out.lines() {
        let Some(rest) = line.strip_prefix("@@") else { continue };
        let (key, val) = rest.split_once(' ').unwrap_or((rest, ""));
        match key {
            "reboot" => u.reboot_required = val == "yes",
            "running" => u.running = val == "yes",
            "kernel" => u.kernel = val.to_string(),
            "os" => u.os = val.to_string(),
            "warn" => u.warning = Some(val.to_string()),
            "log" => u.log.push(val.to_string()),
            "last" => {
                let mut it = val.split_whitespace();
                u.last_time = it.next().and_then(|t| t.parse().ok());
                u.last_ok = it.next().map(|c| c == "0");
            }
            "pkg" => {
                if let Some(p) = parse_pkg(val) {
                    u.packages.push(p);
                }
            }
            _ => {}
        }
    }
    u.packages.sort_by(|a, b| b.security.cmp(&a.security).then(a.name.cmp(&b.name)));
}

/// "tailscale/unknown 1.92.3 amd64 [upgradable from: 1.90.1]"
fn parse_pkg(line: &str) -> Option<SystemPackage> {
    let (name_suite, rest) = line.split_once(' ')?;
    let (name, suite) = name_suite.split_once('/').unwrap_or((name_suite, ""));
    let to = rest.split_whitespace().next().unwrap_or("").to_string();
    let from = rest.split("upgradable from: ").nth(1).map(|s| s.trim_end_matches(']').trim().to_string()).unwrap_or_default();
    Some(SystemPackage { name: name.to_string(), from, to, security: suite.contains("security") })
}

/// What's waiting, whether a restart is needed, and how the last install went.
/// `refresh` also downloads the latest package lists (slower).
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn system_updates_get(refresh: bool) -> Result<SystemUpdates, String> {
    let mut u = SystemUpdates { setup_command: format!("ssh -t {} sudo sh {SETUP_PATH}", ssh::host()), ..Default::default() };
    let version = helper("version").await.unwrap_or_default();
    let version = version.trim();
    if version.is_empty() || version.contains("password") || version.contains("not found") || version.contains("sudo") || version.parse::<u32>().is_err() {
        stage().await?;
        return Ok(u);
    }
    u.ready = true;
    if version != HELPER_VERSION {
        u.outdated = true;
        stage().await?;
    }
    let out = helper(if refresh { "check" } else { "status" }).await?;
    parse(&out, &mut u);
    if refresh {
        // check doesn't print the log; status does
        let st = helper("status").await.unwrap_or_default();
        let mut s = SystemUpdates::default();
        parse(&st, &mut s);
        u.log = s.log;
    }
    Ok(u)
}

/// Install every waiting update (in the background on the server; poll system_updates_get).
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn system_updates_install() -> Result<String, String> {
    let out = helper("upgrade").await?;
    crate::activity::log("server", "Debian updates started from the app").await;
    Ok(out.trim().to_string())
}

/// Restart the server PC in `minutes` (0-60). Minecraft is saved first.
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn system_reboot(minutes: u32) -> Result<String, String> {
    if minutes > 60 {
        return Err("At most 60 minutes.".into());
    }
    if minutes > 0 {
        let _ = crate::gamerules::rcon("minecraft", &[format!("say The server PC restarts in {minutes} minute(s).")]).await;
    }
    // Save the world now; Docker stops every container cleanly when the PC shuts down.
    let _ = crate::docker::prepare_minecraft_stop("minecraft").await;
    let out = helper(&format!("reboot {minutes}")).await?;
    crate::activity::log("server", &format!("PC restart in {minutes} min, started from the app")).await;
    Ok(out.trim().lines().last().unwrap_or("Restarting.").to_string())
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn system_reboot_cancel() -> Result<String, String> {
    let out = helper("cancel-reboot").await?;
    let _ = ssh::run("rm -f /opt/homelab/chunky-hold".into()).await;
    Ok(out.trim().lines().last().unwrap_or("Cancelled.").to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_helper_output() {
        let out = "@@reboot yes\n@@running no\n@@kernel 6.12.107+deb13-amd64\n@@os Debian GNU/Linux 13 (trixie)\n@@last 1797100000 0\n\
            @@pkg tailscale/unknown 1.92.3 amd64 [upgradable from: 1.90.1]\n\
            @@pkg libunbound8/stable-security 1.22.0-2+deb13u1 amd64 [upgradable from: 1.22.0-2]\n";
        let mut u = SystemUpdates::default();
        parse(out, &mut u);
        assert!(u.reboot_required && !u.running);
        assert_eq!(u.last_ok, Some(true));
        assert_eq!(u.packages.len(), 2);
        assert_eq!(u.packages[0].name, "libunbound8"); // security first
        assert!(u.packages[0].security);
        assert_eq!((u.packages[1].from.as_str(), u.packages[1].to.as_str()), ("1.90.1", "1.92.3"));
    }

    #[test]
    fn helper_version_matches() {
        assert!(HELPER.contains(&format!("VERSION={HELPER_VERSION}")));
        assert!(HELPER.starts_with("#!/bin/sh\n# homelab-manager system helper"));
        assert!(SETUP.contains("visudo -cqf"));
    }
}
