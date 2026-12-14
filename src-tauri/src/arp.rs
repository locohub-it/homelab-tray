//! Neighbour (ARP) table: MAC -> IPv4, used to find the IP of VMs without a guest agent.
//! macOS / Windows: `arp -a`; Linux: `ip neigh` (fallback `/proc/net/arp`).

use std::collections::HashMap;
use std::net::Ipv4Addr;

/// Normalises a MAC to lowercase "aa:bb:cc:dd:ee:ff". Accepts ':' or '-' separators and
/// single-digit octets ("6:d8:dc:c9:8:da", as printed by macOS).
pub fn norm_mac(s: &str) -> Option<String> {
    let parts: Vec<&str> = s.split(|c| c == ':' || c == '-').collect();
    if parts.len() != 6 {
        return None;
    }
    let mut out = Vec::with_capacity(6);
    for p in parts {
        if p.is_empty() || p.len() > 2 {
            return None;
        }
        out.push(format!("{:02x}", u8::from_str_radix(p, 16).ok()?));
    }
    Some(out.join(":"))
}

/// Multicast / broadcast / all-zero entries are useless for lookups.
fn usable(mac: &str) -> bool {
    let first = u8::from_str_radix(&mac[0..2], 16).unwrap_or(1);
    first & 1 == 0 && mac != "00:00:00:00:00:00"
}

fn insert(map: &mut HashMap<String, String>, ip: &str, mac: &str) {
    if ip.parse::<Ipv4Addr>().is_err() {
        return;
    }
    if let Some(m) = norm_mac(mac) {
        if usable(&m) {
            map.insert(m, ip.to_string());
        }
    }
}

#[allow(dead_code)] // used on macOS only (tested everywhere)
/// macOS `arp -an`:  `? (192.168.1.5) at 6:d8:dc:c9:8:da on en0 ifscope [ethernet]`
pub fn parse_arp_unix(text: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for line in text.lines() {
        let toks: Vec<&str> = line.split_whitespace().collect();
        let ip = toks.iter().find(|t| t.starts_with('(') && t.ends_with(')')).map(|t| &t[1..t.len() - 1]);
        let mac = toks.iter().position(|t| *t == "at").and_then(|i| toks.get(i + 1));
        if let (Some(ip), Some(mac)) = (ip, mac) {
            insert(&mut map, ip, mac);
        }
    }
    map
}

#[allow(dead_code)] // used on Windows only (tested everywhere)
/// Windows `arp -a`:  `  192.168.1.1           aa-bb-cc-dd-ee-ff     dynamic`
pub fn parse_arp_windows(text: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for line in text.lines() {
        let toks: Vec<&str> = line.split_whitespace().collect();
        if toks.len() >= 2 {
            insert(&mut map, toks[0], toks[1]);
        }
    }
    map
}

/// Linux `ip neigh`:  `192.168.1.5 dev eth0 lladdr aa:bb:cc:dd:ee:ff REACHABLE`
pub fn parse_ip_neigh(text: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for line in text.lines() {
        let toks: Vec<&str> = line.split_whitespace().collect();
        if toks.is_empty() {
            continue;
        }
        if let Some(i) = toks.iter().position(|t| *t == "lladdr") {
            if let Some(mac) = toks.get(i + 1) {
                insert(&mut map, toks[0], mac);
            }
        }
    }
    map
}

/// Linux `/proc/net/arp`: `IP address  HW type  Flags  HW address  Mask  Device`
pub fn parse_proc_arp(text: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for line in text.lines().skip(1) {
        let toks: Vec<&str> = line.split_whitespace().collect();
        if toks.len() >= 4 && toks[2] != "0x0" {
            insert(&mut map, toks[0], toks[3]);
        }
    }
    map
}

pub fn lookup(mac: &str, table: &HashMap<String, String>) -> Option<String> {
    table.get(&norm_mac(mac)?).cloned()
}

fn run(cmd: &str, args: &[&str]) -> Option<String> {
    let mut c = std::process::Command::new(cmd);
    c.args(args).stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let out = c.output().ok()?;
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Reads the table of the local machine (blocking: call from `spawn_blocking`).
pub fn read_table() -> HashMap<String, String> {
    #[cfg(target_os = "macos")]
    {
        run("/usr/sbin/arp", &["-an"]).map(|t| parse_arp_unix(&t)).unwrap_or_default()
    }
    #[cfg(windows)]
    {
        run(&crate::http::system32("arp.exe"), &["-a"]).map(|t| parse_arp_windows(&t)).unwrap_or_default()
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let via_ip = run("ip", &["neigh"]).map(|t| parse_ip_neigh(&t)).unwrap_or_default();
        if !via_ip.is_empty() {
            return via_ip;
        }
        std::fs::read_to_string("/proc/net/arp").map(|t| parse_proc_arp(&t)).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mac_normalisation() {
        assert_eq!(norm_mac("6:d8:dc:c9:8:da").as_deref(), Some("06:d8:dc:c9:08:da"));
        assert_eq!(norm_mac("AA-BB-CC-DD-EE-FF").as_deref(), Some("aa:bb:cc:dd:ee:ff"));
        assert_eq!(norm_mac("aa:bb:cc"), None);
        assert_eq!(norm_mac("(incomplete)"), None);
    }

    #[test]
    fn macos_arp() {
        let t = "? (192.168.1.1) at aa:bb:cc:dd:ee:ff on en0 ifscope [ethernet]\n\
                 ? (192.168.1.50) at 6:d8:dc:c9:8:da on en0 ifscope [ethernet]\n\
                 ? (192.168.1.99) at (incomplete) on en0 ifscope [ethernet]\n\
                 ? (224.0.0.251) at 1:0:5e:0:0:fb on en0 ifscope permanent [ethernet]\n\
                 ? (192.168.1.255) at ff:ff:ff:ff:ff:ff on en0 ifscope [ethernet]\n";
        let m = parse_arp_unix(t);
        assert_eq!(m.len(), 2);
        assert_eq!(m["aa:bb:cc:dd:ee:ff"], "192.168.1.1");
        assert_eq!(m["06:d8:dc:c9:08:da"], "192.168.1.50");
        assert_eq!(lookup("06:D8:DC:C9:08:DA", &m).as_deref(), Some("192.168.1.50"));
    }

    #[test]
    fn windows_arp() {
        let t = "\r\nInterface: 192.168.1.20 --- 0xb\r\n  Internet Address      Physical Address      Type\r\n  \
                 192.168.1.1           aa-bb-cc-dd-ee-ff     dynamic\r\n  \
                 192.168.1.50          bc-24-11-aa-bb-cc     dynamic\r\n  \
                 224.0.0.22            01-00-5e-00-00-16     static\r\n  \
                 255.255.255.255       ff-ff-ff-ff-ff-ff     static\r\n";
        let m = parse_arp_windows(t);
        assert_eq!(m.len(), 2);
        assert_eq!(m["bc:24:11:aa:bb:cc"], "192.168.1.50");
    }

    #[test]
    fn linux_ip_neigh_and_proc() {
        let t = "192.168.1.1 dev eth0 lladdr aa:bb:cc:dd:ee:ff REACHABLE\n\
                 192.168.1.50 dev eth0 lladdr bc:24:11:aa:bb:cc STALE\n\
                 192.168.1.77 dev eth0  FAILED\n\
                 fe80::1 dev eth0 lladdr aa:bb:cc:dd:ee:01 router STALE\n";
        let m = parse_ip_neigh(t);
        assert_eq!(m.len(), 2);
        assert_eq!(m["bc:24:11:aa:bb:cc"], "192.168.1.50");
        let p = "IP address       HW type     Flags       HW address            Mask     Device\n\
                 192.168.1.1      0x1         0x2         aa:bb:cc:dd:ee:ff     *        eth0\n\
                 192.168.1.9      0x1         0x0         00:00:00:00:00:00     *        eth0\n";
        let m = parse_proc_arp(p);
        assert_eq!(m.len(), 1);
        assert_eq!(m["aa:bb:cc:dd:ee:ff"], "192.168.1.1");
    }
}
