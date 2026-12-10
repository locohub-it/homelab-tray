//! Shared application state.

use crate::refresh::{ProbeCache, Snapshot};
use std::sync::atomic::AtomicBool;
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

#[derive(Default)]
pub struct AppState {
    pub snapshot: Mutex<Snapshot>,
    pub probe_cache: Mutex<ProbeCache>,
    /// Wakes the background refresh loop.
    pub wake: Notify,
    pub pinned: AtomicBool,
    pub last_refresh: Mutex<Option<Instant>>,
    /// When the panel was last hidden because it lost focus (to ignore the tray click that caused it).
    pub last_blur_hide: Mutex<Option<Instant>>,
    /// Last known tray icon rectangle, physical pixels: x, y, width, height.
    pub tray_rect: Mutex<Option<(f64, f64, f64, f64)>>,
    pub tray_items: Mutex<Option<TrayItems>>,
    pub tray: Mutex<Option<TrayIcon>>,
}
