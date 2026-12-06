//! "Add films & shows": copy video files from this PC into Jellyfin, named the
//! way Jellyfin likes, then ask Jellyfin to scan.
//!
//! - Films go to Jellyfin's films folder (the host side of `…:/media`):
//!   `Title (Year)/Title (Year).mkv`
//! - Shows go to a separate shows folder (`…:/shows`, added to Jellyfin's compose
//!   file the first time), so they never land in the films library:
//!   `Show/Season 01/Show S01E02.mkv`
//! - Subtitles next to a video (`film.en.srt`) are copied along with it.
//!
//! Copies use rsync over the same SSH login, with live progress.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use serde::{Deserialize, Serialize};
use serde_json::json;
#[cfg(feature = "desktop")]
use tauri::Emitter;

use crate::ssh;

const VIDEO: &[&str] = &["mkv", "mp4", "m4v", "avi", "mov", "webm", "ts", "wmv", "mpg", "mpeg", "flv"];
const SUBS: &[&str] = &["srt", "ass", "ssa", "sub", "vtt", "idx"];
/// Words that mark where the title ends in a release-style filename.
const JUNK: &[&str] = &[
    "2160p", "1080p", "720p", "480p", "4k", "uhd", "hdr", "hdr10", "dv", "bluray", "blu-ray", "brrip", "bdrip", "webrip", "web-dl", "webdl", "web",
    "hdtv", "dvdrip", "dvd", "x264", "x265", "h264", "h265", "hevc", "avc", "aac", "ac3", "dts", "remux", "proper", "repack", "extended", "unrated",
    "remastered", "multi", "10bit", "imax",
];

static CANCEL: AtomicBool = AtomicBool::new(false);
static CHILD: AtomicU32 = AtomicU32::new(0);

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MediaItem {
    /// Full path of the video on this PC.
    path: String,
    size: u64,
    /// movie | episode
    kind: String,
    title: String,
    year: Option<u16>,
    season: Option<u16>,
    episode: Option<u16>,
    /// Subtitle files to copy along: (path on this PC, suffix such as ".en.srt").
    subs: Vec<(String, String)>,
}

/// Split "The.Matrix.1999.1080p" into words, keeping things like "S01E02" whole.
fn words(stem: &str) -> Vec<String> {
    stem.replace(['.', '_'], " ")
        .split_whitespace()
        .map(|w| w.trim_matches(|c: char| "[](){}-".contains(c)).to_string())
        .filter(|w| !w.is_empty())
        .collect()
}

/// "S01E02", "s1e2" or "1x02" -> (1, 2)
fn episode_tag(w: &str) -> Option<(u16, u16)> {
    let l = w.to_ascii_lowercase();
    if let Some(rest) = l.strip_prefix('s') {
        let (s, e) = rest.split_once('e')?;
        let e: String = e.chars().take_while(|c| c.is_ascii_digit()).collect();
        if !s.is_empty() && s.len() <= 2 && s.chars().all(|c| c.is_ascii_digit()) && !e.is_empty() && e.len() <= 3 {
            return Some((s.parse().ok()?, e.parse().ok()?));
        }
    }
    let (s, e) = l.split_once('x')?;
    if (1..=2).contains(&s.len()) && e.len() == 2 && s.chars().chain(e.chars()).all(|c| c.is_ascii_digit()) {
        return Some((s.parse().ok()?, e.parse().ok()?));
    }
    None
}

fn year_of(w: &str) -> Option<u16> {
    let y: u16 = w.parse().ok()?;
    (w.len() == 4 && (1900..=2099).contains(&y)).then_some(y)
}

fn is_junk(w: &str) -> bool {
    JUNK.contains(&w.to_ascii_lowercase().as_str())
}

/// Best guess from a filename (and its folders, for "Season 1/E02.mkv").
pub fn guess(path: &Path) -> (String, String, Option<u16>, Option<u16>, Option<u16>) {
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let w = words(&stem);
    if let Some(i) = w.iter().position(|x| episode_tag(x).is_some()) {
        let (s, e) = episode_tag(&w[i]).unwrap();
        let mut title: Vec<&str> = w[..i].iter().map(String::as_str).filter(|x| year_of(x).is_none()).collect();
        if title.is_empty() {
            // Name is only "S01E02": use the folder (skipping a "Season 1" folder).
            let mut dir = path.parent();
            while let Some(d) = dir {
                let n = d.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                if !n.to_ascii_lowercase().starts_with("season") && !n.is_empty() {
                    let t = words(&n).into_iter().take_while(|x| !is_junk(x) && episode_tag(x).is_none()).collect::<Vec<_>>().join(" ");
                    return ("episode".into(), t, None, Some(s), Some(e));
                }
                dir = d.parent();
            }
            title = vec!["Unknown show"];
        }
        return ("episode".into(), title.join(" "), None, Some(s), Some(e));
    }
    // A film: the title runs up to the year (the last one, for "2001 A Space Odyssey 1968") or the first junk word.
    let year_at = w.iter().enumerate().skip(1).filter(|(_, x)| year_of(x).is_some()).map(|(i, _)| i).last();
    let end = year_at.or_else(|| w.iter().position(|x| is_junk(x))).unwrap_or(w.len());
    let title = w[..end.max(1).min(w.len())].join(" ");
    ("movie".into(), title, year_at.and_then(|i| year_of(&w[i])), None, None)
}

fn ext_of(p: &Path) -> String {
    p.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default()
}

/// Subtitles next to `video` whose name starts with the video's name.
fn subtitles_for(video: &Path) -> Vec<(String, String)> {
    let (Some(dir), Some(stem)) = (video.parent(), video.file_stem().map(|s| s.to_string_lossy().into_owned())) else { return vec![] };
    let Ok(entries) = std::fs::read_dir(dir) else { return vec![] };
    let mut out = vec![];
    for e in entries.flatten() {
        let p = e.path();
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if SUBS.contains(&ext_of(&p).as_str()) && name.starts_with(&stem) {
            out.push((p.to_string_lossy().into_owned(), name[stem.len()..].to_string()));
        }
    }
    out.sort();
    out
}

fn collect(p: &Path, out: &mut Vec<PathBuf>, depth: u8) {
    if p.is_dir() && depth < 6 {
        if let Ok(entries) = std::fs::read_dir(p) {
            let mut v: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
            v.sort();
            for c in v {
                collect(&c, out, depth + 1);
            }
        }
    } else if p.is_file() && VIDEO.contains(&ext_of(p).as_str()) {
        let name = p.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        if !name.contains("sample") && !name.starts_with('.') {
            out.push(p.to_path_buf());
        }
    }
}

/// Files or folders picked on this PC -> videos with a guessed name.
#[cfg_attr(feature = "desktop", tauri::command)]
pub fn media_guess(paths: Vec<String>) -> Vec<MediaItem> {
    let mut files = vec![];
    for p in &paths {
        collect(Path::new(p), &mut files, 0);
    }
    files.dedup();
    files
        .into_iter()
        .map(|f| {
            let (kind, title, year, season, episode) = guess(&f);
            MediaItem {
                size: std::fs::metadata(&f).map(|m| m.len()).unwrap_or(0),
                subs: subtitles_for(&f),
                path: f.to_string_lossy().into_owned(),
                kind,
                title,
                year,
                season,
                episode,
            }
        })
        .collect()
}

/// Web version: videos picked in a browser, as (id, name with any folders, size).
/// The id stays as the item's `path`; the name is used for guessing.
#[cfg(feature = "web")]
pub fn guess_named(files: Vec<(String, String, u64)>) -> Vec<MediaItem> {
    files
        .into_iter()
        .filter(|(_, name, _)| VIDEO.contains(&ext_of(Path::new(name)).as_str()))
        .map(|(id, name, size)| {
            let (kind, title, year, season, episode) = guess(Path::new(&name));
            // Keep the real extension visible at the end of the id (destination() reads it).
            let path = if id.ends_with(&format!(".{}", ext_of(Path::new(&name)))) { id } else { format!("{id}/{name}") };
            MediaItem { path, size, kind, title, year, season, episode, subs: vec![] }
        })
        .collect()
}

/// Safe file/folder name: no slashes or characters Windows/Jellyfin dislike.
fn clean(s: &str) -> String {
    let s: String = s.chars().map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { ' ' } else { c }).collect();
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    s.trim_matches(|c: char| c == '.' || c == ' ').chars().take(120).collect()
}

/// Where an item goes, relative to the films or shows folder.
fn destination(i: &MediaItem) -> Result<(bool, String), String> {
    let title = clean(&i.title);
    if title.is_empty() {
        return Err(format!("Give {} a title first.", Path::new(&i.path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()));
    }
    let ext = ext_of(Path::new(&i.path));
    if !VIDEO.contains(&ext.as_str()) {
        return Err(format!("{} isn't a video file.", i.path));
    }
    if i.kind == "episode" {
        let (s, e) = (i.season.unwrap_or(1), i.episode.ok_or(format!("Which episode is {title}?"))?);
        Ok((true, format!("{title}/Season {s:02}/{title} S{s:02}E{e:02}.{ext}")))
    } else {
        let name = match i.year {
            Some(y) => format!("{title} ({y})"),
            None => title,
        };
        Ok((false, format!("{name}/{name}.{ext}")))
    }
}

/// Finds Jellyfin's films folder and adds a shows folder (…:/shows) if missing.
const PREPARE: &str = r###"
import json, os, re, subprocess, sys
home = sys.argv[1]
p = "/opt/homelab/jellyfin/compose.yaml"
try:
    src = open(p).read()
except OSError:
    sys.exit("Jellyfin isn't set up in /opt/homelab/jellyfin.")
def mount(target):
    return re.search(r'^([ \t]*)-[ \t]*"?([^:"\n]+):' + target + r'(?::ro)?"?[ \t]*(?:#.*)?$', src, re.M)
mf = mount("/media")
if not mf:
    sys.exit("Couldn't find Jellyfin's films folder (a line ending in :/media) in its compose file.")
films = mf.group(2).strip()
ms = mount("/shows")
changed = False
if ms:
    shows = ms.group(2).strip()
else:
    shows = home + "/Videos/shows"
    os.makedirs(shows, exist_ok=True)
    nl = src.find("\n", mf.end())
    nl = len(src) if nl < 0 else nl + 1
    new = src[:nl] + mf.group(1) + "- " + shows + ":/shows   # TV shows (added by Homelab Manager)\n" + src[nl:]
    open(p + ".before-shows", "w").write(src)
    open(p, "w").write(new)
    r = subprocess.run(["docker", "compose", "-f", p, "up", "-d"], capture_output=True, text=True)
    if r.returncode:
        open(p, "w").write(src)
        subprocess.run(["docker", "compose", "-f", p, "up", "-d"], capture_output=True)
        sys.exit("Couldn't add the shows folder to Jellyfin: " + (r.stderr.strip().splitlines() or ["unknown error"])[-1])
    changed = True
os.makedirs(films, exist_ok=True)
print(json.dumps({"films": films, "shows": shows, "changed": changed}))
"###;

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Progress {
    index: usize,
    percent: u8,
    /// copying | done | failed | skipped
    state: &'static str,
    message: Option<String>,
}

fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// rsync one file, reporting percent through `tick`.
fn rsync(src: &str, dest: &str, mut tick: impl FnMut(u8)) -> Result<(), String> {
    let mut cmd = Command::new("rsync");
    if let Some(sock) = ssh::find_agent() {
        cmd.env("SSH_AUTH_SOCK", sock);
    }
    let ssh_cmd = format!(
        "ssh {} -o BatchMode=yes -o ConnectTimeout=10",
        ssh::identity_args().iter().map(|a| format!("'{a}'")).collect::<Vec<_>>().join(" ")
    );
    let mut child = cmd
        .args(["-s", "--partial", "--info=progress2", "--no-inc-recursive", "--chmod=D755,F644", "-t", "-e", &ssh_cmd])
        .arg(src)
        .arg(format!("{}:{dest}", ssh::host()))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| if e.kind() == std::io::ErrorKind::NotFound { "rsync isn't installed on this PC. Install it with: sudo pacman -S rsync".to_string() } else { format!("Couldn't run rsync: {e}") })?;
    CHILD.store(child.id(), Ordering::SeqCst);
    let mut out = child.stdout.take().unwrap();
    let mut buf = [0u8; 4096];
    let mut line = String::new();
    while let Ok(n) = out.read(&mut buf) {
        if n == 0 {
            break;
        }
        for c in String::from_utf8_lossy(&buf[..n]).chars() {
            if c == '\r' || c == '\n' {
                if let Some(p) = line.split_whitespace().find_map(|w| w.strip_suffix('%').and_then(|v| v.parse::<u8>().ok())) {
                    tick(p);
                }
                line.clear();
            } else {
                line.push(c);
            }
        }
    }
    let mut err = String::new();
    if let Some(mut e) = child.stderr.take() {
        let _ = e.read_to_string(&mut err);
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    CHILD.store(0, Ordering::SeqCst);
    if CANCEL.load(Ordering::SeqCst) {
        return Err("Stopped.".into());
    }
    if status.success() {
        Ok(())
    } else if err.contains("No space left") {
        Err("The server's disk is full.".into())
    } else {
        Err(err.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("rsync failed.").to_string())
    }
}

/// Copy everything, then add the libraries (if needed) and scan.
#[cfg(feature = "desktop")]
#[tauri::command]
pub async fn media_upload(app: tauri::AppHandle, items: Vec<MediaItem>) -> Result<String, String> {
    CANCEL.store(false, Ordering::SeqCst);
    // 1. Folders on the server (and the shows folder in Jellyfin, first time only).
    let (full, changed) = prepare(&items).await?;

    // 2. Copy, one file at a time.
    let app2 = app.clone();
    let results = tokio::task::spawn_blocking(move || {
        let mut ok = 0usize;
        let mut failed: Vec<String> = vec![];
        for (index, (item, dest)) in items.iter().zip(full.iter()).enumerate() {
            if CANCEL.load(Ordering::SeqCst) {
                let _ = app2.emit("media-progress", Progress { index, percent: 0, state: "skipped", message: None });
                continue;
            }
            let _ = app2.emit("media-progress", Progress { index, percent: 0, state: "copying", message: None });
            let mut last = 0u8;
            let res = rsync(&item.path, dest, |p| {
                if p != last {
                    last = p;
                    let _ = app2.emit("media-progress", Progress { index, percent: p, state: "copying", message: None });
                }
            });
            match res {
                Ok(()) => {
                    // Subtitles: same name as the video, plus their own ending (".en.srt").
                    let base = dest.rsplit_once('.').map(|(b, _)| b.to_string()).unwrap_or(dest.clone());
                    for (sub, suffix) in &item.subs {
                        let _ = rsync(sub, &format!("{base}{suffix}"), |_| {});
                    }
                    ok += 1;
                    let _ = app2.emit("media-progress", Progress { index, percent: 100, state: "done", message: None });
                }
                Err(e) => {
                    failed.push(format!("{}: {e}", item.title));
                    let _ = app2.emit("media-progress", Progress { index, percent: 0, state: "failed", message: Some(e) });
                }
            }
        }
        (ok, failed)
    })
    .await
    .map_err(|e| format!("Internal error: {e}"))?;
    let (ok, failed) = results;
    finish(ok, failed, changed).await
}

/// Where each item goes on the server (full paths), after making the folders.
/// The bool says Jellyfin got a new Shows folder (and restarted once).
pub(crate) async fn prepare(items: &[MediaItem]) -> Result<(Vec<String>, bool), String> {
    if items.is_empty() {
        return Err("Nothing to add.".into());
    }
    let plans: Vec<(bool, String)> = items.iter().map(destination).collect::<Result<_, _>>()?;
    let cfg = crate::settings::load();
    let home = if cfg.server_home.is_empty() { crate::settings::DEFAULT_SERVER_HOME.to_string() } else { cfg.server_home.clone() };
    let out = ssh::run_with_input(format!("python3 - {}", quote(&home)), PREPARE.as_bytes().to_vec()).await?;
    let info: serde_json::Value = serde_json::from_str(out.trim().lines().last().unwrap_or("{}")).map_err(|_| format!("Unexpected answer: {}", out.trim()))?;
    let films = info["films"].as_str().ok_or("Couldn't find the films folder.")?.to_string();
    let shows = info["shows"].as_str().ok_or("Couldn't find the shows folder.")?.to_string();
    let full: Vec<String> = plans.iter().map(|(is_show, rel)| format!("{}/{rel}", if *is_show { &shows } else { &films })).collect();
    let dirs: Vec<String> = full.iter().filter_map(|f| f.rsplit_once('/').map(|(d, _)| quote(d))).collect();
    ssh::run(format!("mkdir -p -- {}", dirs.join(" "))).await?;
    Ok((full, info["changed"].as_bool() == Some(true)))
}

/// After copying: add the libraries, ask Jellyfin to scan, and say how it went.
pub(crate) async fn finish(ok: usize, failed: Vec<String>, changed: bool) -> Result<String, String> {
    let mut note = String::new();
    if ok > 0 {
        let libs = json!({ "libraries": [
            { "name": "Movies", "type": "movies", "path": "/media" },
            { "name": "Shows", "type": "tvshows", "path": "/shows" },
        ]});
        match crate::jellyfin::run_helper("media-libraries", libs).await {
            Ok(v) => note = format!(" {}", v["done"].as_str().unwrap_or("")),
            Err(e) if e.contains("API key first") => note = " Add your Jellyfin API key in the Customise tab and new things show up straight away; without it Jellyfin finds them on its next scheduled scan.".into(),
            Err(e) => note = format!(" (Couldn't ask Jellyfin to scan: {e})"),
        }
    }
    let shows_added = if changed { " Jellyfin got a new Shows folder and restarted once." } else { "" };
    if failed.is_empty() {
        Ok(format!("Added {ok} file{} to Jellyfin.{shows_added}{note}", if ok == 1 { "" } else { "s" }))
    } else if ok > 0 {
        Err(format!("Added {ok}, but {} failed:\n{}{note}", failed.len(), failed.join("\n")))
    } else {
        Err(failed.join("\n"))
    }
}

/// Stop the current copy (what's already copied stays).
#[cfg_attr(feature = "desktop", tauri::command)]
pub fn media_cancel() {
    CANCEL.store(true, Ordering::SeqCst);
    let pid = CHILD.load(Ordering::SeqCst);
    if pid != 0 {
        let _ = Command::new("kill").arg(pid.to_string()).status();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn g(p: &str) -> (String, String, Option<u16>, Option<u16>, Option<u16>) {
        guess(Path::new(p))
    }

    #[test]
    fn films() {
        assert_eq!(g("/x/The.Matrix.1999.1080p.BluRay.x264.mkv"), ("movie".into(), "The Matrix".into(), Some(1999), None, None));
        assert_eq!(g("/x/Big Buck Bunny (2008).mp4"), ("movie".into(), "Big Buck Bunny".into(), Some(2008), None, None));
        assert_eq!(g("/x/2001.A.Space.Odyssey.1968.mkv").2, Some(1968));
        assert_eq!(g("/x/2001.A.Space.Odyssey.1968.mkv").1, "2001 A Space Odyssey");
        assert_eq!(g("/x/Home_Video.720p.mkv"), ("movie".into(), "Home Video".into(), None, None, None));
        assert_eq!(g("/x/holiday.mp4").1, "holiday");
    }

    #[test]
    fn episodes() {
        assert_eq!(g("/x/Some.Show.S02E05.720p.mkv"), ("episode".into(), "Some Show".into(), None, Some(2), Some(5)));
        assert_eq!(g("/x/Some Show 1x03.mkv"), ("episode".into(), "Some Show".into(), None, Some(1), Some(3)));
        assert_eq!(g("/tv/Great Show/Season 1/S01E02.mkv"), ("episode".into(), "Great Show".into(), None, Some(1), Some(2)));
    }

    #[test]
    fn destinations() {
        let mut i = MediaItem { path: "/x/a.mkv".into(), size: 1, kind: "movie".into(), title: "Big: Buck/Bunny".into(), year: Some(2008), season: None, episode: None, subs: vec![] };
        assert_eq!(destination(&i).unwrap(), (false, "Big Buck Bunny (2008)/Big Buck Bunny (2008).mkv".into()));
        i.kind = "episode".into();
        i.title = "Show".into();
        i.season = Some(1);
        i.episode = Some(12);
        assert_eq!(destination(&i).unwrap(), (true, "Show/Season 01/Show S01E12.mkv".into()));
        i.title = " .. ".into();
        assert!(destination(&i).is_err());
    }
}
