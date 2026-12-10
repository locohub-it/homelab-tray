//! Configuration file: load, save, legacy (ProxmoxBar) import.
//!
//! Field names are kept compatible with the macOS "ProxmoxBar" app so its
//! `config.json` can be imported as is.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::path::Path;

fn is_false(b: &bool) -> bool {
    !*b
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct ServerConfig {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub host: String,
    #[serde(default)]
    pub token_id: String,
    #[serde(default)]
    pub fingerprint: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token_secret: Option<String>,
    /// Empty or missing = "root".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ssh_user: Option<String>,
    /// Only used between backend and UI ("a secret is stored"); never written to disk.
    #[serde(default, skip_serializing_if = "is_false")]
    pub has_secret: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct DockerHostConfig {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub url: String,
    /// "<serverId>/<vmid>" of the guest the containers are shown under.
    #[serde(default)]
    pub attach_to: String,
}

fn d_refresh() -> u32 {
    1800
}
fn d_scale() -> f64 {
    1.2
}
fn d_true() -> bool {
    true
}
fn d_lang() -> String {
    "auto".into()
}
fn d_tray_icon() -> String {
    "rack".into()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    #[serde(default)]
    pub servers: Vec<ServerConfig>,
    #[serde(default)]
    pub docker_hosts: Vec<DockerHostConfig>,
    #[serde(default)]
    pub url_overrides: HashMap<String, String>,
    #[serde(default)]
    pub ip_overrides: HashMap<String, String>,
    #[serde(default = "d_refresh")]
    pub refresh_seconds: u32,
    #[serde(default)]
    pub names: HashMap<String, String>,
    /// Values are Lucide icon names (kebab-case), e.g. "hard-drive".
    #[serde(default)]
    pub icons: HashMap<String, String>,
    #[serde(default = "d_scale")]
    pub text_scale: f64,
    #[serde(default = "d_true")]
    pub notifications: bool,
    /// Stage B: "<serverId>/<vmid>" -> GPU reader URL.
    #[serde(default)]
    pub gpu_monitors: HashMap<String, String>,
    #[serde(default)]
    pub pinned: bool,
    /// Stage B: terminal used for SSH.
    #[serde(default)]
    pub terminal_app: String,
    /// "rack" | "stack" | "drive"
    #[serde(default = "d_tray_icon")]
    pub menu_bar_icon: String,
    /// "auto" or a locale code (file name in src/locales).
    #[serde(default = "d_lang")]
    pub language: String,
    /// Unknown keys (e.g. `pinnedOrigin` from ProxmoxBar) are kept as they are.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for AppConfig {
    fn default() -> Self {
        serde_json::from_str("{}").expect("empty config parses")
    }
}

impl AppConfig {
    /// Blank the secrets before sending the config to the UI.
    pub fn redacted(&self) -> AppConfig {
        let mut c = self.clone();
        for s in &mut c.servers {
            s.has_secret = s.token_secret.as_deref().map_or(false, |v| !v.is_empty());
            s.token_secret = None;
        }
        c
    }

    /// Config coming back from the UI: servers without a typed secret keep the stored one.
    pub fn merge_secrets_from(&mut self, previous: &AppConfig) {
        for s in &mut self.servers {
            let typed = s.token_secret.as_deref().map_or(false, |v| !v.is_empty());
            if !typed {
                s.token_secret = previous
                    .servers
                    .iter()
                    .find(|p| p.id == s.id)
                    .and_then(|p| p.token_secret.clone())
                    .filter(|v| !v.is_empty());
            }
            s.has_secret = false;
            if s.ssh_user.as_deref().map_or(false, |u| u.trim().is_empty()) {
                s.ssh_user = None;
            }
        }
    }

    pub fn server(&self, id: &str) -> Option<&ServerConfig> {
        self.servers.iter().find(|s| s.id == id)
    }
}

impl ServerConfig {
    #[allow(dead_code)] // STAGE B: SSH from the panel
    pub fn ssh_user_or_root(&self) -> String {
        match self.ssh_user.as_deref().map(str::trim) {
            Some(u) if !u.is_empty() => u.to_string(),
            _ => "root".into(),
        }
    }
}

/// Parses a config file (HomeLab Tray or ProxmoxBar flavour), applying the same
/// migrations as the Swift app.
pub fn parse_config(text: &str) -> Result<AppConfig, String> {
    let mut v: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let obj = v.as_object_mut().ok_or("config is not a JSON object")?;
    // Legacy text size keyword.
    if let Some(old) = obj.remove("textSize") {
        if !obj.contains_key("textScale") {
            let scale = match old.as_str() {
                Some("normale") => 1.0,
                Some("molto_grande") => 1.4,
                _ => 1.2,
            };
            obj.insert("textScale".into(), Value::from(scale));
        }
    }
    let mut cfg: AppConfig = serde_json::from_value(v).map_err(|e| e.to_string())?;
    // Old default of 30 s is migrated to 30 minutes.
    if cfg.refresh_seconds < 300 {
        cfg.refresh_seconds = 1800;
    }
    cfg.text_scale = cfg.text_scale.clamp(0.8, 1.8);
    if !["rack", "stack", "drive"].contains(&cfg.menu_bar_icon.as_str()) {
        cfg.menu_bar_icon = map_menu_icon(&cfg.menu_bar_icon).into();
    }
    for s in &mut cfg.servers {
        s.has_secret = false;
    }
    Ok(cfg)
}

pub fn load_from(path: &Path) -> AppConfig {
    match std::fs::read_to_string(path) {
        Ok(text) => parse_config(&text).unwrap_or_default(),
        Err(_) => AppConfig::default(),
    }
}

/// Writes the config atomically with 0600 permissions on unix (it contains token secrets).
pub fn save_to(path: &Path, cfg: &AppConfig) -> Result<(), String> {
    let mut clean = cfg.clone();
    for s in &mut clean.servers {
        s.has_secret = false;
        if s.token_secret.as_deref().map_or(false, str::is_empty) {
            s.token_secret = None;
        }
    }
    let json = serde_json::to_string_pretty(&clean).map_err(|e| e.to_string())?;
    let dir = path.parent().ok_or("invalid config path")?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
    }
    let tmp = path.with_extension("json.tmp");
    write_private(&tmp, json.as_bytes()).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(unix)]
fn write_private(path: &Path, data: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)?;
    f.write_all(data)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
}

#[cfg(not(unix))]
fn write_private(path: &Path, data: &[u8]) -> std::io::Result<()> {
    std::fs::write(path, data)
}

// ---- ProxmoxBar import ------------------------------------------------------------------------

/// SF Symbol name (ProxmoxBar) -> closest Lucide icon name. Unknown -> `None` (default icon).
pub fn map_icon(sf: &str) -> Option<&'static str> {
    Some(match sf {
        "film" => "film",
        "house" => "house",
        "externaldrive" | "externaldrive.connected.to.line.below" => "hard-drive",
        "arrow.down.circle" => "circle-arrow-down",
        "square.stack.3d.up" => "layers",
        "cpu" => "cpu",
        "doc.text.magnifyingglass" => "file-search",
        "airplane" => "plane",
        "testtube.2" => "test-tubes",
        "cylinder.split.1x2" => "database",
        "tag" => "tag",
        "heart.text.square" => "heart",
        "rectangle.3.group" => "layout-dashboard",
        "globe" => "globe",
        "point.3.connected.trianglepath.dotted" => "workflow",
        "wrench.and.screwdriver" => "wrench",
        "star" => "star",
        "bolt" => "zap",
        "music.note" => "music",
        "photo" => "image",
        "gamecontroller" => "gamepad-2",
        "printer" => "printer",
        "wifi" => "wifi",
        "lock" => "lock",
        "terminal" => "terminal",
        "chart.bar" => "chart-bar",
        "calendar" => "calendar",
        "envelope" => "mail",
        "cloud" => "cloud",
        "network" => "network",
        "gearshape" => "settings",
        "folder" => "folder",
        "server.rack" => "server",
        "display" => "monitor",
        "shippingbox" => "package",
        "cube" => "box",
        "square.dashed" => "square-dashed",
        _ => return None,
    })
}

pub fn map_menu_icon(sf: &str) -> &'static str {
    match sf {
        "square.stack.3d.up" => "stack",
        "externaldrive.connected.to.line.below" | "externaldrive" => "drive",
        _ => "rack",
    }
}

/// Parses a ProxmoxBar `config.json` and converts icon names. The result is a normal config.
pub fn import_proxmoxbar(text: &str) -> Result<AppConfig, String> {
    let mut cfg = parse_config(text)?;
    cfg.icons = cfg
        .icons
        .iter()
        .filter_map(|(k, v)| {
            // Already a Lucide name (contains no dot and is not a known SF name)? keep it.
            match map_icon(v) {
                Some(m) => Some((k.clone(), m.to_string())),
                None if !v.contains('.') && !v.is_empty() => Some((k.clone(), v.clone())),
                None => None,
            }
        })
        .collect();
    cfg.extra.remove("pinnedOrigin");
    cfg.language = "auto".into();
    Ok(cfg)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fake data in the shape written by ProxmoxBar.
    const OLD: &str = r#"{
      "servers": [
        {"id":"srv1","name":"Server One","host":"192.168.1.10","tokenId":"ro@pve!tray","fingerprint":"AA:BB:CC","tokenSecret":"s3cret","sshUser":"admin"},
        {"id":"srv2","name":"Server Two","host":"10.0.0.20","tokenId":"","fingerprint":""}
      ],
      "dockerHosts":[{"name":"Docker","url":"http://10.0.0.3:2380","attachTo":"srv1/100"}],
      "urlOverrides":{"srv1/100":"http://192.168.1.50:8123","srv1/105":""},
      "ipOverrides":{"srv1/101":"192.168.1.60"},
      "refreshSeconds": 30,
      "names":{"srv1/100":"Home"},
      "icons":{"srv1/100":"house","srv1/101":"externaldrive","srv1/102":"some.unknown.symbol","srv1":"server.rack"},
      "textSize":"molto_grande",
      "notifications": false,
      "gpuMonitors":{"srv1/101":"http://10.0.0.7:9401/gpu"},
      "pinned": true,
      "pinnedOrigin":{"x":10.0,"y":20.0},
      "terminalApp":"com.apple.Terminal",
      "menuBarIcon":"square.stack.3d.up"
    }"#;

    #[test]
    fn parses_old_proxmoxbar_config() {
        let c = parse_config(OLD).unwrap();
        assert_eq!(c.servers.len(), 2);
        assert_eq!(c.servers[0].token_secret.as_deref(), Some("s3cret"));
        assert_eq!(c.servers[0].ssh_user_or_root(), "admin");
        assert_eq!(c.servers[1].ssh_user_or_root(), "root");
        assert_eq!(c.refresh_seconds, 1800, "old 30 s default migrated");
        assert!((c.text_scale - 1.4).abs() < 1e-9, "legacy textSize migrated");
        assert!(!c.notifications);
        assert!(c.pinned);
        assert_eq!(c.menu_bar_icon, "stack");
        assert_eq!(c.language, "auto");
        assert!(c.extra.contains_key("pinnedOrigin"));
    }

    #[test]
    fn import_maps_icons() {
        let c = import_proxmoxbar(OLD).unwrap();
        assert_eq!(c.icons.get("srv1/100").map(String::as_str), Some("house"));
        assert_eq!(c.icons.get("srv1/101").map(String::as_str), Some("hard-drive"));
        assert_eq!(c.icons.get("srv1").map(String::as_str), Some("server"));
        assert!(!c.icons.contains_key("srv1/102"), "unknown symbol -> default");
        assert!(!c.extra.contains_key("pinnedOrigin"));
    }

    #[test]
    fn empty_object_gives_defaults() {
        let c = parse_config("{}").unwrap();
        assert_eq!(c, AppConfig::default());
        assert_eq!(c.refresh_seconds, 1800);
        assert!((c.text_scale - 1.2).abs() < 1e-9);
        assert!(c.notifications);
        assert_eq!(c.language, "auto");
    }

    #[test]
    fn save_load_round_trip_and_permissions() {
        let dir = std::env::temp_dir().join(format!("homelab-tray-test-{}", std::process::id()));
        let path = dir.join("config.json");
        let mut c = parse_config(OLD).unwrap();
        c.language = "it".into();
        save_to(&path, &c).unwrap();
        let back = load_from(&path);
        assert_eq!(back, c);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn redaction_and_secret_merge() {
        let stored = parse_config(OLD).unwrap();
        let red = stored.redacted();
        assert!(red.servers[0].has_secret && red.servers[0].token_secret.is_none());
        assert!(!red.servers[1].has_secret);
        // The UI sends the redacted config back: the stored secret survives.
        let mut back = red.clone();
        back.merge_secrets_from(&stored);
        assert_eq!(back.servers[0].token_secret.as_deref(), Some("s3cret"));
        assert!(!back.servers[0].has_secret);
        // A newly typed secret wins.
        let mut typed = red.clone();
        typed.servers[0].token_secret = Some("new".into());
        typed.merge_secrets_from(&stored);
        assert_eq!(typed.servers[0].token_secret.as_deref(), Some("new"));
        // hasSecret is never written to disk.
        let json = serde_json::to_string(&{
            let mut c = back.clone();
            c.servers[0].has_secret = false;
            c
        })
        .unwrap();
        assert!(!json.contains("hasSecret"));
    }
}
