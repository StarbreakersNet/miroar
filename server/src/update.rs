//! Mises à jour du serveur : téléchargées en arrière-plan, installées quand aucun client ne
//! regarde, puis le serveur se relance avec les mêmes arguments.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use miroar_update::{Program, State, Updater};

use crate::control::Server;

const INSTALL_POLL: Duration = Duration::from_secs(30);

pub fn start(server: Arc<Server>) {
    let updater = Updater::new(Program::server(), env!("CARGO_PKG_VERSION"));
    updater.cleanup();
    updater.start_auto_check();
    let _ = std::thread::Builder::new().name("miroar-update-install".into()).spawn(move || {
        loop {
            std::thread::sleep(INSTALL_POLL);
            if matches!(updater.state(), State::Ready { .. }) && server.reserve_for_update() {
                install_and_relaunch(&updater, &server);
            }
        }
    });
}

fn install_and_relaunch(updater: &Updater, server: &Server) {
    match updater.install() {
        Ok(exe) => relaunch(&exe),
        Err(error) => {
            log::error!("Host update failed: {error}");
            server.end_update_reservation();
        }
    }
}

/// Le nouveau serveur attend que l'ancien libère le port (voir `main.rs`).
fn relaunch(exe: &Path) -> ! {
    log::info!("Update installed, restarting the host");
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if let Err(error) = miroar_update::relaunch(exe, &args) {
        log::error!("Cannot relaunch {exe:?}: {error}; restart the host manually");
    }
    miroar_logging::flush();
    std::process::exit(0);
}
