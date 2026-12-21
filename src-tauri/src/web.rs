//! The web version: the same app, served to a browser from a Docker container.
//!
//! - `GET /` and friends: the built pages (HM_WEB_DIR, default /app/dist).
//! - `POST /api/cmd/<name>` with a JSON body of arguments: runs the same
//!   command the desktop app would, and answers with its result as JSON.
//! - `POST /api/upload/mc_upload_mod`: a mod .jar as the raw body.
//! - `/api/auth/*`: one password for the whole app, chosen on the first visit.
//!   It is stored only as an Argon2 hash. Sessions are random cookies; only their
//!   SHA-256 is saved (in /data), so logins survive updates and restarts.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use argon2::password_hash::rand_core::{OsRng, RngCore};
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use axum::body::Bytes;
use axum::extract::{ConnectInfo, DefaultBodyLimit, Path, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Value};
use tower_http::services::{ServeDir, ServeFile};

const COOKIE: &str = "hm_session";
const SESSION_DAYS: u64 = 90;

#[derive(Default)]
struct AppState {
    /// SHA-256 of each session token -> when it expires (unix seconds)
    sessions: Mutex<HashMap<String, u64>>,
    /// Serialises password checks so guessing is slow.
    login_lock: tokio::sync::Mutex<()>,
    /// Wrong passwords in a row from each device (each one makes that device's next try wait longer).
    /// Per device, so someone guessing on the network can't lock you out.
    failures: Mutex<HashMap<std::net::IpAddr, u32>>,
}

/// When the app started: the first password can only be chosen soon after a start,
/// so someone else on the network can't claim an unattended install later.
static STARTED: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
const SETUP_WINDOW: Duration = Duration::from_secs(30 * 60);
type Shared = Arc<AppState>;

fn password_file() -> PathBuf {
    crate::settings::config_dir().join("web-password")
}

fn has_password() -> bool {
    std::fs::read_to_string(password_file()).map(|s| !s.trim().is_empty()).unwrap_or(false)
}

fn new_token() -> String {
    let mut b = [0u8; 32];
    OsRng.fill_bytes(&mut b);
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn token_from(headers: &HeaderMap) -> Option<String> {
    headers.get_all(header::COOKIE).iter().filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(';')).find_map(|c| {
        let (k, v) = c.trim().split_once('=')?;
        (k == COOKIE).then(|| v.to_string())
    })
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Only this is stored, so the sessions file can't be used to log in.
fn token_hash(t: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(t.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

fn sessions_file() -> PathBuf {
    crate::settings::config_dir().join("web-sessions")
}

/// Logins saved by an earlier run (lines of "hash expiry"); expired ones are dropped.
fn load_sessions() -> HashMap<String, u64> {
    parse_sessions(&std::fs::read_to_string(sessions_file()).unwrap_or_default(), now_secs())
}

fn parse_sessions(text: &str, now: u64) -> HashMap<String, u64> {
    text.lines()
        .filter_map(|l| {
            let (h, e) = l.trim().split_once(' ')?;
            let exp: u64 = e.parse().ok()?;
            (h.len() == 64 && h.chars().all(|c| c.is_ascii_hexdigit()) && exp > now).then(|| (h.to_string(), exp))
        })
        .collect()
}

fn save_sessions(s: &HashMap<String, u64>) {
    let path = sessions_file();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let tmp = path.with_extension("tmp");
    let text: String = s.iter().map(|(h, e)| format!("{h} {e}\n")).collect();
    if std::fs::write(&tmp, text).is_ok() {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
        }
        let _ = std::fs::rename(&tmp, &path);
    }
}

fn logged_in(state: &Shared, headers: &HeaderMap) -> bool {
    let Some(t) = token_from(headers) else { return false };
    let mut s = state.sessions.lock().unwrap();
    let now = now_secs();
    s.retain(|_, exp| *exp > now);
    s.contains_key(&token_hash(&t))
}

fn err(status: StatusCode, msg: impl Into<String>) -> Response {
    (status, Json(json!({ "error": msg.into() }))).into_response()
}

/// Start a session and set its cookie.
fn session_response(state: &Shared) -> Response {
    let t = new_token();
    {
        let mut s = state.sessions.lock().unwrap();
        s.insert(token_hash(&t), now_secs() + SESSION_DAYS * 86400);
        save_sessions(&s);
    }
    let cookie = format!("{COOKIE}={t}; Path=/; HttpOnly; SameSite=Strict; Max-Age={}", SESSION_DAYS * 86400);
    ([(header::SET_COOKIE, cookie)], Json(json!({ "ok": true }))).into_response()
}

async fn auth_status(State(state): State<Shared>, headers: HeaderMap) -> Response {
    Json(json!({ "hasPassword": has_password(), "loggedIn": logged_in(&state, &headers), "version": VERSION })).into_response()
}

#[derive(Deserialize)]
struct PasswordBody {
    password: String,
}

/// First visit only: choose the password.
async fn auth_setup(State(state): State<Shared>, Json(body): Json<PasswordBody>) -> Response {
    let _guard = state.login_lock.lock().await;
    if has_password() {
        return err(StatusCode::FORBIDDEN, "A password is already set. Log in instead.");
    }
    if STARTED.get().is_some_and(|t| t.elapsed() > SETUP_WINDOW) {
        return err(StatusCode::FORBIDDEN, "For safety, the first password can only be chosen in the first 30 minutes after the app starts. Restart it (docker compose restart) and try again.");
    }
    if body.password.chars().count() < 8 {
        return err(StatusCode::BAD_REQUEST, "Use at least 8 characters.");
    }
    let salt = SaltString::generate(&mut OsRng);
    let hash = match Argon2::default().hash_password(body.password.as_bytes(), &salt) {
        Ok(h) => h.to_string(),
        Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    };
    let path = password_file();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Err(e) = std::fs::write(&path, hash) {
        return err(StatusCode::INTERNAL_SERVER_ERROR, format!("Couldn't save the password: {e}"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    session_response(&state)
}

async fn auth_login(State(state): State<Shared>, ConnectInfo(addr): ConnectInfo<std::net::SocketAddr>, Json(body): Json<PasswordBody>) -> Response {
    let ip = addr.ip();
    let ok = {
        // Checks run one at a time (so guessing is slow), but the lock is let go before any waiting below.
        let _guard = state.login_lock.lock().await;
        let stored = std::fs::read_to_string(password_file()).unwrap_or_default();
        PasswordHash::new(stored.trim()).is_ok_and(|h| Argon2::default().verify_password(body.password.as_bytes(), &h).is_ok())
    };
    if !ok {
        let n = {
            let mut f = state.failures.lock().unwrap();
            if f.len() > 10_000 {
                f.clear();
            }
            let n = f.entry(ip).or_insert(0);
            *n += 1;
            *n
        };
        // 2 s, then longer and longer after 5 wrong tries in a row from this device (up to a minute each).
        let wait = if n <= 5 { 2 } else { (2u64 << (n - 5).min(5)).min(60) };
        tokio::time::sleep(Duration::from_secs(wait)).await;
        return err(StatusCode::UNAUTHORIZED, "Wrong password.");
    }
    state.failures.lock().unwrap().remove(&ip);
    session_response(&state)
}

async fn auth_logout(State(state): State<Shared>, headers: HeaderMap) -> Response {
    if !same_origin(&headers) {
        return err(StatusCode::FORBIDDEN, "Requests from other sites aren't allowed.");
    }
    if let Some(t) = token_from(&headers) {
        let mut s = state.sessions.lock().unwrap();
        s.remove(&token_hash(&t));
        save_sessions(&s);
    }
    ([(header::SET_COOKIE, format!("{COOKIE}=; Path=/; HttpOnly; SameSite=Strict; Max-Age=0"))], Json(json!({ "ok": true }))).into_response()
}

/// Requests must come from this app's own page. Browsers treat other ports on the
/// same server (Jellyfin, n8n…) as the same site, so the SameSite cookie alone
/// isn't enough: check the Origin header, and require JSON for commands (which a
/// page elsewhere can't send without the browser asking this server first).
fn same_origin(headers: &HeaderMap) -> bool {
    let host = headers.get(header::HOST).and_then(|v| v.to_str().ok()).unwrap_or("");
    match headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()) {
        None => true, // not from a browser page (or a same-origin GET)
        Some(origin) => origin.split_once("://").map(|(_, rest)| rest) == Some(host),
    }
}

async fn cmd(State(state): State<Shared>, headers: HeaderMap, Path(name): Path<String>, body: Bytes) -> Response {
    if !same_origin(&headers) {
        return err(StatusCode::FORBIDDEN, "Requests from other sites aren't allowed.");
    }
    let json = headers.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).is_some_and(|v| v.starts_with("application/json"));
    if !json {
        return err(StatusCode::UNSUPPORTED_MEDIA_TYPE, "Commands must be sent as JSON.");
    }
    if !logged_in(&state, &headers) {
        return err(StatusCode::UNAUTHORIZED, "Please log in again.");
    }
    let args: Value = if body.is_empty() {
        json!({})
    } else {
        match serde_json::from_slice(&body) {
            Ok(v) => v,
            Err(e) => return err(StatusCode::BAD_REQUEST, format!("Bad request: {e}")),
        }
    };
    match dispatch(&name, args).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

/// A macro app (.flatpak) for the Bee Swarm desktop, as the raw body.
async fn upload_bss(State(state): State<Shared>, headers: HeaderMap, body: Bytes) -> Response {
    if !same_origin(&headers) {
        return err(StatusCode::FORBIDDEN, "Requests from other sites aren't allowed.");
    }
    if !logged_in(&state, &headers) {
        return err(StatusCode::UNAUTHORIZED, "Please log in again.");
    }
    let Some(file) = headers.get("x-filename").and_then(|v| v.to_str().ok()).map(String::from) else {
        return err(StatusCode::BAD_REQUEST, "No file name was sent.");
    };
    match crate::beeswarm::install_file(file, body.to_vec()).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

async fn upload_mod(State(state): State<Shared>, headers: HeaderMap, body: Bytes) -> Response {
    if !same_origin(&headers) {
        return err(StatusCode::FORBIDDEN, "Requests from other sites aren't allowed.");
    }
    if !logged_in(&state, &headers) {
        return err(StatusCode::UNAUTHORIZED, "Please log in again.");
    }
    let Some(file) = headers.get("x-filename").and_then(|v| v.to_str().ok()).map(String::from) else {
        return err(StatusCode::BAD_REQUEST, "No file name was sent.");
    };
    let server = headers.get("x-server").and_then(|v| v.to_str().ok()).unwrap_or("minecraft").to_string();
    match crate::mods::upload_mod(server, file, body.to_vec()).await {
        Ok(()) => Json(Value::Null).into_response(),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

// ---------------------------------------------------------------- updates
//
// The container can't replace itself, but it can ask the server it manages
// (over the same SSH login) to pull the new image and recreate it. That runs
// detached on the server, so it finishes even though this container stops halfway.

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Where releases are published (HM_UPDATE_REPO overrides it for forks).
fn update_repo() -> String {
    std::env::var("HM_UPDATE_REPO")
        .ok()
        .filter(|r| r.len() < 100 && r.contains('/') && r.chars().all(|c| c.is_ascii_alphanumeric() || "-_./".contains(c)))
        .unwrap_or_else(|| "StikaCZ/homelab-manager".into())
}

/// "v0.7.1" -> (0, 7, 1)
fn semver(v: &str) -> Option<(u32, u32, u32)> {
    let mut it = v.trim().trim_start_matches('v').split(['.', '-']).map(|x| x.parse::<u32>().ok());
    Some((it.next()??, it.next()??, it.next().flatten().unwrap_or(0)))
}

/// The newest release's tag, asked through the server (the image has no web client); cached for 3 hours.
async fn latest_release() -> Option<String> {
    static CACHE: Mutex<Option<(Instant, Option<String>)>> = Mutex::new(None);
    if let Some((at, v)) = CACHE.lock().unwrap().clone() {
        if at.elapsed() < Duration::from_secs(3 * 3600) {
            return v;
        }
    }
    let script = format!(
        "import json, urllib.request\nr = urllib.request.urlopen(urllib.request.Request('https://api.github.com/repos/{}/releases/latest', headers={{'User-Agent': 'homelab-manager', 'Accept': 'application/vnd.github+json'}}), timeout=10)\nprint(json.load(r).get('tag_name', ''))\n",
        update_repo()
    );
    let tag = crate::ssh::run_with_input("python3 -".into(), script.into_bytes())
        .await
        .ok()
        .map(|o| o.trim().lines().last().unwrap_or("").to_string())
        .filter(|t| semver(t).is_some());
    *CACHE.lock().unwrap() = Some((Instant::now(), tag.clone()));
    tag
}

/// This container's id (Docker sets it as the hostname).
fn container_id() -> Option<String> {
    let id = std::fs::read_to_string("/etc/hostname").ok()?.trim().to_string();
    (id.len() >= 12 && id.len() <= 64 && id.chars().all(|c| c.is_ascii_hexdigit())).then_some(id)
}

/// The folder with this container's compose.yaml, on the server, if the server is the one running it.
async fn compose_dir() -> Option<String> {
    let id = container_id().unwrap_or_else(|| "homelab-manager".into());
    let out = crate::ssh::run(format!("docker inspect -f '{{{{index .Config.Labels \"com.docker.compose.project.working_dir\"}}}}' {id} 2>/dev/null")).await.ok()?;
    let dir = out.trim().to_string();
    (dir.starts_with('/') && dir.len() < 300 && !dir.contains("..") && dir.chars().all(|c| c.is_ascii_alphanumeric() || "/_.- ".contains(c))).then_some(dir)
}

async fn update_info() -> Result<Value, String> {
    let latest = latest_release().await;
    let newer = match (latest.as_deref().and_then(semver), semver(VERSION)) {
        (Some(l), Some(c)) => l > c,
        _ => false,
    };
    let dir = compose_dir().await;
    Ok(json!({
        "current": VERSION,
        "latest": latest.map(|t| t.trim_start_matches('v').to_string()),
        "newer": newer,
        "canUpdate": dir.is_some(),
        "composeDir": dir,
        "releaseUrl": format!("https://github.com/{}/releases/latest", update_repo()),
    }))
}

async fn update_run() -> Result<Value, String> {
    let dir = compose_dir().await.ok_or("This app isn't running on the server it manages, so update it where it runs: docker compose pull && docker compose up -d")?;
    let quoted = format!("'{}'", dir.replace('\'', "'\\''"));
    crate::ssh::run(format!(
        "cd {quoted} && nohup setsid sh -c 'docker compose pull -q && docker compose up -d' >/tmp/homelab-manager-update.log 2>&1 </dev/null & echo started"
    ))
    .await?;
    Ok(json!({ "started": true }))
}

// ------------------------------------------------------- films & shows upload
//
// 1. media_web_plan: the browser says what it will send; we make the folders on
//    the server and hand back one ticket per file (so the page never names paths).
// 2. POST /api/upload/media?ticket=…: the file, streamed straight into
//    `ssh … cat > file` on the server, so even a 50 GB film never sits in memory.
// 3. media_web_finish: Jellyfin libraries + scan, like the desktop app.

static TICKETS: Mutex<Option<HashMap<String, (String, Instant)>>> = Mutex::new(None);

async fn media_plan(items: Vec<crate::media::MediaItem>) -> Result<Value, String> {
    let (paths, changed) = crate::media::prepare(&items).await?;
    let mut t = TICKETS.lock().unwrap();
    let map = t.get_or_insert_with(HashMap::new);
    map.retain(|_, (_, at)| at.elapsed() < Duration::from_secs(24 * 3600));
    let tickets: Vec<String> = paths
        .into_iter()
        .map(|p| {
            let id = new_token();
            map.insert(id.clone(), (p, Instant::now()));
            id
        })
        .collect();
    Ok(json!({ "tickets": tickets, "changed": changed }))
}

fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

async fn upload_media(
    State(state): State<Shared>,
    headers: HeaderMap,
    axum::extract::Query(q): axum::extract::Query<HashMap<String, String>>,
    body: axum::body::Body,
) -> Response {
    use futures_util::StreamExt;
    use tokio::io::AsyncWriteExt;
    if !same_origin(&headers) {
        return err(StatusCode::FORBIDDEN, "Requests from other sites aren't allowed.");
    }
    if !logged_in(&state, &headers) {
        return err(StatusCode::UNAUTHORIZED, "Please log in again.");
    }
    let Some(dest) = q.get("ticket").and_then(|t| TICKETS.lock().unwrap().as_mut().and_then(|m| m.remove(t))).map(|(p, _)| p) else {
        return err(StatusCode::BAD_REQUEST, "That upload wasn't prepared. Try again.");
    };
    let part = format!("{dest}.part");
    let remote = format!("cat > {} && mv -f {} {}", sh_quote(&part), sh_quote(&part), sh_quote(&dest));
    let (program, args) = crate::ssh::remote_argv(&crate::ssh::host(), &remote);
    let mut child = match tokio::process::Command::new(program)
        .args(args)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true)
        .spawn()
    {
        Ok(c) => c,
        Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, format!("Couldn't run ssh: {e}")),
    };
    let mut stdin = child.stdin.take().expect("piped");
    let mut stream = body.into_data_stream();
    let mut failed: Option<String> = None;
    while let Some(chunk) = stream.next().await {
        match chunk {
            Ok(bytes) => {
                if let Err(e) = stdin.write_all(&bytes).await {
                    failed = Some(format!("The server stopped taking the file: {e}"));
                    break;
                }
            }
            Err(_) => {
                failed = Some("The upload was stopped.".into());
                break;
            }
        }
    }
    if let Some(msg) = failed {
        let _ = child.kill().await;
        let _ = crate::ssh::run(format!("rm -f {}", sh_quote(&part))).await;
        return err(StatusCode::INTERNAL_SERVER_ERROR, msg);
    }
    drop(stdin); // end of file: cat finishes, then the rename
    match child.wait_with_output().await {
        Ok(out) if out.status.success() => Json(json!({ "ok": true })).into_response(),
        Ok(out) => {
            let e = String::from_utf8_lossy(&out.stderr);
            let msg = if e.contains("No space left") { "The server's disk is full.".to_string() } else { e.lines().last().unwrap_or("Copying failed.").to_string() };
            err(StatusCode::INTERNAL_SERVER_ERROR, msg)
        }
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

/// One named argument (the browser sends them camelCased, like the desktop app).
fn arg<T: DeserializeOwned>(a: &Value, key: &str) -> Result<T, String> {
    serde_json::from_value(a.get(key).cloned().unwrap_or(Value::Null)).map_err(|e| format!("Bad value for {key}: {e}"))
}

fn res<T: serde::Serialize>(r: Result<T, String>) -> Result<Value, String> {
    r.and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string()))
}

fn ok<T: serde::Serialize>(v: T) -> Result<Value, String> {
    serde_json::to_value(v).map_err(|e| e.to_string())
}

/// The commands the pages can call. Generated from the #[tauri::command]
/// functions; the desktop-only ones (app update/restart, drag-and-drop media
/// upload) are left out.
async fn dispatch(name: &str, a: Value) -> Result<Value, String> {
    match name {
        "app_update" | "app_restart" => Err("In the web version, update with: docker compose pull && docker compose up -d".into()),
        "web_update_info" => res(update_info().await),
        "web_update_run" => res(update_run().await),
        "alerts_status" => res(crate::alerts::alerts_status().await),
        "alerts_set" => res(crate::alerts::alerts_set(arg(&a, "enabled")?, arg(&a, "checks")?, arg(&a, "diskPct")?, arg(&a, "memPct")?, arg(&a, "discordWebhook")?, arg(&a, "announce")?).await),
        "alerts_test" => res(crate::alerts::alerts_test().await),
        "app_update_info" => ok(crate::appupdate::app_update_info()),
        "autoupdate_get" => res(crate::autoupdate::autoupdate_get().await),
        "autoupdate_set" => res(crate::autoupdate::autoupdate_set(arg(&a, "config")?).await),
        "autoupdate_run_now" => res(crate::autoupdate::autoupdate_run_now().await),
        "catalog_list" => ok(crate::catalog::catalog_list()),
        "catalog_add" => res(crate::catalog::catalog_add(arg(&a, "template")?, arg(&a, "values")?, arg(&a, "start")?).await),
        "catalog_add_custom" => res(crate::catalog::catalog_add_custom(arg(&a, "id")?, arg(&a, "compose")?, arg(&a, "env")?, arg(&a, "start")?).await),
        "catalog_remove" => res(crate::catalog::catalog_remove(arg(&a, "id")?).await),
        "disk_report" => res(crate::disk::disk_report().await),
        "disk_clean" => res(crate::disk::disk_clean(arg(&a, "what")?).await),
        "check_connection" => res(crate::docker::check_connection().await),
        "list_services" => res(crate::docker::list_services().await),
        "service_action" => res(crate::docker::service_action(arg(&a, "id")?, arg(&a, "action")?).await),
        "get_logs" => res(crate::docker::get_logs(arg(&a, "id")?, arg(&a, "lines")?).await),
        "game_settings" => res(crate::game::game_settings(arg(&a, "id")?).await),
        "game_settings_save" => res(crate::game::game_settings_save(arg(&a, "id")?, arg(&a, "values")?).await),
        "game_world_load" => res(crate::game::game_world_load(arg(&a, "id")?, arg(&a, "world")?).await),
        "game_world_delete" => res(crate::game::game_world_delete(arg(&a, "id")?, arg(&a, "world")?).await),
        "game_world_new" => res(crate::game::game_world_new(arg(&a, "id")?, arg(&a, "world")?).await),
        "health_check" => res(crate::health::health_check().await),
        "players_history" => res(crate::history::players_history(arg(&a, "game")?).await),
        "players_tracking_enable" => res(crate::history::players_tracking_enable().await),
        "join_notify_get" => res(crate::history::join_notify_get().await),
        "join_notify_set" => res(crate::history::join_notify_set(arg(&a, "config")?).await),
        "ipban_list" => res(crate::ipban::ipban_list().await),
        "ipban_add" => res(crate::ipban::ipban_add(arg(&a, "ip")?, arg(&a, "note")?).await),
        "ipban_remove" => res(crate::ipban::ipban_remove(arg(&a, "ip")?).await),
        "jf_status" => res(crate::jellyfin::jf_status().await),
        "jf_dashboard" => res(crate::jellyfin::jf_dashboard().await),
        "jf_set_key" => res(crate::jellyfin::jf_set_key(arg(&a, "key")?)),
        "bss_status" => res(crate::beeswarm::bss_status().await),
        "bss_action" => res(crate::beeswarm::bss_action(arg(&a, "action")?).await),
        "bss_screenshot" => res(crate::beeswarm::bss_screenshot(arg(&a, "quality")?).await),
        "bss_logs" => res(crate::beeswarm::bss_logs(arg(&a, "lines")?).await),
        "bss_input" => res(crate::beeswarm::bss_input(arg(&a, "input")?).await),
        "bss_install_url" => res(crate::beeswarm::bss_install_url(arg(&a, "url")?).await),
        "bss_remove" => res(crate::beeswarm::bss_remove(arg(&a, "id")?).await),
        "bss_set_active" => res(crate::beeswarm::bss_set_active(arg(&a, "id")?).await),
        "bss_config_set" => res(crate::beeswarm::bss_config_set(arg(&a, "config")?).await),
        "bss_rev_get" => res(crate::beeswarm::bss_rev_get().await),
        "bss_rev_set" => res(crate::beeswarm::bss_rev_set(arg(&a, "changes")?).await),
        "jf_apply" => res(crate::jellyfin::jf_apply(arg(&a, "action")?, arg(&a, "css")?, arg(&a, "plugins")?, arg(&a, "libraries")?, arg(&a, "language")?).await),
        "update_service" => res(crate::maintenance::update_service(arg(&a, "id")?).await),
        "backup_service" => res(crate::maintenance::backup_service(arg(&a, "id")?).await),
        "restore_backup" => res(crate::maintenance::restore_backup(arg(&a, "id")?, arg(&a, "file")?).await),
        "list_backups" => res(crate::maintenance::list_backups(arg(&a, "id")?).await),
        "mc_info" => res(crate::mods::mc_info(arg(&a, "server")?).await),
        "mc_old_mods" => res(crate::mods::mc_old_mods(arg(&a, "server")?).await),
        "mc_old_mods_remove" => res(crate::mods::mc_old_mods_remove(arg(&a, "server")?, arg(&a, "gameVersion")?).await),
        "mc_list_mods" => res(crate::mods::mc_list_mods(arg(&a, "server")?).await),
        "mc_set_enabled" => res(crate::mods::mc_set_enabled(arg(&a, "server")?, arg(&a, "file")?, arg(&a, "enabled")?).await),
        "mc_remove_mod" => res(crate::mods::mc_remove_mod(arg(&a, "server")?, arg(&a, "file")?).await),
        "mc_install_url" => res(crate::mods::mc_install_url(arg(&a, "server")?, arg(&a, "url")?, arg(&a, "file")?, arg(&a, "sha512")?).await),
        "nightly_status" => res(crate::nightly::nightly_status().await),
        "nightly_set" => res(crate::nightly::nightly_set(arg(&a, "enabled")?, arg(&a, "hour")?).await),
        "nightly_run_now" => res(crate::nightly::nightly_run_now().await),
        "offsite_status" => ok(crate::offsite::offsite_status()),
        "offsite_set" => res(crate::offsite::offsite_set(arg(&a, "enabled")?, arg(&a, "dest")?)),
        "offsite_copy" => res(crate::offsite::offsite_copy().await),
        "players_snapshot" => res(crate::players::players_snapshot(arg(&a, "game")?).await),
        "players_action" => res(crate::players::players_action(arg(&a, "game")?, arg(&a, "action")?, arg(&a, "id")?, arg(&a, "name")?, arg(&a, "reason")?).await),
        "public_status" => res(crate::public::public_status(arg(&a, "id")?).await),
        "public_set" => res(crate::public::public_set(arg(&a, "id")?, arg(&a, "on")?).await),
        "rust_list_plugins" => res(crate::rustmods::rust_list_plugins().await),
        "rust_set_enabled" => res(crate::rustmods::rust_set_enabled(arg(&a, "name")?, arg(&a, "enabled")?).await),
        "rust_remove_plugin" => res(crate::rustmods::rust_remove_plugin(arg(&a, "name")?).await),
        "rust_install_plugin" => res(crate::rustmods::rust_install_plugin(arg(&a, "downloadUrl")?).await),
        "rust_search_plugins" => res(crate::rustmods::rust_search_plugins(arg(&a, "query")?, arg(&a, "page")?).await),
        "schedules_list" => res(crate::schedules::schedules_list().await),
        "schedules_save" => res(crate::schedules::schedules_save(arg(&a, "list")?).await),
        "security_check" => res(crate::security::security_check().await),
        "security_fix" => res(crate::security::security_fix(arg(&a, "action")?, arg(&a, "target")?).await),
        "settings_get" => ok(crate::settings::settings_get()),
        "brand_set" => res(crate::settings::brand_set(arg(&a, "name")?, arg(&a, "icon")?, arg(&a, "color")?, arg(&a, "theme")?)),
        "welcome_reset" => res(crate::settings::welcome_reset()),
        "settings_set" => res(crate::settings::settings_set(arg(&a, "sshHost")?, arg(&a, "lanIp")?, arg(&a, "tailscaleIp")?)),
        "settings_probe" => res(crate::settings::settings_probe().await),
        "setup_key" => res(crate::setup::setup_key()),
        "setup_check" => res(crate::setup::setup_check(arg(&a, "host")?, arg(&a, "useAppKey")?).await),
        "setup_save" => res(crate::setup::setup_save(arg(&a, "host")?, arg(&a, "useAppKey")?, arg(&a, "lanIp")?, arg(&a, "tailscaleIp")?, arg(&a, "serverHome")?)),
        "setup_mark_done" => res(crate::setup::setup_mark_done()),
        "get_stats" => res(crate::stats::get_stats().await),
        "status_get" => res(crate::statuspage::status_get().await),
        "status_save" => res(crate::statuspage::status_save(arg(&a, "enabled")?, arg(&a, "config")?).await),
        "tm_list_mods" => res(crate::tmod::tm_list_mods().await),
        "tm_set_enabled" => res(crate::tmod::tm_set_enabled(arg(&a, "name")?, arg(&a, "enabled")?).await),
        "tm_install" => res(crate::tmod::tm_install(arg(&a, "link")?).await),
        "tm_workshop_info" => res(crate::tmod::tm_workshop_info(arg(&a, "ids")?).await),
        "tm_search" => res(crate::tmod::tm_search(arg(&a, "query")?).await),
        "tm_remove" => res(crate::tmod::tm_remove(arg(&a, "workshopId")?).await),
        "tm_update_all" => res(crate::tmod::tm_update_all().await),
        "versions_info" => res(crate::versions::versions_info(arg(&a, "id")?).await),
        "versions_switch" => res(crate::versions::versions_switch(arg(&a, "id")?, arg(&a, "version")?).await),
        "summary_get" => res(crate::weekly::summary_get().await),
        "summary_set" => res(crate::weekly::summary_set(arg(&a, "config")?).await),
        "summary_send_now" => res(crate::weekly::summary_send_now(arg(&a, "config")?).await),
        "router_status" => res(crate::upnp::router_status(arg(&a, "id")?).await),
        "router_set" => res(crate::upnp::router_set(arg(&a, "id")?, arg(&a, "on")?).await),
        "media_guess_names" => ok(crate::media::guess_named(arg(&a, "files")?)),
        "media_web_plan" => res(media_plan(arg(&a, "items")?).await),
        "media_web_finish" => res(crate::media::finish(arg(&a, "ok")?, arg(&a, "failed")?, arg(&a, "changed")?).await),
        "scripts_refresh" => res(crate::scripts::scripts_refresh().await),
        "players_tool" => res(crate::players::players_tool(arg(&a, "game")?, arg(&a, "tool")?, arg(&a, "id")?, arg(&a, "name")?, arg(&a, "text")?).await),
        "game_map" => res(crate::map::game_map(arg(&a, "id")?).await),
        "chunky_status" => res(crate::chunky::chunky_status().await),
        "chunky_start" => res(crate::chunky::chunky_start(arg(&a, "job")?).await),
        "chunky_action" => res(crate::chunky::chunky_action(arg(&a, "action")?).await),
        "chunky_auto" => res(crate::chunky::chunky_auto(arg(&a, "enabled")?).await),
        "dh_start" => res(crate::chunky::dh_start(arg(&a, "job")?).await),
        "dh_stop" => res(crate::chunky::dh_stop().await),
        "log_sources" => res(crate::activity::log_sources(arg(&a, "id")?).await),
        "log_read" => res(crate::activity::log_read(arg(&a, "id")?, arg(&a, "key")?, arg(&a, "lines")?).await),
        "mc_crash_check" => res(crate::doctor::mc_crash_check().await),
        "mc_memory" => res(crate::doctor::mc_memory().await),
        "mc_memory_set" => res(crate::doctor::mc_memory_set(arg(&a, "gb")?).await),
        "mc_lag" => res(crate::doctor::mc_lag().await),
        "mc_lag_profile" => res(crate::doctor::mc_lag_profile().await),
        "mc_restart_status" => res(crate::doctor::mc_restart_status().await),
        "mc_restart_countdown" => res(crate::doctor::mc_restart_countdown(arg(&a, "minutes")?, arg(&a, "reason")?).await),
        "mc_restart_cancel" => res(crate::doctor::mc_restart_cancel().await),
        "drives_report" => res(crate::drives::drives_report().await),
        "drive_prepare" => res(crate::drives::drive_prepare(arg(&a, "name")?, arg(&a, "confirm")?).await),
        "mc_move_to" => res(crate::drives::mc_move_to(arg(&a, "name")?).await),
        "mc_move_cleanup" => res(crate::drives::mc_move_cleanup().await),
        "service_health" => res(crate::svchealth::service_health(arg(&a, "id")?).await),
        "game_mods_list" => res(crate::gamemods::game_mods_list(arg(&a, "id")?).await),
        "game_mods_search" => res(crate::gamemods::game_mods_search(arg(&a, "id")?, arg(&a, "query")?).await),
        "game_mods_add" => res(crate::gamemods::game_mods_add(arg(&a, "id")?, arg(&a, "reference")?).await),
        "game_mods_remove" => res(crate::gamemods::game_mods_remove(arg(&a, "id")?, arg(&a, "item")?).await),
        "game_rules" => res(crate::gamerules::game_rules(arg(&a, "id")?).await),
        "game_rule_set" => res(crate::gamerules::game_rule_set(arg(&a, "id")?, arg(&a, "key")?, arg(&a, "value")?).await),
        "live_map_status" => res(crate::livemap::live_map_status(arg(&a, "id")?).await),
        "live_map_setup" => res(crate::livemap::live_map_setup(arg(&a, "id")?).await),
        "live_map_render" => res(crate::livemap::live_map_render(arg(&a, "id")?, arg(&a, "what")?).await),
        "mc_border" => res(crate::border::mc_border(arg(&a, "id")?).await),
        "economy_report" => res(crate::economy::economy_report(arg(&a, "id")?, arg(&a, "days")?).await),
        "economy_available" => res(crate::economy::economy_available(arg(&a, "id")?).await),
        "economy_mods" => res(crate::economy::economy_mods(arg(&a, "id")?).await),
        "playtime_get" => res(crate::playtime::playtime_get().await),
        "playtime_set" => res(crate::playtime::playtime_set(arg(&a, "config")?).await),
        "shop_get" => res(crate::shopedit::shop_get(arg(&a, "id")?).await),
        "shop_settings_set" => res(crate::shopedit::shop_settings_set(arg(&a, "id")?, arg(&a, "settings")?).await),
        "shop_prices_set" => res(crate::shopedit::shop_prices_set(arg(&a, "id")?, arg(&a, "changes")?).await),
        "shop_category_set" => res(crate::shopedit::shop_category_set(arg(&a, "id")?, arg(&a, "name")?, arg(&a, "icon")?, arg(&a, "enabled")?).await),
        "shop_rules_set" => res(crate::shopedit::shop_rules_set(arg(&a, "id")?, arg(&a, "rules")?).await),
        "shop_prices_preview" => res(crate::shopedit::shop_prices_preview(arg(&a, "id")?, arg(&a, "changes")?, arg(&a, "rules")?).await),
        "shop_rarity" => res(crate::shopedit::shop_rarity(arg(&a, "id")?, arg(&a, "rules")?).await),
        "shop_rarity_adjust" => res(crate::shopedit::shop_rarity_adjust(arg(&a, "id")?, arg(&a, "rules")?).await),
        "shop_rarity_rebase" => res(crate::shopedit::shop_rarity_rebase(arg(&a, "id")?).await),
        "extras_get" => res(crate::shopedit::extras_get().await),
        "shop_sales" => res(crate::shoptools::shop_sales(arg(&a, "id")?).await),
        "shop_item_info" => res(crate::shoptools::shop_item_info(arg(&a, "id")?, arg(&a, "item")?).await),
        "shop_history" => res(crate::shoptools::shop_history(arg(&a, "id")?).await),
        "shop_history_restore" => res(crate::shoptools::shop_history_restore(arg(&a, "id")?, arg(&a, "file")?).await),
        "shop_profiles" => res(crate::shoptools::shop_profiles(arg(&a, "id")?).await),
        "shop_profile_save" => res(crate::shoptools::shop_profile_save(arg(&a, "id")?, arg(&a, "name")?).await),
        "shop_profile_apply" => res(crate::shoptools::shop_profile_apply(arg(&a, "id")?, arg(&a, "name")?).await),
        "shop_profile_delete" => res(crate::shoptools::shop_profile_delete(arg(&a, "id")?, arg(&a, "name")?).await),
        "shop_item_add" => res(crate::shoptools::shop_item_add(arg(&a, "id")?, arg(&a, "item")?, arg(&a, "category")?, arg(&a, "buy")?, arg(&a, "sell")?).await),
        "shop_category_rename" => res(crate::shoptools::shop_category_rename(arg(&a, "id")?, arg(&a, "key")?, arg(&a, "label")?).await),
        "shop_categories_order" => res(crate::shoptools::shop_categories_order(arg(&a, "id")?, arg(&a, "keys")?).await),
        "rare_get" => res(crate::shoptools::rare_get().await),
        "rare_item_set" => res(crate::shoptools::rare_item_set(arg(&a, "item")?, arg(&a, "group")?).await),
        "rare_black_market_set" => res(crate::shoptools::rare_black_market_set(arg(&a, "item")?, arg(&a, "allowed")?).await),
        "system_updates_get" => res(crate::system::system_updates_get(arg(&a, "refresh")?).await),
        "system_updates_install" => res(crate::system::system_updates_install().await),
        "system_reboot" => res(crate::system::system_reboot(arg(&a, "minutes")?).await),
        "system_reboot_cancel" => res(crate::system::system_reboot_cancel().await),
        "extras_set" => res(crate::shopedit::extras_set(arg(&a, "extras")?).await),
        "mod_config_list" => res(crate::modconfig::mod_config_list(arg(&a, "id")?).await),
        "mod_config_read" => res(crate::modconfig::mod_config_read(arg(&a, "id")?, arg(&a, "path")?).await),
        "mod_config_write" => res(crate::modconfig::mod_config_write(arg(&a, "id")?, arg(&a, "path")?, arg(&a, "text")?).await),
        "mc_border_set" => res(crate::border::mc_border_set(arg(&a, "id")?, arg(&a, "x")?, arg(&a, "z")?, arg(&a, "size")?, arg(&a, "seconds")?).await),
        "gamewatch_get" => res(crate::gamewatch::gamewatch_get().await),
        "gamewatch_set" => res(crate::gamewatch::gamewatch_set(arg(&a, "config")?).await),
        "gamewatch_check" => res(crate::gamewatch::gamewatch_check(arg(&a, "config")?).await),
        "ui_set" => res(crate::settings::ui_set(arg(&a, "ui")?)),
        "adopt_scan" => res(crate::adopt::adopt_scan().await),
        "adopt_run" => res(crate::adopt::adopt_run(arg(&a, "project")?).await),
        "adopt_add" => res(crate::adopt::adopt_add(arg(&a, "dir")?, arg(&a, "start")?).await),
        _ => Err(format!("Unknown command: {name}")),
    }
}

/// Start the web server. HM_PORT (default 8080), HM_WEB_DIR (default /app/dist).
/// Local mode (HM_LOCAL_USER set): fill in the settings the setup wizard would
/// ask for, from the machine itself, so a plain compose file is all you need.
async fn local_mode_setup() {
    let Some(user) = crate::ssh::local_user() else { return };
    let mut s = crate::settings::load();
    let needs = s.lan_ip.is_empty() || s.server_home.is_empty() || !s.setup_done || s.ssh_host.is_empty();
    if !needs {
        return;
    }
    let out = crate::ssh::run(
        "echo HOME=$HOME; echo HOST=$(hostname); \
         echo IP=$(ip -4 route get 1.1.1.1 2>/dev/null | awk '{for (i=1;i<NF;i++) if ($i==\"src\") {print $(i+1); exit}}'); \
         echo TS=$(tailscale ip -4 2>/dev/null | head -1)"
            .into(),
    )
    .await;
    let Ok(out) = out else {
        eprintln!("Local mode: couldn't run commands as {user} on this machine. Check pid: host, privileged: true and user: \"0:0\" in compose.yaml.");
        return;
    };
    let get = |k: &str| out.lines().find_map(|l| l.strip_prefix(&format!("{k}="))).map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    if s.server_home.is_empty() {
        s.server_home = get("HOME").unwrap_or_default();
    }
    if s.lan_ip.is_empty() {
        s.lan_ip = get("IP").filter(|ip| crate::settings::is_home_ip(ip)).unwrap_or_default();
    }
    if s.tailscale_ip.is_empty() {
        s.tailscale_ip = get("TS").unwrap_or_default();
    }
    if s.ssh_host.is_empty() {
        s.ssh_host = format!("{user}@{}", get("HOST").unwrap_or_else(|| "this-server".into()));
    }
    s.setup_done = true;
    let _ = crate::settings::save(&s);
    println!("Local mode: managing this machine as {user} (address {}).", if s.lan_ip.is_empty() { "unknown" } else { &s.lan_ip });
}

/// For Docker's health check (and you): is the web server up?
async fn health() -> Response {
    Json(json!({ "ok": true, "version": VERSION })).into_response()
}

/// Stop cleanly on "docker stop" (SIGTERM) or Ctrl+C: finish what's in flight, then exit.
async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let term = async {
        if let Ok(mut s) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            s.recv().await;
        }
    };
    #[cfg(not(unix))]
    let term = std::future::pending::<()>();
    tokio::select! {
        _ = ctrl_c => {},
        _ = term => {},
    }
}

/// No framing by other pages (clickjacking), no type guessing, no referrers leaking addresses.
async fn security_headers(mut res: Response) -> Response {
    let h = res.headers_mut();
    h.insert(header::X_FRAME_OPTIONS, header::HeaderValue::from_static("DENY"));
    h.insert(header::X_CONTENT_TYPE_OPTIONS, header::HeaderValue::from_static("nosniff"));
    h.insert(header::REFERRER_POLICY, header::HeaderValue::from_static("no-referrer"));
    h.insert(
        header::CONTENT_SECURITY_POLICY,
        header::HeaderValue::from_static("frame-ancestors 'none'; base-uri 'self'; form-action 'self'"),
    );
    res
}

pub async fn serve() {
    let _ = STARTED.set(Instant::now());
    tokio::spawn(local_mode_setup());
    let port: u16 = std::env::var("HM_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(8080);
    let dir = PathBuf::from(std::env::var("HM_WEB_DIR").unwrap_or_else(|_| "/app/dist".into()));
    let pages = ServeDir::new(&dir).fallback(ServeFile::new(dir.join("index.html")));
    let state: Shared = Arc::new(AppState { sessions: Mutex::new(load_sessions()), ..Default::default() });
    let app = Router::new()
        .route("/api/health", get(health))
        .route("/api/auth", get(auth_status))
        .route("/api/auth/setup", post(auth_setup))
        .route("/api/auth/login", post(auth_login))
        .route("/api/auth/logout", post(auth_logout))
        .route("/api/cmd/{name}", post(cmd).layer(DefaultBodyLimit::max(4 * 1024 * 1024)))
        .route("/api/upload/mc_upload_mod", post(upload_mod).layer(DefaultBodyLimit::max(200 * 1024 * 1024)))
        .route("/api/upload/bss_install_file", post(upload_bss).layer(DefaultBodyLimit::max(1024 * 1024 * 1024)))
        .route("/api/upload/media", post(upload_media).layer(DefaultBodyLimit::disable()))
        .fallback_service(pages)
        .layer(axum::middleware::map_response(security_headers))
        .with_state(state);
    let listener = tokio::net::TcpListener::bind(("0.0.0.0", port)).await.expect("Couldn't open the web port");
    println!("Homelab Manager (web) is running on port {port}.");
    if !has_password() {
        println!("Open it in a browser to choose your password.");
    }
    axum::serve(listener, app.into_make_service_with_connect_info::<std::net::SocketAddr>()).with_graceful_shutdown(shutdown_signal()).await.expect("Web server stopped");
    println!("Homelab Manager (web) stopped.");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert_eq!(semver("v0.7.1"), Some((0, 7, 1)));
        assert_eq!(semver("0.10"), Some((0, 10, 0)));
        assert!(semver("v1.0.0").unwrap() > semver("0.9.9").unwrap());
        assert_eq!(semver("latest"), None);
    }

    #[test]
    fn saved_logins() {
        let h = super::token_hash("abc");
        assert_eq!(h.len(), 64);
        assert_ne!(h, "abc");
        let text = format!("{h} 2000\n{h}x 3000\nbad\n{} 500\n", "0".repeat(64));
        let s = super::parse_sessions(&text, 1000);
        assert_eq!(s.len(), 1, "expired and malformed lines are dropped");
        assert_eq!(s[&h], 2000);
    }
}
