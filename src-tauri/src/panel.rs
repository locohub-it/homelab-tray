//! Tray icon, panel window (borderless, under the tray icon) and settings window.

use crate::commands::{load_config, request_refresh};
use crate::config::{self, AppConfig, PinPoint};
use crate::ctxmenu::CustomizeTarget;
use crate::state::{AppState, TrayItems};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
    WindowEvent,
};

pub const PANEL: &str = "panel";
pub const SETTINGS: &str = "settings";
pub const CUSTOMIZE: &str = "customize";
pub const PANEL_BASE_WIDTH: f64 = 340.0;
const SETTINGS_DEFAULT: (f64, f64) = (780.0, 640.0);
const SETTINGS_MIN: (f64, f64) = (640.0, 520.0);

pub fn create_panel(app: &AppHandle, scale: f64) -> tauri::Result<()> {
    let win = WebviewWindowBuilder::new(app, PANEL, WebviewUrl::App("index.html".into()))
        .title("HomeLab Tray")
        .inner_size(PANEL_BASE_WIDTH * scale, 320.0)
        .decorations(false)
        .resizable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .visible(false)
        .focused(false)
        .transparent(true)
        .shadow(cfg!(target_os = "macos"))
        .visible_on_all_workspaces(true)
        .build()?;
    let handle = app.clone();
    win.on_window_event(move |e| match e {
        WindowEvent::Focused(false) => hide_on_blur(&handle),
        WindowEvent::Moved(_) => on_moved(&handle),
        _ => {}
    });
    Ok(())
}

fn hide_on_blur(app: &AppHandle) {
    let st = app.state::<AppState>();
    if st.pinned.load(Ordering::SeqCst) {
        return;
    }
    // The detached card (or nothing) is shown: only the full panel hides on blur.
    if !st.panel_visible.load(Ordering::SeqCst) {
        return;
    }
    // A native context menu of the panel is open: losing focus is expected.
    if st.ctx_until.lock().unwrap().map_or(false, |t| t > Instant::now()) {
        return;
    }
    if let Some(w) = app.get_webview_window(PANEL) {
        if w.is_visible().unwrap_or(false) {
            *st.last_blur_hide.lock().unwrap() = Some(Instant::now());
            hide_panel(app);
        }
    }
}

/// Is a card detached? (the window rests as that card instead of disappearing)
pub fn rests_as_card(cfg: &AppConfig) -> bool {
    cfg.detached.as_deref().map_or(false, |d| !d.trim().is_empty())
}

/// Closes the full panel. With a detached card the same window goes back to the card; otherwise it hides
/// and the UI stops the live polling.
pub fn hide_panel(app: &AppHandle) {
    let st = app.state::<AppState>();
    if !st.panel_visible.load(Ordering::SeqCst) && st.card_mode.load(Ordering::SeqCst) {
        return; // only the card is there
    }
    // Like ProxmoxBar: closing the panel after seeing it clears the red dots.
    if st.panel_visible.load(Ordering::SeqCst) {
        st.detector.lock().unwrap().clear_flags();
        st.snapshot.lock().unwrap().flagged.clear();
    }
    st.panel_visible.store(false, Ordering::SeqCst);
    if rests_as_card(&load_config(app)) {
        show_card(app);
        return;
    }
    if let Some(w) = app.get_webview_window(PANEL) {
        let _ = w.hide();
    }
    let _ = app.emit("panel-visible", false);
}

pub fn hide_unless_pinned(app: &AppHandle) {
    let st = app.state::<AppState>();
    if !st.pinned.load(Ordering::SeqCst) && st.panel_visible.load(Ordering::SeqCst) {
        hide_panel(app);
    }
}

pub fn toggle_panel(app: &AppHandle) {
    let st = app.state::<AppState>();
    if st.panel_visible.load(Ordering::SeqCst) {
        hide_panel(app);
        return;
    }
    let recent = st.last_blur_hide.lock().unwrap().map_or(false, |t| t.elapsed() < Duration::from_millis(300));
    if !recent {
        show_panel(app);
    }
}

/// Shows the full panel (in the same window, over the card if there is one).
pub fn show_panel(app: &AppHandle) {
    let Some(w) = app.get_webview_window(PANEL) else { return };
    let st = app.state::<AppState>();
    set_card_mode(app, false);
    let mut placed = false;
    if st.pinned.load(Ordering::SeqCst) {
        if let Some(o) = load_config(app).pinned_origin {
            placed = move_to_origin(app, &w, o);
        }
    }
    if !placed {
        position_panel(app, &w);
    }
    let _ = w.show();
    let _ = w.set_focus();
    st.panel_visible.store(true, Ordering::SeqCst);
    st.detector.lock().unwrap().acknowledge();
    update_tray(app);
    let _ = app.emit("panel-shown", ());
    let _ = app.emit("panel-visible", true);
    request_refresh(app, false);
}

/// The window becomes the small card of the detached machine: always on top, no focus, at its own position.
/// It counts as visible for the UI (live polling runs for that one machine).
fn show_card(app: &AppHandle) {
    let Some(w) = app.get_webview_window(PANEL) else { return };
    let was_visible = w.is_visible().unwrap_or(false);
    set_card_mode(app, true);
    let _ = w.set_always_on_top(true);
    let placed = load_config(app).detached_origin.map_or(false, |o| move_to_origin(app, &w, o));
    if !placed && !was_visible {
        position_panel(app, &w);
    }
    let _ = w.show();
    let _ = app.emit("panel-visible", true);
}

/// Shows the card at startup / after the config says so, unless something is already on screen.
pub fn ensure_card(app: &AppHandle) {
    let st = app.state::<AppState>();
    if st.card_mode.load(Ordering::SeqCst) || st.panel_visible.load(Ordering::SeqCst) {
        return;
    }
    if rests_as_card(&load_config(app)) {
        show_card(app);
    }
}

fn set_card_mode(app: &AppHandle, card: bool) {
    app.state::<AppState>().card_mode.store(card, Ordering::SeqCst);
    let _ = app.emit("panel-mode", card);
}

/// "Detach card": remember the machine, keep the card where it already was (first time: where the panel is),
/// and turn the panel window into the card.
pub fn detach_card(app: &AppHandle, id: String) {
    let here = app.get_webview_window(PANEL).and_then(|w| w.outer_position().ok());
    {
        let _guard = config::lock_config();
        let mut cfg = load_config(app);
        cfg.detached = Some(id);
        if cfg.detached_origin.is_none() {
            cfg.detached_origin = here.map(|p| PinPoint { x: p.x as f64, y: p.y as f64 });
        }
        let _ = config::save_to(&crate::commands::config_path(app), &cfg);
    }
    let _ = app.emit("config-changed", ());
    hide_panel(app); // the full panel closes -> the card appears
}

/// "Back to the panel": forget the card and show the full panel.
pub fn reattach_card(app: &AppHandle) {
    {
        let _guard = config::lock_config();
        let mut cfg = load_config(app);
        cfg.detached = None;
        let _ = config::save_to(&crate::commands::config_path(app), &cfg);
    }
    let _ = app.emit("config-changed", ());
    show_panel(app);
}

fn mark_programmatic(app: &AppHandle) {
    *app.state::<AppState>().programmatic_move.lock().unwrap() = Some(Instant::now());
}

/// Moves the window to a remembered position (pinned panel or card) if that is still on a monitor.
fn move_to_origin(app: &AppHandle, w: &WebviewWindow, o: PinPoint) -> bool {
    let mons = w.available_monitors().unwrap_or_default();
    let on_screen = mons.iter().any(|m| {
        let (p, s) = (m.position(), m.size());
        o.x + 20.0 >= p.x as f64 && o.x + 20.0 < p.x as f64 + s.width as f64 && o.y + 20.0 >= p.y as f64 && o.y + 20.0 < p.y as f64 + s.height as f64
    });
    if !on_screen {
        return false;
    }
    mark_programmatic(app);
    w.set_position(PhysicalPosition::new(o.x as i32, o.y as i32)).is_ok()
}

/// The user moved the card or the pinned panel: remember where, saved 0.4 s after the last move.
fn on_moved(app: &AppHandle) {
    let st = app.state::<AppState>();
    let card = st.card_mode.load(Ordering::SeqCst);
    if !card && !(st.pinned.load(Ordering::SeqCst) && st.panel_visible.load(Ordering::SeqCst)) {
        return;
    }
    if st.programmatic_move.lock().unwrap().map_or(false, |t| t.elapsed() < Duration::from_millis(500)) {
        return;
    }
    save_origin_later(app, card);
}

/// `card`: the position belongs to the detached card, otherwise to the pinned panel.
fn save_origin_later(app: &AppHandle, card: bool) {
    let gen = app.state::<AppState>().origin_gen.fetch_add(1, Ordering::SeqCst) + 1;
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(400)).await;
        let st = app.state::<AppState>();
        // Superseded by a newer move, or the window changed mode meanwhile (its position is not ours any more).
        if st.origin_gen.load(Ordering::SeqCst) != gen || st.card_mode.load(Ordering::SeqCst) != card {
            return;
        }
        let Some(w) = app.get_webview_window(PANEL) else { return };
        let Ok(p) = w.outer_position() else { return };
        let _guard = config::lock_config();
        let mut cfg = load_config(&app);
        let point = Some(PinPoint { x: p.x as f64, y: p.y as f64 });
        if card {
            cfg.detached_origin = point;
        } else {
            cfg.pinned_origin = point;
        }
        let _ = config::save_to(&crate::commands::config_path(&app), &cfg);
    });
}

/// Pin toggled: pinned panels stay on top / can be dragged; unpinned ones go back under the tray icon.
pub fn apply_pin(app: &AppHandle, pinned: bool) {
    app.state::<AppState>().pinned.store(pinned, Ordering::SeqCst);
    let Some(w) = app.get_webview_window(PANEL) else { return };
    let _ = w.set_always_on_top(true);
    // The card is not the panel: a Settings save must not move it under the tray icon.
    if w.is_visible().unwrap_or(false) && !app.state::<AppState>().card_mode.load(Ordering::SeqCst) {
        if pinned {
            save_origin_later(app, false);
        } else {
            position_panel(app, &w);
        }
    }
}

/// Places the panel next to the tray icon.
/// - macOS: menu bar is on top -> under the icon (positioner TrayBottomCenter).
/// - Windows / Linux with a known icon rectangle: above the icon if it is in the lower half of its
///   monitor (taskbar at the bottom), under it otherwise.
/// - Without an icon rectangle (Linux AppIndicator sends no click events; menu-triggered "Show panel"):
///   top right on Linux (GNOME/KDE top bars), bottom right on Windows.
pub fn position_panel(app: &AppHandle, w: &WebviewWindow) {
    use tauri_plugin_positioner::{Position, WindowExt};
    mark_programmatic(app);
    #[cfg(target_os = "macos")]
    {
        let _ = app;
        if w.move_window(Position::TrayBottomCenter).is_err() {
            let _ = w.move_window(Position::TopRight);
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let rect = *app.state::<AppState>().tray_rect.lock().unwrap();
        match rect {
            Some(r) => place_near_rect(w, r),
            None => {
                let fallback = if cfg!(windows) { Position::BottomRight } else { Position::TopRight };
                let _ = w.move_window(fallback);
            }
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn place_near_rect(w: &WebviewWindow, (tx, ty, tw, th): (f64, f64, f64, f64)) {
    let size = w.outer_size().unwrap_or(PhysicalSize::new(400, 400));
    let (ww, wh) = (size.width as f64, size.height as f64);
    let (cx, cy) = (tx + tw / 2.0, ty + th / 2.0);
    let mons = w.available_monitors().unwrap_or_default();
    let mon = mons
        .iter()
        .find(|m| {
            let (p, s) = (m.position(), m.size());
            cx >= p.x as f64 && cx < p.x as f64 + s.width as f64 && cy >= p.y as f64 && cy < p.y as f64 + s.height as f64
        })
        .or(mons.first());
    let gap = 8.0 * w.scale_factor().unwrap_or(1.0);
    let (mx, my, mw, mh) = match mon {
        Some(m) => (m.position().x as f64, m.position().y as f64, m.size().width as f64, m.size().height as f64),
        None => (0.0, 0.0, 1920.0, 1080.0),
    };
    let x = (cx - ww / 2.0).clamp(mx + gap, (mx + mw - ww - gap).max(mx + gap));
    let y = if cy > my + mh / 2.0 { ty - wh - gap } else { ty + th + gap };
    let y = y.clamp(my + gap, (my + mh - wh - gap).max(my + gap));
    let _ = w.set_position(PhysicalPosition::new(x as i32, y as i32));
}

pub fn open_settings(app: &AppHandle) {
    hide_unless_pinned(app);
    if let Some(w) = app.get_webview_window(SETTINGS) {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
        return;
    }
    let (w0, h0) = match load_config(app).settings_size {
        Some(s) if s.w.is_finite() && s.h.is_finite() => (s.w.clamp(SETTINGS_MIN.0, 3000.0), s.h.clamp(SETTINGS_MIN.1, 3000.0)),
        _ => SETTINGS_DEFAULT,
    };
    let built = WebviewWindowBuilder::new(app, SETTINGS, WebviewUrl::App("index.html".into()))
        .title("Settings")
        .inner_size(w0, h0)
        .min_inner_size(SETTINGS_MIN.0, SETTINGS_MIN.1)
        .center()
        .build();
    if let Ok(w) = built {
        let handle = app.clone();
        w.on_window_event(move |e| {
            if let WindowEvent::Resized(_) = e {
                save_settings_size_later(&handle);
            }
        });
        let _ = w.set_focus();
    }
}

/// Remembers the size the user gave the Settings window (logical pixels), once the resize has settled.
fn save_settings_size_later(app: &AppHandle) {
    let gen = app.state::<AppState>().settings_size_gen.fetch_add(1, Ordering::SeqCst) + 1;
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(600)).await;
        if app.state::<AppState>().settings_size_gen.load(Ordering::SeqCst) != gen {
            return;
        }
        let Some(w) = app.get_webview_window(SETTINGS) else { return };
        if w.is_minimized().unwrap_or(false) || w.is_maximized().unwrap_or(false) || w.is_fullscreen().unwrap_or(false) {
            return;
        }
        let (Ok(size), Ok(scale)) = (w.inner_size(), w.scale_factor()) else { return };
        let (lw, lh) = (size.width as f64 / scale, size.height as f64 / scale);
        if lw < SETTINGS_MIN.0 - 1.0 || lh < SETTINGS_MIN.1 - 1.0 {
            return;
        }
        let _guard = config::lock_config();
        let mut cfg = load_config(&app);
        let new = config::WinSize { w: lw.round(), h: lh.round() };
        if cfg.settings_size != Some(new) {
            cfg.settings_size = Some(new);
            let _ = config::save_to(&crate::commands::config_path(&app), &cfg);
        }
    });
}

/// Opens (or reuses) the Customize window for a row.
pub fn open_customize(app: &AppHandle, target: CustomizeTarget) {
    *app.state::<AppState>().customize_target.lock().unwrap() = Some(target.clone());
    if let Some(w) = app.get_webview_window(CUSTOMIZE) {
        let _ = app.emit_to(CUSTOMIZE, "customize-target", target);
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
        return;
    }
    let built = WebviewWindowBuilder::new(app, CUSTOMIZE, WebviewUrl::App("index.html".into()))
        .title("Customize")
        .inner_size(460.0, 660.0)
        .min_inner_size(420.0, 420.0)
        .center()
        .build();
    if let Ok(w) = built {
        let _ = w.set_focus();
    }
}

// ---- tray ------------------------------------------------------------------------------------

/// `dark` = black glyph (macOS template image, or a light Windows taskbar); otherwise white.
fn tray_image(name: &str, alert: bool, dark: bool) -> Image<'static> {
    match (name, alert, dark) {
        ("stack", false, true) => tauri::include_image!("icons/tray/stack-dark.png"),
        ("stack", false, false) => tauri::include_image!("icons/tray/stack-light.png"),
        ("stack", true, true) => tauri::include_image!("icons/tray/stack-alert-dark.png"),
        ("stack", true, false) => tauri::include_image!("icons/tray/stack-alert-light.png"),
        ("drive", false, true) => tauri::include_image!("icons/tray/drive-dark.png"),
        ("drive", false, false) => tauri::include_image!("icons/tray/drive-light.png"),
        ("drive", true, true) => tauri::include_image!("icons/tray/drive-alert-dark.png"),
        ("drive", true, false) => tauri::include_image!("icons/tray/drive-alert-light.png"),
        ("chip", false, true) => tauri::include_image!("icons/tray/chip-dark.png"),
        ("chip", false, false) => tauri::include_image!("icons/tray/chip-light.png"),
        ("chip", true, true) => tauri::include_image!("icons/tray/chip-alert-dark.png"),
        ("chip", true, false) => tauri::include_image!("icons/tray/chip-alert-light.png"),
        ("home", false, true) => tauri::include_image!("icons/tray/home-dark.png"),
        ("home", false, false) => tauri::include_image!("icons/tray/home-light.png"),
        ("home", true, true) => tauri::include_image!("icons/tray/home-alert-dark.png"),
        ("home", true, false) => tauri::include_image!("icons/tray/home-alert-light.png"),
        ("cube", false, true) => tauri::include_image!("icons/tray/cube-dark.png"),
        ("cube", false, false) => tauri::include_image!("icons/tray/cube-light.png"),
        ("cube", true, true) => tauri::include_image!("icons/tray/cube-alert-dark.png"),
        ("cube", true, false) => tauri::include_image!("icons/tray/cube-alert-light.png"),
        ("pulse", false, true) => tauri::include_image!("icons/tray/pulse-dark.png"),
        ("pulse", false, false) => tauri::include_image!("icons/tray/pulse-light.png"),
        ("pulse", true, true) => tauri::include_image!("icons/tray/pulse-alert-dark.png"),
        ("pulse", true, false) => tauri::include_image!("icons/tray/pulse-alert-light.png"),
        ("cloud", false, true) => tauri::include_image!("icons/tray/cloud-dark.png"),
        ("cloud", false, false) => tauri::include_image!("icons/tray/cloud-light.png"),
        ("cloud", true, true) => tauri::include_image!("icons/tray/cloud-alert-dark.png"),
        ("cloud", true, false) => tauri::include_image!("icons/tray/cloud-alert-light.png"),
        (_, false, true) => tauri::include_image!("icons/tray/rack-dark.png"),
        (_, false, false) => tauri::include_image!("icons/tray/rack-light.png"),
        (_, true, true) => tauri::include_image!("icons/tray/rack-alert-dark.png"),
        (_, true, false) => tauri::include_image!("icons/tray/rack-alert-light.png"),
    }
}

/// Windows: is the taskbar light? (`reg query ... SystemUsesLightTheme`). Other systems: false.
fn taskbar_is_light() -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let out = std::process::Command::new(crate::http::system32("reg.exe"))
            .args(["query", r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "/v", "SystemUsesLightTheme"])
            .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
            .output();
        if let Ok(o) = out {
            return parse_reg_light(&String::from_utf8_lossy(&o.stdout)).unwrap_or(false);
        }
    }
    false
}

/// Output of `reg query ... /v SystemUsesLightTheme`: "    SystemUsesLightTheme    REG_DWORD    0x1".
#[cfg_attr(not(windows), allow(dead_code))]
pub fn parse_reg_light(out: &str) -> Option<bool> {
    let line = out.lines().find(|l| l.contains("SystemUsesLightTheme"))?;
    match line.split_whitespace().last()? {
        "0x1" => Some(true),
        "0x0" => Some(false),
        _ => None,
    }
}

/// Black glyph for macOS (template) and for a light Windows taskbar, white otherwise.
fn want_dark(light_taskbar: bool) -> bool {
    cfg!(target_os = "macos") || light_taskbar
}

/// Sets the tray icon from the config glyph, the alert state and the taskbar theme (only if it changed).
pub fn update_tray(app: &AppHandle) {
    let st = app.state::<AppState>();
    let name = load_config(app).menu_bar_icon;
    let alert = st.detector.lock().unwrap().has_alert();
    let light = taskbar_is_light();
    let want = (name.clone(), alert, light);
    {
        let mut shown = st.tray_shown.lock().unwrap();
        if shown.as_ref() == Some(&want) {
            return;
        }
        *shown = Some(want);
    }
    let guard = st.tray.lock().unwrap();
    if let Some(tray) = guard.as_ref() {
        let _ = tray.set_icon(Some(tray_image(&name, alert, want_dark(light))));
        #[cfg(target_os = "macos")]
        let _ = tray.set_icon_as_template(true);
    }
}

pub fn setup_tray(app: &AppHandle, icon_name: &str) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, "show", "Show panel", true, None::<&str>)?;
    let refresh = MenuItem::with_id(app, "refresh", "Refresh", true, None::<&str>)?;
    let settings = MenuItem::with_id(app, "settings", "Settings…", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&show, &refresh, &settings, &sep, &quit])?;

    let builder = TrayIconBuilder::with_id("main")
        .icon(tray_image(icon_name, false, want_dark(taskbar_is_light())))
        .tooltip("HomeLab Tray")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => show_panel(app),
            "refresh" => request_refresh(app, true),
            "settings" => open_settings(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            let app = tray.app_handle();
            tauri_plugin_positioner::on_tray_event(app, &event);
            if let TrayIconEvent::Click { button, button_state, rect, .. } = &event {
                let p = rect.position.to_physical::<f64>(1.0);
                let s = rect.size.to_physical::<f64>(1.0);
                *app.state::<AppState>().tray_rect.lock().unwrap() = Some((p.x, p.y, s.width, s.height));
                if *button == MouseButton::Left && *button_state == MouseButtonState::Up {
                    toggle_panel(app);
                }
            }
        });
    #[cfg(target_os = "macos")]
    let builder = builder.icon_as_template(true);
    let tray = builder.build(app)?;

    let st = app.state::<AppState>();
    *st.tray.lock().unwrap() = Some(tray);
    *st.tray_shown.lock().unwrap() = Some((icon_name.to_string(), false, taskbar_is_light()));
    *st.tray_items.lock().unwrap() = Some(TrayItems { show, refresh, settings, quit });
    let _ = load_config(app); // touch config early so a broken file shows up in logs
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{parse_reg_light, rests_as_card};
    use crate::config::parse_config;

    #[test]
    fn card_is_the_rest_state_only_with_a_detached_machine() {
        assert!(!rests_as_card(&parse_config("{}").unwrap()));
        assert!(!rests_as_card(&parse_config(r#"{"detached":"  "}"#).unwrap()));
        assert!(rests_as_card(&parse_config(r#"{"detached":"srv:s1"}"#).unwrap()));
    }

    #[test]
    fn reads_windows_theme_value() {
        let light = "\r\nHKEY_CURRENT_USER\\Software\\X\r\n    SystemUsesLightTheme    REG_DWORD    0x1\r\n";
        let dark = "    SystemUsesLightTheme    REG_DWORD    0x0\n";
        assert_eq!(parse_reg_light(light), Some(true));
        assert_eq!(parse_reg_light(dark), Some(false));
        assert_eq!(parse_reg_light("garbage"), None);
    }
}
