//! Customise Jellyfin through its own API: theme (Custom CSS), plugins,
//! hardware transcoding, and libraries.
//!
//! A small Python helper runs on the server and talks to Jellyfin on
//! 127.0.0.1:8096. The API key (from Settings, stored on this PC only) goes to
//! it through stdin inside the script, never on a command line. Every change
//! makes a Jellyfin backup first.

use serde::Deserialize;
use serde_json::{json, Value};

use crate::maintenance::backup_service;
use crate::settings;
use crate::ssh;

const HELPER: &str = r##"import json, re, subprocess, sys, urllib.error, urllib.parse, urllib.request
req = json.load(sys.stdin)
KEY, ACTION, OPT = req["key"], req["action"], req.get("options", {})
BASE = "http://127.0.0.1:8096"

def call(method, path, body=None):
    data = None if body is None else json.dumps(body).encode()
    # Newer Jellyfin wants "Authorization: MediaBrowser Token=..."; older accepts X-Emby-Token. Send both.
    r = urllib.request.Request(BASE + path, data=data, method=method,
                               headers={"Authorization": 'MediaBrowser Client="Homelab Manager", Device="Homelab Manager", DeviceId="homelab-manager", Version="1.0", Token="%s"' % KEY,
                                        "X-Emby-Token": KEY, "Content-Type": "application/json"})
    try:
        with urllib.request.urlopen(r, timeout=90) as resp:
            t = resp.read().decode("utf-8", "replace")
            return json.loads(t) if t.strip() else None
    except urllib.error.HTTPError as e:
        if e.code == 401:
            sys.exit("Jellyfin rejected the API key. Make a new one in Jellyfin: Dashboard > API Keys.")
        sys.exit("Jellyfin answered %d for %s" % (e.code, path.split("?")[0]))
    except urllib.error.URLError as e:
        sys.exit("Can't reach Jellyfin on port 8096 (%s). Is it running?" % e.reason)

def g(d, k):  # Jellyfin mixes camelCase and PascalCase
    return d.get(k, d.get(k[:1].upper() + k[1:]))

def vainfo(driver=None):
    args = ["docker", "exec"] + (["-e", "LIBVA_DRIVER_NAME=" + driver] if driver else []) + \
           ["jellyfin", "/usr/lib/jellyfin-ffmpeg/vainfo", "--display", "drm", "--device", "/dev/dri/renderD128"]
    p = subprocess.run(args, capture_output=True, text=True)
    text = p.stdout + p.stderr
    drv = re.search(r"Driver version: (.*)", text)
    return ("VAProfileH264" in text, drv.group(1).strip() if drv else "", set(re.findall(r"VAProfile([A-Za-z0-9]+)", text)))

out = {}
if ACTION == "status":
    info = call("GET", "/System/Info")
    out["server"] = {"name": info.get("ServerName"), "version": info.get("Version")}
    out["libraries"] = [{"name": l["Name"], "type": l.get("CollectionType") or "mixed", "paths": l.get("Locations", [])}
                        for l in call("GET", "/Library/VirtualFolders")]
    css = (call("GET", "/System/Configuration/branding") or {}).get("CustomCss") or ""
    out["theme"] = "homelab" if "homelab-manager-theme" in css else ("custom" if css.strip() else "")
    out["gpu"] = call("GET", "/System/Configuration/encoding").get("HardwareAccelerationType") or "none"
    out["plugins"] = [{"name": p["Name"], "version": p["Version"], "status": p.get("Status", "")} for p in call("GET", "/Plugins")]
elif ACTION == "theme":
    b = call("GET", "/System/Configuration/branding") or {}
    b["CustomCss"] = OPT.get("css", "")
    call("POST", "/System/Configuration/branding", b)
    out["done"] = "Theme applied. Reload Jellyfin in your browser (Ctrl+Shift+R) to see it." if b["CustomCss"] else "Theme removed: Jellyfin looks like it did before."
elif ACTION == "gpu":
    ok, drv, profiles = vainfo()
    driver = ""
    if not ok:
        ok, drv, profiles = vainfo("i965")   # older Intel CPUs (Haswell and before)
        driver = "i965" if ok else ""
    if not ok:
        sys.exit("The GPU doesn't work inside Jellyfin's container (no H.264 support found), so hardware transcoding was left off.")
    names = (("h264", "H264"), ("hevc", "HEVC"), ("mpeg2video", "MPEG2"), ("vc1", "VC1"), ("vp8", "VP8"), ("vp9", "VP9"), ("av1", "AV1"))
    codecs = [c for c, prof in names if any(p.startswith(prof) for p in profiles)]
    enc = call("GET", "/System/Configuration/encoding")
    enc.update({"HardwareAccelerationType": "vaapi", "VaapiDevice": "/dev/dri/renderD128", "EnableHardwareEncoding": True,
                "HardwareDecodingCodecs": codecs, "AllowHevcEncoding": False})
    call("POST", "/System/Configuration/encoding", enc)
    out["done"] = "Hardware transcoding is on (VA-API%s). The GPU decodes: %s." % ((", " + drv) if drv else "", ", ".join(codecs))
    out["driver"] = driver
elif ACTION == "libraries":
    existing = {p for l in call("GET", "/Library/VirtualFolders") for p in l.get("Locations", [])}
    added = []
    for lib in OPT.get("libraries", []):
        if lib["path"] in existing:
            continue
        q = urllib.parse.urlencode({"name": lib["name"], "collectionType": lib["type"], "refreshLibrary": "true"})
        body = {"LibraryOptions": {"EnableRealtimeMonitor": True, "PreferredMetadataLanguage": OPT.get("language", "en"),
                                   "MetadataCountryCode": OPT.get("country", "GB"), "PathInfos": [{"Path": lib["path"]}]}}
        call("POST", "/Library/VirtualFolders?" + q, body)
        added.append(lib["name"])
    out["done"] = ("Added " + ", ".join(added) + ". Jellyfin is scanning them now.") if added else "Those libraries already exist."
elif ACTION == "users":
    out["noPassword"] = [u["Name"] for u in call("GET", "/Users") or [] if not u.get("HasPassword") and not u.get("HasConfiguredPassword")]
elif ACTION == "dashboard":
    c = call("GET", "/Items/Counts") or {}
    out["counts"] = {"movies": g(c, "movieCount") or 0, "shows": g(c, "seriesCount") or 0, "episodes": g(c, "episodeCount") or 0}
    q = urllib.parse.urlencode({"SortBy": "DateCreated", "SortOrder": "Descending", "IncludeItemTypes": "Movie,Episode",
                                "Recursive": "true", "Limit": "60", "Fields": "DateCreated", "EnableImageTypes": "Primary"})
    recent, seen = [], {}
    for it in (call("GET", "/Items?" + q) or {}).get("Items", []):
        if it.get("Type") == "Episode":
            sid = it.get("SeriesId") or it["Id"]
            if sid in seen:
                seen[sid]["newEpisodes"] += 1
                continue
            entry = {"id": sid, "kind": "show", "title": it.get("SeriesName") or it.get("Name"),
                     "detail": "S%02dE%02d %s" % (it.get("ParentIndexNumber") or 0, it.get("IndexNumber") or 0, it.get("Name") or ""),
                     "added": it.get("DateCreated"), "newEpisodes": 1}
            seen[sid] = entry
        else:
            entry = {"id": it["Id"], "kind": "movie", "title": it.get("Name"), "detail": str(it.get("ProductionYear") or ""),
                     "added": it.get("DateCreated"), "newEpisodes": 0}
        recent.append(entry)
        if len(recent) >= 12:
            break
    out["recent"] = recent
    watching = []
    for s in call("GET", "/Sessions?ActiveWithinSeconds=300") or []:
        n = s.get("NowPlayingItem")
        if not n:
            continue
        title = n.get("Name") or ""
        if n.get("SeriesName"):
            title = "%s S%02dE%02d" % (n["SeriesName"], n.get("ParentIndexNumber") or 0, n.get("IndexNumber") or 0)
        ticks, pos = n.get("RunTimeTicks") or 0, (s.get("PlayState") or {}).get("PositionTicks") or 0
        watching.append({"user": s.get("UserName") or "Someone", "title": title, "device": s.get("DeviceName") or s.get("Client") or "",
                         "percent": int(pos * 100 / ticks) if ticks else None, "paused": bool((s.get("PlayState") or {}).get("IsPaused"))})
    out["watching"] = watching
elif ACTION == "media-libraries":
    # Make sure each folder is in a library: skip if already, add to a library of that name, else create one.
    libs = call("GET", "/Library/VirtualFolders")
    existing = {p for l in libs for p in l.get("Locations", [])}
    added = []
    for lib in OPT.get("libraries", []):
        if lib["path"] in existing:
            continue
        same = next((l for l in libs if l["Name"] == lib["name"]), None)
        if same:
            call("POST", "/Library/VirtualFolders/Paths?refreshLibrary=false", {"Name": lib["name"], "PathInfo": {"Path": lib["path"]}})
        else:
            q = urllib.parse.urlencode({"name": lib["name"], "collectionType": lib["type"], "refreshLibrary": "false"})
            call("POST", "/Library/VirtualFolders?" + q, {"LibraryOptions": {"EnableRealtimeMonitor": True, "PathInfos": [{"Path": lib["path"]}]}})
        added.append(lib["name"])
    call("POST", "/Library/Refresh")
    out["done"] = ("Set up the " + " and ".join(added) + " librar" + ("ies" if len(added) > 1 else "y") + ". " if added else "") + "Jellyfin is scanning: new things appear in a minute or two."
elif ACTION == "plugins":
    want = OPT.get("plugins", [])
    repos = call("GET", "/Repositories") or []
    if "Intro Skipper" in want and not any("intro-skipper" in (g(r, "url") or "") for r in repos):
        repos.append({"Name": "Intro Skipper", "Url": "https://intro-skipper.org/manifest.json", "Enabled": True})
        call("POST", "/Repositories", repos)
    installed = {p["Name"] for p in call("GET", "/Plugins")}
    packages = {g(p, "name"): p for p in call("GET", "/Packages")}
    done, missing = [], []
    for name in want:
        if name in installed:
            continue
        p = packages.get(name)
        versions = (g(p, "versions") or []) if p else []
        if not versions:
            missing.append(name)
            continue
        v = versions[0]
        q = urllib.parse.urlencode({"assemblyGuid": g(p, "guid"), "version": g(v, "version"), "repositoryUrl": g(v, "repositoryUrl") or ""})
        call("POST", "/Packages/Installed/" + urllib.parse.quote(name) + "?" + q)
        done.append(name)
    if done:
        call("POST", "/System/Restart")
    msg = []
    if done:
        msg.append("Installed " + ", ".join(done) + ". Jellyfin is restarting to load them (about a minute).")
    if missing:
        msg.append("Not available for this Jellyfin version yet: " + ", ".join(missing) + ".")
    out["done"] = " ".join(msg) or "Those plugins are already installed."
else:
    sys.exit("Unknown action")
print(json.dumps(out))
"##;

/// For other modules (e.g. adding films): run one helper action.
pub(crate) async fn run_helper(action: &str, options: Value) -> Result<Value, String> {
    helper(action, options).await
}

/// Run the helper on the server with `action` and `options`.
async fn helper(action: &str, options: Value) -> Result<Value, String> {
    let key = settings::load().jellyfin_key.ok_or("Add your Jellyfin API key first.")?;
    let payload = json!({ "key": key, "action": action, "options": options }).to_string();
    let script = String::from("T=$(mktemp)\ncat > \"$T\" <<'HMPY'\n")
        + HELPER
        + "HMPY\npython3 \"$T\" <<'HMJSON'\n"
        + &payload
        + "\nHMJSON\nrc=$?; rm -f \"$T\"; exit $rc\n";
    let out = ssh::run_script(script).await?;
    serde_json::from_str(out.trim().lines().last().unwrap_or("{}")).map_err(|_| format!("Unexpected answer: {}", out.trim()))
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn jf_status() -> Result<Value, String> {
    if settings::load().jellyfin_key.is_none() {
        return Ok(json!({ "needsKey": true }));
    }
    helper("status", json!({})).await
}

/// Servers page card: counts, recently added (episodes grouped per show), who's watching.
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn jf_dashboard() -> Result<Value, String> {
    if settings::load().jellyfin_key.is_none() {
        return Ok(json!({ "needsKey": true }));
    }
    let mut v = helper("dashboard", json!({})).await?;
    // Posters load straight from Jellyfin on the home network (its image links need no login).
    v["base"] = json!(format!("http://{}:8096", settings::load().lan_ip));
    Ok(v)
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub fn jf_set_key(key: String) -> Result<(), String> {
    let key = key.trim().to_string();
    if !(16..=128).contains(&key.len()) || !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err("That doesn't look like a Jellyfin API key: copy just the key from Dashboard > API Keys (no spaces).".into());
    }
    let mut s = settings::load();
    s.jellyfin_key = Some(key);
    settings::save(&s)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Library {
    name: String,
    /// movies | tvshows | music | homevideos
    kind: String,
    path: String,
}

/// action: theme | plugins | gpu | libraries
#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn jf_apply(action: String, css: Option<String>, plugins: Option<Vec<String>>, libraries: Option<Vec<Library>>, language: Option<String>) -> Result<String, String> {
    let options = match action.as_str() {
        "theme" => {
            let css = css.unwrap_or_default();
            if css.len() > 30_000 {
                return Err("That theme is too big.".into());
            }
            json!({ "css": css })
        }
        "plugins" => {
            const ALLOWED: [&str; 4] = ["Intro Skipper", "Fanart", "TMDb Box Sets", "Playback Reporting"];
            let list = plugins.unwrap_or_default();
            if list.iter().any(|p| !ALLOWED.contains(&p.as_str())) {
                return Err("Unknown plugin.".into());
            }
            json!({ "plugins": list })
        }
        "gpu" => json!({}),
        "libraries" => {
            let libs = libraries.unwrap_or_default();
            for l in &libs {
                let ok_type = ["movies", "tvshows", "music", "homevideos"].contains(&l.kind.as_str());
                let ok_path = l.path.starts_with('/') && !l.path.contains("..") && l.path.chars().all(|c| c.is_ascii_alphanumeric() || "/_.- ".contains(c));
                let ok_name = !l.name.is_empty() && l.name.len() <= 40 && l.name.chars().all(|c| c.is_ascii_alphanumeric() || " -_".contains(c));
                if !(ok_type && ok_path && ok_name) {
                    return Err(format!("Library '{}' has an invalid name, type or folder.", l.name));
                }
            }
            let lang = language.unwrap_or_else(|| "en".into());
            if lang.len() > 5 || !lang.chars().all(|c| c.is_ascii_alphabetic() || c == '-') {
                return Err("Bad language code.".into());
            }
            json!({ "libraries": libs.iter().map(|l| json!({"name": l.name, "type": l.kind, "path": l.path})).collect::<Vec<_>>(), "language": lang })
        }
        _ => return Err("Unknown action.".into()),
    };
    backup_service("jellyfin".into()).await.map_err(|e| format!("The backup before changing Jellyfin failed, so nothing was changed: {e}"))?;
    let out = helper(&action, options).await?;
    let mut msg = out["done"].as_str().unwrap_or("Done.").to_string();

    // Older Intel GPUs need the i965 driver in Jellyfin itself: add it to compose and recreate.
    if action == "gpu" && out["driver"].as_str() == Some("i965") {
        ssh::run_script(
            r#"
J=/opt/homelab/jellyfin/compose.yaml
if ! grep -q 'LIBVA_DRIVER_NAME' "$J"; then
  sed -i '0,/^    environment:/s//    environment:\n      - LIBVA_DRIVER_NAME=i965   # older Intel GPU driver (added by Homelab Manager)/' "$J"
fi
cd /opt/homelab/jellyfin && docker compose up -d >/dev/null 2>&1
"#
            .into(),
        )
        .await?;
        msg.push_str(" Jellyfin was restarted with the driver for older Intel GPUs.");
    }
    Ok(msg)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helper_is_plain_python() {
        assert!(HELPER.starts_with("import json"));
        assert!(!HELPER.contains("HMPY") && !HELPER.contains("HMJSON"));
    }
}
