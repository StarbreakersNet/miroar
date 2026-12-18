//! Console server, for development and headless use: the Miroar app runs the same host
//! with a window and a tray icon.

use std::net::{Ipv4Addr, TcpListener};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use miroar_logging::Side;
use miroar_server::check;
use miroar_server::config::ServerConfig;
use miroar_server::control::Server;
use miroar_server::discovery;
use miroar_server::media::backend_for;
use miroar_server::store::ServerStore;

const USAGE: &str = "miroar-server [--config <file.toml>] [--test-pattern] [--check]";

fn main() -> ExitCode {
    miroar_logging::init(Side::Host, miroar_logging::default_dir());
    let code = match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            log::error!("{error}");
            ExitCode::FAILURE
        }
    };
    miroar_logging::flush();
    code
}

fn run() -> Result<(), String> {
    let mut config_path: Option<PathBuf> = ServerConfig::default_path();
    let mut force_test_pattern = false;
    let mut is_check = false;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--config" => config_path = Some(args.next().ok_or(USAGE)?.into()),
            "--test-pattern" => force_test_pattern = true,
            "--check" => is_check = true,
            _ => return Err(format!("unknown argument {arg:?}; usage: {USAGE}")),
        }
    }
    let mut config = match &config_path {
        Some(path) => ServerConfig::load(path)?,
        None => ServerConfig::default(),
    };
    config.test_pattern |= force_test_pattern;
    let backend = backend_for(&config)?;
    if is_check {
        let report = check::run(backend.as_ref());
        return if report.video.is_ok { Ok(()) } else { Err("video check failed".to_owned()) };
    }
    let store = ServerStore::open(ServerStore::default_path());
    let listener = TcpListener::bind((Ipv4Addr::UNSPECIFIED, config.port))
        .map_err(|error| format!("port {}: {error}", config.port))?;
    log::info!(
        "Miroar host {} started: {:?} listening on port {}, {} paired client(s)",
        env!("CARGO_PKG_VERSION"),
        config.display_name(),
        config.port,
        store.clients().len()
    );
    let show_pin = Arc::new(|pin: &str| {
        log::warn!("Pairing code to enter on the client: {pin}");
    });
    let _announcement = config
        .announce
        .then(|| {
            discovery::announce(&config.display_name(), store.server_id(), config.port, config.interface.as_deref())
        })
        .flatten();
    let server = Arc::new(Server::new(config, backend, store, show_pin));
    server.serve(listener).map_err(|error| error.to_string())
}
