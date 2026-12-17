use std::net::{Ipv4Addr, TcpListener};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::{Duration, Instant};

use miroar_logging::Side;
use miroar_protocol::video::VideoFormat;
use miroar_server::check;
use miroar_server::config::ServerConfig;
use miroar_server::control::Server;
use miroar_server::discovery;
use miroar_server::media::MediaBackend;
use miroar_server::store::ServerStore;
use miroar_server::test_pattern::TestPatternBackend;
use miroar_server::update;

/// After an update, the old server may hold the port for a few more moments.
const BIND_PATIENCE: Duration = Duration::from_secs(15);
const BIND_RETRY: Duration = Duration::from_millis(500);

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
    let mut config_path = ServerConfig::default_path();
    let mut force_test_pattern = false;
    let mut is_check = false;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--config" => config_path = args.next().ok_or(USAGE)?.into(),
            "--test-pattern" => force_test_pattern = true,
            "--check" => is_check = true,
            _ => return Err(format!("unknown argument {arg:?}; usage: {USAGE}")),
        }
    }
    let mut config = ServerConfig::load(&config_path)?;
    config.test_pattern |= force_test_pattern;
    let backend = backend(&config)?;
    if is_check {
        return run_check(backend.as_ref());
    }
    let store = ServerStore::open(ServerStore::default_path());
    let listener = bind(config.port)?;
    let auto_update = config.auto_update && !cfg!(debug_assertions);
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
    let _announcement =
        config.announce.then(|| discovery::announce(&config.display_name(), store.server_id(), config.port)).flatten();
    let server = Arc::new(Server::new(config, backend, store, show_pin));
    if auto_update {
        update::start(server.clone());
    }
    server.serve(listener).map_err(|error| error.to_string())
}

fn bind(port: u16) -> Result<TcpListener, String> {
    let deadline = Instant::now() + BIND_PATIENCE;
    loop {
        match TcpListener::bind((Ipv4Addr::UNSPECIFIED, port)) {
            Ok(listener) => return Ok(listener),
            Err(error) if error.kind() == std::io::ErrorKind::AddrInUse && Instant::now() < deadline => {
                std::thread::sleep(BIND_RETRY);
            }
            Err(error) => return Err(format!("port {port}: {error}")),
        }
    }
}

/// Without a client: capture, encoding and audio for a few seconds, then a report.
fn run_check(backend: &dyn MediaBackend) -> Result<(), String> {
    for display in backend.displays() {
        log::info!("Display {:?}: {display:?}", display.name);
    }
    // HDR requested: the server only keeps it if Windows shows this display in HDR.
    let requested = VideoFormat { hdr: true, ..VideoFormat::default() };
    log::info!("Checking video, requested format: {requested:?}");
    let video = check::check_video(backend, &requested);
    match &video {
        Ok(report) => {
            log::info!("Video check passed: {report}");
            miroar_server::control::log_limits(&report.limits);
        }
        Err(error) => log::error!("Video check failed: {error}"),
    }
    match check::check_audio(backend) {
        Ok(report) => log::info!("Audio check passed: {} packets, {} samples", report.packets, report.samples),
        Err(error) => log::error!("Audio check failed: {error}"),
    }
    video.map(|_| ()).map_err(|error| error.to_string())
}

fn backend(config: &ServerConfig) -> Result<Arc<dyn MediaBackend>, String> {
    if config.test_pattern {
        log::warn!("Test pattern mode: no display capture, no NVENC");
        return Ok(Arc::new(TestPatternBackend::default()));
    }
    platform_backend(config)
}

#[cfg(windows)]
fn platform_backend(config: &ServerConfig) -> Result<Arc<dyn MediaBackend>, String> {
    Ok(Arc::new(miroar_server::windows::WindowsBackend::new(config.display)))
}

#[cfg(not(windows))]
fn platform_backend(_config: &ServerConfig) -> Result<Arc<dyn MediaBackend>, String> {
    Err("display capture is only available on Windows: use --test-pattern".to_owned())
}
