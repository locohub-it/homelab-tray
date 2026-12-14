//! Proxmox VE API client (API token, pinned certificate). Read-only, except `post` which is only
//! used by the opt-in expert mode (power commands, see `power.rs`).

use crate::arp;
use crate::config::ServerConfig;
use crate::tls::{pinned_client, PinnedClient};
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::net::Ipv4Addr;
use std::sync::Mutex;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq)]
pub enum PveError {
    NoToken,
    NoFingerprint,
    NoPermission,
    CertChanged,
    Unreachable,
    Auth(u16),
    Http(u16),
    BadData,
}

impl PveError {
    /// Stable code; the UI translates it (`err.<code>`), e.g. "http:500".
    pub fn code(&self) -> String {
        match self {
            PveError::NoToken => "noToken".into(),
            PveError::NoFingerprint => "noFingerprint".into(),
            PveError::NoPermission => "noPermission".into(),
            PveError::CertChanged => "certChanged".into(),
            PveError::Unreachable => "unreachable".into(),
            PveError::Auth(_) => "auth".into(),
            PveError::Http(c) => format!("http:{c}"),
            PveError::BadData => "badData".into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum GuestKind {
    Vm,
    Lxc,
}

impl GuestKind {
    pub fn path_name(self) -> &'static str {
        match self {
            GuestKind::Vm => "qemu",
            GuestKind::Lxc => "lxc",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Guest {
    pub node: String,
    pub vmid: i64,
    pub name: String,
    pub kind: GuestKind,
    pub running: bool,
    pub ip: Option<String>,
}

/// "host" or "host:port" (a pasted "https://host:8006/" is accepted) -> "host:port".
pub fn host_with_port(host: &str) -> String {
    let h = host.trim().trim_start_matches("https://").trim_start_matches("http://");
    let h = h.split('/').next().unwrap_or(h);
    let has_port = if h.starts_with('[') { h.contains("]:") } else { h.matches(':').count() == 1 };
    if has_port { h.to_string() } else { format!("{h}:8006") }
}

pub fn web_url(host: &str, kind: GuestKind, vmid: i64) -> String {
    format!("https://{}/#v1:0:=%s%2F{}", host_with_port(host), vmid).replace("%s", kind.path_name())
}

fn as_int(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| v.as_f64().map(|f| f as i64)).or_else(|| v.as_str().and_then(|s| s.parse().ok()))
}

/// First usable IPv4 of "10.0.0.5/24".
fn ipv4(s: &str) -> Option<String> {
    let ip = s.split('/').next()?;
    let a: Ipv4Addr = ip.parse().ok()?;
    if a.is_loopback() || a.is_link_local() || a.is_unspecified() {
        return None;
    }
    Some(a.to_string())
}

/// MAC out of a net0 value ("virtio=BC:24:11:AA:BB:CC,bridge=vmbr0" / "...,hwaddr=BC:24:...,ip=dhcp").
pub fn mac_from_net(s: &str) -> Option<String> {
    s.split(',').flat_map(|p| p.split('=')).find_map(|p| {
        if p.matches(':').count() == 5 { arp::norm_mac(p) } else { None }
    })
}

/// application/x-www-form-urlencoded body.
pub fn form_body(form: &[(&str, &str)]) -> String {
    fn enc(s: &str) -> String {
        let mut o = String::new();
        for b in s.bytes() {
            if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
                o.push(b as char);
            } else {
                o.push_str(&format!("%{b:02X}"));
            }
        }
        o
    }
    form.iter().map(|(k, v)| format!("{}={}", enc(k), enc(v))).collect::<Vec<_>>().join("&")
}

/// "message" of a Proxmox error body ({"data":null,"message":"VM is locked\n"}), if there is one.
fn error_message(body: &str) -> Option<String> {
    let v: Value = serde_json::from_str(body).ok()?;
    let m = v.get("message")?.as_str()?.trim();
    if m.is_empty() { None } else { Some(m.chars().take(300).collect()) }
}

pub struct ProxmoxClient {
    server: ServerConfig,
    secret: Option<String>,
    client: PinnedClient,
    base: String,
    /// Text of the last network error (shown as a tooltip on an unreachable server).
    last_error: Mutex<Option<String>>,
}

/// "error sending request: client error (Connect): tcp connect error: Connection refused (os error 111)"
fn error_chain(e: &reqwest::Error) -> String {
    use std::error::Error;
    let mut s = e.to_string();
    let mut src = e.source();
    while let Some(x) = src {
        s.push_str(": ");
        s.push_str(&x.to_string());
        src = x.source();
    }
    s
}

impl ProxmoxClient {
    /// `pinned == false`: accept any certificate and just record it (only for "fetch fingerprint").
    pub fn new(server: &ServerConfig, secret: Option<String>, pinned: bool) -> Result<Self, PveError> {
        let expected = if pinned {
            if server.fingerprint.trim().is_empty() {
                return Err(PveError::NoFingerprint);
            }
            Some(server.fingerprint.clone())
        } else {
            None
        };
        let client = pinned_client(expected, Duration::from_secs(5)).map_err(|_| PveError::Unreachable)?;
        Ok(Self {
            base: format!("https://{}/api2/json", host_with_port(&server.host)),
            server: server.clone(),
            secret,
            client,
            last_error: Mutex::new(None),
        })
    }

    /// Exact text of the last network error, if any.
    pub fn last_detail(&self) -> Option<String> {
        self.last_error.lock().unwrap().clone()
    }

    pub fn seen_fingerprint(&self) -> Option<String> {
        self.client.seen()
    }

    fn has_token(&self) -> bool {
        !self.server.token_id.trim().is_empty() && self.secret.as_deref().map_or(false, |s| !s.is_empty())
    }

    pub async fn raw_get(&self, path: &str, auth: bool) -> Result<(u16, String), PveError> {
        let mut req = self.client.http.get(format!("{}{}", self.base, path));
        if auth {
            if let Some(s) = &self.secret {
                req = req.header("Authorization", format!("PVEAPIToken={}={}", self.server.token_id.trim(), s));
            }
        }
        match req.send().await {
            Ok(r) => {
                let code = r.status().as_u16();
                Ok((code, crate::http::read_text(r, crate::http::MAX_BODY).await.unwrap_or_default()))
            }
            Err(e) => {
                *self.last_error.lock().unwrap() = Some(error_chain(&e));
                Err(if self.client.mismatch() { PveError::CertChanged } else { PveError::Unreachable })
            }
        }
    }

    /// Authenticated GET; returns the content of "data".
    pub async fn get(&self, path: &str) -> Result<Value, PveError> {
        if !self.has_token() {
            return Err(PveError::NoToken);
        }
        let (code, body) = self.raw_get(path, true).await?;
        if code == 401 || code == 403 {
            return Err(PveError::Auth(code));
        }
        if !(200..300).contains(&code) {
            return Err(PveError::Http(code));
        }
        let v: Value = serde_json::from_str(&body).map_err(|_| PveError::BadData)?;
        v.get("data").cloned().ok_or(PveError::BadData)
    }

    /// Authenticated POST with a form body (API tokens need no CSRF token); returns "data" (a task id).
    /// On an error status the text of the server message, if any, is available through `last_detail`.
    pub async fn post(&self, path: &str, form: &[(&str, &str)]) -> Result<Value, PveError> {
        if !self.has_token() {
            return Err(PveError::NoToken);
        }
        let secret = self.secret.as_deref().unwrap_or_default();
        let req = self
            .client
            .http
            .post(format!("{}{}", self.base, path))
            .header("Authorization", format!("PVEAPIToken={}={}", self.server.token_id.trim(), secret))
            .header("Content-Type", "application/x-www-form-urlencoded")
            .body(form_body(form));
        match req.send().await {
            Ok(r) => {
                let code = r.status().as_u16();
                let body = crate::http::read_text(r, crate::http::MAX_BODY).await.unwrap_or_default();
                if code == 401 || code == 403 {
                    return Err(PveError::Auth(code));
                }
                if !(200..300).contains(&code) {
                    *self.last_error.lock().unwrap() = error_message(&body);
                    return Err(PveError::Http(code));
                }
                let v: Value = serde_json::from_str(&body).map_err(|_| PveError::BadData)?;
                Ok(v.get("data").cloned().unwrap_or(Value::Null))
            }
            Err(e) => {
                *self.last_error.lock().unwrap() = Some(error_chain(&e));
                Err(if self.client.mismatch() { PveError::CertChanged } else { PveError::Unreachable })
            }
        }
    }

    /// Number of nodes the token can see (used by "Test connection").
    pub async fn check(&self) -> Result<usize, PveError> {
        let nodes = self.get("/nodes").await?;
        let n = nodes.as_array().map_or(0, |a| a.len());
        if n == 0 {
            return Err(PveError::NoPermission);
        }
        Ok(n)
    }

    pub async fn fetch_guests(&self, arp: &HashMap<String, String>) -> Result<Vec<Guest>, PveError> {
        let nodes: Vec<String> = self
            .get("/nodes")
            .await?
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|n| n["node"].as_str().map(String::from))
            .collect();
        // A token with privilege separation but no permissions gets empty lists, not an error.
        let perms = self.get("/access/permissions").await.ok();
        let perms_empty = perms.as_ref().and_then(|p| p.as_object()).map_or(false, |o| o.is_empty());
        if nodes.is_empty() || perms_empty {
            return Err(PveError::NoPermission);
        }
        let mut guests: Vec<Guest> = Vec::new();
        for node in &nodes {
            for kind in [GuestKind::Vm, GuestKind::Lxc] {
                let Ok(list) = self.get(&format!("/nodes/{node}/{}", kind.path_name())).await else { continue };
                for item in list.as_array().into_iter().flatten() {
                    let Some(vmid) = as_int(&item["vmid"]) else { continue };
                    let fallback = format!("{} {vmid}", if kind == GuestKind::Vm { "VM" } else { "LXC" });
                    guests.push(Guest {
                        node: node.clone(),
                        vmid,
                        name: item["name"].as_str().map(String::from).unwrap_or(fallback),
                        kind,
                        running: item["status"].as_str() == Some("running"),
                        ip: None,
                    });
                }
            }
        }
        let ips = futures::future::join_all(
            guests.iter().map(|g| async move { if g.running { self.resolve_ip(g, arp).await } else { None } }),
        )
        .await;
        for (g, ip) in guests.iter_mut().zip(ips) {
            g.ip = ip;
        }
        guests.sort_by_key(|g| g.vmid);
        Ok(guests)
    }

    async fn resolve_ip(&self, g: &Guest, arp: &HashMap<String, String>) -> Option<String> {
        let base = format!("/nodes/{}/{}/{}", g.node, g.kind.path_name(), g.vmid);
        match g.kind {
            GuestKind::Lxc => {
                if let Ok(v) = self.get(&format!("{base}/interfaces")).await {
                    for i in v.as_array().into_iter().flatten() {
                        if i["name"].as_str() == Some("lo") {
                            continue;
                        }
                        if let Some(ip) = i["inet"].as_str().and_then(ipv4) {
                            return Some(ip);
                        }
                    }
                }
            }
            GuestKind::Vm => {
                // Needs the guest agent (and the Sys.Audit/VM.Monitor permission); otherwise falls through to ARP.
                if let Ok(v) = self.get(&format!("{base}/agent/network-get-interfaces")).await {
                    for i in v["result"].as_array().into_iter().flatten() {
                        if i["name"].as_str() == Some("lo") {
                            continue;
                        }
                        for a in i["ip-addresses"].as_array().into_iter().flatten() {
                            if a["ip-address-type"].as_str() == Some("ipv4") {
                                if let Some(ip) = a["ip-address"].as_str().and_then(ipv4) {
                                    return Some(ip);
                                }
                            }
                        }
                    }
                }
            }
        }
        let cfg = self.get(&format!("{base}/config")).await.ok()?;
        let mac = mac_from_net(cfg["net0"].as_str()?)?;
        arp::lookup(&mac, arp)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_and_urls() {
        assert_eq!(host_with_port("192.168.1.10"), "192.168.1.10:8006");
        assert_eq!(host_with_port(" https://pve.lan:8006/ "), "pve.lan:8006");
        assert_eq!(host_with_port("pve.lan:8443"), "pve.lan:8443");
        assert_eq!(host_with_port("[fe80::1]"), "[fe80::1]:8006");
        assert_eq!(
            web_url("192.168.1.10", GuestKind::Lxc, 101),
            "https://192.168.1.10:8006/#v1:0:=lxc%2F101"
        );
    }

    #[test]
    fn mac_from_net0() {
        assert_eq!(
            mac_from_net("virtio=BC:24:11:AA:BB:CC,bridge=vmbr0,firewall=1").as_deref(),
            Some("bc:24:11:aa:bb:cc")
        );
        assert_eq!(
            mac_from_net("name=eth0,bridge=vmbr0,hwaddr=BC:24:11:00:11:22,ip=dhcp,type=veth").as_deref(),
            Some("bc:24:11:00:11:22")
        );
        assert_eq!(mac_from_net("name=eth0,bridge=vmbr0"), None);
    }

    #[test]
    fn ipv4_filter() {
        assert_eq!(ipv4("10.0.0.5/24").as_deref(), Some("10.0.0.5"));
        assert_eq!(ipv4("127.0.0.1/8"), None);
        assert_eq!(ipv4("169.254.1.1/16"), None);
        assert_eq!(ipv4("fe80::1/64"), None);
    }

    #[test]
    fn form_encoding_and_error_message() {
        assert_eq!(form_body(&[("command", "reboot")]), "command=reboot");
        assert_eq!(form_body(&[("a b", "x&y=z")]), "a%20b=x%26y%3Dz");
        assert_eq!(form_body(&[]), "");
        assert_eq!(error_message(r#"{"data":null,"message":"VM 100 is locked\n"}"#).as_deref(), Some("VM 100 is locked"));
        assert_eq!(error_message("not json"), None);
    }

    #[test]
    fn error_codes() {
        assert_eq!(PveError::Http(500).code(), "http:500");
        assert_eq!(PveError::NoPermission.code(), "noPermission");
    }
}
