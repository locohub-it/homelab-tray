mod alerts;
mod arp;
mod commands;
mod config;
mod ctxmenu;
mod detect;
mod disks;
mod docker;
mod http;
mod iconmap;
mod panel;
mod power;
mod probe;
mod proxmox;
mod refresh;
mod ssh;
mod state;
mod stats;
mod terminal;
mod tls;

use std::sync::atomic::Ordering;
use tauri::{Manager, RunEvent};
use tauri_plugin_autostart::MacosLauncher;

pub fn run() {
    let app = tauri::Builder::default()
        // Must be the first plugin: a second launch just shows the panel of the running instance.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| panel::show_panel(app)))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, None))
        .plugin(tauri_plugin_positioner::init())
        .manage(state::AppState::default())
        .on_menu_event(|app, event| ctxmenu::handle_event(app, event.id().as_ref()))
        .invoke_handler(tauri::generate_handler![
            commands::get_config,
            commands::save_config,
            commands::pick_config_file,
            commands::import_config_from_file,
            commands::export_config,
            commands::set_pinned,
            commands::get_customize_target,
            commands::save_customization,
            commands::get_live,
            commands::get_container_disk,
            commands::get_temp_sensors,
            commands::list_terminals,
            commands::setup_ssh_key,
            commands::show_context_menu,
            commands::get_snapshot,
            commands::refresh_now,
            commands::fetch_fingerprint,
            commands::test_connection,
            commands::open_url,
            commands::open_config_file,
            commands::open_settings,
            commands::hide_panel,
            commands::reattach_card,
            commands::get_panel_state,
            commands::quit_app,
            commands::resize_panel,
            commands::set_labels,
            commands::check_power_permissions,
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
            commands::spawn_refresh_loop(handle.clone());
            alerts::spawn_loop(handle.clone());
            disks::spawn_loop(handle);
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
