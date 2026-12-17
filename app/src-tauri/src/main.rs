#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod discovery;
mod host;
mod logs;
mod mode;
mod session;
mod update;

use miroar_logging::Side;
use tauri::{AppHandle, Manager, RunEvent, WindowEvent};
use tauri_plugin_window_state::StateFlags;

use crate::mode::AppMode;

fn main() {
    let mode = AppMode::detect();
    let side = if mode == AppMode::Host { Side::Host } else { Side::Client };
    miroar_logging::init(side, miroar_logging::default_dir());
    log::info!("Miroar {} started in {mode:?} mode", env!("CARGO_PKG_VERSION"));
    let is_hidden = mode == AppMode::Host && std::env::args().any(|arg| arg == host::HIDDEN_ARG);

    let mut builder = tauri::Builder::default();
    // macOS already keeps a single instance of an app.
    if !cfg!(target_os = "macos") {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_main_window(app)));
    }
    if mode == AppMode::Host {
        builder = builder.plugin(tauri_plugin_autostart::Builder::new().args([host::HIDDEN_ARG]).build());
    }
    builder
        // Visibility is the mode's business: the host starts hidden at session opening.
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_state_flags(StateFlags::all() - StateFlags::VISIBLE)
                .build(),
        )
        .manage(mode)
        .setup(move |app| {
            app.manage(update::AppUpdater::start(app.handle()));
            match mode {
                AppMode::Host => host::setup(app)?,
                AppMode::Client => {
                    app.manage(commands::Store::open());
                    app.manage(session::ActiveSession::default());
                    app.manage(discovery::LocalNetwork::start(app.handle()));
                }
            }
            if !is_hidden {
                show_main_window(app.handle());
            }
            Ok(())
        })
        .on_window_event(move |window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event
                && mode == AppMode::Host
            {
                api.prevent_close();
                let _ = window.hide();
            }
        })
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
            host::host_status,
            host::host_settings,
            host::save_host_settings,
            host::host_retry_listening,
            host::host_forget_client,
            host::host_check,
            host::set_tray_texts,
        ])
        .build(tauri::generate_context!())
        .expect("start Tauri")
        .run(|app, event| {
            if let RunEvent::Exit = event {
                if let Some(updater) = app.try_state::<update::AppUpdater>() {
                    updater.install_on_exit();
                }
                miroar_logging::flush();
            }
        });
}

pub fn show_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}
