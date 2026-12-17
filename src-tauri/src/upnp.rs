//! "Open on my router": forward a game's ports on your home router automatically
//! (UPnP), so friends can join with your home's public IP, no router menus.
//!
//! /opt/homelab/bin/homelab-upnp (Python, no extra packages) runs on the server:
//! it finds the router on the network, adds the port forwards to the server's own
//! address, and is re-run from cron every 30 minutes (`renew`) so they come back
//! after a router restart. What's open is kept in /opt/homelab/upnp.json.

use serde::{Deserialize, Serialize};

use crate::docker::is_valid_id;
use crate::ssh;

pub(crate) const SCRIPT_PATH: &str = "/opt/homelab/bin/homelab-upnp";
const MARK: &str = "# homelab-manager upnp";

pub(crate) const SCRIPT: &str = r###"#!/usr/bin/env python3
# Installed by Homelab Manager: opens game ports on your router (UPnP), renewed every 30 minutes.
import json, os, re, socket, sys, urllib.error, urllib.parse, urllib.request
from xml.etree import ElementTree as ET

CONF = "/opt/homelab/upnp.json"

def load():
    try:
        return json.load(open(CONF))
    except Exception:
        return {}

def save(d):
    json.dump(d, open(CONF + ".tmp", "w"))
    os.replace(CONF + ".tmp", CONF)

def discover():
    """The router's port-forwarding service: (control URL, service type, router address)."""
    msg = 'M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\nMAN: "ssdp:discover"\r\nMX: 2\r\nST: %s\r\n\r\n'
    s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM, socket.IPPROTO_UDP)
    s.settimeout(3)
    s.setsockopt(socket.IPPROTO_IP, socket.IP_MULTICAST_TTL, 2)
    for st in ("urn:schemas-upnp-org:device:InternetGatewayDevice:1", "urn:schemas-upnp-org:device:InternetGatewayDevice:2",
               "urn:schemas-upnp-org:service:WANIPConnection:1", "urn:schemas-upnp-org:service:WANIPConnection:2"):
        s.sendto((msg % st).encode(), ("239.255.255.250", 1900))
    locations = []
    try:
        while True:
            d, _ = s.recvfrom(4096)
            m = re.search(rb"(?im)^location:\s*(\S+)", d)
            if m and m.group(1).decode() not in locations:
                locations.append(m.group(1).decode())
    except socket.timeout:
        pass
    for loc in locations:
        try:
            root = ET.fromstring(urllib.request.urlopen(loc, timeout=5).read())
        except Exception:
            continue
        for svc in root.iter():
            if not svc.tag.endswith("service"):
                continue
            t = c = None
            for ch in svc:
                if ch.tag.endswith("serviceType"):
                    t = ch.text
                elif ch.tag.endswith("controlURL"):
                    c = ch.text
            if t and c and ("WANIPConnection" in t or "WANPPPConnection" in t):
                return urllib.parse.urljoin(loc, c), t, urllib.parse.urlparse(loc).hostname
    return None

def soap(ctrl, stype, action, args):
    inner = "".join("<%s>%s</%s>" % (k, v, k) for k, v in args)
    body = ('<?xml version="1.0"?><s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/" '
            's:encodingStyle="http://schemas.xmlsoap.org/soap/encoding/"><s:Body><u:%s xmlns:u="%s">%s</u:%s></s:Body></s:Envelope>'
            % (action, stype, inner, action))
    req = urllib.request.Request(ctrl, data=body.encode(), headers={
        "Content-Type": 'text/xml; charset="utf-8"', "SOAPAction": '"%s#%s"' % (stype, action)})
    try:
        return urllib.request.urlopen(req, timeout=6).read().decode(errors="replace")
    except urllib.error.HTTPError as e:
        txt = e.read().decode(errors="replace")
        m = re.search(r"<errorDescription>(.*?)</errorDescription>", txt)
        c = re.search(r"<errorCode>(\d+)</errorCode>", txt)
        raise RuntimeError((m.group(1) if m else "the router said no") + (" (code %s)" % c.group(1) if c else ""))

def local_ip(host):
    s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    s.connect((host, 1900))
    ip = s.getsockname()[0]
    s.close()
    return ip

def external_ip(ctrl, t):
    try:
        m = re.search(r"<NewExternalIPAddress>(.*?)</NewExternalIPAddress>", soap(ctrl, t, "GetExternalIPAddress", []))
        return m.group(1) if m else None
    except Exception:
        return None

def add(ctrl, t, me, port, proto, desc):
    base = [("NewRemoteHost", ""), ("NewExternalPort", port), ("NewProtocol", proto), ("NewInternalPort", port),
            ("NewInternalClient", me), ("NewEnabled", 1), ("NewPortMappingDescription", desc)]
    try:
        soap(ctrl, t, "AddPortMapping", base + [("NewLeaseDuration", 0)])
    except RuntimeError:
        # Some routers only allow forwards that expire; cron renews them.
        soap(ctrl, t, "AddPortMapping", base + [("NewLeaseDuration", 7200)])

def delete(ctrl, t, port, proto):
    try:
        soap(ctrl, t, "DeletePortMapping", [("NewRemoteHost", ""), ("NewExternalPort", port), ("NewProtocol", proto)])
    except RuntimeError:
        pass

def forwarded_to(ctrl, t, port, proto):
    try:
        x = soap(ctrl, t, "GetSpecificPortMappingEntry", [("NewRemoteHost", ""), ("NewExternalPort", port), ("NewProtocol", proto)])
        m = re.search(r"<NewInternalClient>(.*?)</NewInternalClient>", x)
        return m.group(1) if m else ""
    except RuntimeError:
        return None

def private(ip):
    o = [int(x) for x in ip.split(".")]
    return o[0] == 10 or (o[0] == 172 and 16 <= o[1] <= 31) or (o[0] == 192 and o[1] == 168) or (o[0] == 100 and 64 <= o[1] <= 127)

mode = sys.argv[1]
conf = load()
if sys.argv[1] == "off":
    # Forget it first, so the 30-minute renew can't open it again even if the router is asleep now.
    conf.pop(sys.argv[2], None)
    save(conf)
gw = discover()
if not gw:
    print(json.dumps({"state": "no-upnp"}))
    sys.exit(0)
ctrl, stype, host = gw
me = local_ip(host)

if mode == "renew":
    for sid, m in conf.items():
        for port, proto in m.get("ports", []):
            try:
                add(ctrl, stype, me, port, proto, "homelab-" + sid)
            except Exception:
                pass
    sys.exit(0)

sid, ports = sys.argv[2], json.loads(sys.argv[3])
if mode == "on":
    done = []
    try:
        for port, proto in ports:
            add(ctrl, stype, me, port, proto, "homelab-" + sid)
            done.append((port, proto))
    except RuntimeError as e:
        for port, proto in done:
            try:
                delete(ctrl, stype, port, proto)
            except Exception:
                pass
        print(json.dumps({"state": "refused", "detail": str(e)}))
        sys.exit(0)
    conf[sid] = {"ports": ports}
    save(conf)
elif mode == "off":
    for port, proto in ports:
        delete(ctrl, stype, port, proto)
    conf.pop(sid, None)
    save(conf)

is_open = all(forwarded_to(ctrl, stype, p, pr) == me for p, pr in ports)
ip = external_ip(ctrl, stype)
print(json.dumps({"state": "on" if is_open else "off", "address": "%s:%d" % (ip, ports[0][0]) if ip else None,
                  "behindCgnat": bool(ip and private(ip))}))
"###;

#[derive(Serialize, Deserialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct RouterStatus {
    /// on | off | no-upnp | refused | unsupported
    state: String,
    #[serde(default)]
    address: Option<String>,
    #[serde(default)]
    detail: Option<String>,
    /// The router itself is behind your provider's shared address: forwards won't help.
    #[serde(default)]
    behind_cgnat: bool,
}

/// [[port, "UDP"], …] for a game, from the same table as "Make it public".
fn ports_for(id: &str) -> Option<Vec<(u16, &'static str)>> {
    let (port, ptype, count, _) = crate::public::game(id)?;
    let protos: &[&'static str] = match ptype {
        "tcp" => &["TCP"],
        "udp" => &["UDP"],
        _ => &["TCP", "UDP"],
    };
    Some((port..port + count).flat_map(|p| protos.iter().map(move |pr| (p, *pr))).collect())
}

async fn run(mode: &str, id: &str) -> Result<RouterStatus, String> {
    if !is_valid_id(id) {
        return Err("Bad server name.".into());
    }
    let Some(ports) = ports_for(id) else {
        return Ok(RouterStatus { state: "unsupported".into(), ..Default::default() });
    };
    let list = serde_json::to_string(&ports.iter().map(|(p, pr)| serde_json::json!([p, pr])).collect::<Vec<_>>()).unwrap();
    // Install/refresh the script, keep the renew job in cron, then run it.
    ssh::run_with_input(
        format!("mkdir -p /opt/homelab/bin && cat > {SCRIPT_PATH}.tmp && chmod 755 {SCRIPT_PATH}.tmp && mv -f {SCRIPT_PATH}.tmp {SCRIPT_PATH}"),
        SCRIPT.as_bytes().to_vec(),
    )
    .await?;
    if mode == "on" {
        ssh::run(format!(
            "command -v crontab >/dev/null && {{ crontab -l 2>/dev/null | grep -vF '{MARK}'; echo '*/30 * * * * {SCRIPT_PATH} renew {MARK}'; }} | crontab - ; true"
        ))
        .await?;
    }
    let out = ssh::run(format!("{SCRIPT_PATH} {mode} {id} '{list}'")).await?;
    let line = out.lines().rev().find(|l| l.trim_start().starts_with('{')).ok_or("No answer from the router helper.")?;
    serde_json::from_str(line).map_err(|e| format!("Unexpected answer from the router helper: {e}"))
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn router_status(id: String) -> Result<RouterStatus, String> {
    run("status", &id).await
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn router_set(id: String, on: bool) -> Result<RouterStatus, String> {
    run(if on { "on" } else { "off" }, &id).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ports() {
        assert_eq!(ports_for("rust").unwrap(), vec![(28015, "UDP")]);
        assert_eq!(ports_for("valheim").unwrap(), vec![(2456, "UDP"), (2457, "UDP")]);
        assert_eq!(ports_for("cs2").unwrap(), vec![(27015, "TCP"), (27015, "UDP")]);
        assert!(ports_for("jellyfin").is_none());
        assert!(SCRIPT.starts_with("#!/usr/bin/env python3"));
    }
}
