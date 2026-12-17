//! Runs a command on the homelab server through the user's own `ssh` and
//! SSH config. The app never sees or stores passwords or keys.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Shell snippet for scripts that use cron: stops with the right install command for
/// the server's Linux (Debian/Ubuntu/Raspberry Pi OS, Fedora/RHEL, Arch, Alpine, openSUSE).
pub const CRON_CHECK: &str = r#"command -v crontab >/dev/null || { if command -v apt-get >/dev/null; then i="sudo apt install cron"; elif command -v dnf >/dev/null; then i="sudo dnf install cronie && sudo systemctl enable --now crond"; elif command -v pacman >/dev/null; then i="sudo pacman -S cronie && sudo systemctl enable --now cronie"; elif command -v apk >/dev/null; then i="sudo apk add dcron && sudo rc-update add dcron && sudo rc-service dcron start"; elif command -v zypper >/dev/null; then i="sudo zypper install cron"; else i="your package manager (the package is usually called cron or cronie)"; fi; echo "cron isn't installed on the server. Install it once with: $i" >&2; exit 1; }"#;

/// The SSH alias from ~/.ssh/config or user@host (set in the setup wizard / Settings).
pub fn host() -> String {
    crate::settings::load().ssh_host
}

/// Longest any server command may take before the app stops waiting (backups and updates can be slow).
const DEFAULT_LIMIT_SECS: u64 = 30 * 60;

thread_local! {
    /// Time limit for commands run on this (blocking-pool) thread.
    static LIMIT: std::cell::Cell<u64> = const { std::cell::Cell::new(DEFAULT_LIMIT_SECS) };
}

/// Like `run`, but gives up after `secs` (for quick checks the app repeats, so a stuck server
/// never leaves a spinner going or piles up waiting commands).
pub async fn run_limited(remote: String, secs: u64) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        LIMIT.with(|l| l.set(secs));
        let r = run_blocking(&remote, None);
        LIMIT.with(|l| l.set(DEFAULT_LIMIT_SECS));
        r
    })
    .await
    .map_err(|e| format!("Internal error: {e}"))?
}

/// Run `remote` on the server and return its stdout.
pub async fn run(remote: String) -> Result<String, String> {
    tokio::task::spawn_blocking(move || run_blocking(&remote, None))
        .await
        .map_err(|e| format!("Internal error: {e}"))?
}

/// Run a multi-line bash script on the server (sent over stdin, so no quoting games).
pub async fn run_script(script: String) -> Result<String, String> {
    tokio::task::spawn_blocking(move || run_blocking("bash -s", Some(script.as_bytes())))
        .await
        .map_err(|e| format!("Internal error: {e}"))?
}

/// Run `remote` with `data` piped to its stdin (used to upload files).
pub async fn run_with_input(remote: String, data: Vec<u8>) -> Result<String, String> {
    tokio::task::spawn_blocking(move || run_blocking(&remote, Some(&data)))
        .await
        .map_err(|e| format!("Internal error: {e}"))?
}

/// Extra ssh options: the app's own key when Settings say so.
pub(crate) fn identity_args() -> Vec<String> {
    let s = crate::settings::load();
    if s.use_app_key {
        let key = crate::settings::app_key_path();
        vec!["-i".into(), key.to_string_lossy().into_owned(), "-o".into(), "IdentitiesOnly=yes".into()]
    } else {
        vec![]
    }
}

fn run_blocking(remote: &str, stdin: Option<&[u8]>) -> Result<String, String> {
    run_blocking_on(&host(), remote, stdin)
}

/// Like run_blocking, but against an explicit host (used by the setup wizard).
/// Local mode (web version running on the server itself, see docker/compose.yaml):
/// HM_LOCAL_USER names the server user, and commands run straight on the server
/// (through its process 1, as that user) instead of over SSH. No SSH server,
/// keys or network needed.
pub(crate) fn local_user() -> Option<String> {
    std::env::var("HM_LOCAL_USER").ok().filter(|u| {
        !u.is_empty() && u.len() <= 32 && !u.starts_with('-') && u.chars().all(|c| c.is_ascii_alphanumeric() || "_.-".contains(c))
    })
}

/// The program and arguments that run `remote` on the server: over SSH, or directly in local mode.
pub(crate) fn remote_argv(host: &str, remote: &str) -> (String, Vec<String>) {
    remote_argv_with(host, remote, true)
}

fn remote_argv_with(host: &str, remote: &str, shared: bool) -> (String, Vec<String>) {
    if let Some(user) = local_user() {
        let mut a: Vec<String> = ["-t", "1", "-m", "-u", "-i", "-n", "-p", "--", "su", "-", user.as_str(), "-s", "/bin/bash", "-c"].iter().map(|s| s.to_string()).collect();
        a.push(remote.to_string());
        return ("nsenter".into(), a);
    }
    let mut a = base_args();
    // Use the shared connection when it's there (ssh connects normally when it isn't).
    if let Some(path) = shared.then(|| shared_connection(host)).flatten() {
        a.extend(["-o".into(), "ControlMaster=no".into(), "-o".into(), format!("ControlPath={}", path.display())]);
    }
    a.push(host.to_string());
    a.push(remote.to_string());
    ("ssh".into(), a)
}

fn base_args() -> Vec<String> {
    let mut a = identity_args();
    // ServerAlive: notice a dropped connection within ~45 s instead of waiting forever.
    a.extend(
        ["-o", "BatchMode=yes", "-o", "ConnectTimeout=5", "-o", "StrictHostKeyChecking=accept-new", "-o", "ServerAliveInterval=15", "-o", "ServerAliveCountMax=3"]
            .iter()
            .map(|s| s.to_string()),
    );
    a
}

/// One SSH connection kept open and shared by every command, so each one starts in
/// ~0.01 s instead of logging in again (~0.2 s, more over the internet). It's started on
/// its own with nothing attached (a shared connection started inside a command keeps that
/// command's output open), checked at most once a minute, and closes itself 5 minutes
/// after the app stops using it.
fn shared_connection(host: &str) -> Option<PathBuf> {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    static CHECKED: Mutex<Option<(String, Instant, bool)>> = Mutex::new(None);

    let name: String = host.chars().map(|c| if c.is_ascii_alphanumeric() || "._-".contains(c) { c } else { '_' }).take(40).collect();
    // Short path: Unix sockets can't be longer than ~100 characters.
    let path = PathBuf::from(std::env::var_os("HOME")?).join(".ssh").join(format!("hm-{name}"));
    let mut last = CHECKED.lock().ok()?;
    if let Some((h, at, ok)) = last.as_ref() {
        if h == host && at.elapsed() < Duration::from_secs(60) {
            return ok.then_some(path);
        }
    }
    let ssh = |extra: &[&str]| {
        let mut c = Command::new("ssh");
        if let Some(sock) = find_agent() {
            c.env("SSH_AUTH_SOCK", sock);
        }
        c.args(base_args()).args(extra).arg("-o").arg(format!("ControlPath={}", path.display())).arg(host);
        c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        c.status().map(|s| s.success()).unwrap_or(false)
    };
    let mut ok = path.exists() && ssh(&["-O", "check"]);
    if !ok {
        let _ = std::fs::remove_file(&path); // left over from a connection that ended
        ok = path.parent().is_some_and(|d| d.is_dir()) && ssh(&["-f", "-N", "-o", "ControlMaster=yes", "-o", "ControlPersist=300"]);
    }
    *last = Some((host.to_string(), Instant::now(), ok));
    ok.then_some(path)
}

pub(crate) fn run_blocking_on(host: &str, remote: &str, stdin: Option<&[u8]>) -> Result<String, String> {
    match run_once(host, remote, stdin, true) {
        // The shared connection refused another session (servers allow 10 at once by
        // default). The command never started, so run it on its own connection instead.
        Err(e) if e.contains("mux_client") || e.contains("Session open refused") => run_once(host, remote, stdin, false),
        r => r,
    }
}

fn run_once(host: &str, remote: &str, stdin: Option<&[u8]>, shared: bool) -> Result<String, String> {
    let (program, args) = remote_argv_with(host, remote, shared);
    let mut cmd = Command::new(&program);
    if let Some(sock) = find_agent() {
        cmd.env("SSH_AUTH_SOCK", sock);
    }
    let mut child = cmd
        .args(&args)
        .stdin(if stdin.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Couldn't run {program}: {e}"))?;
    // Send the input from another thread while this one reads the output, so a command
    // that prints a lot before it has read all its input can't leave both sides waiting.
    let writer = match (stdin, child.stdin.take()) {
        (Some(data), Some(mut pipe)) => {
            let data = data.to_vec();
            // dropping `pipe` at the end closes stdin so the remote side knows it's complete
            Some(std::thread::spawn(move || pipe.write_all(&data)))
        }
        _ => None,
    };
    // Watchdog: if the command hangs, stop it after the time limit instead of waiting forever.
    // (The process isn't reaped until wait_with_output returns, so its pid can't be reused meanwhile.)
    let limit = LIMIT.with(|l| l.get());
    let pid = child.id();
    let timed_out = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (done, done_rx) = std::sync::mpsc::channel::<()>();
    let watchdog = {
        let timed_out = timed_out.clone();
        std::thread::spawn(move || {
            if let Err(std::sync::mpsc::RecvTimeoutError::Timeout) = done_rx.recv_timeout(std::time::Duration::from_secs(limit)) {
                timed_out.store(true, std::sync::atomic::Ordering::SeqCst);
                let _ = Command::new("kill").arg("-TERM").arg(pid.to_string()).status();
            }
        })
    };
    let out = child.wait_with_output();
    let _ = done.send(());
    let _ = watchdog.join();
    if timed_out.load(std::sync::atomic::Ordering::SeqCst) {
        return Err(format!("The server took too long to answer (over {} so the app stopped waiting. Try again; if it keeps happening, the server may be overloaded.", if limit >= 120 { format!("{} minutes),", limit / 60) } else { format!("{limit} seconds),") }));
    }
    let out = out.map_err(|e| format!("ssh failed: {e}"))?;
    if let Some(w) = writer {
        if let Ok(Err(e)) = w.join() {
            if out.status.success() {
                return Err(format!("Couldn't send data to the server: {e}"));
            }
        }
    }

    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(explain(&String::from_utf8_lossy(&out.stderr)))
    }
}

/// Find the user's SSH agent when the app wasn't started from a terminal
/// (e.g. from the app launcher, where SSH_AUTH_SOCK isn't set).
/// Only the socket *path* is read — never any key material.
pub(crate) fn find_agent() -> Option<PathBuf> {
    let is_socket = |p: &Path| {
        use std::os::unix::fs::FileTypeExt;
        std::fs::metadata(p).map(|m| m.file_type().is_socket()).unwrap_or(false)
    };
    // 1. Inherited from a terminal: use as-is.
    if let Some(s) = std::env::var_os("SSH_AUTH_SOCK").map(PathBuf::from) {
        if is_socket(&s) {
            return None; // already in our environment
        }
    }
    // 2. keychain writes the running agent's socket to ~/.keychain/<host>-sh.
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        if let Ok(entries) = std::fs::read_dir(home.join(".keychain")) {
            for e in entries.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if !(name.ends_with("-sh") || name.ends_with("-fish")) {
                    continue;
                }
                if let Some(sock) = std::fs::read_to_string(e.path()).ok().and_then(|t| sock_from_keychain(&t)) {
                    if is_socket(&sock) {
                        return Some(sock);
                    }
                }
            }
        }
    }
    // 3. Common agents: systemd ssh-agent.service, GNOME keyring / gcr.
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from)?;
    ["ssh-agent.socket", "gcr/ssh", "keyring/ssh"]
        .iter()
        .map(|p| runtime.join(p))
        .find(|p| is_socket(p))
}

/// "SSH_AUTH_SOCK=/tmp/ssh-x/agent.1; export SSH_AUTH_SOCK;"  (sh)
/// "set -x -U SSH_AUTH_SOCK /tmp/ssh-x/agent.1;"               (fish)
fn sock_from_keychain(text: &str) -> Option<PathBuf> {
    // Every mention, since fish files start with `set -e SSH_AUTH_SOCK;` (no path).
    text.match_indices("SSH_AUTH_SOCK").find_map(|(i, key)| {
        let rest = text[i + key.len()..].trim_start_matches(|c: char| c == '=' || c.is_whitespace());
        let path: String = rest.chars().take_while(|c| *c != ';' && !c.is_whitespace()).collect();
        path.starts_with('/').then(|| PathBuf::from(path))
    })
}

/// Turn ssh/docker errors into something a human can act on.
fn explain(stderr: &str) -> String {
    // Drop banner art and noise ("-----", "@@@@", known-hosts notices) so the real error shows.
    let kept: Vec<&str> = stderr
        .lines()
        .map(str::trim)
        .filter(|l| l.chars().any(|c| c.is_alphanumeric()) && !l.starts_with("Warning: Permanently added"))
        .collect();
    let joined = kept.join("\n");
    let s = joined.as_str();
    let lower = s.to_lowercase();
    // Local mode: no SSH, so no key or address problems. Explain local-mode trouble instead.
    if let Some(user) = local_user() {
        if lower.contains("nsenter") && (lower.contains("operation not permitted") || lower.contains("permission denied")) {
            return "The app can't reach this server's processes. In compose.yaml it needs pid: host, privileged: true and user: \"0:0\"; then run docker compose up -d.".into();
        }
        if lower.contains("does not exist") && lower.contains("user") || lower.contains("unknown id") {
            return format!("There's no user called {user} on this server. Set HM_LOCAL_USER in compose.yaml to your username (type whoami), then docker compose up -d.");
        }
    }
    if s.contains("Permission denied (publickey") {
        format!("Your SSH key isn't unlocked yet. Open a terminal, run `ssh {} true` once and enter your key's passphrase, then click Try again.", host())
    } else if ["timed out", "No route to host", "Connection refused", "Could not resolve"]
        .iter()
        .any(|m| s.contains(m))
    {
        format!("Can't reach the server ({}). Is it switched on and on the network?", host())
    } else if lower.contains("permission denied while trying to connect to the docker") || lower.contains("docker.sock: connect: permission denied") {
        format!("Connected, but your user can't use Docker on the server yet. On the server, run: sudo usermod -aG docker $(whoami) and then click Try again. ({})", host())
    } else if lower.contains("cannot connect to the docker daemon") || lower.contains("is the docker daemon running") {
        "Connected, but Docker isn't running on the server. On the server, run: sudo systemctl enable --now docker".into()
    } else if lower.contains("docker: command not found") || lower.contains("docker: not found") {
        "Connected, but Docker isn't installed on the server.".into()
    } else if s.is_empty() {
        "The command failed without saying why.".into()
    } else {
        // docker compose prints progress lines; the useful bit is at the end.
        let lines: Vec<&str> = s.lines().collect();
        lines[lines.len().saturating_sub(3)..].join("\n")
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn explain_skips_banners() {
        let e = super::explain("--------------------\nWelcome\n--------------------\npermission denied while trying to connect to the Docker daemon socket at unix:///var/run/docker.sock\n");
        assert!(e.contains("can't use Docker"), "{e}");
        assert!(!super::explain("@@@@@@@@\nsomething broke\n--------").contains("@@"));
    }

    use super::{explain, sock_from_keychain};
    use std::path::PathBuf;

    #[test]
    fn reads_keychain_files() {
        assert_eq!(
            sock_from_keychain("SSH_AUTH_SOCK=/tmp/ssh-abc/agent.12; export SSH_AUTH_SOCK;\nSSH_AGENT_PID=13; export SSH_AGENT_PID;\n"),
            Some(PathBuf::from("/tmp/ssh-abc/agent.12"))
        );
        assert_eq!(
            sock_from_keychain("set -e SSH_AUTH_SOCK; set -x -U SSH_AUTH_SOCK /tmp/ssh-abc/agent.12;"),
            Some(PathBuf::from("/tmp/ssh-abc/agent.12"))
        );
        assert_eq!(sock_from_keychain("nothing here"), None);
    }

    #[test]
    fn explains_locked_key() {
        assert!(explain("you@1.2.3.4: Permission denied (publickey,password).").contains("isn't unlocked"));
    }

    #[test]
    fn keeps_last_lines_of_unknown_errors() {
        assert_eq!(explain("a\nb\nc\nd"), "b\nc\nd");
    }
}
