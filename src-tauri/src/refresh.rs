//! Builds the data shown in the panel: one section per server, rows per guest, Docker containers.
//! Down detection lives in `detect.rs`, live stats in `stats.rs`.

use crate::config::AppConfig;
use crate::docker::{self, DockerContainer};
use crate::probe;
use crate::proxmox::{web_url, Guest, GuestKind, ProxmoxClient};
use serde::Serialize;
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContainerRow {
    pub id: String,
    pub docker_host: String,
    pub name: String,
    pub running: bool,
    pub url: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GuestRow {
    /// "<serverId>/<vmid>" (same key as names / icons / urlOverrides)
    pub id: String,
    pub vmid: i64,
    /// Proxmox node the guest runs on (needed for the live stats).
    pub node: String,
    pub name: String,
    pub kind: GuestKind,
    pub running: bool,
    pub ip: Option<String>,
    pub url: String,
    pub url_is_proxmox: bool,
    pub proxmox_url: String,
    pub containers: Option<Vec<ContainerRow>>,
    /// error code, e.g. "dockerUnreachable"
    pub docker_error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Section {
    pub id: String,
    pub name: String,
    /// error code (see `PveError::code`)
    pub error: Option<String>,
    /// exact text of the network error, shown as a tooltip
    pub error_detail: Option<String>,
    pub node: Option<String>,
    pub rows: Vec<GuestRow>,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub sections: Vec<Section>,
    /// Unix milliseconds of the last finished refresh.
    pub last_update: Option<u64>,
    pub loading: bool,
    /// Keys of items that went down and are not running again yet (see `detect.rs`).
    pub flagged: Vec<String>,
}

/// key -> (ip the probe ran for, detected URL)
pub type ProbeCache = HashMap<String, (String, Option<String>)>;

pub async fn build_sections(cfg: &AppConfig, arp: &HashMap<String, String>, cache: &mut ProbeCache) -> Vec<Section> {
    // Servers and Docker readers in parallel.
    let servers = futures::future::join_all(cfg.servers.iter().map(|s| async move {
        match ProxmoxClient::new(s, s.token_secret.clone(), true) {
            Ok(c) => c.fetch_guests(arp).await.map_err(|e| (e.code(), c.last_detail())),
            Err(e) => Err((e.code(), None)),
        }
    }));
    let dockers = futures::future::join_all(cfg.docker_hosts.iter().map(|d| async move { docker::fetch(&d.url).await.ok() }));
    let (server_results, docker_results) = futures::join!(servers, dockers);

    // IP overrides.
    let mut guests_by_server: Vec<Result<Vec<Guest>, (String, Option<String>)>> = Vec::new();
    for (s, res) in cfg.servers.iter().zip(server_results) {
        guests_by_server.push(res.map(|mut gs| {
            for g in &mut gs {
                if let Some(o) = cfg.ip_overrides.get(&format!("{}/{}", s.id, g.vmid)) {
                    if !o.is_empty() {
                        g.ip = Some(o.clone());
                    }
                }
            }
            gs
        }));
    }

    // Probe ports for running guests without URL override whose IP is new or still without URL.
    let mut to_probe: Vec<(String, String)> = Vec::new();
    for (s, res) in cfg.servers.iter().zip(&guests_by_server) {
        for g in res.iter().flatten().filter(|g| g.running) {
            let key = format!("{}/{}", s.id, g.vmid);
            let Some(ip) = &g.ip else { continue };
            if cfg.url_overrides.contains_key(&key) {
                continue;
            }
            let stale = cache.get(&key).map_or(true, |(cip, url)| cip != ip || url.is_none());
            if stale {
                to_probe.push((key, ip.clone()));
            }
        }
    }
    let probed = futures::future::join_all(to_probe.into_iter().map(|(key, ip)| async move {
        let url = probe::detect(&ip).await;
        (key, ip, url)
    }))
    .await;
    for (key, ip, url) in probed {
        cache.insert(key, (ip, url));
    }

    // Assemble.
    let mut out = Vec::new();
    for (s, res) in cfg.servers.iter().zip(guests_by_server) {
        let (error, error_detail, guests) = match res {
            Ok(g) => (None, None, g),
            Err((e, d)) => (Some(e), d, Vec::new()),
        };
        let node = guests.first().map(|g| g.node.clone());
        let mut rows = Vec::new();
        for g in guests {
            let key = format!("{}/{}", s.id, g.vmid);
            let prox = web_url(&s.host, g.kind, g.vmid);
            let (mut url, mut is_prox) = (prox.clone(), true);
            match cfg.url_overrides.get(&key) {
                Some(o) if !o.is_empty() => {
                    url = o.clone();
                    is_prox = false;
                }
                Some(_) => {}
                None => {
                    if let Some((cip, Some(u))) = cache.get(&key) {
                        if Some(cip) == g.ip.as_ref() {
                            url = u.clone();
                            is_prox = false;
                        }
                    }
                }
            }
            let mut row = GuestRow {
                id: key.clone(),
                vmid: g.vmid,
                node: g.node.clone(),
                name: g.name.clone(),
                kind: g.kind,
                running: g.running,
                ip: g.ip.clone(),
                url,
                url_is_proxmox: is_prox,
                proxmox_url: prox,
                containers: None,
                docker_error: None,
            };
            for (d, res) in cfg.docker_hosts.iter().zip(&docker_results) {
                if d.attach_to != key {
                    continue;
                }
                match res {
                    Some(list) => {
                        let mapped = list.iter().map(|c: &DockerContainer| ContainerRow {
                            id: format!("{}/{}", d.name, c.name),
                            docker_host: d.name.clone(),
                            name: c.name.clone(),
                            running: c.running,
                            url: c.url.clone(),
                        });
                        row.containers.get_or_insert_with(Vec::new).extend(mapped);
                    }
                    None => row.docker_error = Some("dockerUnreachable".into()),
                }
            }
            rows.push(row);
        }
        out.push(Section { id: s.id.clone(), name: s.name.clone(), error, error_detail, node, rows });
    }
    out
}
