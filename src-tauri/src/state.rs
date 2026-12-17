//! Shared application state.

use crate::ctxmenu::{CtxAction, CustomizeTarget};
use crate::detect::Detector;
use crate::refresh::{ProbeCache, Snapshot};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::sync::Mutex;
use std::time::Instant;
use tauri::menu::MenuItem;
use tauri::tray::TrayIcon;
use tauri::Wry;
use tokio::sync::Notify;

pub struct TrayItems {
    pub show: MenuItem<Wry>,
    pub refresh: MenuItem<Wry>,
    pub settings: MenuItem<Wry>,
    pub quit: MenuItem<Wry>,
}

/// Texts the backend needs but only the UI can translate (pushed by the panel window).
#[derive(Debug, Clone)]
pub struct Labels {
    /// "{name} stopped"
    pub notif_stopped: String,
    /// "{name} is not responding"
    pub notif_no_response: String,
    /// "Server: {server}"
    pub notif_server: String,
    /// "Server: {server} — {error}"
    pub notif_server_error: String,
    pub notif_gone: String,
    /// title of error notifications ("SSH")
    pub error_title: String,
    /// "{name}: {metric} at {value}%"
    pub notif_resource_title: String,
    /// "Server: {server} · above {limit}% for {minutes} min"
    pub notif_resource_body: String,
    pub metric_cpu: String,
    pub metric_ram: String,
    pub metric_disk: String,
    /// "{server}: check a disk"
    pub notif_disk_warn: String,
    /// "{server}: disk failing"
    pub notif_disk_bad: String,
    /// "{label}: {reasons}"
    pub notif_disk_body: String,
    /// reason code -> text with "{n}" ("pending" -> "{n} pending sectors")
    pub disk_reasons: HashMap<String, String>,
}

impl Default for Labels {
    fn default() -> Self {
        Self {
            notif_stopped: "{name} stopped".into(),
            notif_no_response: "{name} is not responding".into(),
            notif_server: "Server: {server}".into(),
            notif_server_error: "Server: {server} — {error}".into(),
            notif_gone: "No longer in the list".into(),
            error_title: "HomeLab Tray".into(),
            notif_resource_title: "{name}: {metric} at {value}%".into(),
            notif_resource_body: "Server: {server} · above {limit}% for {minutes} min".into(),
            metric_cpu: "CPU".into(),
            metric_ram: "RAM".into(),
            metric_disk: "Disk".into(),
            notif_disk_warn: "{server}: check a disk".into(),
            notif_disk_bad: "{server}: disk failing".into(),
            notif_disk_body: "{label}: {reasons}".into(),
            disk_reasons: HashMap::new(),
        }
    }
}

#[derive(Default)]
pub struct AppState {
    pub snapshot: Mutex<Snapshot>,
    pub probe_cache: Mutex<ProbeCache>,
    /// Wakes the background refresh loop.
    pub wake: Notify,
    /// Disk health readings per server (SMART, read at most every 6 hours) and the doorbell of its loop.
    pub disk_cache: crate::disks::DiskCache,
    /// Wakes the resource alerts loop (settings saved).
    pub alerts_wake: Notify,
    /// Generation counter for the debounced "save Settings window size".
    pub settings_size_gen: AtomicU64,
    pub pinned: AtomicBool,
    /// The full panel is shown (not the detached card, not hidden).
    pub panel_visible: AtomicBool,
    /// The window currently shows the detached card.
    pub card_mode: AtomicBool,
    pub last_refresh: Mutex<Option<Instant>>,
    /// When the panel was last hidden because it lost focus (to ignore the tray click that caused it).
    pub last_blur_hide: Mutex<Option<Instant>>,
    /// Last known tray icon rectangle, physical pixels: x, y, width, height.
    pub tray_rect: Mutex<Option<(f64, f64, f64, f64)>>,
    pub tray_items: Mutex<Option<TrayItems>>,
    pub tray: Mutex<Option<TrayIcon>>,
    /// (glyph name, alert, light taskbar) of the icon currently shown.
    pub tray_shown: Mutex<Option<(String, bool, bool)>>,
    pub detector: Mutex<Detector>,
    pub labels: Mutex<Labels>,
    /// Menu item id -> action of the context menu currently shown.
    pub ctx_actions: Mutex<HashMap<String, CtxAction>>,
    /// Expert mode texts sent with the context menu that is currently shown.
    pub ctx_power_texts: Mutex<HashMap<String, String>>,
    /// While a native context menu is open the panel must not hide when it loses focus.
    pub ctx_until: Mutex<Option<Instant>>,
    /// Path returned by the last file picker for "Import"; `import_config_from_file` accepts only this one.
    pub picked_config: Mutex<Option<String>>,
    pub customize_target: Mutex<Option<CustomizeTarget>>,
    /// Moves caused by the app itself (not by the user dragging) are not saved as the pinned / card position.
    pub programmatic_move: Mutex<Option<Instant>>,
    /// Generation counter for the debounced "save pinned / card position".
    pub origin_gen: AtomicU64,
}
