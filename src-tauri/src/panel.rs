//! Tray icon, panel window (borderless, under the tray icon) and settings window.

use crate::commands::{load_config, request_refresh};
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
pub const PANEL_BASE_WIDTH: f64 = 340.0;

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
    win.on_window_event(move |e| {
        if let WindowEvent::Focused(false) = e {
            hide_on_blur(&handle);
        }
    });
    Ok(())
}

fn hide_on_blur(app: &AppHandle) {
    let st = app.state::<AppState>();
    if st.pinned.load(Ordering::SeqCst) {
        return;
    }
    if let Some(w) = app.get_webview_window(PANEL) {
        if w.is_visible().unwrap_or(false) {
            *st.last_blur_hide.lock().unwrap() = Some(Instant::now());
            let _ = w.hide();
        }
    }
}

pub fn hide_panel(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(PANEL) {
        let _ = w.hide();
    }
}

pub fn toggle_panel(app: &AppHandle) {
    let Some(w) = app.get_webview_window(PANEL) else { return };
    if w.is_visible().unwrap_or(false) {
        let _ = w.hide();
        return;
    }
    let st = app.state::<AppState>();
    let recent = st.last_blur_hide.lock().unwrap().map_or(false, |t| t.elapsed() < Duration::from_millis(300));
    if !recent {
        show_panel(app);
    }
}

pub fn show_panel(app: &AppHandle) {
    let Some(w) = app.get_webview_window(PANEL) else { return };
    position_panel(app, &w);
    let _ = w.show();
    let _ = w.set_focus();
    let _ = app.emit("panel-shown", ());
    request_refresh(app, false);
}

/// Places the panel next to the tray icon.
/// - macOS: menu bar is on top -> under the icon (positioner TrayBottomCenter).
/// - Windows / Linux with a known icon rectangle: above the icon if it is in the lower half of its
///   monitor (taskbar at the bottom), under it otherwise.
/// - Without an icon rectangle (Linux AppIndicator sends no click events; menu-triggered "Show panel"):
///   top right on Linux (GNOME/KDE top bars), bottom right on Windows.
pub fn position_panel(app: &AppHandle, w: &WebviewWindow) {
    use tauri_plugin_positioner::{Position, WindowExt};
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
    if !app.state::<AppState>().pinned.load(Ordering::SeqCst) {
        hide_panel(app);
    }
    if let Some(w) = app.get_webview_window(SETTINGS) {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
        return;
    }
    let built = WebviewWindowBuilder::new(app, SETTINGS, WebviewUrl::App("index.html".into()))
        .title("Settings")
        .inner_size(600.0, 680.0)
        .min_inner_size(520.0, 480.0)
        .center()
        .build();
    if let Ok(w) = built {
        let _ = w.set_focus();
    }
}

// ---- tray ------------------------------------------------------------------------------------

#[cfg(target_os = "macos")]
fn tray_image(name: &str) -> Image<'static> {
    // Black glyph: used as a template image (the OS tints it for light / dark menu bars).
    match name {
        "stack" => tauri::include_image!("icons/tray/stack-dark.png"),
        "drive" => tauri::include_image!("icons/tray/drive-dark.png"),
        _ => tauri::include_image!("icons/tray/rack-dark.png"),
    }
}

#[cfg(not(target_os = "macos"))]
fn tray_image(name: &str) -> Image<'static> {
    // White glyph: most Windows taskbars / Linux panels are dark.
    match name {
        "stack" => tauri::include_image!("icons/tray/stack-light.png"),
        "drive" => tauri::include_image!("icons/tray/drive-light.png"),
        _ => tauri::include_image!("icons/tray/rack-light.png"),
    }
}

pub fn set_tray_icon(app: &AppHandle, name: &str) {
    if let Some(tray) = app.state::<AppState>().tray.lock().unwrap().as_ref() {
        let _ = tray.set_icon(Some(tray_image(name)));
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
        .icon(tray_image(icon_name))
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
    *st.tray_items.lock().unwrap() = Some(TrayItems { show, refresh, settings, quit });
    let _ = load_config(app); // touch config early so a broken file shows up in logs
    Ok(())
}
