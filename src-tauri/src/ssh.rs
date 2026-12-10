//! Building SSH commands (never executes anything). Arguments that reach a shell are either
//! validated against a strict character set or quoted.

/// Host name / IP out of the server address field: "https://pve.lan:8006/" -> "pve.lan".
pub fn ssh_host(host: &str) -> String {
    let h = host.trim().trim_start_matches("https://").trim_start_matches("http://");
    let h = h.split('/').next().unwrap_or(h);
    if let Some(rest) = h.strip_prefix('[') {
        return rest.split(']').next().unwrap_or(rest).to_string();
    }
    if h.matches(':').count() == 1 {
        return h.split(':').next().unwrap_or(h).to_string();
    }
    h.to_string()
}

fn safe_word(s: &str, extra: &str) -> bool {
    !s.is_empty()
        && !s.starts_with('-')
        && s.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c) || extra.contains(c))
}

pub fn valid_user(u: &str) -> bool {
    safe_word(u, "")
}
pub fn valid_host(h: &str) -> bool {
    safe_word(h, ":") // ':' for IPv6
}
/// Docker container names: [a-zA-Z0-9][a-zA-Z0-9_.-]*
pub fn valid_container(n: &str) -> bool {
    safe_word(n, "")
}

/// POSIX shell quoting; plain words stay bare.
pub fn quote_sh(s: &str) -> String {
    let plain = !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "_@%+=:,./-".contains(c));
    if plain { s.to_string() } else { format!("'{}'", s.replace('\'', "'\\''")) }
}

/// PowerShell single-quoted string.
pub fn quote_ps(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

fn target(user: &str, host: &str) -> Option<String> {
    let host = ssh_host(host);
    if valid_user(user) && valid_host(&host) { Some(format!("{user}@{host}")) } else { None }
}

fn base(user: &str, host: &str) -> Option<Vec<String>> {
    Some(vec!["ssh".into(), "-t".into(), target(user, host)?])
}

fn words<'a>(a: &'a [&'a str]) -> impl Iterator<Item = String> + 'a {
    a.iter().map(|s| s.to_string())
}

/// `ssh -t user@host`
pub fn server_argv(user: &str, host: &str) -> Option<Vec<String>> {
    base(user, host)
}

/// `ssh -t user@host pct enter <vmid>`; VMs have no entry (None).
pub fn lxc_argv(user: &str, host: &str, vmid: i64, is_lxc: bool) -> Option<Vec<String>> {
    if !is_lxc {
        return None;
    }
    let mut v = base(user, host)?;
    v.extend(words(&["pct", "enter"]));
    v.push(vmid.to_string());
    Some(v)
}

/// `ssh -t user@host pct exec <vmid> -- docker exec -it <name> sh` (container inside an LXC).
pub fn docker_argv(user: &str, host: &str, vmid: i64, is_lxc: bool, container: &str) -> Option<Vec<String>> {
    if !is_lxc || !valid_container(container) {
        return None;
    }
    let mut v = base(user, host)?;
    v.extend(words(&["pct", "exec"]));
    v.push(vmid.to_string());
    v.extend(words(&["--", "docker", "exec", "-it"]));
    v.push(container.to_string());
    v.push("sh".into());
    Some(v)
}

/// argv -> one POSIX shell line.
pub fn render_sh(argv: &[String]) -> String {
    argv.iter().map(|a| quote_sh(a)).collect::<Vec<_>>().join(" ")
}

/// argv -> one cmd.exe line (elements are restricted to a safe character set by the builders above).
pub fn render_cmd(argv: &[String]) -> String {
    argv.join(" ")
}

/// Creates ~/.ssh/id_ed25519 if missing and copies the public key to the server (mac / Linux).
pub fn key_setup_sh(user: &str, host: &str) -> Option<String> {
    let t = target(user, host)?;
    Some(format!(
        "{{ [ -f ~/.ssh/id_ed25519 ] || {{ mkdir -p ~/.ssh && ssh-keygen -t ed25519 -N \"\" -f ~/.ssh/id_ed25519; }}; }} && ssh-copy-id {}",
        quote_sh(&t)
    ))
}

/// Same for Windows (PowerShell): the .pub file is piped into ssh.
pub fn key_setup_ps(user: &str, host: &str) -> Option<String> {
    let t = target(user, host)?;
    Some(format!(
        "$k = Join-Path $env:USERPROFILE '.ssh\\id_ed25519'; \
if (-not (Test-Path $k)) {{ New-Item -ItemType Directory -Force (Join-Path $env:USERPROFILE '.ssh') | Out-Null; ssh-keygen -t ed25519 -N '\"\"' -f $k }}; \
Get-Content \"$k.pub\" | ssh {} 'mkdir -p ~/.ssh && cat >> ~/.ssh/authorized_keys && chmod 700 ~/.ssh && chmod 600 ~/.ssh/authorized_keys'",
        quote_ps(&t)
    ))
}

/// PowerShell script for an argv: `& 'ssh' '-t' ...`
pub fn render_ps(argv: &[String]) -> String {
    let parts: Vec<String> = argv.iter().map(|a| quote_ps(a)).collect();
    format!("& {}", parts.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_extraction() {
        assert_eq!(ssh_host("192.168.1.10"), "192.168.1.10");
        assert_eq!(ssh_host("https://pve.lan:8006/"), "pve.lan");
        assert_eq!(ssh_host("pve.lan:8006"), "pve.lan");
        assert_eq!(ssh_host("[fe80::1]:8006"), "fe80::1");
        assert_eq!(ssh_host("fe80::1"), "fe80::1");
    }

    #[test]
    fn server_lxc_docker_commands() {
        assert_eq!(render_sh(&server_argv("admin", "192.168.1.10").unwrap()), "ssh -t admin@192.168.1.10");
        assert_eq!(
            render_sh(&lxc_argv("root", "10.0.0.5:8006", 101, true).unwrap()),
            "ssh -t root@10.0.0.5 pct enter 101"
        );
        assert_eq!(
            render_sh(&docker_argv("root", "10.0.0.5", 101, true, "web-1").unwrap()),
            "ssh -t root@10.0.0.5 pct exec 101 -- docker exec -it web-1 sh"
        );
    }

    #[test]
    fn vm_has_no_ssh_entry() {
        assert!(lxc_argv("root", "10.0.0.5", 100, false).is_none());
        assert!(docker_argv("root", "10.0.0.5", 100, false, "web").is_none());
    }

    #[test]
    fn rejects_unsafe_values() {
        assert!(server_argv("root", "-oProxyCommand=evil").is_none());
        assert!(server_argv("ro ot", "10.0.0.5").is_none());
        assert!(server_argv("root", "host;rm -rf /").is_none());
        assert!(server_argv("-x", "10.0.0.5").is_none());
        assert!(docker_argv("root", "10.0.0.5", 1, true, "a b; reboot").is_none());
        assert!(docker_argv("root", "10.0.0.5", 1, true, "$(id)").is_none());
    }

    #[test]
    fn quoting() {
        assert_eq!(quote_sh("plain-1.0"), "plain-1.0");
        assert_eq!(quote_sh("it's"), "'it'\\''s'");
        assert_eq!(quote_sh("a b"), "'a b'");
        assert_eq!(quote_sh(""), "''");
        assert_eq!(quote_sh("$(id)"), "'$(id)'");
        assert_eq!(quote_ps("it's"), "'it''s'");
    }

    #[test]
    fn key_setup() {
        let sh = key_setup_sh("root", "10.0.0.5").unwrap();
        assert!(sh.contains("ssh-keygen -t ed25519") && sh.ends_with("ssh-copy-id root@10.0.0.5"));
        let ps = key_setup_ps("root", "10.0.0.5").unwrap();
        assert!(ps.contains("authorized_keys") && ps.contains("ssh 'root@10.0.0.5'"));
        assert!(key_setup_sh("root", "x y").is_none());
        assert_eq!(render_ps(&server_argv("root", "10.0.0.5").unwrap()), "& 'ssh' '-t' 'root@10.0.0.5'");
    }
}
