use std::process::ExitCode;

use miroar_server::config::ServerConfig;

fn main() -> ExitCode {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let config = ServerConfig::default();
    log::info!(
        "Miroar serveur {} : écoute sur {}, format {:?}",
        env!("CARGO_PKG_VERSION"),
        config.listen,
        config.format
    );
    match miroar_server::run(&config) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            log::error!("arrêt du serveur : {error}");
            ExitCode::FAILURE
        }
    }
}
