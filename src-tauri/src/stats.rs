//! Live statistics of an expanded row: guest, node + storages, GPU reader. Read-only GETs.

use crate::config::AppConfig;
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

async fn fetch_gpu(url: &str) -> Option<Vec<GpuInfo>> {
    let parsed = reqwest::Url::parse(url.trim()).ok()?;
    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        return None;
    }
    let client = reqwest::Client::builder().timeout(Duration::from_secs(3)).build().ok()?;
    let resp = client.get(parsed).send().await.ok()?;
    if resp.status().as_u16() != 200 {
        return None;
    }
    let v: Value = serde_json::from_str(&resp.text().await.ok()?).ok()?;
    parse_gpus(&v)
}

/// Fetches live data for the given row ids: "srv:<serverId>" or "<serverId>/<vmid>".
pub async fn fetch_live(cfg: &AppConfig, snap: &Snapshot, ids: Vec<String>) -> HashMap<String, LiveData> {
    let jobs = ids.into_iter().map(|id| async move {
        let data = fetch_one(cfg, snap, &id).await;
        (id, data)
    });
    futures::future::join_all(jobs).await.into_iter().filter_map(|(id, d)| d.map(|d| (id, d))).collect()
}

async fn fetch_one(cfg: &AppConfig, snap: &Snapshot, id: &str) -> Option<LiveData> {
    if let Some(sid) = id.strip_prefix("srv:") {
        let server = cfg.server(sid)?;
        let node = snap.sections.iter().find(|s| s.id == sid)?.node.clone()?;
        let client = ProxmoxClient::new(server, server.token_secret.clone(), true).ok()?;
        let (p_status, p_storage) = (format!("/nodes/{node}/status"), format!("/nodes/{node}/storage"));
        let (st, sg) = futures::join!(client.get(&p_status), client.get(&p_storage));
        return Some(LiveData {
            node: st.ok().as_ref().and_then(parse_node),
            storages: sg.ok().map(|v| parse_storages(&v)),
            ..Default::default()
        });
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
}
