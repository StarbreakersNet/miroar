#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod discovery;
mod logs;
mod session;
mod update;

use tauri::{Manager, RunEvent};

fn main() {
    miroar_logging::init(miroar_logging::Side::Client, miroar_logging::default_dir());
    log::info!("Miroar client {} started", env!("CARGO_PKG_VERSION"));
    tauri::Builder::default()
        .plugin(tauri_plugin_window_state::Builder::default().build())
        .setup(|app| {
            app.manage(update::ClientUpdater::start(app.handle()));
            app.manage(discovery::LocalNetwork::start(app.handle()));
            Ok(())
        })
        .manage(commands::Store::open())
        .manage(session::ActiveSession::default())
        .invoke_handler(tauri::generate_handler![
            commands::app_info,
            commands::list_hosts,
            commands::add_host,
            commands::remove_host,
            commands::choose_host_display,
            discovery::discovered_hosts,
            commands::stream_settings,
            commands::save_stream_settings,
            session::connect,
            session::submit_pin,
            session::disconnect,
            logs::read_logs,
            update::update_info,
            update::update_check,
            update::update_install,
        ])
        .build(tauri::generate_context!())
        .expect("start Tauri")
        .run(|app, event| {
            if let RunEvent::Exit = event {
                if let Some(updater) = app.try_state::<update::ClientUpdater>() {
                    updater.install_on_exit();
                }
                miroar_logging::flush();
            }
        });
}
