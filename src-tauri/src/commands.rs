//! Tauri commands called by the UI, plus the refresh loop.

use crate::arp;
use crate::config::{self, AppConfig, ServerConfig};
use crate::ctxmenu::{self, CustomizeTarget, MenuLabels};
use crate::detect::{DownEvent, EventKind};
use crate::panel;
use crate::proxmox::ProxmoxClient;
use crate::refresh::{self, Snapshot};
use crate::state::{AppState, Labels};
use crate::stats::{self, LiveData};
use crate::terminal::{self, Job, TerminalInfo};
use serde::Deserialize;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_opener::OpenerExt;

pub fn config_path(app: &AppHandle) -> PathBuf {
    app.path()
        .app_config_dir()
        .unwrap_or_else(|_| std::env::temp_dir().join("homelab-tray"))
        .join("config.json")
}

/// Loads the config; SF Symbol icon names left by an old import are converted (and the file rewritten).
pub fn load_config(app: &AppHandle) -> AppConfig {
    config::load_and_migrate(&config_path(app))
}

/// Writes the config and tells everybody. The CALLER holds `config::CONFIG_LOCK` (it is not reentrant: do not take it here).
fn store_config(app: &AppHandle, cfg: &AppConfig) -> Result<(), String> {
    config::save_to(&config_path(app), cfg)?;
    panel::apply_pin(app, cfg.pinned);
    panel::update_tray(app);
    let _ = app.emit("config-changed", ());
    request_refresh(app, true);
    app.state::<AppState>().alerts_wake.notify_one();
    app.state::<AppState>().disk_cache.wake.notify_one(); // the disk loop reads what is missing (or goes idle)
    Ok(())
}

/// Asks the background loop to refresh (not more often than every 5 s unless `force`).
pub fn request_refresh(app: &AppHandle, force: bool) {
    let st = app.state::<AppState>();
    if !force {
        if let Some(t) = *st.last_refresh.lock().unwrap() {
            if t.elapsed() < Duration::from_secs(5) {
                return;
            }
        }
    }
    st.wake.notify_one();
}

/// Title and body of the notification for an event, with the texts the UI pushed.
pub fn notif_text(l: &Labels, e: &DownEvent) -> (String, String) {
    match e.kind {
        EventKind::Stopped => (l.notif_stopped.replace("{name}", &e.name), l.notif_server.replace("{server}", &e.server)),
        EventKind::NoResponse => (
            l.notif_no_response.replace("{name}", &e.name),
            l.notif_server_error.replace("{server}", &e.server).replace("{error}", &e.detail),
        ),
        EventKind::Gone => (l.notif_no_response.replace("{name}", &e.name), l.notif_gone.clone()),
    }
}

async fn run_refresh(app: &AppHandle) {
    let st = app.state::<AppState>();
    {
        let mut s = st.snapshot.lock().unwrap();
        s.loading = true;
        let _ = app.emit("snapshot", &*s);
    }
    let cfg = load_config(app);
    let arp_table = tokio::task::spawn_blocking(arp::read_table).await.unwrap_or_default();
    let mut cache = std::mem::take(&mut *st.probe_cache.lock().unwrap());
    let sections = refresh::build_sections(&cfg, &arp_table, &mut cache).await;
    *st.probe_cache.lock().unwrap() = cache;

    // Down detection: one OS notification per transition, flags until running again.
    let (events, flagged) = {
        let mut d = st.detector.lock().unwrap();
        let ev = d.update(&sections, &cfg.names);
        // Something went down while the user is looking at the panel: no alert icon needed.
        if st.panel_visible.load(std::sync::atomic::Ordering::SeqCst) {
            d.acknowledge();
        }
        (ev, d.flagged())
    };
    if cfg.notifications && !events.is_empty() {
        let labels = st.labels.lock().unwrap().clone();
        for e in &events {
            let (title, body) = notif_text(&labels, e);
            let _ = app.notification().builder().title(title).body(body).show();
        }
    }

    let now_ms = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).ok();
    {
        let mut s = st.snapshot.lock().unwrap();
        *s = Snapshot { sections, last_update: now_ms, loading: false, flagged };
        *st.last_refresh.lock().unwrap() = Some(Instant::now());
        let _ = app.emit("snapshot", &*s);
    }
    panel::update_tray(app); // alert variant / taskbar theme
    panel::ensure_card(app); // a detached card shows up once there is data (also at start-up)
}

/// Background loop: refresh now, then every `refreshSeconds` (also while the panel is hidden) or when woken up.
pub fn spawn_refresh_loop(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        loop {
            run_refresh(&app).await;
            let secs = config::snap_refresh(load_config(&app).refresh_seconds) as u64;
            let st = app.state::<AppState>();
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(secs)) => {}
                _ = st.wake.notified() => {}
            }
        }
    });
}

// ---- config ------------------------------------------------------------------------------------

#[tauri::command]
pub fn get_config(app: AppHandle) -> AppConfig {
    load_config(&app).redacted()
}

/// Saves what the Settings window edits (see `AppConfig::apply_settings`).
#[tauri::command]
pub fn save_config(app: AppHandle, config: AppConfig) -> Result<AppConfig, String> {
    let _guard = config::lock_config();
    let previous = load_config(&app);
    let cfg = previous.apply_settings(&config);
    if cfg.servers != previous.servers || cfg.expert.disk_health_active() != previous.expert.disk_health_active() {
        app.state::<AppState>().disk_cache.clear(); // other servers / option just switched on: read again
    }
    if cfg.servers != previous.servers || cfg.docker_hosts != previous.docker_hosts {
        // Removed servers must not produce "went down" notifications.
        *app.state::<AppState>().detector.lock().unwrap() = Default::default();
    }
    store_config(&app, &cfg)?;
    Ok(cfg.redacted())
}

/// Opens the OS file picker for a configuration file; returns the path or None if cancelled.
#[tauri::command]
pub async fn pick_config_file(app: AppHandle) -> Result<Option<String>, String> {
    let handle = app.clone();
    let state = app.state::<AppState>();
    let picked = tauri::async_runtime::spawn_blocking(move || {
        handle.dialog().file().add_filter("JSON", &["json"]).blocking_pick_file()
    })
    .await
    .map_err(|e| e.to_string())?;
    let path = picked.and_then(|p| p.into_path().ok()).map(|p| p.to_string_lossy().into_owned());
    if let Some(p) = &path {
        // Only the file the user just chose may be imported (the UI cannot name any other path).
        *state.picked_config.lock().unwrap() = Some(p.clone());
    }
    Ok(path)
}

/// Replaces the whole config with a file in HomeLab Tray or ProxmoxBar format (secrets included).
#[tauri::command]
pub fn import_config_from_file(app: AppHandle, path: String) -> Result<AppConfig, String> {
    {
        // one-shot: the path must be the one `pick_config_file` just returned
        let st = app.state::<AppState>();
        let mut picked = st.picked_config.lock().unwrap();
        if picked.as_deref() != Some(path.as_str()) {
            return Err("this file was not chosen with the file picker".into());
        }
        *picked = None;
    }
    let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let cfg = config::import_config(&text)?;
    let _guard = config::lock_config();
    *app.state::<AppState>().detector.lock().unwrap() = Default::default();
    app.state::<AppState>().disk_cache.clear();
    store_config(&app, &cfg)?;
    Ok(cfg.redacted())
}

/// Save dialog, then writes the complete config WITH the token secrets (0600 on unix).
#[tauri::command]
pub async fn export_config(app: AppHandle) -> Result<Option<String>, String> {
    let cfg = load_config(&app);
    let json = config::export_json(&cfg)?;
    let handle = app.clone();
    let picked = tauri::async_runtime::spawn_blocking(move || {
        handle
            .dialog()
            .file()
            .set_file_name("homelab-tray-config.json")
            .add_filter("JSON", &["json"])
            .blocking_save_file()
    })
    .await
    .map_err(|e| e.to_string())?;
    let Some(path) = picked.and_then(|p| p.into_path().ok()) else { return Ok(None) };
    config::write_private_file(&path, json.as_bytes()).map_err(|e| e.to_string())?;
    Ok(Some(path.to_string_lossy().into_owned()))
}

#[tauri::command]
pub fn set_pinned(app: AppHandle, pinned: bool) -> Result<(), String> {
    {
        let _guard = config::lock_config();
        let mut cfg = load_config(&app);
        cfg.pinned = pinned;
        config::save_to(&config_path(&app), &cfg)?;
    }
    panel::apply_pin(&app, pinned);
    let _ = app.emit("config-changed", ());
    Ok(())
}

// ---- customize ---------------------------------------------------------------------------------

#[tauri::command]
pub fn get_customize_target(state: State<'_, AppState>) -> Option<CustomizeTarget> {
    state.customize_target.lock().unwrap().clone()
}

/// Empty strings remove the entry. `url` / `ip` / `gpu` are only sent for guests, `temp_sensors` only for servers.
#[tauri::command]
pub fn save_customization(
    app: AppHandle,
    key: String,
    name: String,
    icon: String,
    url: Option<String>,
    ip: Option<String>,
    gpu: Option<String>,
    temp_sensors: Option<HashMap<String, bool>>,
) -> Result<(), String> {
    let _guard = config::lock_config();
    let mut cfg = load_config(&app);
    let is_server = cfg.server(&key).is_some();
    apply_customization(&mut cfg, &key, &name, &icon, url.as_deref(), ip.as_deref(), gpu.as_deref())?;
    if is_server {
        apply_temp_sensors(&mut cfg, &key, temp_sensors);
    }
    config::save_to(&config_path(&app), &cfg)?;
    let _ = app.emit("config-changed", ());
    request_refresh(&app, true);
    Ok(())
}

fn set_or_remove(map: &mut HashMap<String, String>, key: &str, value: &str) {
    let v = value.trim();
    if v.is_empty() {
        map.remove(key);
    } else {
        map.insert(key.to_string(), v.to_string());
    }
}

fn check_http(label: &str, v: &str) -> Result<(), String> {
    let v = v.trim();
    if v.is_empty() {
        return Ok(());
    }
    let u = reqwest::Url::parse(v).map_err(|e| format!("{label}: {e}"))?;
    if u.scheme() == "http" || u.scheme() == "https" { Ok(()) } else { Err(format!("{label}: only http(s)")) }
}

/// Server only: `Some(map)` replaces the chosen temperature sensors (an empty map clears them, the defaults are
/// worked out again at the next read); `None` leaves them alone.
pub fn apply_temp_sensors(cfg: &mut AppConfig, server_id: &str, choices: Option<HashMap<String, bool>>) {
    match choices {
        Some(m) => {
            // same limits as the reader answers: keys up to 120 characters, at most 256 choices
            let m: HashMap<String, bool> = m
                .into_iter()
                .filter(|(k, _)| k.chars().count() <= stats::MAX_SENSOR_KEY)
                .take(stats::MAX_SENSOR_CHOICES)
                .collect();
            if m.is_empty() {
                cfg.temp_sensors.remove(server_id);
            } else {
                cfg.temp_sensors.insert(server_id.to_string(), m);
            }
        }
        None => {}
    }
}

pub fn apply_customization(
    cfg: &mut AppConfig,
    key: &str,
    name: &str,
    icon: &str,
    url: Option<&str>,
    ip: Option<&str>,
    gpu: Option<&str>,
) -> Result<(), String> {
    for (l, v) in [("URL", url), ("GPU", gpu)] {
        if let Some(v) = v {
            check_http(l, v)?;
        }
    }
    set_or_remove(&mut cfg.names, key, name);
    set_or_remove(&mut cfg.icons, key, icon);
    if let Some(u) = url {
        set_or_remove(&mut cfg.url_overrides, key, u);
    }
    if let Some(i) = ip {
        set_or_remove(&mut cfg.ip_overrides, key, i);
    }
    if let Some(g) = gpu {
        set_or_remove(&mut cfg.gpu_monitors, key, g);
    }
    Ok(())
}

// ---- data --------------------------------------------------------------------------------------

#[tauri::command]
pub fn get_snapshot(state: State<'_, AppState>) -> Snapshot {
    state.snapshot.lock().unwrap().clone()
}

#[tauri::command]
pub fn refresh_now(app: AppHandle) {
    // The Refresh button also reads the disks again (the panel asks for them on its next tick).
    app.state::<AppState>().disk_cache.clear();
    request_refresh(&app, true);
}

/// Live stats of the expanded rows (ids: "srv:<serverId>" or "<serverId>/<vmid>").
#[tauri::command]
pub async fn get_live(app: AppHandle, ids: Vec<String>) -> HashMap<String, LiveData> {
    let cfg = load_config(&app);
    let snap = app.state::<AppState>().snapshot.lock().unwrap().clone();
    let st = app.state::<AppState>();
    stats::fetch_live(&app, &cfg, &snap, ids, &st.disk_cache).await
}

/// Every sensor of the server's temperature reader with the stored choice, for the Customize window.
#[tauri::command]
pub async fn get_temp_sensors(app: AppHandle, server_id: String) -> Result<Vec<stats::TempChoice>, String> {
    stats::list_sensors(&app, &server_id).await
}

/// Size of one Docker container and the disk of its guest. Asked once when a container row is opened
/// (not part of `get_live`, which polls every 3 s). `id` = "c:<guestId>|<dockerHost>/<containerName>".
#[tauri::command]
pub async fn get_container_disk(app: AppHandle, id: String) -> stats::ContainerDisk {
    let cfg = load_config(&app);
    let snap = app.state::<AppState>().snapshot.lock().unwrap().clone();
    stats::fetch_container_disk(&cfg, &snap, &id).await
}

/// Connects once and returns the SHA-256 fingerprint of the server certificate (trust on first use:
/// the UI shows it and the user confirms).
#[tauri::command]
pub async fn fetch_fingerprint(host: String) -> Result<String, String> {
    let server = ServerConfig { host, ..Default::default() };
    let client = ProxmoxClient::new(&server, None, false).map_err(|e| e.code())?;
    let _ = client.raw_get("/version", false).await;
    client.seen_fingerprint().ok_or_else(|| "unreachable".to_string())
}

/// Secret used by "Test connection": the one typed in the form, otherwise the stored one, but the stored one only
/// if host AND fingerprint are still the stored ones (a changed address must not receive the saved secret).
pub fn secret_for_test(server: &ServerConfig, previous: &AppConfig) -> Option<String> {
    server.token_secret.clone().filter(|s| !s.is_empty()).or_else(|| {
        let p = previous.server(&server.id)?;
        let same = config::same_host(&p.host, &server.host)
            && crate::tls::fingerprints_match(&p.fingerprint, &server.fingerprint);
        if same { p.token_secret.clone().filter(|s| !s.is_empty()) } else { None }
    })
}

/// Returns the number of visible nodes, or an error code.
#[tauri::command]
pub async fn test_connection(app: AppHandle, server: ServerConfig) -> Result<usize, String> {
    let previous = load_config(&app);
    let secret = secret_for_test(&server, &previous);
    let client = ProxmoxClient::new(&server, secret, true).map_err(|e| e.code())?;
    client.check().await.map_err(|e| e.code())
}

/// Expert mode: may this token start / stop guests and reboot / shut down the node? (read-only check)
#[tauri::command]
pub async fn check_power_permissions(app: AppHandle, server_id: String) -> Result<crate::power::PowerPerms, String> {
    crate::power::check_permissions(&app, &server_id).await
}

// ---- SSH / terminals ---------------------------------------------------------------------------

/// Installed terminals of this OS.
#[tauri::command]
pub fn list_terminals() -> Vec<TerminalInfo> {
    terminal::list_terminals()
}

/// Opens a terminal that creates ~/.ssh/id_ed25519 if needed and copies it to user@host
/// (the user types the password once).
#[tauri::command]
pub fn setup_ssh_key(app: AppHandle, host: String, user: Option<String>) -> Result<(), String> {
    let user = user.map(|u| u.trim().to_string()).filter(|u| !u.is_empty()).unwrap_or_else(|| "root".into());
    let cfg = load_config(&app);
    terminal::run(&cfg.terminal_app, &Job::KeySetup { user, host })
}

// ---- windows / system --------------------------------------------------------------------------

#[tauri::command]
pub fn open_url(app: AppHandle, url: String) -> Result<(), String> {
    open_http(&app, &url)
}

/// The one way the app opens a link in the browser: only http:// and https:// (a URL can come from an imported file).
pub fn open_http(app: &AppHandle, url: &str) -> Result<(), String> {
    if !crate::http::is_http_url(url) {
        return Err("only http(s) URLs can be opened".into());
    }
    app.opener().open_url(url.trim(), None::<&str>).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn open_config_file(app: AppHandle) -> Result<(), String> {
    let path = config_path(&app);
    if !path.exists() {
        let _guard = config::lock_config();
        if !path.exists() {
            config::save_to(&path, &load_config(&app))?;
        }
    }
    app.opener().open_path(path.to_string_lossy(), None::<&str>).map_err(|e| e.to_string())
}

// async on purpose: a sync command runs on the main thread, and building a
// webview window there deadlocks on Windows (WebView2) -> blank, frozen window.
#[tauri::command]
pub async fn open_settings(app: AppHandle) {
    panel::open_settings(&app);
}

#[tauri::command]
pub fn hide_panel(app: AppHandle) {
    panel::hide_panel(&app);
}

/// "Back to the panel" button of the detached card.
#[tauri::command]
pub fn reattach_card(app: AppHandle) {
    panel::reattach_card(&app);
}

#[derive(serde::Serialize)]
pub struct PanelState {
    /// the window shows the detached card
    pub card: bool,
    /// something is on screen (full panel or card): the UI may poll
    pub visible: bool,
}

/// Read by the UI at start-up (it may have missed the first `panel-mode` / `panel-visible` events).
#[tauri::command]
pub fn get_panel_state(state: State<'_, AppState>) -> PanelState {
    let card = state.card_mode.load(Ordering::SeqCst);
    PanelState { card, visible: card || state.panel_visible.load(Ordering::SeqCst) }
}

#[tauri::command]
pub fn quit_app(app: AppHandle) {
    app.exit(0);
}

/// Native context menu for a row (the UI sends the translated labels).
#[tauri::command]
pub fn show_context_menu(app: AppHandle, kind: String, id: String, parent: Option<String>, labels: MenuLabels) -> Result<(), String> {
    ctxmenu::show(&app, &kind, &id, parent.as_deref(), &labels)
}

/// Resizes the panel to fit its content (height capped at 80% of the monitor).
#[tauri::command]
pub fn resize_panel(app: AppHandle, width: f64, height: f64) {
    let Some(w) = app.get_webview_window(panel::PANEL) else { return };
    let scale = w.scale_factor().unwrap_or(1.0);
    let max_h = w
        .current_monitor()
        .ok()
        .flatten()
        .map(|m| m.size().height as f64 / scale * 0.8)
        .unwrap_or(900.0);
    let h = height.clamp(80.0, max_h.max(120.0));
    let _ = w.set_size(tauri::LogicalSize::new(width, h));
    let st = app.state::<AppState>();
    // Not for the card: it stays where the user put it.
    if w.is_visible().unwrap_or(false) && !st.pinned.load(Ordering::SeqCst) && !st.card_mode.load(Ordering::SeqCst) {
        panel::position_panel(&app, &w);
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackendLabels {
    pub show: String,
    pub refresh: String,
    pub settings: String,
    pub quit: String,
    pub notif_stopped: String,
    pub notif_no_response: String,
    pub notif_server: String,
    pub notif_server_error: String,
    pub notif_gone: String,
    pub error_title: String,
    pub notif_resource_title: String,
    pub notif_resource_body: String,
    pub metric_cpu: String,
    pub metric_ram: String,
    pub metric_disk: String,
    pub notif_disk_warn: String,
    pub notif_disk_bad: String,
    pub notif_disk_body: String,
    pub disk_reasons: HashMap<String, String>,
}

/// The UI owns the translations: it pushes the tray menu and notification texts here.
#[tauri::command]
pub fn set_labels(state: State<'_, AppState>, labels: BackendLabels) {
    if let Some(items) = state.tray_items.lock().unwrap().as_ref() {
        let _ = items.show.set_text(labels.show);
        let _ = items.refresh.set_text(labels.refresh);
        let _ = items.settings.set_text(labels.settings);
        let _ = items.quit.set_text(labels.quit);
    }
    *state.labels.lock().unwrap() = Labels {
        notif_stopped: labels.notif_stopped,
        notif_no_response: labels.notif_no_response,
        notif_server: labels.notif_server,
        notif_server_error: labels.notif_server_error,
        notif_gone: labels.notif_gone,
        error_title: labels.error_title,
        notif_resource_title: labels.notif_resource_title,
        notif_resource_body: labels.notif_resource_body,
        metric_cpu: labels.metric_cpu,
        metric_ram: labels.metric_ram,
        metric_disk: labels.metric_disk,
        notif_disk_warn: labels.notif_disk_warn,
        notif_disk_bad: labels.notif_disk_bad,
        notif_disk_body: labels.notif_disk_body,
        disk_reasons: labels.disk_reasons,
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(kind: EventKind) -> DownEvent {
        DownEvent { key: "k".into(), kind, name: "Web".into(), server: "Srv".into(), detail: "connection refused".into() }
    }

    #[test]
    fn notification_texts() {
        let l = Labels::default();
        assert_eq!(notif_text(&l, &ev(EventKind::Stopped)), ("Web stopped".into(), "Server: Srv".into()));
        assert_eq!(
            notif_text(&l, &ev(EventKind::NoResponse)),
            ("Web is not responding".into(), "Server: Srv — connection refused".into())
        );
    }

    #[test]
    fn customization_sets_and_resets() {
        let mut cfg = AppConfig::default();
        apply_customization(&mut cfg, "s/1", " Home ", "house", Some("http://10.0.0.5:8123"), Some("10.0.0.5"), Some("http://10.0.0.5:9401/gpu")).unwrap();
        assert_eq!(cfg.names["s/1"], "Home");
        assert_eq!(cfg.icons["s/1"], "house");
        assert_eq!(cfg.url_overrides["s/1"], "http://10.0.0.5:8123");
        assert_eq!(cfg.ip_overrides["s/1"], "10.0.0.5");
        assert_eq!(cfg.gpu_monitors["s/1"], "http://10.0.0.5:9401/gpu");
        apply_customization(&mut cfg, "s/1", "", "", Some(""), Some(""), Some("")).unwrap();
        assert!(cfg.names.is_empty() && cfg.icons.is_empty() && cfg.url_overrides.is_empty());
        assert!(cfg.ip_overrides.is_empty() && cfg.gpu_monitors.is_empty());
        assert!(apply_customization(&mut cfg, "s/1", "", "", Some("ftp://x"), None, None).is_err());
        // a server / container customization leaves the guest-only maps alone
        cfg.url_overrides.insert("x".into(), "http://a".into());
        apply_customization(&mut cfg, "x", "N", "", None, None, None).unwrap();
        assert_eq!(cfg.url_overrides["x"], "http://a");
    }

    #[test]
    fn test_connection_secret_only_for_the_same_server() {
        let stored = config::parse_config(
            r#"{"servers":[{"id":"a","host":"10.0.0.1:8006","fingerprint":"AA:BB:CC","tokenId":"t@pve!x","tokenSecret":"s3cret"}]}"#,
        )
        .unwrap();
        let req = |host: &str, fp: &str, secret: Option<&str>| ServerConfig {
            id: "a".into(),
            host: host.into(),
            fingerprint: fp.into(),
            token_secret: secret.map(String::from),
            ..Default::default()
        };
        // unchanged host and fingerprint (fingerprint format does not matter): stored secret
        assert_eq!(secret_for_test(&req("10.0.0.1:8006", "aa:bb:cc", None), &stored).as_deref(), Some("s3cret"));
        assert_eq!(secret_for_test(&req("10.0.0.1:8006", "AABBCC", Some("")), &stored).as_deref(), Some("s3cret"));
        // another host or another fingerprint: nothing is sent
        assert_eq!(secret_for_test(&req("10.9.9.9:8006", "AA:BB:CC", None), &stored), None);
        assert_eq!(secret_for_test(&req("10.0.0.1:8006", "11:22:33", None), &stored), None);
        // a typed secret always wins; an unknown id has no stored secret
        assert_eq!(secret_for_test(&req("10.9.9.9", "", Some("typed")), &stored).as_deref(), Some("typed"));
        let mut other = req("10.0.0.1:8006", "AA:BB:CC", None);
        other.id = "zzz".into();
        assert_eq!(secret_for_test(&other, &stored), None);
    }

    #[test]
    fn temp_sensor_choices_are_capped() {
        let mut cfg = AppConfig::default();
        let mut m: HashMap<String, bool> = (0..400).map(|i| (format!("chip/s{i}"), true)).collect();
        m.insert("x".repeat(121), true);
        apply_temp_sensors(&mut cfg, "s1", Some(m));
        assert_eq!(cfg.temp_sensors["s1"].len(), stats::MAX_SENSOR_CHOICES);
        assert!(cfg.temp_sensors["s1"].keys().all(|k| k.len() <= stats::MAX_SENSOR_KEY));
        // only too-long keys: nothing is stored
        apply_temp_sensors(&mut cfg, "s2", Some([("y".repeat(200), true)].into()));
        assert!(!cfg.temp_sensors.contains_key("s2"));
    }

    #[test]
    fn temp_sensor_choices_save_and_reset() {
        let mut cfg = AppConfig::default();
        let m: HashMap<String, bool> = [("nct6779/CPUTIN".to_string(), true), ("nct6779/AUXTIN".to_string(), false)].into();
        apply_temp_sensors(&mut cfg, "s1", Some(m.clone()));
        apply_temp_sensors(&mut cfg, "s2", Some([("a/b".to_string(), true)].into()));
        assert_eq!(cfg.temp_sensors["s1"], m);
        // None = not sent: untouched; the plain customization does not touch them either
        apply_temp_sensors(&mut cfg, "s1", None);
        apply_customization(&mut cfg, "s1", "N", "", None, None, None).unwrap();
        assert_eq!(cfg.temp_sensors["s1"], m);
        // Reset sends an empty map: only this server is cleared
        apply_temp_sensors(&mut cfg, "s1", Some(HashMap::new()));
        assert!(!cfg.temp_sensors.contains_key("s1"));
        assert!(cfg.temp_sensors.contains_key("s2"));
    }
}
