mod arp;
mod commands;
mod config;
mod docker;
mod panel;
mod probe;
mod proxmox;
mod refresh;
mod state;
mod tls;

use std::sync::atomic::Ordering;
use tauri::{Manager, RunEvent};
use tauri_plugin_autostart::MacosLauncher;

pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, None))
        .plugin(tauri_plugin_positioner::init())
        .manage(state::AppState::default())
        .invoke_handler(tauri::generate_handler![
            commands::get_config,
            commands::save_config,
            commands::import_config_from_file,
            commands::proxmoxbar_config_path,
            commands::set_pinned,
            commands::get_snapshot,
            commands::refresh_now,
            commands::fetch_fingerprint,
            commands::test_connection,
            commands::open_url,
            commands::open_config_file,
            commands::open_settings,
            commands::hide_panel,
            commands::quit_app,
            commands::resize_panel,
            commands::set_tray_labels,
        ])
        .setup(|app| {
            // No dock icon on macOS: tray-only app.
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            let handle = app.handle().clone();
            let cfg = commands::load_config(&handle);
            handle.state::<state::AppState>().pinned.store(cfg.pinned, Ordering::SeqCst);
            panel::create_panel(&handle, cfg.text_scale)?;
            panel::setup_tray(&handle, &cfg.menu_bar_icon)?;
            commands::spawn_refresh_loop(handle);
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building HomeLab Tray");

    app.run(|_app, event| {
        // The app lives in the tray: closing the settings window must not quit it.
        if let RunEvent::ExitRequested { code, api, .. } = event {
            if code.is_none() {
                api.prevent_exit();
            }
        }
    });
}
