//! Block IP addresses from reaching any server, at the firewall.
//!
//! The list lives in /opt/homelab/ipbans.tsv (ip \t note \t date). A sync
//! script puts one DROP rule per IP in Docker's DOCKER-USER chain (the chain
//! Docker provides for exactly this), tagged "homelab-ban" so only our rules
//! are ever touched. It runs after every change and at boot (crontab @reboot).
//! Firewall changes need root; the docker group already allows that via a
//! throwaway container with NET_ADMIN, so no sudo password is needed.

use serde::Serialize;

use crate::ssh;

const LIST: &str = "/opt/homelab/ipbans.tsv";
pub(crate) const SYNC_PATH: &str = "/opt/homelab/bin/homelab-ipbans";
const MARK: &str = "# homelab-manager ipbans";

/// Applies the list to the firewall. Plain bash; braces are literal.
pub(crate) const SYNC: &str = r#"#!/usr/bin/env bash
# Installed by Homelab Manager: applies /opt/homelab/ipbans.tsv to Docker's firewall chain.
touch /opt/homelab/ipbans.tsv
docker run --rm --net=host --cap-add NET_ADMIN --cap-add NET_RAW \
  -v /opt/homelab/ipbans.tsv:/bans:ro alpine:3 sh -c '
apk add -q --no-cache iptables >/dev/null 2>&1 || { echo "Could not get the firewall tool (no internet?)" >&2; exit 1; }
IPT=""
for t in iptables-nft iptables-legacy iptables; do
  command -v $t >/dev/null 2>&1 && $t -L DOCKER-USER -n >/dev/null 2>&1 && { IPT=$t; break; }
done
[ -n "$IPT" ] || { echo "Docker firewall chain (DOCKER-USER) not found" >&2; exit 1; }
$IPT -S DOCKER-USER | grep -- "homelab-ban" | sed "s/^-A /-D /" | while read -r rule; do eval "$IPT $rule"; done
cut -f1 /bans | grep -E "^[0-9]{1,3}(\.[0-9]{1,3}){3}$" | sort -u | while read -r ip; do
  $IPT -I DOCKER-USER -s "$ip" -m comment --comment homelab-ban -j DROP
done
echo applied
'
"#;

#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BlockedIp {
    ip: String,
    note: String,
    date: String,
}

fn valid_ipv4(ip: &str) -> bool {
    // Exactly how the firewall writes it: no "+1", no leading zeros.
    ip.parse::<std::net::Ipv4Addr>().map(|a| a.to_string() == ip).unwrap_or(false)
}

/// Don't let anyone lock themselves (or Tailscale/the server) out by accident.
fn refuse_reason(ip: &str) -> Option<&'static str> {
    let cfg = crate::settings::load();
    if ip == cfg.lan_ip || ip == cfg.tailscale_ip {
        return Some("That's your server's own address.");
    }
    if ip.starts_with("127.") || ip == "0.0.0.0" || ip.starts_with("255.") {
        return Some("That address can't be blocked.");
    }
    if ip.starts_with("100.") && ip.split('.').nth(1).and_then(|o| o.parse::<u8>().ok()).is_some_and(|o| (64..128).contains(&o)) {
        return Some("That's a Tailscale address: Tailscale users come in through Tailscale itself, so remove them from your tailnet instead.");
    }
    None
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn ipban_list() -> Result<Vec<BlockedIp>, String> {
    let out = ssh::run(format!("cat {LIST} 2>/dev/null; true")).await?;
    Ok(parse(&out))
}

fn parse(out: &str) -> Vec<BlockedIp> {
    out.lines()
        .filter_map(|l| {
            let mut f = l.split('\t');
            let ip = f.next()?.trim().to_string();
            valid_ipv4(&ip).then(|| BlockedIp { ip, note: f.next().unwrap_or("").to_string(), date: f.next().unwrap_or("").to_string() })
        })
        .collect()
}

/// Install the sync script + @reboot line, then apply.
async fn sync() -> Result<(), String> {
    ssh::run_with_input(
        format!("mkdir -p /opt/homelab/bin && cat > {SYNC_PATH}.tmp && chmod 755 {SYNC_PATH}.tmp && mv -f {SYNC_PATH}.tmp {SYNC_PATH}"),
        SYNC.as_bytes().to_vec(),
    )
    .await?;
    ssh::run_script(format!(
        "{{ crontab -l 2>/dev/null | grep -vF '{MARK}'; echo '@reboot sleep 60 && {SYNC_PATH} >/dev/null 2>&1 {MARK}'; }} | crontab - 2>/dev/null\n\
         {SYNC_PATH} 2>&1 | tail -1 | grep -q applied || {{ echo 'Saved, but the firewall could not be updated.' >&2; {SYNC_PATH} >&2; exit 1; }}\n"
    ))
    .await
    .map(|_| ())
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn ipban_add(ip: String, note: String) -> Result<String, String> {
    let ip = ip.trim().to_string();
    if !valid_ipv4(&ip) {
        return Err("That isn't an IPv4 address (like 85.12.4.9).".into());
    }
    if let Some(why) = refuse_reason(&ip) {
        return Err(why.into());
    }
    let note: String = note.chars().filter(|c| !c.is_control() && *c != '\'' && *c != '\t').take(60).collect();
    ssh::run(format!(
        "touch {LIST}; awk -F'\\t' -v ip={ip} '$1==ip{{f=1}} END{{exit !f}}' {LIST} || printf '%s\\t%s\\t%s\\n' '{ip}' '{note}' \"$(date +%Y-%m-%d)\" >> {LIST}"
    ))
    .await?;
    sync().await?;
    Ok(format!("Blocked {ip}: it can't reach any of your servers now."))
}

#[cfg_attr(feature = "desktop", tauri::command)]
pub async fn ipban_remove(ip: String) -> Result<String, String> {
    let ip = ip.trim().to_string();
    if !valid_ipv4(&ip) {
        return Err("Bad address.".into());
    }
    ssh::run(format!("[ -f {LIST} ] && awk -F'\\t' -v ip={ip} '$1!=ip' {LIST} > {LIST}.tmp && mv -f {LIST}.tmp {LIST}; true")).await?;
    sync().await?;
    Ok(format!("Unblocked {ip}."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses() {
        assert!(valid_ipv4("85.12.4.9"));
        assert!(!valid_ipv4("85.12.4"));
        assert!(!valid_ipv4("85.12.4.999"));
        assert!(!valid_ipv4("1.2.3.4; rm"));
        assert!(refuse_reason("127.0.0.1").is_some());
        assert!(refuse_reason("100.101.7.3").is_some());
        assert!(refuse_reason("85.12.4.9").is_none());
    }

    #[test]
    fn list() {
        let l = parse("85.12.4.9\tcheater\t2026-12-04\nnot-an-ip\tx\t\n");
        assert_eq!(l, vec![BlockedIp { ip: "85.12.4.9".into(), note: "cheater".into(), date: "2026-12-04".into() }]);
    }
}
