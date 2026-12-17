//! Keep the scripts the app installed on the server up to date.
//!
//! Scripts (player recorder, weekly summary, status page, automatic updates,
//! router ports) are only written when you switch a feature on, so after an
//! app update the server could keep running old versions. On connecting, the
//! app compares a fingerprint of its scripts with the one saved on the server
//! and rewrites the scripts that are installed there if they differ. Features
//! you never switched on stay off: missing scripts aren't added.

use crate::ssh;

const STAMP: &str = "/opt/homelab/bin/.homelab-manager-scripts";

fn scripts() -> Vec<(&'static str, String)> {
    vec![
        (crate::history::SCRIPT_PATH, crate::history::RECORDER.to_string()),
        (crate::weekly::SCRIPT_PATH, crate::weekly::SUMMARY.to_string()),
        (crate::statuspage::GEN_PATH, crate::statuspage::GENERATOR.to_string()),
        (crate::autoupdate::SCRIPT_PATH, crate::autoupdate::script()),
        (crate::upnp::SCRIPT_PATH, crate::upnp::SCRIPT.to_string()),
        ("/opt/homelab/bin/homelab-gamewatch", include_str!("gamewatch.py").to_string()),
        (crate::alerts::SCRIPT_PATH, crate::alerts::CHECKER.replace("__HM_SH__", crate::docker::HM_SH)),
        (crate::ipban::SYNC_PATH, crate::ipban::SYNC.to_string()),
    ]
}

/// FNV-1a: a short fingerprint that's the same on every build of the same scripts.
fn fingerprint(list: &[(&str, String)]) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for (path, body) in list {
        for b in path.bytes().chain(body.bytes()) {
            h ^= b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
    }
    format!("{h:016x}")
}

/// Rewrite outdated scripts on the server. Returns how many were updated.
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn scripts_refresh() -> Result<u32, String> {
    let list = scripts();
    let stamp = fingerprint(&list);
    let current = ssh::run(format!("cat {STAMP} 2>/dev/null; true")).await?;
    if current.trim() == stamp {
        return Ok(0);
    }
    let mut updated = 0;
    for (path, body) in &list {
        let out = ssh::run_with_input(
            format!("if [ -f {path} ]; then cat > {path}.tmp && chmod 755 {path}.tmp && mv -f {path}.tmp {path} && echo UPDATED; else cat >/dev/null; fi"),
            body.clone().into_bytes(),
        )
        .await?;
        if out.contains("UPDATED") {
            updated += 1;
        }
    }
    ssh::run(format!("[ -d /opt/homelab/bin ] && echo {stamp} > {STAMP}; true")).await?;
    Ok(updated)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fingerprint_is_stable() {
        let a = fingerprint(&scripts());
        assert_eq!(a, fingerprint(&scripts()));
        assert_eq!(a.len(), 16);
    }
}
