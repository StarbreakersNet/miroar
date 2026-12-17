#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod session;

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    tauri::Builder::default()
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
        ])
        .run(tauri::generate_context!())
        .expect("démarrage de Tauri");
}
