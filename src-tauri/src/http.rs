//! Small shared helpers for talking to readers / Proxmox: URL check and size-capped body reads.

/// Cap for the answer of a reader or a Proxmox list.
pub const MAX_BODY: usize = 4 * 1024 * 1024;

/// True for an absolute http:// or https:// URL with a host.
pub fn is_http_url(s: &str) -> bool {
    match reqwest::Url::parse(s.trim()) {
        Ok(u) => (u.scheme() == "http" || u.scheme() == "https") && u.host_str().is_some(),
        Err(_) => false,
    }
}

/// Reads the body of a response, refusing more than `max` bytes (checks `Content-Length` first,
/// then counts what really arrives, since the header can be missing or lie).
pub async fn read_capped(mut resp: reqwest::Response, max: usize) -> Result<Vec<u8>, String> {
    if resp.content_length().map_or(false, |n| n > max as u64) {
        return Err("response too large".into());
    }
    let mut out: Vec<u8> = Vec::new();
    while let Some(chunk) = resp.chunk().await.map_err(|e| e.to_string())? {
        if out.len() + chunk.len() > max {
            return Err("response too large".into());
        }
        out.extend_from_slice(&chunk);
    }
    Ok(out)
}

/// `read_capped` as text (invalid UTF-8 is replaced).
pub async fn read_text(resp: reqwest::Response, max: usize) -> Result<String, String> {
    read_capped(resp, max).await.map(|b| String::from_utf8_lossy(&b).into_owned())
}

/// Full path of a Windows system program: `%SystemRoot%\System32\<name>` (fallback `C:\Windows`), so a
/// program with the same name in the current folder or in PATH is never started instead.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn system32_path(system_root: Option<&str>, name: &str) -> String {
    let root = system_root.map(str::trim).filter(|r| !r.is_empty()).unwrap_or(r"C:\Windows");
    format!(r"{}\System32\{}", root.trim_end_matches(['\\', '/']), name)
}

#[cfg_attr(not(windows), allow(dead_code))]
pub fn system32(name: &str) -> String {
    system32_path(std::env::var("SystemRoot").ok().as_deref(), name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    #[test]
    fn http_url_check() {
        assert!(is_http_url("http://10.0.0.1:9401/gpu"));
        assert!(is_http_url(" https://example.org/x "));
        for bad in ["", "ftp://10.0.0.1", "file:///etc/passwd", "javascript:alert(1)", "10.0.0.1", "http://", "mailto:a@b.c"] {
            assert!(!is_http_url(bad), "{bad}");
        }
    }

    #[test]
    fn system32_paths() {
        assert_eq!(system32_path(Some(r"D:\WIN\"), "reg.exe"), r"D:\WIN\System32\reg.exe");
        assert_eq!(system32_path(None, "arp.exe"), r"C:\Windows\System32\arp.exe");
        assert_eq!(system32_path(Some(" "), "cmd.exe"), r"C:\Windows\System32\cmd.exe");
    }

    /// One-shot local server: answers with `head` + `body`, `chunked` = no Content-Length.
    fn serve(body: Vec<u8>, chunked: bool) -> String {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap();
        std::thread::spawn(move || {
            if let Ok((mut s, _)) = l.accept() {
                let mut buf = [0u8; 1024];
                let _ = s.read(&mut buf);
                let head = if chunked {
                    "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n".to_string()
                } else {
                    format!("HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n", body.len())
                };
                let _ = s.write_all(head.as_bytes());
                let _ = s.write_all(&body);
            }
        });
        format!("http://{addr}/")
    }

    #[tokio::test]
    async fn small_body_is_read_and_big_ones_refused() {
        let c = reqwest::Client::new();
        let r = c.get(serve(b"hello".to_vec(), false)).send().await.unwrap();
        assert_eq!(read_text(r, 100).await.unwrap(), "hello");
        // Content-Length above the cap: refused before reading
        let r = c.get(serve(vec![b'a'; 200], false)).send().await.unwrap();
        assert!(read_capped(r, 100).await.is_err());
        // no Content-Length (body ends at close): refused while streaming
        let r = c.get(serve(vec![b'a'; 200], true)).send().await.unwrap();
        assert!(read_capped(r, 100).await.is_err());
        let r = c.get(serve(vec![b'a'; 100], true)).send().await.unwrap();
        assert_eq!(read_capped(r, 100).await.unwrap().len(), 100);
    }
}
