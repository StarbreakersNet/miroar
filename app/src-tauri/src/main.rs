#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod cli;
mod commands;
mod discovery;
mod host;
mod host_update;
mod local_api;
mod logs;
mod mode;
mod session;
mod update;
mod window_look;

use miroar_logging::Side;
use tauri::{AppHandle, Manager, RunEvent, WindowEvent};
use tauri_plugin_window_state::StateFlags;

use crate::mode::AppMode;

fn main() {
    let mode = AppMode::detect();
    let (is_hidden, resume) = match cli::start(mode) {
        cli::Start::App { is_hidden, resume } => (is_hidden, resume),
        cli::Start::Host(command) => std::process::exit(host::boot::run(&command)),
        cli::Start::Exit(code) => std::process::exit(code),
    };
    let is_agent_window = mode == AppMode::Host && host::boot::is_installed();
    let side = if mode == AppMode::Host { Side::Host } else { Side::Client };
    miroar_logging::init(side, miroar_logging::default_dir());
    log::info!("Miroar {} started in {mode:?} mode", env!("CARGO_PKG_VERSION"));

    let mut builder = tauri::Builder::default();
    // macOS already keeps a single instance of an app.
    if !cfg!(target_os = "macos") {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_main_window(app)));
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
            app.manage(update::AppUpdater::start(app.handle(), !is_agent_window));
            match mode {
                AppMode::Host => host::setup(app)?,
                AppMode::Client => {
                    app.manage(commands::Store::open());
                    update::restore_client_channel(app.handle());
                    app.manage(session::ActiveSession::open());
                    app.manage(actions::StreamActions::default());
                    app.manage(discovery::LocalNetwork::start(app.handle()));
                    local_api::start(app.handle());
                    if let Some(resume) = &resume {
                        host_update::resume(app.handle(), resume, is_hidden);
                    }
                }
            }
            if !is_hidden {
                show_main_window(app.handle());
            }
            Ok(())
        })
        // The host keeps running in the tray; the client while it shows a stream, in its own window.
        .on_window_event(move |window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event
                && (mode == AppMode::Host || !session::is_idle(window.app_handle()))
            {
                api.prevent_close();
                let _ = window.hide();
                session::cancel_pin(window.app_handle());
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::app_info,
            commands::list_hosts,
            commands::add_host,
            commands::remove_host,
            commands::choose_host_display,
            discovery::discovered_hosts,
            discovery::search_hosts,
            commands::stream_settings,
            commands::save_stream_settings,
            commands::network_interfaces,
            session::connect,
            session::submit_pin,
            session::disconnect,
            session::session_state,
            session::set_stream_texts,
            actions::test_action,
            actions::set_host_action_name,
            actions::find_baskul,
            logs::read_logs,
            update::update_info,
            update::update_check,
            update::update_install,
            update::update_set_channel,
            update::update_go_back,
            host_update::update_host,
            host::host_status,
            host::host_pin,
            host::host_network_interfaces,
            host::host_settings,
            host::host_default_settings,
            host::save_host_settings,
            host::host_retry_listening,
            host::host_forget_client,
            host::host_check,
            host::set_tray_texts,
        ])
        .build(tauri::generate_context!())
        .expect("start Tauri")
        .run(|app, event| match event {
            RunEvent::Exit => {
                if let Some(updater) = app.try_state::<update::AppUpdater>() {
                    updater.install_on_exit();
                }
                miroar_logging::flush();
            }
            // The Dock icon, or the app opened again. A window minimized into the app's icon has no
            // other way back: the stream comes first.
            #[cfg(target_os = "macos")]
            RunEvent::Reopen { .. } => {
                if !miroar_client_core::macos::restore_minimized_stream() {
                    show_main_window(app);
                }
            }
            _ => {}
        });
}

/// Client mode: once the stream ends with the window closed, the app quits as if the window
/// had just closed.
pub fn quit_if_idle(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        local_api::wait_replies(&app);
        let is_window_shown = app.get_webview_window("main").is_some_and(|window| {
            let _ = window.set_always_on_top(false);
            window.is_visible().unwrap_or(true) || window.is_minimized().unwrap_or(false)
        });
        if !is_window_shown && session::is_idle(&app) {
            log::info!("Nothing watched and no window left: quitting");
            app.exit(0);
        }
    });
}

pub fn hide_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }
}

pub fn is_main_window_shown(app: &AppHandle) -> bool {
    app.get_webview_window("main").is_some_and(|window| window.is_visible().unwrap_or(true))
}

pub fn show_main_window(app: &AppHandle) {
    raise_main_window(app, false);
}

pub fn raise_main_window(app: &AppHandle, is_always_on_top: bool) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.set_always_on_top(is_always_on_top);
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}
