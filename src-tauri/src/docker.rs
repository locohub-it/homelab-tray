//! Docker reader: GET {url}/containers/json?all=1 (read-only socket proxy, see extras/).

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
}
