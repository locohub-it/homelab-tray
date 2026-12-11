//! Resource alerts: "something uses too many resources for too long" (read-only).
//!
//! One GET /cluster/resources per server every 60 s, only while the feature is enabled (while it is
//! off the loop sleeps until the settings change, it does not poll). The decision logic is a small
//! state machine (`Tracker`) with injected time, so it is unit tested without a clock.

use crate::commands::load_config;
use crate::config::{AppConfig, ResourceAlerts};
use crate::proxmox::ProxmoxClient;
use crate::state::{AppState, Labels};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::time::Duration;
use tauri::{AppHandle, Manager};
use tauri_plugin_notification::NotificationExt;

pub const POLL_SECONDS: u64 = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Metric {
    Cpu,
    Ram,
    Disk,
}

/// Current usage (percent, 0..100) of one thing; `None` = not measurable now (stopped, no disk size).
#[derive(Debug, Clone, PartialEq)]
pub struct Sample {
    pub server_id: String,
    /// unique inside the server, e.g. "100" (guest), "node/pve", "storage/pve/local"
    pub key: String,
    pub name: String,
    pub cpu: Option<f64>,
    pub ram: Option<f64>,
    pub disk: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AlertEvent {
    pub server_id: String,
    pub name: String,
    pub metric: Metric,
    pub value: f64,
    pub limit: u8,
    pub minutes: u32,
}

#[derive(Default)]
struct Track {
    /// seconds (injected clock) since when the value is continuously over the limit
    since: Option<u64>,
    fired: bool,
    name: String,
}

#[derive(Default)]
pub struct Tracker {
    tracks: HashMap<(String, String, Metric), Track>,
}

impl Tracker {
    pub fn reset(&mut self) {
        self.tracks.clear();
    }

    /// Feeds one round of samples taken at `now` (seconds). Returns the alerts to send: one per
    /// thing that has been over its limit for `minutes`, and not again until it went below the limit.
    /// Things of `unknown_servers` (request failed) keep their state untouched.
    pub fn update(&mut self, now: u64, samples: &[Sample], th: &ResourceAlerts, unknown_servers: &HashSet<String>) -> Vec<AlertEvent> {
        let mut seen: HashSet<(String, String, Metric)> = HashSet::new();
        let mut out = Vec::new();
        let need = th.minutes as u64 * 60;
        for s in samples {
            for (metric, value, limit) in [(Metric::Cpu, s.cpu, th.cpu), (Metric::Ram, s.ram, th.ram), (Metric::Disk, s.disk, th.disk)] {
                let Some(v) = value else { continue };
                let k = (s.server_id.clone(), s.key.clone(), metric);
                seen.insert(k.clone());
                let tr = self.tracks.entry(k).or_default();
                tr.name = s.name.clone();
                if v >= limit as f64 {
                    let since = *tr.since.get_or_insert(now);
                    if !tr.fired && now.saturating_sub(since) >= need {
                        tr.fired = true;
                        out.push(AlertEvent { server_id: s.server_id.clone(), name: s.name.clone(), metric, value: v, limit, minutes: th.minutes });
                    }
                } else {
                    tr.since = None;
                    tr.fired = false;
                }
            }
        }
        // Gone things (guest stopped / deleted) are forgotten, so they start fresh when they come back.
        self.tracks.retain(|k, _| seen.contains(k) || unknown_servers.contains(&k.0));
        out
    }
}

fn pct(used: &Value, max: &Value) -> Option<f64> {
    let (u, m) = (used.as_f64()?, max.as_f64()?);
    if m > 0.0 { Some(u / m * 100.0) } else { None }
}

/// `data` of GET /cluster/resources -> samples. `names` are the custom names from the config
/// (key "<serverId>/<vmid>"); `server_name` labels nodes and storages.
pub fn parse_resources(server_id: &str, server_name: &str, d: &Value, names: &HashMap<String, String>) -> Vec<Sample> {
    let mut out = Vec::new();
    for r in d.as_array().into_iter().flatten() {
        let typ = r["type"].as_str().unwrap_or("");
        let status = r["status"].as_str().unwrap_or("");
        let node = r["node"].as_str().unwrap_or("");
        match typ {
            "node" if status == "online" => {
                let name = if node.is_empty() { server_name.to_string() } else { node.to_string() };
                out.push(Sample {
                    server_id: server_id.into(),
                    key: format!("node/{node}"),
                    name,
                    cpu: r["cpu"].as_f64().map(|c| c * 100.0),
                    ram: pct(&r["mem"], &r["maxmem"]),
                    disk: None,
                });
            }
            "qemu" | "lxc" if status == "running" => {
                let vmid = r["vmid"].as_i64().map(|v| v.to_string()).unwrap_or_default();
                let custom = names.get(&format!("{server_id}/{vmid}")).map(|s| s.trim()).unwrap_or("");
                let name = if !custom.is_empty() { custom.to_string() } else { r["name"].as_str().map(String::from).unwrap_or_else(|| format!("{typ} {vmid}")) };
                out.push(Sample {
                    server_id: server_id.into(),
                    key: format!("guest/{vmid}"),
                    name,
                    cpu: r["cpu"].as_f64().map(|c| c * 100.0),
                    ram: pct(&r["mem"], &r["maxmem"]),
                    // a VM reports no real disk usage (often 0): only containers are checked
                    disk: if typ == "lxc" { pct(&r["disk"], &r["maxdisk"]) } else { None },
                });
            }
            "storage" if status == "available" || status.is_empty() => {
                let st = r["storage"].as_str().unwrap_or("storage");
                out.push(Sample {
                    server_id: server_id.into(),
                    key: format!("storage/{node}/{st}"),
                    name: if node.is_empty() { st.to_string() } else { format!("{st} ({node})") },
                    cpu: None,
                    ram: None,
                    disk: pct(&r["disk"], &r["maxdisk"]),
                });
            }
            _ => {}
        }
    }
    out
}

/// Title and body of the notification, with the texts the UI pushed.
pub fn notif_text(l: &Labels, e: &AlertEvent, server: &str) -> (String, String) {
    let metric = match e.metric {
        Metric::Cpu => &l.metric_cpu,
        Metric::Ram => &l.metric_ram,
        Metric::Disk => &l.metric_disk,
    };
    let title = l
        .notif_resource_title
        .replace("{name}", &e.name)
        .replace("{metric}", metric)
        .replace("{value}", &format!("{}", e.value.round() as i64));
    let body = l
        .notif_resource_body
        .replace("{server}", server)
        .replace("{limit}", &e.limit.to_string())
        .replace("{minutes}", &e.minutes.to_string());
    (title, body)
}

async fn poll_once(cfg: &AppConfig, tracker: &mut Tracker, now: u64) -> Vec<AlertEvent> {
    let results = futures::future::join_all(cfg.servers.iter().map(|s| async move {
        let client = ProxmoxClient::new(s, s.token_secret.clone(), true).ok()?;
        client.get("/cluster/resources").await.ok()
    }))
    .await;
    let mut samples = Vec::new();
    let mut unknown = HashSet::new();
    for (s, res) in cfg.servers.iter().zip(results) {
        match res {
            Some(d) => samples.extend(parse_resources(&s.id, &s.name, &d, &cfg.names)),
            None => {
                unknown.insert(s.id.clone());
            }
        }
    }
    tracker.update(now, &samples, &cfg.resource_alerts, &unknown)
}

/// Background loop. Idle (no timer, no request) while the feature is off; woken by `alerts_wake`
/// when the settings are saved.
pub fn spawn_loop(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let mut tracker = Tracker::default();
        let started = std::time::Instant::now();
        loop {
            let cfg = load_config(&app);
            let st = app.state::<AppState>();
            if !cfg.resource_alerts.enabled {
                tracker.reset();
                st.alerts_wake.notified().await;
                continue;
            }
            let events = poll_once(&cfg, &mut tracker, started.elapsed().as_secs()).await;
            if cfg.notifications && !events.is_empty() {
                let labels = st.labels.lock().unwrap().clone();
                for e in &events {
                    let server = cfg.server(&e.server_id).map(|s| {
                        let n = cfg.names.get(&s.id).map(|n| n.trim()).unwrap_or("");
                        if n.is_empty() { s.name.clone() } else { n.to_string() }
                    });
                    let (title, body) = notif_text(&labels, e, &server.unwrap_or_default());
                    let _ = app.notification().builder().title(title).body(body).show();
                }
            }
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(POLL_SECONDS)) => {}
                _ = st.alerts_wake.notified() => {}
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn th() -> ResourceAlerts {
        ResourceAlerts { enabled: true, cpu: 90, ram: 80, disk: 90, minutes: 10 }
    }
    fn s(cpu: Option<f64>, ram: Option<f64>, disk: Option<f64>) -> Sample {
        Sample { server_id: "s1".into(), key: "guest/100".into(), name: "Web".into(), cpu, ram, disk }
    }
    fn none() -> HashSet<String> {
        HashSet::new()
    }

    #[test]
    fn fires_once_after_the_time_and_rearms_below_the_limit() {
        let mut t = Tracker::default();
        let hot = [s(Some(95.0), None, None)];
        assert!(t.update(0, &hot, &th(), &none()).is_empty());
        assert!(t.update(300, &hot, &th(), &none()).is_empty(), "5 of 10 minutes");
        assert!(t.update(599, &hot, &th(), &none()).is_empty());
        let ev = t.update(600, &hot, &th(), &none());
        assert_eq!(ev.len(), 1);
        assert_eq!((ev[0].metric, ev[0].limit, ev[0].minutes), (Metric::Cpu, 90, 10));
        assert!(t.update(1200, &hot, &th(), &none()).is_empty(), "no repeat while it stays high");
        // back below, then high again: the clock restarts, and it fires again after 10 minutes
        assert!(t.update(1260, &[s(Some(10.0), None, None)], &th(), &none()).is_empty());
        assert!(t.update(1320, &hot, &th(), &none()).is_empty());
        assert!(t.update(1900, &hot, &th(), &none()).is_empty());
        assert_eq!(t.update(1920, &hot, &th(), &none()).len(), 1);
    }

    #[test]
    fn a_dip_resets_the_clock() {
        let mut t = Tracker::default();
        t.update(0, &[s(Some(95.0), None, None)], &th(), &none());
        t.update(300, &[s(Some(50.0), None, None)], &th(), &none());
        t.update(360, &[s(Some(95.0), None, None)], &th(), &none());
        assert!(t.update(900, &[s(Some(95.0), None, None)], &th(), &none()).is_empty(), "only 9 minutes since the dip");
        assert_eq!(t.update(960, &[s(Some(95.0), None, None)], &th(), &none()).len(), 1);
    }

    #[test]
    fn metrics_are_independent_and_exact_limit_counts() {
        let mut t = Tracker::default();
        let both = [s(Some(90.0), Some(85.0), Some(10.0))];
        t.update(0, &both, &th(), &none());
        let ev = t.update(600, &both, &th(), &none());
        let mut m: Vec<Metric> = ev.iter().map(|e| e.metric).collect();
        m.sort_by_key(|x| *x as u8);
        assert_eq!(m, vec![Metric::Cpu, Metric::Ram]);
    }

    #[test]
    fn disappeared_things_are_forgotten_but_unreachable_servers_keep_state() {
        let mut t = Tracker::default();
        let hot = [s(Some(95.0), None, None)];
        t.update(0, &hot, &th(), &none());
        // the server does not answer for a round: state is kept, timer continues
        t.update(300, &[], &th(), &HashSet::from(["s1".to_string()]));
        assert_eq!(t.update(600, &hot, &th(), &none()).len(), 1);
        // the guest stops (not in the samples): forgotten, restarts from zero when it comes back
        t.update(660, &[], &th(), &none());
        assert!(t.update(700, &hot, &th(), &none()).is_empty());
        assert!(t.update(1299, &hot, &th(), &none()).is_empty());
        assert_eq!(t.update(1300, &hot, &th(), &none()).len(), 1);
    }

    #[test]
    fn parses_cluster_resources() {
        let d: Value = serde_json::from_str(
            r#"[
            {"type":"node","node":"pve","status":"online","cpu":0.95,"maxcpu":8,"mem":30000,"maxmem":32000,"disk":1,"maxdisk":10},
            {"type":"node","node":"off","status":"offline"},
            {"type":"qemu","vmid":100,"name":"vm-a","node":"pve","status":"running","cpu":0.5,"mem":900,"maxmem":1000,"disk":0,"maxdisk":32000},
            {"type":"qemu","vmid":101,"name":"vm-b","node":"pve","status":"stopped","cpu":0,"mem":0,"maxmem":1000},
            {"type":"lxc","vmid":102,"name":"ct-a","node":"pve","status":"running","cpu":0.1,"mem":100,"maxmem":1000,"disk":95,"maxdisk":100},
            {"type":"storage","id":"storage/pve/local","storage":"local","node":"pve","status":"available","disk":96,"maxdisk":100},
            {"type":"storage","id":"storage/pve/nas","storage":"nas","node":"pve","status":"unknown","disk":0,"maxdisk":0},
            {"type":"pool","poolid":"x"}
            ]"#,
        )
        .unwrap();
        let names = HashMap::from([("s1/102".to_string(), " Home ".to_string())]);
        let v = parse_resources("s1", "Server", &d, &names);
        assert_eq!(v.len(), 4);
        assert_eq!(v[0].name, "pve");
        assert!((v[0].cpu.unwrap() - 95.0).abs() < 1e-9 && v[0].disk.is_none());
        assert!((v[0].ram.unwrap() - 93.75).abs() < 1e-9);
        assert_eq!(v[1].name, "vm-a");
        assert_eq!(v[1].disk, None, "qemu disk is skipped");
        assert_eq!(v[2].name, "Home", "custom name wins");
        assert_eq!(v[2].disk, Some(95.0));
        assert_eq!(v[3].name, "local (pve)");
        assert_eq!(v[3].disk, Some(96.0));
    }

    #[test]
    fn notification_text() {
        let l = Labels::default();
        let e = AlertEvent { server_id: "s1".into(), name: "Web".into(), metric: Metric::Ram, value: 91.4, limit: 90, minutes: 10 };
        let (t, b) = notif_text(&l, &e, "Srv");
        assert_eq!(t, "Web: RAM at 91%");
        assert_eq!(b, "Server: Srv · above 90% for 10 min");
    }
}
