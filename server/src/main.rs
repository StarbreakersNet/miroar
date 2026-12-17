use std::net::{Ipv4Addr, TcpListener};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::{Duration, Instant};

use miroar_protocol::video::VideoFormat;
use miroar_server::check;
use miroar_server::config::ServerConfig;
use miroar_server::control::Server;
use miroar_server::media::MediaBackend;
use miroar_server::store::ServerStore;
use miroar_server::test_pattern::TestPatternBackend;
use miroar_server::update;

/// Après une mise à jour, l'ancien serveur peut encore tenir le port quelques instants.
const BIND_PATIENCE: Duration = Duration::from_secs(15);
const BIND_RETRY: Duration = Duration::from_millis(500);

const USAGE: &str = "miroar-server [--config <fichier.toml>] [--test-pattern] [--check]";

fn main() -> ExitCode {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            log::error!("{error}");
            ExitCode::FAILURE
        }
    }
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
            _ => return Err(format!("argument inconnu {arg:?} ; usage : {USAGE}")),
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
        "Miroar serveur {} : {:?} écoute sur le port {}, {} client(s) appairé(s)",
        env!("CARGO_PKG_VERSION"),
        config.display_name(),
        config.port,
        store.clients().len()
    );
    let show_pin = Arc::new(|pin: &str| {
        log::warn!("Code d'appairage à taper sur le client : {pin}");
    });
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
            Err(error) => return Err(format!("port {port} : {error}")),
        }
    }
}

/// Sans client : capture, encodage et son quelques secondes, puis un compte rendu.
fn run_check(backend: &dyn MediaBackend) -> Result<(), String> {
    // HDR demandé : le serveur ne le garde que si Windows affiche cet écran en HDR.
    let requested = VideoFormat { hdr: true, ..VideoFormat::default() };
    log::info!("vérification de la vidéo, format demandé : {requested:?}");
    let video = check::check_video(backend, &requested);
    match &video {
        Ok(report) => log::info!("vidéo OK : {report}"),
        Err(error) => log::error!("vidéo en échec : {error}"),
    }
    match check::check_audio(backend) {
        Ok(report) => log::info!("son OK : {} paquets, {} échantillons", report.packets, report.samples),
        Err(error) => log::error!("son en échec : {error}"),
    }
    video.map(|_| ()).map_err(|error| error.to_string())
}

fn backend(config: &ServerConfig) -> Result<Arc<dyn MediaBackend>, String> {
    if config.test_pattern {
        log::warn!("mire de test : ni capture de l'écran, ni NVENC");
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
    Err("la capture de l'écran n'existe que sous Windows : utiliser --test-pattern".to_owned())
}
