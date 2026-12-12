//! Docker reader: GET {url}/containers/json?all=1 (read-only socket proxy, see extras/).

use serde::Serialize;
use serde_json::Value;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq)]
pub struct DockerContainer {
    pub name: String,
    pub running: bool,
    pub url: Option<String>,
}

const PREFERRED: [i64; 7] = [80, 443, 8080, 3000, 8000, 9000, 9443];
const HTTPS_PRIVATE: [i64; 3] = [443, 9443, 8443];

pub async fn fetch(base_url: &str) -> Result<Vec<DockerContainer>, String> {
    let base = base_url.trim().trim_end_matches('/');
    let url = reqwest::Url::parse(&format!("{base}/containers/json?all=1")).map_err(|e| e.to_string())?;
    let host = url.host_str().ok_or("no host")?.to_string();
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client.get(url).send().await.map_err(|e| e.to_string())?;
    if resp.status().as_u16() != 200 {
        return Err(format!("http {}", resp.status().as_u16()));
    }
    let body = resp.text().await.map_err(|e| e.to_string())?;
    let v: Value = serde_json::from_str(&body).map_err(|e| e.to_string())?;
    Ok(parse_containers(&v, &host))
}

pub fn parse_containers(v: &Value, host: &str) -> Vec<DockerContainer> {
    let mut out: Vec<DockerContainer> = Vec::new();
    for c in v.as_array().into_iter().flatten() {
        let mut name = c["Names"][0]
            .as_str()
            .map(String::from)
            .or_else(|| c["Id"].as_str().map(|i| i.chars().take(12).collect()))
            .unwrap_or_else(|| "?".into());
        if let Some(stripped) = name.strip_prefix('/') {
            name = stripped.to_string();
        }
        if name.contains("socket-proxy") {
            continue;
        }
        let running = c["State"].as_str() == Some("running");
        let ports = c["Ports"].as_array().cloned().unwrap_or_default();
        out.push(DockerContainer { name, running, url: link(&ports, host) });
    }
    out.sort_by_key(|c| c.name.to_lowercase());
    out
}

fn int(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| v.as_str().and_then(|s| s.parse().ok()))
}

pub fn link(ports: &[Value], host: &str) -> Option<String> {
    let tcp: Vec<&Value> = ports
        .iter()
        .filter(|p| int(&p["PublicPort"]).is_some() && p["Type"].as_str().unwrap_or("tcp") == "tcp")
        .collect();
    let p = tcp
        .iter()
        .find(|p| int(&p["PrivatePort"]).map_or(false, |x| PREFERRED.contains(&x)))
        .or_else(|| tcp.first())?;
    let public = int(&p["PublicPort"])?;
    let private = int(&p["PrivatePort"]).unwrap_or(0);
    let scheme = if HTTPS_PRIVATE.contains(&private) { "https" } else { "http" };
    Some(format!("{scheme}://{host}:{public}"))
}

// ---- live stats of one container (GET /containers/{name}/stats?stream=false and /json) ----------

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ContainerStats {
    /// like `docker stats`: 100 = one full core, can go above that
    pub cpu_pct: f64,
    pub cpus: i64,
    pub mem_used: f64,
    pub mem_limit: f64,
    pub net_rx: Option<f64>,
    pub net_tx: Option<f64>,
    pub blk_read: Option<f64>,
    pub blk_write: Option<f64>,
    /// seconds since the container started (None if it is not running or the time is unknown)
    pub uptime: Option<i64>,
    /// bind mounts and volumes (from /json, no extra request); no sizes
    pub mounts: Vec<MountInfo>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MountInfo {
    /// host path (bind) or volume name (anonymous volumes: first 12 characters)
    pub source: String,
    pub destination: String,
    pub read_only: bool,
    /// "bind" | "volume" | other Docker mount type
    pub kind: String,
}

/// Reads only `Mounts` of the `/containers/{id}/json` answer (the rest holds env vars with secrets).
pub fn parse_mounts(v: &Value) -> Vec<MountInfo> {
    let mut out: Vec<MountInfo> = Vec::new();
    for m in v["Mounts"].as_array().into_iter().flatten() {
        let kind = m["Type"].as_str().unwrap_or("").to_string();
        let dest = m["Destination"].as_str().unwrap_or("");
        let src = m["Source"].as_str().unwrap_or("");
        if kind == "tmpfs" || dest.is_empty() || src.ends_with("docker.sock") || dest.ends_with("docker.sock") {
            continue;
        }
        let mut source = if kind == "volume" { m["Name"].as_str().unwrap_or(src) } else { src }.to_string();
        if source.len() == 64 && source.bytes().all(|b| b.is_ascii_hexdigit()) {
            source.truncate(12);
        }
        out.push(MountInfo {
            source,
            destination: dest.to_string(),
            read_only: m["RW"].as_bool() == Some(false),
            kind: if kind.is_empty() { "bind".into() } else { kind },
        });
    }
    out.sort_by(|a, b| a.destination.cmp(&b.destination));
    out
}

fn num(v: &Value) -> Option<f64> {
    v.as_f64()
}

/// Parses the answer of `stats?stream=false`. `uptime` comes from `parse_uptime` of /json.
pub fn parse_stats(v: &Value, uptime: Option<i64>) -> Option<ContainerStats> {
    v.as_object()?;
    let cpu = &v["cpu_stats"];
    let pre = &v["precpu_stats"];
    let total = num(&cpu["cpu_usage"]["total_usage"]).unwrap_or(0.0);
    let pre_total = num(&pre["cpu_usage"]["total_usage"]).unwrap_or(0.0);
    let sys = num(&cpu["system_cpu_usage"]);
    let pre_sys = num(&pre["system_cpu_usage"]);
    let cpus = cpu["online_cpus"]
        .as_i64()
        .filter(|n| *n > 0)
        .or_else(|| cpu["cpu_usage"]["percpu_usage"].as_array().map(|a| a.len() as i64).filter(|n| *n > 0))
        .unwrap_or(1);
    // Without a previous sample (first read) there is no delta: show 0 instead of nonsense.
    let cpu_pct = match (sys, pre_sys) {
        (Some(s), Some(ps)) if ps > 0.0 && s > ps && total >= pre_total => (total - pre_total) / (s - ps) * cpus as f64 * 100.0,
        _ => 0.0,
    };

    let mem = &v["memory_stats"];
    let usage = num(&mem["usage"]).unwrap_or(0.0);
    // Page cache is not "used": cgroup v2 reports inactive_file, cgroup v1 reports cache.
    let cache = num(&mem["stats"]["inactive_file"]).or_else(|| num(&mem["stats"]["cache"])).unwrap_or(0.0);
    let mem_used = (usage - cache).max(0.0);

    let (mut rx, mut tx, mut any_net) = (0.0, 0.0, false);
    for n in v["networks"].as_object().into_iter().flat_map(|m| m.values()) {
        rx += num(&n["rx_bytes"]).unwrap_or(0.0);
        tx += num(&n["tx_bytes"]).unwrap_or(0.0);
        any_net = true;
    }

    let (mut rd, mut wr, mut any_blk) = (0.0, 0.0, false);
    for e in v["blkio_stats"]["io_service_bytes_recursive"].as_array().into_iter().flatten() {
        let val = num(&e["value"]).unwrap_or(0.0);
        match e["op"].as_str().map(str::to_ascii_lowercase).as_deref() {
            Some("read") => {
                rd += val;
                any_blk = true;
            }
            Some("write") => {
                wr += val;
                any_blk = true;
            }
            _ => {}
        }
    }

    Some(ContainerStats {
        cpu_pct,
        cpus,
        mem_used,
        mem_limit: num(&mem["limit"]).unwrap_or(0.0),
        net_rx: any_net.then_some(rx),
        net_tx: any_net.then_some(tx),
        blk_read: any_blk.then_some(rd),
        blk_write: any_blk.then_some(wr),
        uptime,
        mounts: Vec::new(),
    })
}

/// Seconds since "2024-05-01T12:34:56.789Z" (UTC or with +hh:mm offset), as unix time.
pub fn parse_rfc3339(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    if b.len() < 20 || b[4] != b'-' || b[7] != b'-' || (b[10] != b'T' && b[10] != b' ') || b[13] != b':' || b[16] != b':' {
        return None;
    }
    let n = |a: usize, z: usize| s.get(a..z)?.parse::<i64>().ok();
    let (y, mo, d, h, mi, se) = (n(0, 4)?, n(5, 7)?, n(8, 10)?, n(11, 13)?, n(14, 16)?, n(17, 19)?);
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) {
        return None;
    }
    // days from civil (Howard Hinnant)
    let y2 = if mo <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let doy = (153 * (if mo > 2 { mo - 3 } else { mo + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    // skip fractional seconds, then "Z" or "+hh:mm" / "-hh:mm"
    let rest = s[19..].trim_start_matches(|c: char| c == '.' || c.is_ascii_digit());
    let offset = match rest.as_bytes().first() {
        Some(b'Z') | None => 0,
        Some(sign @ (b'+' | b'-')) => {
            let oh: i64 = rest.get(1..3)?.parse().ok()?;
            let om: i64 = rest.get(4..6).and_then(|x| x.parse().ok()).unwrap_or(0);
            let o = oh * 3600 + om * 60;
            if *sign == b'+' { o } else { -o }
        }
        _ => return None,
    };
    Some(days * 86400 + h * 3600 + mi * 60 + se - offset)
}

/// Uptime from the `/containers/{id}/json` answer: only while `State.Running`.
pub fn parse_uptime(v: &Value, now_unix: i64) -> Option<i64> {
    if v["State"]["Running"].as_bool() != Some(true) {
        return None;
    }
    let started = parse_rfc3339(v["State"]["StartedAt"].as_str()?)?;
    Some((now_unix - started).max(0))
}

/// Fetches /containers/{name}/stats?stream=false (Docker needs about a second to fill the previous
/// CPU sample) and /containers/{name}/json in parallel.
pub async fn fetch_stats(base_url: &str, container: &str) -> Option<ContainerStats> {
    let build = |last: &str, query: bool| -> Option<reqwest::Url> {
        let mut u = reqwest::Url::parse(base_url.trim()).ok()?;
        if u.scheme() != "http" && u.scheme() != "https" {
            return None;
        }
        u.path_segments_mut().ok()?.pop_if_empty().extend(["containers", container, last]);
        if query {
            u.query_pairs_mut().append_pair("stream", "false");
        }
        Some(u)
    };
    let client = reqwest::Client::builder().timeout(Duration::from_secs(6)).build().ok()?;
    let get = |u: reqwest::Url| {
        let c = client.clone();
        async move {
            let r = c.get(u).send().await.ok()?;
            if r.status().as_u16() != 200 {
                return None;
            }
            serde_json::from_str::<Value>(&r.text().await.ok()?).ok()
        }
    };
    let (stats, info) = futures::join!(get(build("stats", true)?), get(build("json", false)?));
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let uptime = info.as_ref().and_then(|i| parse_uptime(i, now));
    let mut st = parse_stats(&stats?, uptime)?;
    st.mounts = info.as_ref().map(parse_mounts).unwrap_or_default();
    Some(st)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_container_list() {
        let v: Value = serde_json::from_str(
            r#"[
            {"Id":"abcdef0123456789","Names":["/web"],"State":"running","Ports":[{"PrivatePort":9999,"PublicPort":9999,"Type":"tcp"},{"PrivatePort":80,"PublicPort":8081,"Type":"tcp"}]},
            {"Id":"1111","Names":["/Zed"],"State":"exited","Ports":[]},
            {"Id":"2222","Names":["/lettore-docker-socket-proxy"],"State":"running","Ports":[]},
            {"Id":"abcdef0123456789","State":"running","Ports":[{"PrivatePort":443,"PublicPort":8443,"Type":"tcp"}]}
            ]"#,
        )
        .unwrap();
        let c = parse_containers(&v, "10.0.0.3");
        assert_eq!(c.len(), 3);
        assert_eq!(c[0].name, "abcdef012345");
        assert_eq!(c[0].url.as_deref(), Some("https://10.0.0.3:8443"));
        assert_eq!(c[1].name, "web");
        assert_eq!(c[1].url.as_deref(), Some("http://10.0.0.3:8081"));
        assert!(c[1].running);
        assert_eq!(c[2].name, "Zed");
        assert!(!c[2].running && c[2].url.is_none());
    }

    // cgroup v2 host: memory_stats.stats has inactive_file; networks on two interfaces; blkio lower-case ops.
    const STATS_V2: &str = r#"{
      "read":"2024-05-01T12:00:00Z",
      "cpu_stats":{"cpu_usage":{"total_usage":2000000000},"system_cpu_usage":20000000000,"online_cpus":4},
      "precpu_stats":{"cpu_usage":{"total_usage":1900000000},"system_cpu_usage":19000000000,"online_cpus":4},
      "memory_stats":{"usage":300000000,"limit":1000000000,"stats":{"anon":100000000,"inactive_file":50000000,"file":150000000}},
      "networks":{"eth0":{"rx_bytes":1000,"tx_bytes":500},"eth1":{"rx_bytes":24,"tx_bytes":12}},
      "blkio_stats":{"io_service_bytes_recursive":[
        {"major":8,"minor":0,"op":"read","value":4096},{"major":8,"minor":0,"op":"write","value":8192},
        {"major":8,"minor":16,"op":"Read","value":1000},{"major":8,"minor":0,"op":"Total","value":99999}]}
    }"#;

    #[test]
    fn parses_stats_cgroup_v2() {
        let s = parse_stats(&serde_json::from_str(STATS_V2).unwrap(), Some(3600)).unwrap();
        // cpu_delta 1e8 / system_delta 1e9 * 4 cpus * 100
        assert!((s.cpu_pct - 40.0).abs() < 1e-9, "{}", s.cpu_pct);
        assert_eq!(s.cpus, 4);
        assert_eq!(s.mem_used, 250000000.0, "inactive_file is subtracted");
        assert_eq!(s.mem_limit, 1000000000.0);
        assert_eq!((s.net_rx, s.net_tx), (Some(1024.0), Some(512.0)));
        assert_eq!((s.blk_read, s.blk_write), (Some(5096.0), Some(8192.0)), "case-insensitive, Total ignored");
        assert_eq!(s.uptime, Some(3600));
    }

    #[test]
    fn parses_stats_cgroup_v1_with_null_blkio_and_no_network() {
        let v: Value = serde_json::from_str(
            r#"{"cpu_stats":{"cpu_usage":{"total_usage":500,"percpu_usage":[1,2]},"system_cpu_usage":2000},
                "precpu_stats":{"cpu_usage":{"total_usage":0},"system_cpu_usage":0},
                "memory_stats":{"usage":900,"limit":2000,"stats":{"cache":400}},
                "blkio_stats":{"io_service_bytes_recursive":null}}"#,
        )
        .unwrap();
        let s = parse_stats(&v, None).unwrap();
        assert_eq!(s.cpu_pct, 0.0, "no previous sample yet");
        assert_eq!(s.cpus, 2, "falls back to percpu_usage length");
        assert_eq!(s.mem_used, 500.0, "cache is subtracted");
        assert!(s.net_rx.is_none() && s.blk_read.is_none() && s.blk_write.is_none() && s.uptime.is_none());
        assert!(parse_stats(&serde_json::from_str("[]").unwrap(), None).is_none());
        // memory without a cache entry: usage as it is; never negative
        let v: Value = serde_json::from_str(r#"{"memory_stats":{"usage":10,"limit":20,"stats":{"inactive_file":50}}}"#).unwrap();
        assert_eq!(parse_stats(&v, None).unwrap().mem_used, 0.0);
    }

    #[test]
    fn uptime_only_when_running() {
        let started = parse_rfc3339("2024-05-01T12:00:00.123456789Z").unwrap();
        assert_eq!(started, 1714564800);
        let v: Value = serde_json::from_str(r#"{"State":{"Running":true,"StartedAt":"2024-05-01T12:00:00.123456789Z"}}"#).unwrap();
        assert_eq!(parse_uptime(&v, started + 90), Some(90));
        let v: Value = serde_json::from_str(r#"{"State":{"Running":false,"StartedAt":"2024-05-01T12:00:00Z"}}"#).unwrap();
        assert_eq!(parse_uptime(&v, started + 90), None);
        assert_eq!(parse_rfc3339("2024-05-01T14:00:00+02:00"), Some(1714564800));
        assert_eq!(parse_rfc3339("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse_rfc3339("2000-03-01T00:00:00Z"), Some(951868800));
        assert_eq!(parse_rfc3339("garbage"), None);
    }

    #[test]
    fn parses_mounts() {
        let anon = "a".repeat(64);
        let v: Value = serde_json::from_str(&format!(
            r#"{{"Config":{{"Env":["SECRET=x"]}},"Mounts":[
            {{"Type":"volume","Name":"pgdata","Source":"/var/lib/docker/volumes/pgdata/_data","Destination":"/var/lib/postgresql/data","RW":true}},
            {{"Type":"bind","Source":"/srv/media","Destination":"/media","RW":false}},
            {{"Type":"volume","Name":"{anon}","Source":"/var/lib/docker/volumes/x/_data","Destination":"/cache","RW":true}},
            {{"Type":"bind","Source":"/var/run/docker.sock","Destination":"/var/run/docker.sock","RW":true}},
            {{"Type":"tmpfs","Destination":"/run","RW":true}},
            {{"Type":"bind","Source":"/srv/cfg","Destination":"/config","RW":true}}]}}"#
        ))
        .unwrap();
        let m = parse_mounts(&v);
        let dests: Vec<&str> = m.iter().map(|x| x.destination.as_str()).collect();
        assert_eq!(dests, ["/cache", "/config", "/media", "/var/lib/postgresql/data"], "sorted, socket and tmpfs skipped");
        assert_eq!((m[0].source.as_str(), m[0].kind.as_str()), ("aaaaaaaaaaaa", "volume"), "anonymous volume shortened");
        assert_eq!((m[1].source.as_str(), m[1].kind.as_str(), m[1].read_only), ("/srv/cfg", "bind", false));
        assert!(m[2].read_only && m[2].source == "/srv/media");
        assert_eq!((m[3].source.as_str(), m[3].kind.as_str()), ("pgdata", "volume"), "named volume keeps its name");
        let j = serde_json::to_value(&m[2]).unwrap();
        assert_eq!(j["readOnly"], true);
    }

    #[test]
    fn missing_or_null_mounts_is_empty() {
        for t in [r#"{}"#, r#"{"Mounts":null}"#, r#"{"Mounts":[]}"#, "[]"] {
            let v: Value = serde_json::from_str(t).unwrap();
            assert!(parse_mounts(&v).is_empty(), "{t}");
        }
    }
}
