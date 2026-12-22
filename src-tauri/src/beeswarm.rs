//! Bee Swarm macro: Roblox (Sober) and a macro app running on a headless
//! virtual desktop on the server. Not a Docker stack, so it isn't in the
//! services list (backups, updates and stats all assume compose); it gets its
//! own card and page instead.
//!
//! All the work happens in bss_ctl.py, which the app copies to
//! ~/.local/bin/bss-ctl on the server and runs with a fixed command name and a
//! JSON object on stdin (so nothing from the page ever reaches a shell).

use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::Value;

use crate::ssh;

const SCRIPT: &str = include_str!("bss_ctl.py");

/// Copied this run already (each app start copies it once, so updates land).
static DEPLOYED: AtomicBool = AtomicBool::new(false);

/// Commands bss-ctl knows; anything else is refused before it reaches the server.
const COMMANDS: &[&str] = &["status", "start", "stop", "restart", "input", "install-file", "install-url", "remove", "set-active", "config-set", "rev-get", "rev-set", "logs", "boot", "heartbeat"];

async fn deploy() -> Result<(), String> {
    if DEPLOYED.load(Ordering::Relaxed) {
        return Ok(());
    }
    // Only set up where the Bee Swarm desktop already exists (see bss-start).
    let out = ssh::run_with_input(
        r#"[ -f "$HOME/.config/systemd/user/bss-desktop.service" ] || { echo none; exit 0; }
mkdir -p "$HOME/.local/bin" && t=$(mktemp "$HOME/.local/bin/.bss-ctl.XXXXXX") && cat > "$t" && chmod 755 "$t" && mv -f "$t" "$HOME/.local/bin/bss-ctl"
# The PC launcher and older setups call bss-start.
printf '#!/bin/sh\nexec "$HOME/.local/bin/bss-ctl" start\n' > "$HOME/.local/bin/bss-start" && chmod 755 "$HOME/.local/bin/bss-start"
echo ok"#
            .into(),
        SCRIPT.as_bytes().to_vec(),
    )
    .await?;
    if out.trim() == "none" {
        return Err("none".into());
    }
    DEPLOYED.store(true, Ordering::Relaxed);
    Ok(())
}

/// bss-ctl reads a JSON object on stdin; "no arguments" is `{}`, never `null`.
fn stdin_json(args: &Value) -> String {
    if args.is_null() { "{}".into() } else { args.to_string() }
}

/// Run one bss-ctl command with `args` as JSON on stdin; returns its JSON reply.
async fn ctl(cmd: &str, args: Value) -> Result<Value, String> {
    if !COMMANDS.contains(&cmd) {
        return Err(format!("Unknown Bee Swarm command '{cmd}'."));
    }
    deploy().await?;
    let out = ssh::run_with_input(format!(r#""$HOME/.local/bin/bss-ctl" {cmd}"#), stdin_json(&args).into_bytes()).await?;
    serde_json::from_str(out.trim().lines().last().unwrap_or("{}")).map_err(|_| format!("The server's answer didn't make sense: {}", out.trim()))
}

/// Status: { installed: false } when this server has no Bee Swarm desktop.
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn bss_status() -> Result<Value, String> {
    match ctl("status", Value::Null).await {
        Err(e) if e == "none" => Ok(serde_json::json!({ "installed": false })),
        r => r,
    }
}

/// start | stop | restart (Roblox and the macro app).
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn bss_action(action: String) -> Result<(), String> {
    if !matches!(action.as_str(), "start" | "stop" | "restart") {
        return Err(format!("Unknown action '{action}'."));
    }
    ctl(&action, Value::Null).await?;
    let note = match action.as_str() { "start" => "Started", "stop" => "Stopped", _ => "Restarted" };
    crate::activity::log("beeswarm", note).await;
    Ok(())
}

/// A JPEG of the virtual desktop, as a data URL (None when it isn't up).
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn bss_screenshot(quality: u8) -> Result<Option<String>, String> {
    let q = quality.clamp(20, 90);
    let out = ssh::run_script(format!("f=$(mktemp --suffix=.jpg) && DISPLAY=:1 scrot -o -q {q} \"$f\" 2>/dev/null && base64 -w0 \"$f\"; rm -f \"$f\"")).await?;
    let b64 = out.trim();
    Ok((!b64.is_empty() && b64.chars().all(|c| c.is_ascii_alphanumeric() || "+/=".contains(c))).then(|| format!("data:image/jpeg;base64,{b64}")))
}

/// The macro's recent log (debug lines left out).
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn bss_logs(lines: u32) -> Result<String, String> {
    let v = ctl("logs", serde_json::json!({ "lines": lines })).await?;
    Ok(v["text"].as_str().unwrap_or("").to_string())
}

/// A click, key or text on the virtual desktop: { kind, x, y, dir, amount, key, text }.
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn bss_input(input: Value) -> Result<(), String> {
    ctl("input", input).await.map(|_| ())
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn bss_install_url(url: String) -> Result<Value, String> {
    let v = ctl("install-url", serde_json::json!({ "url": url })).await?;
    crate::activity::log("beeswarm", "Installed a macro app").await;
    Ok(v)
}

#[cfg(feature = "desktop")]
#[tauri::command]
pub async fn bss_install_file(request: tauri::ipc::Request<'_>) -> Result<Value, String> {
    let tauri::ipc::InvokeBody::Raw(data) = request.body() else {
        return Err("No file was sent.".into());
    };
    let file = request.headers().get("x-filename").and_then(|v| v.to_str().ok()).ok_or("No file name was sent.")?.to_string();
    install_file(file, data.clone()).await
}

/// Shared by the desktop app and the web version: upload, then install.
pub async fn install_file(file: String, data: Vec<u8>) -> Result<Value, String> {
    if !file.ends_with(".flatpak") || file.contains('/') {
        return Err("Only .flatpak files can be installed as macro apps.".into());
    }
    deploy().await?;
    let path = ssh::run_with_input("t=$(mktemp /tmp/bss-upload-XXXXXX) && cat > \"$t\" && echo \"$t\"".into(), data).await?;
    let v = ctl("install-file", serde_json::json!({ "file": file, "path": path.trim() })).await?;
    crate::activity::log("beeswarm", &format!("Installed {file}")).await;
    Ok(v)
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn bss_remove(id: String) -> Result<(), String> {
    ctl("remove", serde_json::json!({ "id": id })).await?;
    crate::activity::log("beeswarm", &format!("Removed {id}")).await;
    Ok(())
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn bss_set_active(id: String) -> Result<(), String> {
    ctl("set-active", serde_json::json!({ "id": id })).await.map(|_| ())
}

/// Screen size, start after a server restart, auto-press Start, schedule.
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn bss_config_set(config: Value) -> Result<Value, String> {
    ctl("config-set", config).await
}

/// Revolution Macro's main settings, as simple values.
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn bss_rev_get() -> Result<Value, String> {
    ctl("rev-get", Value::Null).await
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn bss_rev_set(changes: Value) -> Result<Value, String> {
    let v = ctl("rev-set", changes).await?;
    crate::activity::log("beeswarm", "Changed macro settings").await;
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn script_knows_every_command() {
        for c in COMMANDS {
            assert!(SCRIPT.contains(&format!("\"{c}\":")), "bss_ctl.py has no '{c}' command");
        }
    }

    #[test]
    fn no_arguments_are_sent_as_an_empty_object() {
        assert_eq!(stdin_json(&Value::Null), "{}");
        assert_eq!(stdin_json(&serde_json::json!({ "lines": 5 })), r#"{"lines":5}"#);
    }

    /// The real script, fed exactly what the app sends for a no-argument command.
    #[test]
    fn script_accepts_what_the_app_sends() {
        use std::io::Write;
        // The script without its command dispatch, then just args().
        let lib = SCRIPT.replace(r#"if __name__ == "__main__":"#, "if False:");
        assert_ne!(lib, SCRIPT, "bss_ctl.py's main guard changed; update this test");
        for input in ["{}", "null", ""] {
            let mut child = std::process::Command::new("python3")
                .args(["-I", "-c", &format!("{lib}\nprint(json.dumps(args()))")])
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .spawn()
                .expect("python3");
            child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
            let out = child.wait_with_output().unwrap();
            assert!(out.status.success(), "args() rejected {input:?}");
            assert_eq!(String::from_utf8_lossy(&out.stdout).trim().lines().last(), Some("{}"), "input {input:?}");
        }
    }

    #[tokio::test]
    async fn unknown_commands_are_refused_locally() {
        assert!(ctl("rm -rf", Value::Null).await.unwrap_err().contains("Unknown"));
    }
}
