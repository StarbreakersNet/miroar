//! Bout en bout en boucle locale : vrai serveur (mire de test), vrai client, vrais sockets.
//! Appairage par PIN, puis reconnexion avec le secret ; flux chiffré, FEC, son, statistiques.

use std::net::{Ipv4Addr, SocketAddr, TcpListener};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use miroar_client_core::platform::{NullPlatform, WindowOptions};
use miroar_client_core::session::{EndReason, Session, SessionConfig, SessionError, SessionEvent};
use miroar_client_core::store::ClientStore;
use miroar_protocol::control::ErrorKind;
use miroar_protocol::video::VideoFormat;
use miroar_server::config::ServerConfig;
use miroar_server::control::Server;
use miroar_server::store::ServerStore;
use miroar_server::test_pattern::TestPatternBackend;

struct TestServer {
    address: SocketAddr,
    pins: Receiver<String>,
}

fn start_server() -> TestServer {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let address = listener.local_addr().unwrap();
    let (pin_sender, pins) = mpsc::channel();
    let pin_sender = Mutex::new(pin_sender);
    let show_pin = Arc::new(move |pin: &str| {
        let _ = pin_sender.lock().unwrap().send(pin.to_owned());
    });
    let config = ServerConfig { test_pattern: true, ..ServerConfig::default() };
    let server =
        Arc::new(Server::new(config, Arc::new(TestPatternBackend::default()), ServerStore::open(None), show_pin));
    thread::spawn(move || server.serve(listener));
    TestServer { address, pins }
}

fn config(store: &ClientStore, address: SocketAddr) -> SessionConfig {
    SessionConfig {
        address,
        me: store.identity("Mac de test"),
        secret: store.secret(address),
        format: VideoFormat { fps: 120, ..VideoFormat::default() },
        parity_percent: 10,
        audio: true,
        window: WindowOptions::default(),
    }
}

fn wait_for(what: &str, condition: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !condition() {
        assert!(Instant::now() < deadline, "attente trop longue : {what}");
        thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn pairs_streams_and_reconnects() {
    let server = start_server();
    let mut store = ClientStore::open(None);
    store.add_host("PC", server.address);

    let platform = NullPlatform::default();
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink = events.clone();
    let on_event = Arc::new(move |event: SessionEvent| sink.lock().unwrap().push(event));
    let (session, connected) = Session::connect(
        config(&store, server.address),
        &platform,
        &mut || server.pins.recv_timeout(Duration::from_secs(5)).ok(),
        on_event.clone(),
    )
    .expect("appairage et connexion");
    store.save_pairing(server.address, &connected.server.id, &connected.secret);
    assert!(connected.audio.is_some());

    wait_for("des images et du son", || {
        platform.frames.load(Ordering::Relaxed) >= 30 && platform.audio_samples.load(Ordering::Relaxed) > 4800
    });
    assert!(platform.keyframes.load(Ordering::Relaxed) >= 1);
    wait_for("des statistiques", || {
        events.lock().unwrap().iter().any(|event| matches!(event, SessionEvent::Stats { stats } if stats.fps > 30.0))
    });
    session.stop();
    assert!(events.lock().unwrap().contains(&SessionEvent::Ended { end: EndReason::Stopped }));

    let platform = NullPlatform::default();
    let (session, again) = Session::connect(
        config(&store, server.address),
        &platform,
        &mut || panic!("le secret doit suffire, sans nouveau code"),
        on_event,
    )
    .expect("reconnexion avec le secret");
    assert_eq!(again.secret, connected.secret);
    wait_for("des images après reconnexion", || platform.frames.load(Ordering::Relaxed) >= 10);
    drop(session);
}

#[test]
fn wrong_pin_is_refused_and_a_second_viewer_is_busy() {
    let server = start_server();
    let store = ClientStore::open(None);
    let platform = NullPlatform::default();
    let on_event = Arc::new(|_event: SessionEvent| {});

    let refused = Session::connect(
        config(&store, server.address),
        &platform,
        &mut || Some("000000".to_owned()),
        on_event.clone(),
    );
    let pin_was_shown = server.pins.recv_timeout(Duration::from_secs(5)).is_ok();
    assert!(pin_was_shown);
    assert_eq!(refused.err().map(|error| error.code()), Some("wrongPin".to_owned()));

    let (_first, _) = Session::connect(
        config(&store, server.address),
        &platform,
        &mut || server.pins.recv_timeout(Duration::from_secs(5)).ok(),
        on_event.clone(),
    )
    .expect("premier client");
    let busy = Session::connect(config(&store, server.address), &platform, &mut || None, on_event);
    assert!(matches!(busy, Err(SessionError::Handshake(error)) if error.kind() == Some(ErrorKind::Busy)));
}
