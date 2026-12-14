//! Disk health (SMART) of the physical disks of a Proxmox server. Opt-in (expert mode option
//! `diskHealth`), read-only: the PVEAuditor role is enough.
//!
//! * `GET /nodes/{node}/disks/list` lists the disks, `GET /nodes/{node}/disks/smart?disk=/dev/x` gives
//!   the SMART data (a table for SATA, plain text for NVMe).
//! * Reading a disk can wake it up, so nothing is read on every panel tick: the result is cached per
//!   server and read again every 6 hours (`spawn_loop`), or when the cache is empty / the Refresh
//!   button is used. While the option is off nothing is requested at all.
//! * The judgement (`evaluate`) and the "got worse" comparison for notifications are pure functions.

use crate::commands::{config_path, load_config};
use crate::config::{self, ServerConfig};
use crate::proxmox::{form_body, ProxmoxClient};
use crate::state::{AppState, Labels};
use serde::Serialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};
use tauri_plugin_notification::NotificationExt;
use tokio::sync::Notify;

/// How often the disks are read again.
pub const REFRESH_HOURS: u64 = 6;

// ---- levels and reasons ------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Ok,
    Warn,
    Bad,
    Unknown,
}

impl Level {
    pub fn as_str(self) -> &'static str {
        match self {
            Level::Ok => "ok",
            Level::Warn => "warn",
            Level::Bad => "bad",
            Level::Unknown => "unknown",
        }
    }
    /// Higher = worse. "unknown" counts like "ok": not knowing is not a reason to notify.
    fn rank(self) -> u8 {
        match self {
            Level::Ok | Level::Unknown => 0,
            Level::Warn => 1,
            Level::Bad => 2,
        }
    }
}

/// Is `new` worse than the level stored in the config (None = never seen: it counts as fine)?
pub fn is_worse(new: Level, old: Option<&str>) -> bool {
    let old_rank = match old {
        Some("warn") => 1,
        Some("bad") => 2,
        _ => 0,
    };
    new.rank() > old_rank
}

/// A short reason, translated by the UI: code + optional number.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Reason {
    pub code: String,
    pub n: Option<i64>,
}

fn reason(code: &str, n: Option<i64>) -> Reason {
    Reason { code: code.into(), n }
}

// ---- parsing -----------------------------------------------------------------------------------

/// One entry of `disks/list`.
#[derive(Debug, Clone, PartialEq)]
pub struct RawDisk {
    pub devpath: String,
    pub model: String,
    pub serial: String,
    /// "ssd" | "hdd" | "nvme" | "usb" | "unknown"
    pub kind: String,
    pub size: f64,
    pub health: String,
    /// LIFE LEFT in percent (100 = new); None when Proxmox says "N/A"
    pub wearout: Option<f64>,
}

fn dbl(v: &Value) -> Option<f64> {
    v.as_f64().or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
}

pub fn parse_list(d: &Value) -> Vec<RawDisk> {
    let mut out = Vec::new();
    for i in d.as_array().into_iter().flatten() {
        let Some(devpath) = i["devpath"].as_str() else { continue };
        let kind = match i["type"].as_str().map(str::to_ascii_lowercase).as_deref() {
            Some("ssd") => "ssd",
            Some("hdd") => "hdd",
            Some("nvme") => "nvme",
            Some("usb") => "usb",
            _ => "unknown",
        };
        out.push(RawDisk {
            devpath: devpath.to_string(),
            model: i["model"].as_str().unwrap_or("").trim().to_string(),
            serial: i["serial"].as_str().unwrap_or("").trim().to_string(),
            kind: kind.into(),
            size: dbl(&i["size"]).unwrap_or(0.0),
            health: i["health"].as_str().unwrap_or("").trim().to_string(),
            wearout: dbl(&i["wearout"]),
        });
    }
    out.sort_by(|a, b| a.devpath.cmp(&b.devpath));
    out
}

/// What we keep of the SMART answer. Everything is optional: disks report very different things.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SmartData {
    pub health: String,
    /// at least one attribute / value was read
    pub has_data: bool,
    pub pending: Option<i64>,
    pub reallocated: Option<i64>,
    pub offline_uncorrectable: Option<i64>,
    pub hours: Option<i64>,
    /// NVMe "Critical Warning" (bit field)
    pub critical_warning: Option<i64>,
    pub spare: Option<i64>,
    pub spare_threshold: Option<i64>,
    pub media_errors: Option<i64>,
    pub percentage_used: Option<i64>,
}

/// First integer inside a text: "8" -> 8, "27 (Min/Max 18/38)" -> 27, "9,716" -> 9716, "100%" -> 100.
pub fn first_int(s: &str) -> Option<i64> {
    let c: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < c.len() && !c[i].is_ascii_digit() {
        i += 1;
    }
    let mut digits = String::new();
    while i < c.len() {
        if c[i].is_ascii_digit() {
            digits.push(c[i]);
            i += 1;
        } else if c[i] == ',' && i + 1 < c.len() && c[i + 1].is_ascii_digit() {
            i += 1; // thousands separator
        } else {
            break;
        }
    }
    digits.parse().ok()
}

fn raw_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

/// `data` of GET /nodes/{node}/disks/smart (type "ata" with attributes, or type "text").
pub fn parse_smart(d: &Value) -> Option<SmartData> {
    d.as_object()?;
    let mut s = SmartData { health: d["health"].as_str().unwrap_or("").trim().to_string(), ..Default::default() };
    for a in d["attributes"].as_array().into_iter().flatten() {
        let Some(name) = a["name"].as_str() else { continue };
        let val = first_int(&raw_text(&a["raw"]));
        let slot = match name {
            "Current_Pending_Sector" => &mut s.pending,
            "Reallocated_Sector_Ct" => &mut s.reallocated,
            "Offline_Uncorrectable" => &mut s.offline_uncorrectable,
            "Power_On_Hours" => &mut s.hours,
            _ => continue,
        };
        if val.is_some() {
            *slot = val;
            s.has_data = true;
        }
    }
    if let Some(text) = d["text"].as_str() {
        for line in text.lines() {
            let Some((k, v)) = line.split_once(':') else { continue };
            let v = v.trim();
            let slot = match k.trim().to_ascii_lowercase().as_str() {
                "critical warning" => {
                    let hex = v.trim_start_matches("0x").trim_start_matches("0X");
                    if let Ok(n) = i64::from_str_radix(hex.split_whitespace().next().unwrap_or(""), 16) {
                        s.critical_warning = Some(n);
                        s.has_data = true;
                    }
                    continue;
                }
                "available spare" => &mut s.spare,
                "available spare threshold" => &mut s.spare_threshold,
                "percentage used" => &mut s.percentage_used,
                "power on hours" => &mut s.hours,
                "media and data integrity errors" => &mut s.media_errors,
                _ => continue,
            };
            if let Some(n) = first_int(v) {
                *slot = Some(n);
                s.has_data = true;
            }
        }
    }
    Some(s)
}

// ---- judgement ---------------------------------------------------------------------------------

fn health_is_bad(h: &str) -> bool {
    let u = h.trim().to_ascii_uppercase();
    !(u.is_empty() || u == "PASSED" || u == "OK" || u == "UNKNOWN")
}

fn health_is_unknown(h: &str) -> bool {
    let u = h.trim().to_ascii_uppercase();
    u.is_empty() || u == "UNKNOWN"
}

/// Life left in percent: from the list (wearout) or, for NVMe, 100 - "Percentage Used".
pub fn life_left(raw: &RawDisk, smart: Option<&SmartData>) -> Option<i64> {
    raw.wearout
        .map(|w| w.round() as i64)
        .or_else(|| smart.and_then(|s| s.percentage_used).map(|u| 100 - u))
        .map(|l| l.clamp(0, 100))
}

/// Red: failed / critical warning / spare below threshold. Yellow: first signs of wear. Gray: nothing known.
pub fn evaluate(raw: &RawDisk, smart: Option<&SmartData>) -> (Level, Vec<Reason>) {
    let mut bad = Vec::new();
    let mut warn = Vec::new();
    if health_is_bad(&raw.health) || smart.map_or(false, |s| health_is_bad(&s.health)) {
        bad.push(reason("failed", None));
    }
    if let Some(s) = smart {
        if s.critical_warning.map_or(false, |c| c != 0) {
            bad.push(reason("critical", None));
        }
        if let (Some(sp), Some(th)) = (s.spare, s.spare_threshold) {
            if sp < th {
                bad.push(reason("spare", None));
            }
        }
        for (code, v) in [("pending", s.pending), ("realloc", s.reallocated), ("uncorrectable", s.offline_uncorrectable), ("media", s.media_errors)] {
            if let Some(n) = v.filter(|n| *n > 0) {
                warn.push(reason(code, Some(n)));
            }
        }
    }
    if let Some(l) = life_left(raw, smart) {
        if l <= 10 {
            warn.push(reason("life", Some(l)));
        }
    }
    if !bad.is_empty() {
        bad.extend(warn);
        return (Level::Bad, bad);
    }
    if !warn.is_empty() {
        return (Level::Warn, warn);
    }
    let no_data = smart.map_or(true, |s| !s.has_data);
    let smart_unknown = smart.map_or(true, |s| health_is_unknown(&s.health));
    if health_is_unknown(&raw.health) && smart_unknown && no_data && raw.wearout.is_none() {
        return (Level::Unknown, vec![]);
    }
    (Level::Ok, vec![])
}

// ---- what the panel gets -----------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DiskHealth {
    /// key of the "already notified" memory: "<serverId>|<serial or node:devpath>"
    #[serde(skip)]
    pub key: String,
    /// "SSD 512 GB", with "node · " in front on a cluster (used by notifications)
    pub label: String,
    /// proxmox node, only set on a cluster
    pub node: Option<String>,
    pub kind: String,
    pub size: f64,
    pub model: String,
    pub hours: Option<i64>,
    pub life_left: Option<i64>,
    pub level: Level,
    pub reasons: Vec<Reason>,
}

/// What `LiveData.disks` carries: the disks, or an error code when they could not be read.
#[derive(Debug, Clone, Serialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct DisksLive {
    pub items: Vec<DiskHealth>,
    pub error: Option<String>,
}

/// Size as printed on the box (base 1000): 512110190592 -> "512 GB", 1000204886016 -> "1 TB".
fn fmt_size(b: f64) -> String {
    let gb = b.max(0.0) / 1e9;
    if gb >= 1000.0 {
        let s = format!("{:.1}", gb / 1000.0);
        format!("{} TB", s.trim_end_matches(".0"))
    } else {
        format!("{gb:.0} GB")
    }
}

fn kind_name(kind: &str) -> &'static str {
    match kind {
        "ssd" => "SSD",
        "hdd" => "HDD",
        "nvme" => "NVMe",
        "usb" => "USB",
        _ => "Disk",
    }
}

pub fn build(server_id: &str, node: Option<&str>, raw: &RawDisk, smart: Option<&SmartData>) -> DiskHealth {
    let (level, reasons) = evaluate(raw, smart);
    let base = format!("{} {}", kind_name(&raw.kind), fmt_size(raw.size));
    let key_id = if raw.serial.is_empty() { format!("{}:{}", node.unwrap_or(""), raw.devpath) } else { raw.serial.clone() };
    DiskHealth {
        key: format!("{server_id}|{key_id}"),
        label: match node {
            Some(n) => format!("{n} · {base}"),
            None => base,
        },
        node: node.map(String::from),
        kind: raw.kind.clone(),
        size: raw.size,
        model: raw.model.clone(),
        hours: smart.and_then(|s| s.hours),
        life_left: life_left(raw, smart),
        level,
        reasons,
    }
}

// ---- reading from Proxmox ----------------------------------------------------------------------

fn parse_nodes(d: &Value) -> Vec<String> {
    let mut v: Vec<String> = d.as_array().into_iter().flatten().filter_map(|n| n["node"].as_str().map(String::from)).collect();
    v.sort();
    v
}

/// Reads every node of the server. Errors: the code of the failing request (e.g. "auth", "http:500");
/// a node that fails while another answers is just left out.
pub async fn fetch_server(server: &ServerConfig, fallback_node: Option<&str>) -> Result<Vec<DiskHealth>, String> {
    let client = ProxmoxClient::new(server, server.token_secret.clone(), true).map_err(|e| e.code())?;
    let mut nodes = parse_nodes(&client.get("/nodes").await.map_err(|e| e.code())?);
    if nodes.is_empty() {
        nodes = fallback_node.map(|n| vec![n.to_string()]).unwrap_or_default();
    }
    let cluster = nodes.len() > 1;
    let lists = futures::future::join_all(nodes.iter().map(|n| {
        let client = &client;
        async move { client.get(&format!("/nodes/{n}/disks/list")).await.map(|d| parse_list(&d)) }
    }))
    .await;
    let mut first_err = None;
    let mut jobs: Vec<(&String, RawDisk)> = Vec::new();
    for (n, l) in nodes.iter().zip(lists) {
        match l {
            Ok(disks) => jobs.extend(disks.into_iter().map(|d| (n, d))),
            Err(e) => {
                first_err.get_or_insert(e.code());
            }
        }
    }
    if jobs.is_empty() {
        if let Some(e) = first_err {
            return Err(e);
        }
    }
    let smarts = futures::future::join_all(jobs.iter().map(|(n, d)| {
        let client = &client;
        async move {
            let path = format!("/nodes/{n}/disks/smart?{}", form_body(&[("disk", d.devpath.as_str())]));
            client.get(&path).await.ok().and_then(|v| parse_smart(&v))
        }
    }))
    .await;
    Ok(jobs
        .iter()
        .zip(smarts)
        .map(|((n, d), s)| build(&server.id, cluster.then_some(n.as_str()), d, s.as_ref()))
        .collect())
}

// ---- cache -------------------------------------------------------------------------------------

#[derive(Clone)]
pub struct CacheEntry {
    pub at: Instant,
    pub result: Result<Vec<DiskHealth>, String>,
    /// the background loop has compared this reading with what it notified before
    pub notified: bool,
}

/// Last reading per server id. Also the doorbell of the background loop.
#[derive(Default)]
pub struct DiskCache {
    map: Mutex<HashMap<String, CacheEntry>>,
    pub wake: Notify,
}

impl DiskCache {
    pub fn get(&self, id: &str) -> Option<CacheEntry> {
        self.map.lock().unwrap().get(id).cloned()
    }
    /// An entry that is not older than `REFRESH_HOURS`.
    pub fn fresh(&self, id: &str) -> Option<CacheEntry> {
        self.get(id).filter(|e| e.at.elapsed() < Duration::from_secs(REFRESH_HOURS * 3600))
    }
    pub fn put(&self, id: &str, result: Result<Vec<DiskHealth>, String>, notified: bool) {
        self.map.lock().unwrap().insert(id.to_string(), CacheEntry { at: Instant::now(), result, notified });
        if !notified {
            self.wake.notify_one(); // the loop compares it with the notified levels
        }
    }
    pub fn mark_notified(&self, id: &str) {
        if let Some(e) = self.map.lock().unwrap().get_mut(id) {
            e.notified = true;
        }
    }
    /// Forget everything: the next panel tick (or the loop) reads again.
    pub fn clear(&self) {
        self.map.lock().unwrap().clear();
    }
}

/// For the panel: the cached reading, or a new one when the cache is empty.
pub async fn live(cache: &DiskCache, server: &ServerConfig, node: Option<&str>) -> DisksLive {
    let result = match cache.fresh(&server.id) {
        Some(e) => e.result,
        None => {
            let r = fetch_server(server, node).await;
            cache.put(&server.id, r.clone(), false);
            r
        }
    };
    match result {
        Ok(items) => DisksLive { items, error: None },
        Err(e) => DisksLive { items: vec![], error: Some(e) },
    }
}

// ---- notifications -----------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct DiskEvent {
    pub label: String,
    pub level: Level,
    pub reasons: Vec<Reason>,
}

/// Compares a reading of one server with the remembered levels: returns the disks that got worse and
/// stores the new levels (also better ones, so a disk that gets worse again notifies again). Disks
/// that are gone are forgotten.
pub fn update_seen(server_id: &str, disks: &[DiskHealth], seen: &mut HashMap<String, String>) -> Vec<DiskEvent> {
    let mut events = Vec::new();
    for d in disks {
        if is_worse(d.level, seen.get(&d.key).map(String::as_str)) {
            events.push(DiskEvent { label: d.label.clone(), level: d.level, reasons: d.reasons.clone() });
        }
        seen.insert(d.key.clone(), d.level.as_str().to_string());
    }
    let now: HashSet<&str> = disks.iter().map(|d| d.key.as_str()).collect();
    let prefix = format!("{server_id}|");
    seen.retain(|k, _| !k.starts_with(&prefix) || now.contains(k.as_str()));
    events
}

fn reason_text(l: &Labels, r: &Reason) -> String {
    let tpl = l.disk_reasons.get(&r.code).cloned().unwrap_or_else(|| r.code.clone());
    tpl.replace("{n}", &r.n.map(|n| n.to_string()).unwrap_or_default())
}

/// Title and body of the notification, with the texts the UI pushed.
pub fn notif_text(l: &Labels, e: &DiskEvent, server: &str) -> (String, String) {
    let title = if e.level == Level::Bad { &l.notif_disk_bad } else { &l.notif_disk_warn };
    let reasons = e.reasons.iter().map(|r| reason_text(l, r)).collect::<Vec<_>>().join(", ");
    (title.replace("{server}", server), l.notif_disk_body.replace("{label}", &e.label).replace("{reasons}", &reasons))
}

fn save_seen(app: &AppHandle, seen: HashMap<String, String>) {
    let _guard = config::CONFIG_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut cfg = load_config(app);
    if cfg.disk_health_seen != seen {
        cfg.disk_health_seen = seen;
        let _ = config::save_to(&config_path(app), &cfg);
    }
}

/// Background loop. Idle while the option is off (it only wakes when the settings change). Reads all servers
/// every `REFRESH_HOURS`; on a wake-up it only reads servers that have no cached reading and compares readings
/// the panel made meanwhile.
pub fn spawn_loop(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let mut full = true;
        loop {
            let cfg = load_config(&app);
            let st = app.state::<AppState>();
            if !cfg.expert.disk_health_active() {
                st.disk_cache.wake.notified().await;
                full = true;
                continue;
            }
            let mut seen = cfg.disk_health_seen.clone();
            let mut events: Vec<(String, DiskEvent)> = Vec::new();
            for s in &cfg.servers {
                let cached = st.disk_cache.get(&s.id);
                let result = match cached {
                    Some(e) if !full && e.notified => continue,
                    Some(e) if !full => e.result,
                    _ => {
                        let node = st.snapshot.lock().unwrap().sections.iter().find(|x| x.id == s.id).and_then(|x| x.node.clone());
                        let r = fetch_server(s, node.as_deref()).await;
                        st.disk_cache.put(&s.id, r.clone(), true);
                        r
                    }
                };
                st.disk_cache.mark_notified(&s.id);
                if let Ok(disks) = &result {
                    events.extend(update_seen(&s.id, disks, &mut seen).into_iter().map(|e| (s.id.clone(), e)));
                }
            }
            save_seen(&app, seen);
            if cfg.notifications && !events.is_empty() {
                let labels = st.labels.lock().unwrap().clone();
                for (sid, e) in &events {
                    let name = cfg.server(sid).map(|s| {
                        let n = cfg.names.get(&s.id).map(|n| n.trim()).unwrap_or("");
                        if n.is_empty() { s.name.clone() } else { n.to_string() }
                    });
                    let (title, body) = notif_text(&labels, e, &name.unwrap_or_default());
                    let _ = app.notification().builder().title(title).body(body).show();
                }
            }
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(REFRESH_HOURS * 3600)) => { full = true; }
                _ = st.disk_cache.wake.notified() => { full = false; }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn j(s: &str) -> Value {
        serde_json::from_str(s).unwrap()
    }

    const LIST: &str = r#"[
      {"devpath":"/dev/sdb","model":"HDD Model 500","serial":"HD1","type":"hdd","health":"PASSED","wearout":"N/A","size":500107862016},
      {"devpath":"/dev/sda","model":"SSD Model 512","serial":"SS1","type":"ssd","health":"PASSED","wearout":97,"size":512110190592},
      {"devpath":"/dev/sdc","model":"USB Stick","serial":"","type":"usb","health":"UNKNOWN","wearout":"N/A","size":64000000000},
      {"devpath":"/dev/nvme0n1","model":"NVMe Model","serial":"NV1","type":"nvme","health":"PASSED","wearout":99,"size":512110190592},
      {"devpath":"/dev/sdd","type":"weird"}
    ]"#;

    const ATA_BAD: &str = r#"{"health":"PASSED","type":"ata","attributes":[
      {"id":" 5","name":"Reallocated_Sector_Ct","value":100,"worst":100,"threshold":10,"flags":"PO--CK","fail":"-","raw":"0"},
      {"id":" 9","name":"Power_On_Hours","value":70,"worst":70,"threshold":0,"flags":"-O--CK","fail":"-","raw":"25129"},
      {"id":"187","name":"Reported_Uncorrect","value":1,"worst":1,"threshold":0,"flags":"-O--CK","fail":"-","raw":"65536"},
      {"id":"190","name":"Airflow_Temperature_Cel","value":73,"worst":60,"threshold":45,"flags":"-O---K","fail":"-","raw":"27 (Min/Max 18/38)"},
      {"id":"197","name":"Current_Pending_Sector","value":100,"worst":100,"threshold":0,"flags":"-O--C-","fail":"-","raw":"8"},
      {"id":"198","name":"Offline_Uncorrectable","value":100,"worst":100,"threshold":0,"flags":"----C-","fail":"-","raw":"0"}]}"#;

    const ATA_GOOD: &str = r#"{"health":"PASSED","type":"ata","attributes":[
      {"id":"9","name":"Power_On_Hours","raw":"21301"},
      {"id":"5","name":"Reallocated_Sector_Ct","raw":"0"},
      {"id":"197","name":"Current_Pending_Sector","raw":"0"}]}"#;

    const NVME: &str = "SMART/Health Information (NVMe Log 0x02, NSID 0x1)\n\
Critical Warning:                   0x00\n\
Temperature:                        32 Celsius\n\
Available Spare:                    100%\n\
Available Spare Threshold:          10%\n\
Percentage Used:                    1%\n\
Power On Hours:                     9,716\n\
Unsafe Shutdowns:                   169\n\
Media and Data Integrity Errors:    0\n\
Error Information Log Entries:      0\n";

    fn nvme_json(text: &str) -> Value {
        serde_json::json!({"health":"PASSED","type":"text","text":text})
    }

    fn disk(kind: &str, health: &str, wearout: Option<f64>) -> RawDisk {
        RawDisk { devpath: "/dev/sda".into(), model: "M".into(), serial: "S".into(), kind: kind.into(), size: 1e12, health: health.into(), wearout }
    }

    #[test]
    fn parses_list() {
        let l = parse_list(&j(LIST));
        assert_eq!(l.len(), 5);
        assert_eq!(l[0].devpath, "/dev/nvme0n1", "sorted by path");
        let sda = l.iter().find(|d| d.devpath == "/dev/sda").unwrap();
        assert_eq!((sda.kind.as_str(), sda.wearout, sda.size), ("ssd", Some(97.0), 512110190592.0));
        let sdb = l.iter().find(|d| d.devpath == "/dev/sdb").unwrap();
        assert_eq!((sdb.wearout, sdb.serial.as_str()), (None, "HD1"), "N/A means no value");
        let sdd = l.iter().find(|d| d.devpath == "/dev/sdd").unwrap();
        assert_eq!((sdd.kind.as_str(), sdd.health.as_str(), sdd.size), ("unknown", "", 0.0));
        assert!(parse_list(&j("{}")).is_empty());
    }

    #[test]
    fn first_int_handles_text_and_commas() {
        assert_eq!(first_int("8"), Some(8));
        assert_eq!(first_int("27 (Min/Max 18/38)"), Some(27));
        assert_eq!(first_int("9,716"), Some(9716));
        assert_eq!(first_int("1,234,567 hours"), Some(1234567));
        assert_eq!(first_int("100%"), Some(100));
        assert_eq!(first_int("none"), None);
        assert_eq!(first_int(""), None);
    }

    #[test]
    fn parses_ata_smart() {
        let s = parse_smart(&j(ATA_BAD)).unwrap();
        assert_eq!((s.pending, s.reallocated, s.offline_uncorrectable, s.hours), (Some(8), Some(0), Some(0), Some(25129)));
        assert!(s.has_data);
        assert_eq!(s.health, "PASSED");
        let g = parse_smart(&j(ATA_GOOD)).unwrap();
        assert_eq!((g.hours, g.pending, g.offline_uncorrectable), (Some(21301), Some(0), None));
        assert!(parse_smart(&j("[]")).is_none());
        let empty = parse_smart(&j(r#"{"health":"UNKNOWN","type":"ata","attributes":[]}"#)).unwrap();
        assert!(!empty.has_data);
    }

    #[test]
    fn parses_nvme_text_with_thousands_separator() {
        let s = parse_smart(&nvme_json(NVME)).unwrap();
        assert_eq!(s.hours, Some(9716));
        assert_eq!((s.critical_warning, s.spare, s.spare_threshold), (Some(0), Some(100), Some(10)));
        assert_eq!((s.percentage_used, s.media_errors), (Some(1), Some(0)));
        assert!(s.has_data);
        let w = parse_smart(&nvme_json("Critical Warning:   0x04\nAvailable Spare: 5%\nAvailable Spare Threshold: 10%\n")).unwrap();
        assert_eq!((w.critical_warning, w.spare), (Some(4), Some(5)));
    }

    #[test]
    fn evaluates_green() {
        let (lv, r) = evaluate(&disk("ssd", "PASSED", Some(97.0)), parse_smart(&j(ATA_GOOD)).as_ref());
        assert_eq!((lv, r.len()), (Level::Ok, 0));
        let (lv, _) = evaluate(&disk("nvme", "PASSED", Some(99.0)), parse_smart(&nvme_json(NVME)).as_ref());
        assert_eq!(lv, Level::Ok);
        // no SMART data but the list says PASSED: still fine
        assert_eq!(evaluate(&disk("hdd", "PASSED", None), None).0, Level::Ok);
        assert_eq!(evaluate(&disk("hdd", "OK", None), None).0, Level::Ok);
    }

    #[test]
    fn evaluates_yellow() {
        let (lv, r) = evaluate(&disk("hdd", "PASSED", None), parse_smart(&j(ATA_BAD)).as_ref());
        assert_eq!(lv, Level::Warn);
        assert_eq!(r, vec![reason("pending", Some(8))]);
        let smart = |attrs: &str| parse_smart(&j(&format!(r#"{{"health":"PASSED","type":"ata","attributes":[{attrs}]}}"#))).unwrap();
        let (lv, r) = evaluate(&disk("hdd", "PASSED", None), Some(&smart(r#"{"name":"Reallocated_Sector_Ct","raw":"3"},{"name":"Offline_Uncorrectable","raw":"2"}"#)));
        assert_eq!((lv, r), (Level::Warn, vec![reason("realloc", Some(3)), reason("uncorrectable", Some(2))]));
        let (lv, r) = evaluate(&disk("nvme", "PASSED", Some(99.0)), parse_smart(&nvme_json("Media and Data Integrity Errors: 2\nCritical Warning: 0x00\n")).as_ref());
        assert_eq!((lv, r), (Level::Warn, vec![reason("media", Some(2))]));
        let (lv, r) = evaluate(&disk("ssd", "PASSED", Some(10.0)), parse_smart(&j(ATA_GOOD)).as_ref());
        assert_eq!((lv, r), (Level::Warn, vec![reason("life", Some(10))]));
        assert_eq!(evaluate(&disk("ssd", "PASSED", Some(11.0)), None).0, Level::Ok, "11% is still fine");
    }

    #[test]
    fn evaluates_red() {
        let (lv, r) = evaluate(&disk("hdd", "FAILED!", None), None);
        assert_eq!((lv, r), (Level::Bad, vec![reason("failed", None)]));
        // any health that is not PASSED / OK / UNKNOWN is bad
        assert_eq!(evaluate(&disk("hdd", "DEGRADED", None), None).0, Level::Bad);
        // the SMART answer can say FAILED while the list still says PASSED
        let failed = parse_smart(&j(r#"{"health":"FAILED","type":"ata","attributes":[]}"#)).unwrap();
        assert_eq!(evaluate(&disk("hdd", "PASSED", None), Some(&failed)).0, Level::Bad);
        let (lv, r) = evaluate(&disk("nvme", "PASSED", Some(99.0)), parse_smart(&nvme_json("Critical Warning: 0x04\n")).as_ref());
        assert_eq!((lv, r), (Level::Bad, vec![reason("critical", None)]));
        let (lv, r) = evaluate(
            &disk("nvme", "PASSED", None),
            parse_smart(&nvme_json("Critical Warning: 0x00\nAvailable Spare: 5%\nAvailable Spare Threshold: 10%\nMedia and Data Integrity Errors: 1\n")).as_ref(),
        );
        assert_eq!((lv, r), (Level::Bad, vec![reason("spare", None), reason("media", Some(1))]), "red keeps the yellow reasons too");
    }

    #[test]
    fn evaluates_unknown() {
        // a USB stick: health UNKNOWN, SMART gives nothing
        assert_eq!(evaluate(&disk("usb", "UNKNOWN", None), None).0, Level::Unknown);
        let empty = parse_smart(&j(r#"{"health":"UNKNOWN","type":"text","text":"SMART support is: Unavailable"}"#)).unwrap();
        assert_eq!(evaluate(&disk("usb", "UNKNOWN", None), Some(&empty)).0, Level::Unknown);
        // UNKNOWN but SMART data are there and fine: green
        assert_eq!(evaluate(&disk("hdd", "UNKNOWN", None), parse_smart(&j(ATA_GOOD)).as_ref()).0, Level::Ok);
    }

    #[test]
    fn nvme_life_from_percentage_used() {
        let s = parse_smart(&nvme_json(NVME)).unwrap();
        assert_eq!(life_left(&disk("nvme", "PASSED", None), Some(&s)), Some(99));
        assert_eq!(life_left(&disk("nvme", "PASSED", Some(80.0)), Some(&s)), Some(80), "the list value wins");
        assert_eq!(life_left(&disk("hdd", "PASSED", None), None), None);
        let worn = parse_smart(&nvme_json("Percentage Used: 95%\n")).unwrap();
        assert_eq!(evaluate(&disk("nvme", "PASSED", None), Some(&worn)).1, vec![reason("life", Some(5))]);
    }

    #[test]
    fn worse_than_is_strict() {
        assert!(is_worse(Level::Warn, None));
        assert!(is_worse(Level::Warn, Some("ok")));
        assert!(is_worse(Level::Bad, Some("warn")));
        assert!(!is_worse(Level::Warn, Some("warn")));
        assert!(!is_worse(Level::Warn, Some("bad")));
        assert!(!is_worse(Level::Ok, None));
        assert!(!is_worse(Level::Unknown, None));
        assert!(!is_worse(Level::Bad, Some("bad")));
    }

    fn health(key: &str, level: Level) -> DiskHealth {
        DiskHealth {
            key: key.into(),
            label: "SSD 477 GB".into(),
            node: None,
            kind: "ssd".into(),
            size: 1.0,
            model: String::new(),
            hours: None,
            life_left: None,
            level,
            reasons: if level == Level::Ok { vec![] } else { vec![reason("pending", Some(8))] },
        }
    }

    #[test]
    fn update_seen_notifies_only_when_worse_and_remembers_improvements() {
        let mut seen = HashMap::new();
        // first reading: a healthy disk is silent, a yellow one notifies
        assert!(update_seen("s1", &[health("s1|A", Level::Ok)], &mut seen).is_empty());
        let ev = update_seen("s1", &[health("s1|A", Level::Warn)], &mut seen);
        assert_eq!(ev.len(), 1);
        assert_eq!(seen["s1|A"], "warn");
        // same level again: silent
        assert!(update_seen("s1", &[health("s1|A", Level::Warn)], &mut seen).is_empty());
        // red is worse than yellow
        assert_eq!(update_seen("s1", &[health("s1|A", Level::Bad)], &mut seen).len(), 1);
        // it gets better (stored), then worse again: notifies again
        assert!(update_seen("s1", &[health("s1|A", Level::Ok)], &mut seen).is_empty());
        assert_eq!(seen["s1|A"], "ok");
        assert_eq!(update_seen("s1", &[health("s1|A", Level::Warn)], &mut seen).len(), 1);
        // disks that disappeared are forgotten, other servers are not touched
        seen.insert("s2|Z".into(), "bad".into());
        update_seen("s1", &[health("s1|B", Level::Ok)], &mut seen);
        assert!(!seen.contains_key("s1|A") && seen.contains_key("s2|Z") && seen.contains_key("s1|B"));
    }

    #[test]
    fn notification_texts() {
        let mut l = Labels::default();
        l.disk_reasons.insert("pending".into(), "{n} pending sectors".into());
        l.disk_reasons.insert("failed".into(), "SMART: failed".into());
        let warn = DiskEvent { label: "pve · HDD 1 TB".into(), level: Level::Warn, reasons: vec![reason("pending", Some(8))] };
        assert_eq!(notif_text(&l, &warn, "Home"), ("Home: check a disk".to_string(), "pve · HDD 1 TB: 8 pending sectors".to_string()));
        let bad = DiskEvent { label: "SSD 1 TB".into(), level: Level::Bad, reasons: vec![reason("failed", None), reason("other", None)] };
        let (t, b) = notif_text(&l, &bad, "Home");
        assert_eq!(t, "Home: disk failing");
        assert_eq!(b, "SSD 1 TB: SMART: failed, other");
    }

    #[test]
    fn build_labels_keys_and_serialization() {
        let raw = RawDisk { devpath: "/dev/sda".into(), model: "M".into(), serial: "SN9".into(), kind: "ssd".into(), size: 512110190592.0, health: "PASSED".into(), wearout: Some(97.0) };
        let single = build("s1", None, &raw, parse_smart(&j(ATA_GOOD)).as_ref());
        assert_eq!((single.key.as_str(), single.label.as_str()), ("s1|SN9", "SSD 512 GB"));
        assert_eq!((single.hours, single.life_left, single.level), (Some(21301), Some(97), Level::Ok));
        let no_serial = RawDisk { serial: String::new(), ..raw.clone() };
        let c = build("s1", Some("pve2"), &no_serial, None);
        assert_eq!((c.key.as_str(), c.label.as_str()), ("s1|pve2:/dev/sda", "pve2 · SSD 512 GB"));
        let v = serde_json::to_value(&single).unwrap();
        assert_eq!((v["level"].as_str(), v["lifeLeft"].as_i64(), v["kind"].as_str()), (Some("ok"), Some(97), Some("ssd")));
        assert!(v.get("key").is_none());
        assert_eq!(fmt_size(1e12), "1 TB");
        assert_eq!(fmt_size(500107862016.0), "500 GB");
        assert_eq!(fmt_size(1024.0 * 1024.0 * 1024.0 * 1024.0), "1.1 TB");
    }

    #[test]
    fn cache_freshness_and_clear() {
        let c = DiskCache::default();
        assert!(c.fresh("s1").is_none());
        c.put("s1", Err("auth".into()), true);
        assert_eq!(c.fresh("s1").unwrap().result, Err("auth".to_string()));
        assert!(c.get("s1").unwrap().notified);
        c.put("s1", Ok(vec![]), false);
        assert!(!c.get("s1").unwrap().notified);
        c.mark_notified("s1");
        assert!(c.get("s1").unwrap().notified);
        c.clear();
        assert!(c.get("s1").is_none());
    }
}
