#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod session;
mod update;

use tauri::{Manager, RunEvent};

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    tauri::Builder::default()
        .setup(|app| {
            app.manage(update::ClientUpdater::start(app.handle()));
            Ok(())
        })
        .manage(commands::Store::open())
        .manage(session::ActiveSession::default())
        .invoke_handler(tauri::generate_handler![
            commands::app_info,
            commands::list_hosts,
            commands::add_host,
            commands::remove_host,
            commands::stream_settings,
            commands::save_stream_settings,
            session::connect,
            session::submit_pin,
            session::disconnect,
            update::update_info,
            update::update_check,
            update::update_install,
        ])
        .build(tauri::generate_context!())
        .expect("démarrage de Tauri")
        .run(|app, event| {
            if let (RunEvent::Exit, Some(updater)) = (event, app.try_state::<update::ClientUpdater>()) {
                updater.install_on_exit();
            }
        });
}
