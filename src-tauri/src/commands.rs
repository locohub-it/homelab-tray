//! Tauri commands called by the UI, plus the refresh loop.

use crate::arp;
use crate::config::{self, AppConfig, ServerConfig};
use crate::panel;
use crate::proxmox::ProxmoxClient;
use crate::refresh::{self, Snapshot};
use crate::state::AppState;
use serde::Deserialize;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_opener::OpenerExt;

pub fn config_path(app: &AppHandle) -> PathBuf {
    app.path()
        .app_config_dir()
        .unwrap_or_else(|_| std::env::temp_dir().join("homelab-tray"))
        .join("config.json")
}

pub fn load_config(app: &AppHandle) -> AppConfig {
    config::load_from(&config_path(app))
}

fn store_config(app: &AppHandle, cfg: &AppConfig) -> Result<(), String> {
    config::save_to(&config_path(app), cfg)?;
    app.state::<AppState>().pinned.store(cfg.pinned, Ordering::SeqCst);
    panel::set_tray_icon(app, &cfg.menu_bar_icon);
    let _ = app.emit("config-changed", ());
    request_refresh(app, true);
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
    let now_ms = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).ok();
    let mut s = st.snapshot.lock().unwrap();
    *s = Snapshot { sections, last_update: now_ms, loading: false };
    *st.last_refresh.lock().unwrap() = Some(Instant::now());
    let _ = app.emit("snapshot", &*s);
}

/// Background loop: refresh now, then every `refreshSeconds` or when woken up.
pub fn spawn_refresh_loop(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        loop {
            run_refresh(&app).await;
            let secs = load_config(&app).refresh_seconds.max(60) as u64;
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

#[tauri::command]
pub fn save_config(app: AppHandle, config: AppConfig) -> Result<AppConfig, String> {
    let previous = load_config(&app);
    let mut cfg = config;
    cfg.merge_secrets_from(&previous);
    // Keys the UI does not know (e.g. pinnedOrigin) survive a save.
    for (k, v) in previous.extra {
        cfg.extra.entry(k).or_insert(v);
    }
    store_config(&app, &cfg)?;
    Ok(cfg.redacted())
}

#[tauri::command]
pub fn import_config_from_file(app: AppHandle, path: String) -> Result<AppConfig, String> {
    let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let cfg = config::import_proxmoxbar(&text)?;
    store_config(&app, &cfg)?;
    Ok(cfg.redacted())
}

/// Path of the ProxmoxBar config if this is macOS and the file exists.
#[tauri::command]
pub fn proxmoxbar_config_path() -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        let home = std::env::var("HOME").ok()?;
        let p = PathBuf::from(home).join("Library/Application Support/ProxmoxBar/config.json");
        return p.is_file().then(|| p.to_string_lossy().into_owned());
    }
    #[cfg(not(target_os = "macos"))]
    None
}

#[tauri::command]
pub fn set_pinned(app: AppHandle, pinned: bool) -> Result<(), String> {
    let mut cfg = load_config(&app);
    cfg.pinned = pinned;
    config::save_to(&config_path(&app), &cfg)?;
    app.state::<AppState>().pinned.store(pinned, Ordering::SeqCst);
    let _ = app.emit("config-changed", ());
    Ok(())
}

// ---- data --------------------------------------------------------------------------------------

#[tauri::command]
pub fn get_snapshot(state: State<'_, AppState>) -> Snapshot {
    state.snapshot.lock().unwrap().clone()
}

#[tauri::command]
pub fn refresh_now(app: AppHandle) {
    request_refresh(&app, true);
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

/// Returns the number of visible nodes, or an error code.
#[tauri::command]
pub async fn test_connection(app: AppHandle, server: ServerConfig) -> Result<usize, String> {
    let previous = load_config(&app);
    let secret = server
        .token_secret
        .clone()
        .filter(|s| !s.is_empty())
        .or_else(|| previous.server(&server.id).and_then(|p| p.token_secret.clone()));
    let client = ProxmoxClient::new(&server, secret, true).map_err(|e| e.code())?;
    client.check().await.map_err(|e| e.code())
}

// ---- windows / system --------------------------------------------------------------------------

#[tauri::command]
pub fn open_url(app: AppHandle, url: String) -> Result<(), String> {
    let parsed = reqwest::Url::parse(&url).map_err(|e| e.to_string())?;
    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        return Err("only http(s) URLs can be opened".into());
    }
    app.opener().open_url(url, None::<&str>).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn open_config_file(app: AppHandle) -> Result<(), String> {
    let path = config_path(&app);
    if !path.exists() {
        config::save_to(&path, &load_config(&app))?;
    }
    app.opener().open_path(path.to_string_lossy(), None::<&str>).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn open_settings(app: AppHandle) {
    panel::open_settings(&app);
}

#[tauri::command]
pub fn hide_panel(app: AppHandle) {
    panel::hide_panel(&app);
}

#[tauri::command]
pub fn quit_app(app: AppHandle) {
    app.exit(0);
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
    if w.is_visible().unwrap_or(false) && !app.state::<AppState>().pinned.load(Ordering::SeqCst) {
        panel::position_panel(&app, &w);
    }
}

#[derive(Deserialize)]
pub struct TrayLabels {
    pub show: String,
    pub refresh: String,
    pub settings: String,
    pub quit: String,
}

/// The UI owns the translations: it pushes the tray menu texts here.
#[tauri::command]
pub fn set_tray_labels(state: State<'_, AppState>, labels: TrayLabels) {
    if let Some(items) = state.tray_items.lock().unwrap().as_ref() {
        let _ = items.show.set_text(labels.show);
        let _ = items.refresh.set_text(labels.refresh);
        let _ = items.settings.set_text(labels.settings);
        let _ = items.quit.set_text(labels.quit);
    }
}
