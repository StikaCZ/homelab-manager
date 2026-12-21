//! Bee Swarm macro: Roblox (Sober) and Revolution Macro running on a headless
//! virtual desktop on the server. Not a Docker stack, so it isn't in the
//! services list (backups, updates and stats all assume compose); it gets its
//! own card instead.
//!
//! The server side is set up by hand (see the bss-* user systemd units and
//! ~/.local/bin/bss-start). This module only reads its state and runs those
//! fixed commands: nothing here takes free text from the page.

use serde::Serialize;

use crate::ssh;

/// `systemctl --user` needs the user's runtime dir. Over SSH it is set, but in
/// local mode (web version, `su - user`) it isn't.
const USER_ENV: &str = r#"export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}""#;

const LOGS: &str = "$HOME/.var/app/com.revolutionmacro.RevolutionMacro/.local/state/RevolutionMacro/logs";

#[derive(Serialize, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BssStatus {
    /// The setup exists on the server (bss-start is there).
    installed: bool,
    /// The virtual desktop (Xvnc) is up.
    desktop: bool,
    /// Roblox (Sober) is open.
    roblox: bool,
    /// The Revolution Macro app is open (not necessarily gathering).
    macro_app: bool,
    /// Honey last read by the macro.
    honey: Option<u64>,
    /// Honey made since the macro was started.
    session: Option<u64>,
    /// Seconds since the macro last wrote to its log (small = it's doing things).
    log_age_secs: Option<u64>,
    /// The macro's last non-debug log line.
    last: Option<String>,
}

const STATUS: &str = r#"
__ENV__
[ -x "$HOME/.local/bin/bss-start" ] || { echo installed=0; exit 0; }
echo installed=1
for u in bss-desktop bss-sober bss-revolution; do echo "$u=$(systemctl --user is-active "$u" 2>/dev/null)"; done
L=$(command ls -t "__LOGS__"/*.log 2>/dev/null | head -1)
if [ -n "$L" ]; then
  echo "honey=$(grep -o 'Detected Honey: [0-9]*' "$L" | tail -1 | grep -o '[0-9]*$')"
  echo "session=$(grep -o 'session=[0-9]*' "$L" | tail -1 | cut -d= -f2)"
  echo "age=$(( $(date +%s) - $(stat -c %Y "$L") ))"
  echo "last=$(grep -E '\] (INFO|WARNING|ERROR):' "$L" | tail -1 | cut -c1-200)"
fi
"#;

fn script(s: &str) -> String {
    s.replace("__ENV__", USER_ENV).replace("__LOGS__", LOGS)
}

fn parse_status(out: &str) -> BssStatus {
    let mut st = BssStatus::default();
    for line in out.lines() {
        let Some((k, v)) = line.split_once('=') else { continue };
        let v = v.trim();
        match k.trim() {
            "installed" => st.installed = v == "1",
            "bss-desktop" => st.desktop = v == "active",
            "bss-sober" => st.roblox = v == "active",
            "bss-revolution" => st.macro_app = v == "active",
            "honey" => st.honey = v.parse().ok(),
            "session" => st.session = v.parse().ok(),
            "age" => st.log_age_secs = v.parse().ok(),
            "last" if !v.is_empty() => st.last = Some(v.to_string()),
            _ => {}
        }
    }
    st
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn bss_status() -> Result<BssStatus, String> {
    Ok(parse_status(&ssh::run_script(script(STATUS)).await?))
}

/// start: open Roblox and the macro (whichever isn't open). stop: close both.
/// restart: close both, then open them again.
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn bss_action(action: String) -> Result<(), String> {
    let stop = "systemctl --user stop bss-revolution bss-sober 2>/dev/null; flatpak kill com.revolutionmacro.RevolutionMacro 2>/dev/null; flatpak kill org.vinegarhq.Sober 2>/dev/null; true";
    let start = r#"[ -x "$HOME/.local/bin/bss-start" ] || { echo "The Bee Swarm setup isn't on this server." >&2; exit 1; }; "$HOME/.local/bin/bss-start" >/dev/null"#;
    let body = match action.as_str() {
        "start" => start.to_string(),
        "stop" => stop.to_string(),
        "restart" => format!("{stop}; sleep 3; {start}"),
        _ => return Err(format!("Unknown action '{action}'.")),
    };
    ssh::run_script(format!("{USER_ENV}\n{body}\n")).await?;
    let note = match action.as_str() { "start" => "Started", "stop" => "Stopped", _ => "Restarted" };
    crate::activity::log("beeswarm", note).await;
    Ok(())
}

/// A small JPEG of the virtual desktop, as a data URL (None when it isn't up).
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn bss_screenshot() -> Result<Option<String>, String> {
    let out = ssh::run_script(
        "f=$(mktemp --suffix=.jpg) && DISPLAY=:1 scrot -o -q 55 \"$f\" 2>/dev/null && base64 -w0 \"$f\"; rm -f \"$f\"".into(),
    )
    .await?;
    let b64 = out.trim();
    Ok((!b64.is_empty() && b64.chars().all(|c| c.is_ascii_alphanumeric() || "+/=".contains(c))).then(|| format!("data:image/jpeg;base64,{b64}")))
}

/// The macro's recent log (debug lines left out).
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn bss_logs(lines: u32) -> Result<String, String> {
    let lines = lines.clamp(20, 2000);
    ssh::run_script(script(&format!(
        r#"L=$(command ls -t "__LOGS__"/*.log 2>/dev/null | head -1); [ -n "$L" ] && grep -vE '\] DEBUG:' "$L" | tail -n {lines}"#
    )))
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_running_setup() {
        let out = "installed=1\nbss-desktop=active\nbss-sober=active\nbss-revolution=inactive\nhoney=3052489930097\nsession=740200\nage=4\nlast=[19:48:08] WARNING: Macro stall\n";
        let st = parse_status(out);
        assert!(st.installed && st.desktop && st.roblox && !st.macro_app);
        assert_eq!(st.honey, Some(3_052_489_930_097));
        assert_eq!(st.session, Some(740_200));
        assert_eq!(st.log_age_secs, Some(4));
        assert_eq!(st.last.as_deref(), Some("[19:48:08] WARNING: Macro stall"));
    }

    #[test]
    fn not_installed() {
        assert_eq!(parse_status("installed=0\n"), BssStatus::default());
    }

    #[test]
    fn empty_values_stay_none() {
        let st = parse_status("installed=1\nhoney=\nsession=\nlast=\n");
        assert!(st.installed);
        assert_eq!((st.honey, st.session, st.last), (None, None, None));
    }
}
