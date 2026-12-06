//! "Make it public": one playit.gg tunnel per game server, so friends without
//! Tailscale can join over the internet.
//!
//! Uses the playit agent that "Add server → playit.gg tunnel" installed. The
//! agent's secret key stays on the server: the helper below reads it from
//! /opt/homelab/playit/.env and talks to api.playit.gg itself, so the key never
//! comes to this PC. Tunnels are named `homelab-<id>` so we only ever touch our own.

use serde::{Deserialize, Serialize};

use crate::docker::is_valid_id;
use crate::ssh;

/// Local port, protocol, port count and playit's tunnel type for each game.
/// Ports are the host ports from each compose file (the agent uses host networking).
pub(crate) fn game(id: &str) -> Option<(u16, &'static str, u16, Option<&'static str>)> {
    Some(match id {
        "minecraft" => (25567, "tcp", 1, Some("minecraft-java")),
        "paper" => (25565, "tcp", 1, Some("minecraft-java")),
        "modpack" => (25568, "tcp", 1, Some("minecraft-java")),
        "bedrock" => (19132, "udp", 1, Some("minecraft-bedrock")),
        "terraria" => (7777, "tcp", 1, Some("terraria")),
        "rust" => (28015, "udp", 1, Some("rust")),
        "valheim" => (2456, "udp", 2, Some("valheim")),
        "sevendays" => (26900, "both", 1, Some("7days")),
        "palworld" => (8211, "udp", 1, None),
        "factorio" => (34197, "udp", 1, None),
        "satisfactory" => (7778, "both", 1, None),
        "zomboid" => (16261, "udp", 2, None),
        "enshrouded" => (15636, "udp", 2, None),
        "vrising" => (9876, "udp", 2, None),
        "cs2" => (27015, "both", 1, None),
        _ => return None,
    })
}

const HELPER: &str = r###"
import json, sys, time, urllib.request, urllib.error

mode, sid, port, ptype, count, ttype = sys.argv[1:7]
name = "homelab-" + sid
key = ""
try:
    for line in open("/opt/homelab/playit/.env"):
        if line.startswith("SECRET_KEY="):
            key = line.split("=", 1)[1].strip().strip('"').strip("'")
except OSError:
    pass
if not key:
    print(json.dumps({"state": "no-agent"})); sys.exit(0)

FRIENDLY = {
    "RequiresVerifiedAccount": "playit.gg needs you to verify your account (check your email) before it makes this kind of tunnel.",
    "RequiresPlayitPremium": "This kind of tunnel needs playit.gg Premium.",
    "AgentNotFound": "playit.gg doesn't know this agent. Check the playit server is running and its key is right.",
    "AgentVersionTooOld": "The playit agent is out of date. Update it from its card (Backups & updates).",
    "InvalidAgentKey": "playit.gg rejected the secret key. Re-add the playit server with a fresh key.",
    "NotAllowedWithReadOnly": "Your playit key can run tunnels but not create them (newer playit keys work like that). Make it once on playit.gg: your agent, then New Tunnel, with this game's port (any name). The app finds it by its port: press Make it public again here.",
}

def api(path, body):
    req = urllib.request.Request("https://api.playit.gg" + path, data=json.dumps(body).encode(),
        headers={"Authorization": "Agent-Key " + key, "Content-Type": "application/json", "Accept": "application/json"}, method="POST")
    try:
        with urllib.request.urlopen(req, timeout=20) as r:
            res = json.load(r)
    except urllib.error.HTTPError as e:
        try:
            res = json.load(e)
        except Exception:
            raise SystemExit("playit.gg answered with HTTP %d." % e.code)
    except Exception as e:
        raise SystemExit("Couldn't reach playit.gg: %s" % e)
    if res.get("status") == "success":
        return res.get("data")
    d = res.get("data")
    code = d if isinstance(d, str) else (d or {}).get("message") or (d or {}).get("type") or str(d)
    if isinstance(code, dict):
        code = next(iter(code), str(code))
    raise PlayitError(str(code))

class PlayitError(Exception):
    def friendly(self):
        return FRIENDLY.get(self.args[0], "playit.gg said: %s" % self.args[0])

def run_tunnels():
    """The tunnels this agent runs (readable with any agent key, even read-only ones)."""
    return api("/agents/rundata", {}).get("tunnels") or []

def ours():
    try:
        for t in api("/tunnels/list", {"tunnel_id": None, "agent_id": None}).get("tunnels", []):
            if t.get("name") == name:
                return t
    except PlayitError:
        pass
    # Read-only keys can't list the account's tunnels: look at what the agent runs,
    # by our name or, for a tunnel made by hand on playit.gg, by this game's port.
    try:
        tunnels = run_tunnels()
    except PlayitError:
        return None
    for t in tunnels:
        if t.get("name") == name:
            return {"_run": t}
    for t in tunnels:
        if int(t.get("local_port") or 0) == int(port) and not t.get("disabled"):
            return {"_run": t}
    return None

def describe(t):
    if not t:
        return {"state": "off"}
    if "_run" in t:
        r = t["_run"]
        if r.get("disabled"):
            return {"state": "problem", "detail": str(r.get("disabled"))}
        dom = r.get("custom_domain") or r.get("assigned_domain")
        p = (r.get("port") or {}).get("from")
        return {"state": "on", "address": "%s:%s" % (dom, p)} if dom and p else {"state": "pending"}
    alloc = t.get("alloc") or {}
    if alloc.get("status") != "allocated":
        reason = t.get("disabled_reason") or (alloc.get("data") if alloc.get("status") == "disabled" else None)
        return {"state": "pending" if alloc.get("status") == "pending" else "problem", "detail": str(reason or "")}
    a = alloc["data"]
    dom, p = a.get("assigned_domain") or a.get("ip_hostname"), a.get("port_start")
    # Minecraft Java finds the port by itself (SRV record), so the bare name is enough.
    addr = dom if t.get("tunnel_type") == "minecraft-java" and a.get("assigned_srv") else "%s:%s" % (dom, p)
    return {"state": "on", "address": addr}

def main():
  if mode == "list":
    found = []
    try:
        for t in api("/tunnels/list", {"tunnel_id": None, "agent_id": None}).get("tunnels", []):
            if (t.get("name") or "").startswith("homelab-"):
                d = describe(t)
                found.append({"id": t["name"][8:], "address": d.get("address") or "", "state": d["state"]})
    except PlayitError:
        # Read-only key: report what the agent runs instead.
        for r in run_tunnels():
            d = describe({"_run": r})
            found.append({"id": (r.get("name") or "tunnel").replace("homelab-", ""), "address": d.get("address") or "", "state": d["state"]})
    print(json.dumps({"tunnels": found}))
  elif mode == "status":
    print(json.dumps(describe(ours())))
  elif mode == "off":
    t = ours()
    if t and "_run" in t:
        raise SystemExit("This tunnel was made on playit.gg, so remove it there (your agent, then the tunnel, then Delete).")
    if t:
        api("/tunnels/delete", {"tunnel_id": t["id"]})
    print(json.dumps({"state": "off"}))
  elif mode == "on":
    t = ours()
    if not t:
        agent = api("/agents/rundata", {})["agent_id"]
        api("/tunnels/create", {
            "name": name, "tunnel_type": None if ttype == "-" else ttype, "port_type": ptype, "port_count": int(count),
            "origin": {"type": "agent", "data": {"agent_id": agent, "local_ip": "127.0.0.1", "local_port": int(port)}},
            "enabled": True, "alloc": None, "firewall_id": None, "proxy_protocol": None,
        })
    for _ in range(10):
        d = describe(ours())
        if d["state"] != "pending":
            break
        time.sleep(2)
    print(json.dumps(d))

try:
    main()
except PlayitError as e:
    raise SystemExit(e.friendly())
"###;

#[derive(Serialize, Deserialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct PublicStatus {
    /// no-agent | off | pending | on | problem | unsupported
    state: String,
    #[serde(default)]
    address: Option<String>,
    #[serde(default)]
    detail: Option<String>,
}

async fn run(mode: &str, id: &str) -> Result<PublicStatus, String> {
    if !is_valid_id(id) {
        return Err("Bad server name.".into());
    }
    let Some((port, ptype, count, ttype)) = game(id) else {
        return Ok(PublicStatus { state: "unsupported".into(), ..Default::default() });
    };
    let out = ssh::run_with_input(
        format!("python3 - {mode} {id} {port} {ptype} {count} {}", ttype.unwrap_or("-")),
        HELPER.as_bytes().to_vec(),
    )
    .await?;
    let line = out.lines().rev().find(|l| l.trim_start().starts_with('{')).ok_or("No answer from the playit helper.")?;
    serde_json::from_str(line).map_err(|e| format!("Unexpected answer from the playit helper: {e}"))
}

/// Every tunnel the app made: [{id, address, state}] (empty without the playit agent).
pub(crate) async fn list_tunnels() -> Result<serde_json::Value, String> {
    let out = ssh::run_with_input("python3 - list x 0 tcp 1 -".into(), HELPER.as_bytes().to_vec()).await?;
    let line = out.lines().rev().find(|l| l.trim_start().starts_with('{')).unwrap_or("{}");
    let v: serde_json::Value = serde_json::from_str(line).unwrap_or_default();
    Ok(v.get("tunnels").cloned().unwrap_or_else(|| serde_json::json!([])))
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn public_status(id: String) -> Result<PublicStatus, String> {
    run("status", &id).await
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn public_set(id: String, on: bool) -> Result<PublicStatus, String> {
    run(if on { "on" } else { "off" }, &id).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn games_have_sane_ports() {
        for id in ["minecraft", "terraria", "rust", "valheim", "cs2", "zomboid"] {
            let (port, ptype, count, _) = game(id).unwrap();
            assert!(port > 1024 && (1..=2).contains(&count) && ["tcp", "udp", "both"].contains(&ptype), "{id}");
        }
        assert!(game("jellyfin").is_none());
    }

    #[test]
    fn parses_helper_answer() {
        let s: PublicStatus = serde_json::from_str(r#"{"state": "on", "address": "abc.joinmc.link"}"#).unwrap();
        assert_eq!(s.state, "on");
        assert_eq!(s.address.as_deref(), Some("abc.joinmc.link"));
        let s: PublicStatus = serde_json::from_str(r#"{"state": "off"}"#).unwrap();
        assert!(s.address.is_none());
    }
}
