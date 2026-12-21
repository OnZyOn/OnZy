//! Resolve only an explicitly chosen network. Never listen on a wildcard or fall
//! back from the encrypted overlay to the LAN when the virtual adapter is down.
use super::*;
use std::net::Ipv4Addr;
use std::process::Command;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Endpoint {
    pub ip: Ipv4Addr,
    pub network: String,
    pub prefix: u32,
}

impl Endpoint {
    pub fn allows(&self, peer: Ipv4Addr) -> bool {
        if cfg!(test) && self.ip.is_loopback() {
            return peer.is_loopback();
        }
        if !peer.is_private() {
            return false;
        }
        let mask = u32::MAX.checked_shl(32 - self.prefix).unwrap_or(0);
        u32::from(peer) & mask == u32::from(self.ip) & mask
    }
}

fn networks(data: &V) -> Vec<Endpoint> {
    let mut found = vec![];
    for net in list(data) {
        let id = s(&net["id"]);
        if net["type"] != "PRIVATE"
            || net["status"] != "OK"
            || id.len() != 16
            || !id.bytes().all(|c| c.is_ascii_hexdigit())
        {
            continue;
        }
        for item in list(&net["assignedAddresses"]) {
            if let Some((ip, prefix)) = s(item).split_once('/')
                && let (Ok(ip), Ok(prefix)) = (ip.parse::<Ipv4Addr>(), prefix.parse::<u32>())
                && ip.is_private()
                && (1..=32).contains(&prefix)
            {
                found.push(Endpoint {
                    ip,
                    network: id.to_owned(),
                    prefix,
                });
            }
        }
    }
    found
}

fn discover_zt() -> Vec<Endpoint> {
    #[cfg(unix)]
    let mut cmd = Command::new("/usr/local/bin/zerotier-cli");
    #[cfg(windows)]
    let mut cmd = {
        use std::os::windows::process::CommandExt;
        let mut c = Command::new(
            std::path::PathBuf::from(
                std::env::var_os("ProgramData").unwrap_or_else(|| r"C:\ProgramData".into()),
            )
            .join(r"ZeroTier\One\zerotier-one_x64.exe"),
        );
        c.creation_flags(0x08000000).arg("-q");
        c
    };
    cmd.args(["-j", "listnetworks"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| serde_json::from_slice::<V>(&o.stdout).ok())
        .map_or_else(Vec::new, |v| networks(&v))
}

fn lan() -> Option<Ipv4Addr> {
    #[cfg(windows)]
    {
        let socket = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
        socket.connect("192.0.2.1:9").ok()?;
        if let std::net::IpAddr::V4(ip) = socket.local_addr().ok()?.ip()
            && ip.is_private()
        {
            return Some(ip);
        }
    }
    #[cfg(unix)]
    for iface in ["en0", "en1"] {
        let Ok(out) = Command::new("/usr/sbin/ipconfig")
            .args(["getifaddr", iface])
            .output()
        else {
            continue;
        };
        if let Ok(ip) = String::from_utf8_lossy(&out.stdout)
            .trim()
            .parse::<Ipv4Addr>()
            && ip.is_private()
        {
            return Some(ip);
        }
    }
    None
}

pub(super) fn resolve(zt: bool, previous: Option<&Endpoint>) -> Option<Endpoint> {
    if zt {
        let mut choices = discover_zt();
        if let Some(p) = previous {
            return choices.into_iter().find(|e| e == p);
        }
        // Never silently choose between different private organisations.
        if choices.len() == 1 {
            choices.pop()
        } else {
            None
        }
    } else {
        lan()
            .map(|ip| Endpoint {
                ip,
                network: String::new(),
                prefix: 0,
            })
            .filter(|ip| previous.is_none_or(|p| p == ip))
    }
}

#[test]
fn accepts_only_authorized_private_overlay_assignments() {
    let source = json!({"id":"0123456789abcdef","status":"OK","type":"PRIVATE","assignedAddresses":["10.20.30.5/24","8.8.8.8/8","::1/128","not-an-ip","10.0.0.1/33"]});
    let found = networks(&json!([source]));
    assert_eq!(found.len(), 1);
    assert!(found[0].allows("10.20.30.9".parse().unwrap()));
    assert!(!found[0].allows("10.20.31.9".parse().unwrap()));
    assert!(!found[0].allows("8.8.8.8".parse().unwrap()));
    for (field, val) in [("type", "PUBLIC"), ("status", "ACCESS_DENIED"), ("id", "")] {
        let mut data = source.clone();
        data[field] = json!(val);
        assert!(networks(&json!([data])).is_empty());
    }
}
