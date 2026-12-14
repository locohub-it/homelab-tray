//! Configuration file: load, save, legacy (ProxmoxBar) import.
//!
//! Field names are kept compatible with the macOS "ProxmoxBar" app so its
//! `config.json` can be imported as is.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::path::Path;

use crate::iconmap;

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
    /// Optional temperature reader (extras/temp-reader) running on the Proxmox host.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temp_reader_url: Option<String>,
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

/// Last position of the pinned panel (physical pixels, top-left corner of the window).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct PinPoint {
    pub x: f64,
    pub y: f64,
}

/// Size of the Settings window (logical pixels), remembered when the user resizes it.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct WinSize {
    pub w: f64,
    pub h: f64,
}

/// Allowed refresh intervals in seconds: 1 min, 5 min, 15 min, 30 min, 1 h.
pub const REFRESH_CHOICES: [u32; 5] = [60, 300, 900, 1800, 3600];

/// Below 60 s (e.g. the old ProxmoxBar default of 30) -> 30 minutes; otherwise the nearest allowed value.
pub fn snap_refresh(v: u32) -> u32 {
    if v < 60 {
        return 1800;
    }
    *REFRESH_CHOICES.iter().min_by_key(|c| c.abs_diff(v)).unwrap_or(&1800)
}

/// "Something uses too many resources for too long" warnings (read-only, see `alerts.rs`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ResourceAlerts {
    pub enabled: bool,
    pub cpu: u8,
    pub ram: u8,
    pub disk: u8,
    pub minutes: u32,
}

impl Default for ResourceAlerts {
    fn default() -> Self {
        Self { enabled: false, cpu: 90, ram: 90, disk: 90, minutes: 10 }
    }
}

impl ResourceAlerts {
    /// Percentages 50..=99, minutes one of 5, 10, 15, 30.
    pub fn clamped(&self) -> ResourceAlerts {
        let minutes = [5u32, 10, 15, 30].into_iter().min_by_key(|m| m.abs_diff(self.minutes)).unwrap_or(10);
        ResourceAlerts {
            enabled: self.enabled,
            cpu: self.cpu.clamp(50, 99),
            ram: self.ram.clamp(50, 99),
            disk: self.disk.clamp(50, 99),
            minutes,
        }
    }
}

/// Opt-in "Expert mode": power commands (start / shut down / reboot) on top of the read-only app.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ExpertConfig {
    pub enabled: bool,
    /// start / shut down / reboot / force stop of VMs and containers
    pub guest_power: bool,
    /// reboot / shut down of the Proxmox server itself
    pub node_power: bool,
    /// SMART health of the physical disks (read-only, see `disks.rs`)
    pub disk_health: bool,
}

impl Default for ExpertConfig {
    fn default() -> Self {
        Self { enabled: false, guest_power: true, node_power: false, disk_health: false }
    }
}

impl ExpertConfig {
    pub fn guest_actions(&self) -> bool {
        self.enabled && self.guest_power
    }
    pub fn node_actions(&self) -> bool {
        self.enabled && self.node_power
    }
    pub fn disk_health_active(&self) -> bool {
        self.enabled && self.disk_health
    }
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
/// Names of the tray icons that exist in `icons/tray/` (anything else falls back to rack).
pub const TRAY_ICONS: [&str; 8] = ["rack", "stack", "drive", "chip", "home", "cube", "pulse", "cloud"];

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
    pub resource_alerts: ResourceAlerts,
    #[serde(default)]
    pub expert: ExpertConfig,
    /// Size of the Settings window the user chose. Not carried over by an import.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings_size: Option<WinSize>,
    #[serde(default)]
    pub names: HashMap<String, String>,
    /// Values are Lucide icon names (kebab-case), e.g. "hard-drive".
    #[serde(default)]
    pub icons: HashMap<String, String>,
    #[serde(default = "d_scale")]
    pub text_scale: f64,
    #[serde(default = "d_true")]
    pub notifications: bool,
    /// "<serverId>/<vmid>" -> GPU reader URL.
    #[serde(default)]
    pub gpu_monitors: HashMap<String, String>,
    #[serde(default)]
    pub pinned: bool,
    /// Where the pinned panel was left (physical pixels). Not carried over by an import.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pinned_origin: Option<PinPoint>,
    /// Terminal used for SSH (id from `terminal::list_terminals`; empty = first installed).
    #[serde(default)]
    pub terminal_app: String,
    /// "rack" | "stack" | "drive" | "chip" | "home" | "cube" | "pulse" | "cloud"
    #[serde(default = "d_tray_icon")]
    pub menu_bar_icon: String,
    /// "auto" or a locale code (file name in src/locales).
    #[serde(default = "d_lang")]
    pub language: String,
    /// Owned by the backend (not the Settings window): "<serverId>|<disk serial or path>" -> last level
    /// we notified about ("ok" | "warn" | "bad" | "unknown"). Not carried over by an import.
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub disk_health_seen: HashMap<String, String>,
    /// Which temperature sensors the panel shows: serverId -> "<chip>/<label>" -> shown. Owned by the backend
    /// and the Customize window (the Settings window never changes it); it is exported and imported with the rest.
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub temp_sensors: HashMap<String, HashMap<String, bool>>,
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
            s.temp_reader_url = s.temp_reader_url.take().map(|u| u.trim().to_string()).filter(|u| !u.is_empty());
        }
    }

    /// Applies what the Settings window owns (servers, Docker readers, notifications, resource alerts, expert mode,
    /// refresh interval, terminal, language, text size, tray icon) on top of the stored config. Everything else (names, icons,
    /// overrides, GPU readers, pin state and position, Settings window size, disk health memory, chosen temperature sensors) keeps the stored value, so a Settings window
    /// that was open for a long time cannot overwrite changes made in the panel meanwhile.
    pub fn apply_settings(&self, incoming: &AppConfig) -> AppConfig {
        let mut c = self.clone();
        c.servers = incoming.servers.clone();
        c.docker_hosts = incoming.docker_hosts.clone();
        c.notifications = incoming.notifications;
        c.resource_alerts = incoming.resource_alerts.clamped();
        c.expert = incoming.expert.clone();
        c.refresh_seconds = snap_refresh(incoming.refresh_seconds);
        c.terminal_app = incoming.terminal_app.clone();
        c.language = incoming.language.clone();
        c.text_scale = incoming.text_scale.clamp(0.8, 1.8);
        c.menu_bar_icon = incoming.menu_bar_icon.clone();
        c.merge_secrets_from(self);
        // The choices of a removed server go away with it.
        c.temp_sensors.retain(|id, _| c.servers.iter().any(|s| &s.id == id));
        c
    }

    pub fn server(&self, id: &str) -> Option<&ServerConfig> {
        self.servers.iter().find(|s| s.id == id)
    }
}

impl ServerConfig {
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
    parse_config_ex(text).map(|(c, _)| c)
}

/// Like `parse_config`; the flag says that SF Symbol icon names were converted (the file should be rewritten).
pub fn parse_config_ex(text: &str) -> Result<(AppConfig, bool), String> {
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
    // Old default of 30 s becomes 30 minutes; anything else snaps to an allowed choice.
    cfg.refresh_seconds = snap_refresh(cfg.refresh_seconds);
    cfg.resource_alerts = cfg.resource_alerts.clamped();
    cfg.text_scale = cfg.text_scale.clamp(0.8, 1.8);
    if !TRAY_ICONS.contains(&cfg.menu_bar_icon.as_str()) {
        cfg.menu_bar_icon = iconmap::map_menu_icon(&cfg.menu_bar_icon).into();
    }
    for s in &mut cfg.servers {
        s.has_secret = false;
    }
    let changed = iconmap::migrate_icons(&mut cfg.icons);
    Ok((cfg, changed))
}

#[cfg(test)]
pub fn load_from(path: &Path) -> AppConfig {
    match std::fs::read_to_string(path) {
        Ok(text) => parse_config(&text).unwrap_or_default(),
        Err(_) => AppConfig::default(),
    }
}

/// Loads the config; if it still had SF Symbol icon names they are converted and the file is rewritten.
pub fn load_and_migrate(path: &Path) -> AppConfig {
    match std::fs::read_to_string(path) {
        Ok(text) => match parse_config_ex(&text) {
            Ok((cfg, changed)) => {
                if changed {
                    let _ = save_to(path, &cfg);
                }
                cfg
            }
            Err(_) => AppConfig::default(),
        },
        Err(_) => AppConfig::default(),
    }
}

/// Held while the backend reads the config, changes it and writes it back, so two background tasks
/// (disk loop, panel reads) or a Customize save cannot overwrite each other's change.
pub static CONFIG_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Serializes the whole config for a backup file, token secrets included.
pub fn export_json(cfg: &AppConfig) -> Result<String, String> {
    let mut c = cfg.clone();
    c.disk_health_seen.clear(); // disk serials stay on this computer
    for s in &mut c.servers {
        s.has_secret = false;
        if s.token_secret.as_deref().map_or(false, str::is_empty) {
            s.token_secret = None;
        }
    }
    serde_json::to_string_pretty(&c).map_err(|e| e.to_string())
}

/// Writes a file readable only by the owner (0600 on unix).
pub fn write_private_file(path: &Path, data: &[u8]) -> std::io::Result<()> {
    write_private(path, data)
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

// ---- import ------------------------------------------------------------------------------------

/// Parses a config file in either format (HomeLab Tray or the old ProxmoxBar one, detected by
/// its content: SF Symbol names are converted) for an import. The pinned position and the Settings
/// window size of another computer / app are dropped. Token secrets in the file are kept.
pub fn import_config(text: &str) -> Result<AppConfig, String> {
    let mut cfg = parse_config(text)?;
    cfg.pinned_origin = None;
    cfg.settings_size = None;
    cfg.disk_health_seen.clear();
    cfg.extra.remove("pinnedOrigin");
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
        assert_eq!(c.pinned_origin, Some(PinPoint { x: 10.0, y: 20.0 }));
    }

    #[test]
    fn import_maps_icons() {
        let c = import_config(OLD).unwrap();
        assert_eq!(c.icons.get("srv1/100").map(String::as_str), Some("house"));
        assert_eq!(c.icons.get("srv1/101").map(String::as_str), Some("hard-drive"));
        assert_eq!(c.icons.get("srv1").map(String::as_str), Some("server"));
        assert!(!c.icons.contains_key("srv1/102"), "unknown symbol -> default");
        assert!(!c.extra.contains_key("pinnedOrigin"));
        assert!(c.pinned_origin.is_none());
        assert_eq!(c.servers[0].token_secret.as_deref(), Some("s3cret"), "secrets are imported");
    }

    #[test]
    fn load_converts_sf_names_and_rewrites_file() {
        let dir = std::env::temp_dir().join(format!("homelab-tray-mig-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        std::fs::write(&path, OLD).unwrap();
        let c = load_and_migrate(&path);
        assert_eq!(c.icons.get("srv1/101").map(String::as_str), Some("hard-drive"));
        assert_eq!(c.icons.get("srv1").map(String::as_str), Some("server"));
        assert!(!c.icons.contains_key("srv1/102"));
        let on_disk = std::fs::read_to_string(&path).unwrap();
        assert!(on_disk.contains("hard-drive") && !on_disk.contains("externaldrive"), "file was rewritten");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn export_includes_secrets_and_round_trips() {
        let c = parse_config(OLD).unwrap();
        let json = export_json(&c).unwrap();
        assert!(json.contains("s3cret"));
        let back = import_config(&json).unwrap();
        assert_eq!(back.servers[0].token_secret.as_deref(), Some("s3cret"));
        assert_eq!(back.servers.len(), 2);
    }

    #[test]
    fn settings_save_keeps_panel_owned_fields() {
        let stored = parse_config(OLD).unwrap();
        let mut ui = stored.redacted();
        ui.names.clear(); // stale copy in the Settings window
        ui.pinned = false;
        ui.language = "it".into();
        let merged = stored.apply_settings(&ui);
        assert_eq!(merged.names.get("srv1/100").map(String::as_str), Some("Home"));
        assert!(merged.pinned);
        assert_eq!(merged.language, "it");
        assert_eq!(merged.servers[0].token_secret.as_deref(), Some("s3cret"));
    }

    #[test]
    fn refresh_interval_snaps_to_allowed_values() {
        for (input, want) in [(0, 1800), (30, 1800), (59, 1800), (60, 60), (100, 60), (200, 300), (300, 300), (600, 300), (601, 900),
            (900, 900), (1000, 900), (1800, 1800), (2500, 1800), (2800, 3600), (3600, 3600), (86400, 3600)] {
            assert_eq!(snap_refresh(input), want, "input {input}");
        }
        let c = parse_config(r#"{"refreshSeconds": 900}"#).unwrap();
        assert_eq!(c.refresh_seconds, 900);
        // a Settings save snaps and applies the interval
        let stored = parse_config("{}").unwrap();
        let mut ui = stored.clone();
        ui.refresh_seconds = 3500;
        assert_eq!(stored.apply_settings(&ui).refresh_seconds, 3600);
    }

    #[test]
    fn resource_alerts_defaults_clamp_and_save() {
        let c = parse_config("{}").unwrap();
        assert_eq!(c.resource_alerts, ResourceAlerts { enabled: false, cpu: 90, ram: 90, disk: 90, minutes: 10 });
        let c = parse_config(r#"{"resourceAlerts":{"enabled":true,"cpu":10,"ram":120,"minutes":7}}"#).unwrap();
        assert!(c.resource_alerts.enabled);
        assert_eq!((c.resource_alerts.cpu, c.resource_alerts.ram, c.resource_alerts.disk), (50, 99, 90));
        assert_eq!(c.resource_alerts.minutes, 5);
        let mut ui = c.clone();
        ui.resource_alerts.cpu = 75;
        assert_eq!(c.apply_settings(&ui).resource_alerts.cpu, 75);
    }

    #[test]
    fn settings_size_and_temp_reader_round_trip() {
        let mut stored = parse_config(
            r#"{"settingsSize":{"w":900.0,"h":700.0},"servers":[{"id":"a","tempReaderUrl":"http://10.0.0.2:9402/temps"}]}"#,
        )
        .unwrap();
        assert_eq!(stored.settings_size, Some(WinSize { w: 900.0, h: 700.0 }));
        assert_eq!(stored.servers[0].temp_reader_url.as_deref(), Some("http://10.0.0.2:9402/temps"));
        // the Settings window cannot overwrite the size
        let mut ui = stored.clone();
        ui.settings_size = None;
        assert_eq!(stored.apply_settings(&ui).settings_size, Some(WinSize { w: 900.0, h: 700.0 }));
        // an import drops it
        let json = export_json(&stored).unwrap();
        assert!(import_config(&json).unwrap().settings_size.is_none());
        stored.settings_size = None;
        assert!(!export_json(&stored).unwrap().contains("settingsSize"));
    }

    #[test]
    fn tray_icon_names_survive_and_unknown_falls_back() {
        for n in ["rack", "stack", "drive", "chip", "home", "cube", "pulse", "cloud"] {
            let c = parse_config(&format!(r#"{{"menuBarIcon":"{n}"}}"#)).unwrap();
            assert_eq!(c.menu_bar_icon, n);
        }
        let c = parse_config(r#"{"menuBarIcon":"banana"}"#).unwrap();
        assert_eq!(c.menu_bar_icon, "rack");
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

    #[test]
    fn expert_defaults_save_and_export() {
        let c = parse_config("{}").unwrap();
        assert_eq!(c.expert, ExpertConfig { enabled: false, guest_power: true, node_power: false, disk_health: false });
        assert!(!c.expert.guest_actions() && !c.expert.node_actions() && !c.expert.disk_health_active());
        let c = parse_config(r#"{"expert":{"enabled":true,"nodePower":true}}"#).unwrap();
        assert!(c.expert.guest_actions() && c.expert.node_actions());
        let mut ui = c.clone();
        ui.expert = ExpertConfig { enabled: true, guest_power: false, node_power: false, disk_health: true };
        let saved = c.apply_settings(&ui);
        assert!(!saved.expert.guest_actions() && !saved.expert.node_actions() && saved.expert.disk_health_active());
        let json = export_json(&saved).unwrap();
        assert!(json.contains("\"guestPower\": false"));
        assert_eq!(import_config(&json).unwrap().expert, saved.expert);
    }

    #[test]
    fn disk_health_old_config_and_seen_map_is_kept() {
        // an old config without the new fields loads, with the feature off
        let c = parse_config(r#"{"expert":{"enabled":true,"guestPower":true}}"#).unwrap();
        assert!(!c.expert.disk_health && !c.expert.disk_health_active());
        assert!(c.disk_health_seen.is_empty());
        // only active when expert mode AND the option are on
        let c = parse_config(r#"{"expert":{"enabled":false,"diskHealth":true}}"#).unwrap();
        assert!(c.expert.disk_health && !c.expert.disk_health_active());
        // the Settings window cannot overwrite the remembered levels
        let mut stored = parse_config(r#"{"diskHealthSeen":{"s1|SN1":"warn"}}"#).unwrap();
        let mut ui = stored.clone();
        ui.disk_health_seen.clear();
        ui.expert.enabled = true;
        ui.expert.disk_health = true;
        let saved = stored.apply_settings(&ui);
        assert_eq!(saved.disk_health_seen.get("s1|SN1").map(String::as_str), Some("warn"));
        assert!(saved.expert.disk_health_active());
        // written to the config file, but not exported
        assert!(serde_json::to_string(&saved).unwrap().contains("diskHealthSeen"));
        assert!(!export_json(&saved).unwrap().contains("diskHealthSeen"));
        stored.disk_health_seen.clear();
        assert!(!serde_json::to_string(&stored).unwrap().contains("diskHealthSeen"));
    }

    #[test]
    fn temp_sensors_kept_by_settings_exported_and_dropped_with_server() {
        let stored = parse_config(
            r#"{"servers":[{"id":"s1","name":"A","host":"10.0.0.1"}],"tempSensors":{"s1":{"nct6779/CPUTIN":false},"gone":{"x/y":true}}}"#,
        )
        .unwrap();
        let mut ui = stored.clone();
        ui.temp_sensors.clear(); // stale copy in the Settings window
        let saved = stored.apply_settings(&ui);
        assert_eq!(saved.temp_sensors["s1"]["nct6779/CPUTIN"], false);
        assert!(!saved.temp_sensors.contains_key("gone"), "entry of a server that no longer exists is dropped");
        // unlike diskHealthSeen it travels with an export / import
        let json = export_json(&saved).unwrap();
        assert!(json.contains("tempSensors"));
        assert_eq!(import_config(&json).unwrap().temp_sensors["s1"]["nct6779/CPUTIN"], false);
        // empty map is not written
        let empty = parse_config("{}").unwrap();
        assert!(!serde_json::to_string(&empty).unwrap().contains("tempSensors"));
    }
}
