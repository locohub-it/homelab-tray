//! Port probe: finds the web page of a guest by trying common ports on its IP.

use std::collections::HashSet;
use std::time::Duration;
use tokio::net::TcpStream;

pub const PORTS: [u16; 12] = [443, 80, 8080, 8000, 8096, 8123, 5001, 9443, 3000, 5000, 8443, 9000];
const HTTPS_PORTS: [u16; 4] = [443, 5001, 9443, 8443];

async fn is_open(ip: &str, port: u16) -> bool {
    matches!(
        tokio::time::timeout(Duration::from_millis(600), TcpStream::connect((ip, port))).await,
        Ok(Ok(_))
    )
}

/// First open port in `PORTS` order -> URL.
pub fn pick_url(ip: &str, open: &HashSet<u16>) -> Option<String> {
    let port = *PORTS.iter().find(|p| open.contains(p))?;
    let https = HTTPS_PORTS.contains(&port);
    let default = (https && port == 443) || (!https && port == 80);
    let scheme = if https { "https" } else { "http" };
    Some(if default { format!("{scheme}://{ip}") } else { format!("{scheme}://{ip}:{port}") })
}

pub async fn detect(ip: &str) -> Option<String> {
    let results = futures::future::join_all(PORTS.iter().map(|&p| async move { (p, is_open(ip, p).await) })).await;
    let open: HashSet<u16> = results.into_iter().filter(|(_, ok)| *ok).map(|(p, _)| p).collect();
    pick_url(ip, &open)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_by_list_order() {
        let open: HashSet<u16> = [8123, 80].into_iter().collect();
        assert_eq!(pick_url("10.0.0.5", &open).as_deref(), Some("http://10.0.0.5"));
        let open: HashSet<u16> = [5001, 9000].into_iter().collect();
        assert_eq!(pick_url("10.0.0.5", &open).as_deref(), Some("https://10.0.0.5:5001"));
        let open: HashSet<u16> = [443].into_iter().collect();
        assert_eq!(pick_url("10.0.0.5", &open).as_deref(), Some("https://10.0.0.5"));
        assert_eq!(pick_url("10.0.0.5", &HashSet::new()), None);
    }
}
