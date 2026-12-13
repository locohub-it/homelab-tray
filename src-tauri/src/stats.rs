//! Live statistics of an expanded row: guest, node + storages, GPU / temperature readers,
//! Docker container. Read-only GETs.

use crate::config::AppConfig;
use crate::disks::{self, DiskCache, DisksLive};
use crate::docker::{self, ContainerStats};
use crate::proxmox::{GuestKind, ProxmoxClient};
use crate::refresh::Snapshot;
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::time::Duration;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GuestStats {
    pub running: bool,
    /// fraction of the total CPU (0..1), as Proxmox reports it
    pub cpu: f64,
    pub cpus: i64,
    pub mem: f64,
    pub maxmem: f64,
    pub disk: f64,
    pub maxdisk: f64,
    pub uptime: i64,
    pub netin: f64,
    pub netout: f64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct NodeStats {
    pub cpu: f64,
    pub cpus: i64,
    pub mem_used: f64,
    pub mem_total: f64,
    pub uptime: i64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StorageStat {
    pub name: String,
    pub used: f64,
    pub total: f64,
    pub avail: f64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GpuInfo {
    pub name: String,
    pub util: Option<f64>,
    pub mem_used_mb: Option<f64>,
    pub mem_total_mb: Option<f64>,
    pub temp_c: Option<f64>,
    pub power_w: Option<f64>,
    pub power_limit_w: Option<f64>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TempInfo {
    pub chip: String,
    pub label: String,
    pub celsius: f64,
    pub max: Option<f64>,
    pub crit: Option<f64>,
}

/// What the UI gets for one expanded row. A missing part means "not available (yet)".
#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LiveData {
    pub guest: Option<GuestStats>,
    pub node: Option<NodeStats>,
    pub storages: Option<Vec<StorageStat>>,
    /// A GPU reader URL is configured for this guest.
    pub gpu_configured: bool,
    pub gpus: Option<Vec<GpuInfo>>,
    /// Docker container live stats.
    pub container: Option<ContainerStats>,
    /// Temperature reader sensors of a server (None = no reader configured or it did not answer).
    pub temps: Option<Vec<TempInfo>>,
    /// Disk health of a server (None = the option is off).
    pub disks: Option<DisksLive>,
}

fn dbl(v: &Value) -> Option<f64> {
    v.as_f64().or_else(|| v.as_str().and_then(|s| s.parse().ok()))
}
fn int(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| v.as_f64().map(|f| f as i64)).or_else(|| v.as_str().and_then(|s| s.parse().ok()))
}

/// `data` of GET /nodes/{node}/{qemu|lxc}/{vmid}/status/current
pub fn parse_guest(d: &Value) -> Option<GuestStats> {
    d.as_object()?;
    Some(GuestStats {
        running: d["status"].as_str() == Some("running"),
        cpu: dbl(&d["cpu"]).unwrap_or(0.0),
        cpus: int(&d["cpus"]).unwrap_or(1).max(1),
        mem: dbl(&d["mem"]).unwrap_or(0.0),
        maxmem: dbl(&d["maxmem"]).unwrap_or(0.0),
        disk: dbl(&d["disk"]).unwrap_or(0.0),
        maxdisk: dbl(&d["maxdisk"]).unwrap_or(0.0),
        uptime: int(&d["uptime"]).unwrap_or(0),
        netin: dbl(&d["netin"]).unwrap_or(0.0),
        netout: dbl(&d["netout"]).unwrap_or(0.0),
    })
}

/// Size of one container plus the disk of the guest it runs in (separate from `get_live`: heavier, asked once).
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ContainerDisk {
    /// image + the container's own files, volumes not included
    pub size: Option<f64>,
    pub guest_used: Option<f64>,
    pub guest_total: Option<f64>,
}

/// Used / total disk of the guest. Only an LXC reports its used space (a VM's `disk` is not real).
pub fn guest_disk(g: &GuestStats, kind: GuestKind) -> (Option<f64>, Option<f64>) {
    if kind == GuestKind::Lxc && g.maxdisk > 0.0 {
        (Some(g.disk), Some(g.maxdisk))
    } else {
        (None, None)
    }
}

/// `data` of GET /nodes/{node}/status
pub fn parse_node(d: &Value) -> Option<NodeStats> {
    d.as_object()?;
    Some(NodeStats {
        cpu: dbl(&d["cpu"]).unwrap_or(0.0),
        cpus: int(&d["cpuinfo"]["cpus"]).unwrap_or(1).max(1),
        mem_used: dbl(&d["memory"]["used"]).unwrap_or(0.0),
        mem_total: dbl(&d["memory"]["total"]).unwrap_or(0.0),
        uptime: int(&d["uptime"]).unwrap_or(0),
    })
}

/// `data` of GET /nodes/{node}/storage: only active storages with a size.
pub fn parse_storages(d: &Value) -> Vec<StorageStat> {
    let mut out = Vec::new();
    for i in d.as_array().into_iter().flatten() {
        let Some(name) = i["storage"].as_str() else { continue };
        if int(&i["active"]).unwrap_or(1) == 0 {
            continue;
        }
        let total = dbl(&i["total"]).unwrap_or(0.0);
        if total <= 0.0 {
            continue;
        }
        let used = dbl(&i["used"]).unwrap_or(0.0);
        let avail = dbl(&i["avail"]).unwrap_or((total - used).max(0.0));
        out.push(StorageStat { name: name.to_string(), used, total, avail });
    }
    // Proxmox returns storages in no fixed order: sort so rows don't swap on refresh.
    out.sort_by_key(|s| s.name.to_lowercase());
    out
}

/// GPU reader answer: {"gpus":[{...}]}, every number may be null.
pub fn parse_gpus(v: &Value) -> Option<Vec<GpuInfo>> {
    let arr = v["gpus"].as_array()?;
    Some(
        arr.iter()
            .map(|g| GpuInfo {
                name: g["name"].as_str().unwrap_or("GPU").to_string(),
                util: dbl(&g["util"]),
                mem_used_mb: dbl(&g["mem_used_mb"]),
                mem_total_mb: dbl(&g["mem_total_mb"]),
                temp_c: dbl(&g["temp_c"]),
                power_w: dbl(&g["power_w"]),
                power_limit_w: dbl(&g["power_limit_w"]),
            })
            .collect(),
    )
}

/// Temperature reader answer: {"sensors":[{"chip","label","celsius","max","crit"}]}.
pub fn parse_temps(v: &Value) -> Option<Vec<TempInfo>> {
    let arr = v["sensors"].as_array()?;
    Some(
        arr.iter()
            .filter_map(|s| {
                Some(TempInfo {
                    chip: s["chip"].as_str().unwrap_or("").to_string(),
                    label: s["label"].as_str().unwrap_or("").to_string(),
                    celsius: dbl(&s["celsius"])?,
                    max: dbl(&s["max"]),
                    crit: dbl(&s["crit"]),
                })
            })
            .collect(),
    )
}

/// Plain http(s) GET with a 3 s timeout; the JSON body or None (failure just hides the block).
async fn get_json(url: &str) -> Option<Value> {
    let parsed = reqwest::Url::parse(url.trim()).ok()?;
    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        return None;
    }
    let client = reqwest::Client::builder().timeout(Duration::from_secs(3)).build().ok()?;
    let resp = client.get(parsed).send().await.ok()?;
    if resp.status().as_u16() != 200 {
        return None;
    }
    serde_json::from_str(&resp.text().await.ok()?).ok()
}

async fn fetch_gpu(url: &str) -> Option<Vec<GpuInfo>> {
    parse_gpus(&get_json(url).await?)
}

async fn fetch_temps(url: &str) -> Option<Vec<TempInfo>> {
    parse_temps(&get_json(url).await?)
}

/// Fetches live data for the given row ids: "srv:<serverId>" or "<serverId>/<vmid>".
pub async fn fetch_live(cfg: &AppConfig, snap: &Snapshot, ids: Vec<String>, disk_cache: &DiskCache) -> HashMap<String, LiveData> {
    let jobs = ids.into_iter().map(|id| async move {
        let data = fetch_one(cfg, snap, &id, disk_cache).await;
        (id, data)
    });
    futures::future::join_all(jobs).await.into_iter().filter_map(|(id, d)| d.map(|d| (id, d))).collect()
}

async fn fetch_one(cfg: &AppConfig, snap: &Snapshot, id: &str, disk_cache: &DiskCache) -> Option<LiveData> {
    if let Some(sid) = id.strip_prefix("srv:") {
        let server = cfg.server(sid)?;
        let node = snap.sections.iter().find(|s| s.id == sid)?.node.clone()?;
        let client = ProxmoxClient::new(server, server.token_secret.clone(), true).ok()?;
        let (p_status, p_storage) = (format!("/nodes/{node}/status"), format!("/nodes/{node}/storage"));
        let temp_url = server.temp_reader_url.as_deref().map(str::trim).filter(|u| !u.is_empty());
        let temp_fut = async {
            match temp_url {
                Some(u) => fetch_temps(u).await,
                None => None,
            }
        };
        let disks_fut = async {
            if cfg.expert.disk_health_active() {
                Some(disks::live(disk_cache, server, Some(&node)).await)
            } else {
                None
            }
        };
        let (st, sg, temps, disks) = futures::join!(client.get(&p_status), client.get(&p_storage), temp_fut, disks_fut);
        return Some(LiveData {
            node: st.ok().as_ref().and_then(parse_node),
            storages: sg.ok().map(|v| parse_storages(&v)),
            temps,
            disks,
            ..Default::default()
        });
    }
    if let Some(rest) = id.strip_prefix("c:") {
        return fetch_container(cfg, snap, rest).await;
    }
    let (sec, row) = snap.sections.iter().find_map(|s| s.rows.iter().find(|r| r.id == id).map(|r| (s, r)))?;
    if !row.running {
        return Some(LiveData::default());
    }
    let server = cfg.server(&sec.id)?;
    let client = ProxmoxClient::new(server, server.token_secret.clone(), true).ok()?;
    let kind = match row.kind {
        GuestKind::Vm => "qemu",
        GuestKind::Lxc => "lxc",
    };
    let path = format!("/nodes/{}/{kind}/{}/status/current", row.node, row.vmid);
    let gpu_url = cfg.gpu_monitors.get(id).filter(|u| !u.trim().is_empty()).cloned();
    let gpu_fut = async {
        match &gpu_url {
            Some(u) => fetch_gpu(u).await,
            None => None,
        }
    };
    let (st, gpus) = futures::join!(client.get(&path), gpu_fut);
    Some(LiveData {
        guest: st.ok().as_ref().and_then(parse_guest),
        gpu_configured: gpu_url.is_some(),
        gpus,
        ..Default::default()
    })
}

/// `rest` = "<guestId>|<dockerHost>/<containerName>" (same key as the "went down" flags).
async fn fetch_container(cfg: &AppConfig, snap: &Snapshot, rest: &str) -> Option<LiveData> {
    let (guest, cid) = rest.split_once('|')?;
    let row = snap.sections.iter().flat_map(|s| &s.rows).find(|r| r.id == guest)?;
    let c = row.containers.iter().flatten().find(|c| c.id == cid)?;
    if !c.running {
        return Some(LiveData::default());
    }
    let host = cfg.docker_hosts.iter().find(|d| d.name == c.docker_host && d.attach_to == guest)?;
    Some(LiveData { container: docker::fetch_stats(&host.url, &c.name).await, ..Default::default() })
}

/// `id` = "c:<guestId>|<dockerHost>/<containerName>". Both sides are fetched in parallel; a failure leaves
/// its fields empty.
pub async fn fetch_container_disk(cfg: &AppConfig, snap: &Snapshot, id: &str) -> ContainerDisk {
    let mut out = ContainerDisk::default();
    let Some(rest) = id.strip_prefix("c:") else { return out };
    let Some((guest, cid)) = rest.split_once('|') else { return out };
    let Some((sec, row)) = snap.sections.iter().find_map(|s| s.rows.iter().find(|r| r.id == guest).map(|r| (s, r))) else {
        return out;
    };
    let Some(c) = row.containers.iter().flatten().find(|c| c.id == cid) else { return out };
    let host = cfg.docker_hosts.iter().find(|d| d.name == c.docker_host && d.attach_to == guest);
    let size_fut = async {
        match host {
            Some(h) => docker::fetch_size(&h.url, &c.name).await,
            None => None,
        }
    };
    let guest_fut = async {
        let server = cfg.server(&sec.id)?;
        let client = ProxmoxClient::new(server, server.token_secret.clone(), true).ok()?;
        let kind = match row.kind {
            GuestKind::Vm => "qemu",
            GuestKind::Lxc => "lxc",
        };
        let st = client.get(&format!("/nodes/{}/{kind}/{}/status/current", row.node, row.vmid)).await.ok()?;
        Some(guest_disk(&parse_guest(&st)?, row.kind))
    };
    let (size, g) = futures::join!(size_fut, guest_fut);
    out.size = size;
    if let Some((u, t)) = g {
        out.guest_used = u;
        out.guest_total = t;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn j(s: &str) -> Value {
        serde_json::from_str(s).unwrap()
    }

    #[test]
    fn parses_lxc_and_vm() {
        let lxc = parse_guest(&j(
            r#"{"status":"running","cpu":0.0234,"cpus":4,"mem":1288490188,"maxmem":4294967296,"disk":8800000000,"maxdisk":34359738368,"uptime":533000,"netin":1288490188,"netout":356515840}"#,
        ))
        .unwrap();
        assert!(lxc.running && lxc.cpus == 4 && lxc.maxdisk > 0.0 && lxc.uptime == 533000);
        let vm = parse_guest(&j(r#"{"status":"running","cpu":0.51,"cpus":2,"mem":2147483648,"maxmem":4294967296,"disk":0,"maxdisk":34359738368}"#)).unwrap();
        assert_eq!(vm.disk, 0.0);
        let stopped = parse_guest(&j(r#"{"status":"stopped","cpus":1}"#)).unwrap();
        assert!(!stopped.running);
        assert!(parse_guest(&j("[]")).is_none());
    }

    #[test]
    fn guest_disk_lxc_vm_and_zero() {
        let lxc = parse_guest(&j(r#"{"status":"running","disk":8800000000,"maxdisk":34359738368}"#)).unwrap();
        assert_eq!(guest_disk(&lxc, GuestKind::Lxc), (Some(8800000000.0), Some(34359738368.0)));
        assert_eq!(guest_disk(&lxc, GuestKind::Vm), (None, None), "a VM does not report its used space");
        let zero = parse_guest(&j(r#"{"status":"running","disk":0,"maxdisk":0}"#)).unwrap();
        assert_eq!(guest_disk(&zero, GuestKind::Lxc), (None, None));
        let serialized = serde_json::to_value(ContainerDisk { size: Some(1.0), guest_used: None, guest_total: Some(2.0) }).unwrap();
        assert_eq!(serialized["guestTotal"], 2.0);
        assert!(serialized["guestUsed"].is_null());
    }

    #[test]
    fn storages_sorted_by_name() {
        let st = parse_storages(&j(
            r#"[{"storage":"winshare","active":1,"total":100,"used":10},
                {"storage":"local","active":1,"total":100,"used":10}]"#,
        ));
        assert_eq!(st.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["local", "winshare"]);
    }

    #[test]
    fn parses_node_and_storages() {
        let n = parse_node(&j(r#"{"cpu":0.087,"cpuinfo":{"cpus":8},"memory":{"used":8589934592,"total":34359738368},"uptime":1209600}"#)).unwrap();
        assert_eq!(n.cpus, 8);
        assert_eq!(n.mem_total, 34359738368.0);
        let st = parse_storages(&j(
            r#"[{"storage":"local","active":1,"total":107374182400,"used":21474836480,"avail":85899345920},
                {"storage":"nas","active":0,"total":0},
                {"storage":"empty","active":1,"total":0}]"#,
        ));
        assert_eq!(st.len(), 1);
        assert_eq!(st[0].name, "local");
    }

    #[test]
    fn parses_gpu_with_nulls() {
        let g = parse_gpus(&j(
            r#"{"gpus":[{"name":"RTX","util":13.0,"mem_used_mb":1200.0,"mem_total_mb":12288.0,"temp_c":45.0,"power_w":30.5,"power_limit_w":170.0},
                        {"name":"x","util":null,"mem_used_mb":null}]}"#,
        ))
        .unwrap();
        assert_eq!(g.len(), 2);
        assert_eq!(g[0].util, Some(13.0));
        assert_eq!(g[1].util, None);
        assert!(parse_gpus(&j(r#"{"nope":1}"#)).is_none());
    }

    #[test]
    fn parses_temps() {
        let t = parse_temps(&j(
            r#"{"sensors":[{"chip":"k10temp","label":"Tctl","celsius":52.1,"max":null,"crit":95.0},
                           {"chip":"nvme","label":"Composite","celsius":40,"max":84.8,"crit":89.8},
                           {"chip":"bad","label":"x","celsius":null}]}"#,
        ))
        .unwrap();
        assert_eq!(t.len(), 2, "a sensor without a value is dropped");
        assert_eq!((t[0].chip.as_str(), t[0].celsius, t[0].max, t[0].crit), ("k10temp", 52.1, None, Some(95.0)));
        assert_eq!(parse_temps(&j(r#"{"sensors":[]}"#)).unwrap().len(), 0);
        assert!(parse_temps(&j(r#"{"x":1}"#)).is_none());
    }
}
