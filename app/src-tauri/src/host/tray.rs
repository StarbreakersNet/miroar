//! Tray icon of host mode: the app keeps running there when its window is closed.

use serde::Deserialize;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Wry};

use crate::show_main_window;

const OPEN_ID: &str = "open";
const QUIT_ID: &str = "quit";

/// The front end translates them, and updates `status` and `tooltip` as the host changes.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrayTexts {
    open: String,
    quit: String,
    status: String,
    tooltip: String,
}

pub struct Tray {
    icon: TrayIcon<Wry>,
    status: MenuItem<Wry>,
    open: MenuItem<Wry>,
    quit: MenuItem<Wry>,
}

impl Tray {
    /// English until the window has loaded and sent its translations.
    pub fn create(app: &AppHandle) -> tauri::Result<Self> {
        let status = MenuItem::with_id(app, "status", "Miroar", false, None::<&str>)?;
        let open = MenuItem::with_id(app, OPEN_ID, "Open Miroar", true, None::<&str>)?;
        let quit = MenuItem::with_id(app, QUIT_ID, "Quit", true, None::<&str>)?;
        let separator = PredefinedMenuItem::separator(app)?;
        let menu = Menu::with_items(app, &[&status, &separator, &open, &quit])?;
        let mut builder = TrayIconBuilder::with_id("main")
            .menu(&menu)
            .show_menu_on_left_click(false)
            .tooltip("Miroar")
            .on_menu_event(|app, event| match event.id().as_ref() {
                OPEN_ID => show_main_window(app),
                QUIT_ID => app.exit(0),
                _ => {}
            })
            .on_tray_icon_event(|tray, event| {
                if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } =
                    event
                {
                    show_main_window(tray.app_handle());
                }
            });
        if let Some(icon) = app.default_window_icon() {
            builder = builder.icon(icon.clone());
        }
        let icon = builder.build(app)?;
        Ok(Self { icon, status, open, quit })
    }

    pub fn set_texts(&self, texts: &TrayTexts) {
        let results = [
            self.status.set_text(&texts.status),
            self.open.set_text(&texts.open),
            self.quit.set_text(&texts.quit),
            self.icon.set_tooltip(Some(&texts.tooltip)),
        ];
        if let Some(Err(error)) = results.into_iter().find(Result::is_err) {
            log::warn!("Cannot update the tray icon: {error}");
        }
    }
}
