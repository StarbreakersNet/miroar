//! End to end over loopback: real server (test pattern), real client, real sockets.
//! PIN pairing, then reconnection with the secret; encrypted stream, FEC, audio, statistics.

use std::net::{Ipv4Addr, SocketAddr, TcpListener};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use miroar_client_core::platform::NullPlatform;
use miroar_client_core::session::{EndReason, Session, SessionConfig, SessionError, SessionEvent};
use miroar_client_core::store::ClientStore;
use miroar_protocol::control::{ErrorKind, HostUpdate, HostUpdateState};
use miroar_protocol::crop::{Crop, CropRequest};
use miroar_protocol::desktop_tuning::DesktopTuning;
use miroar_protocol::layout::HostWindow;
use miroar_protocol::video::VideoFormat;
use miroar_server::config::ServerConfig;
use miroar_server::control::{HostUpdates, Server};
use miroar_server::store::ServerStore;
use miroar_server::test_pattern::{self, TestPatternBackend};

struct TestServer {
    address: SocketAddr,
    pins: Receiver<String>,
    server: Arc<Server>,
}

fn start_server() -> TestServer {
    start_server_with(None)
}

fn start_server_with(updates: Option<Arc<dyn HostUpdates>>) -> TestServer {
    start_server_showing(TestPatternBackend::default(), updates)
}

fn start_server_showing(pattern: TestPatternBackend, updates: Option<Arc<dyn HostUpdates>>) -> TestServer {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let address = listener.local_addr().unwrap();
    let (pin_sender, pins) = mpsc::channel();
    let pin_sender = Mutex::new(pin_sender);
    let show_pin = Arc::new(move |pin: &str| {
        let _ = pin_sender.lock().unwrap().send(pin.to_owned());
    });
    let config = ServerConfig { test_pattern: true, ..ServerConfig::default() };
    let server = Arc::new(Server::new(config, Arc::new(pattern), ServerStore::open(None), show_pin));
    if let Some(updates) = updates {
        server.set_updates(updates);
    }
    let serving = server.clone();
    thread::spawn(move || serving.serve(listener));
    TestServer { address, pins, server }
}

fn config(store: &ClientStore, address: SocketAddr) -> SessionConfig {
    SessionConfig {
        address,
        me: store.identity("Test client"),
        secret: store.secret(address),
        format: VideoFormat { fps: 120, ..VideoFormat::default() },
        parity_percent: 10,
        audio: true,
        display: store.chosen_display(address),
        interface: None,
        has_auto_crop: true,
        hides_desktop: false,
        desktop_tuning: DesktopTuning::default(),
    }
}

fn wait_for(what: &str, condition: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !condition() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn pairs_streams_and_reconnects() {
    let server = start_server();
    let mut store = ClientStore::open(None);
    store.add_host("PC", server.address, None);

    let platform = NullPlatform::default();
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink = events.clone();
    let on_event = Arc::new(move |event: SessionEvent| sink.lock().unwrap().push(event));
    let (session, connected) = Session::connect(
        config(&store, server.address),
        &platform.view(),
        &platform,
        &mut || server.pins.recv_timeout(Duration::from_secs(5)).ok(),
        on_event.clone(),
    )
    .expect("appairage et connexion");
    store.save_pairing(server.address, &connected.server.id, &connected.secret);
    assert!(connected.audio.is_some());
    assert_eq!(connected.displays.len(), 1);
    assert_eq!(connected.display.as_deref(), Some(connected.displays[0].id.as_str()));

    wait_for("frames and audio", || {
        platform.frames.load(Ordering::Relaxed) >= 30 && platform.audio_samples.load(Ordering::Relaxed) > 4800
    });
    assert!(platform.keyframes.load(Ordering::Relaxed) >= 1);
    wait_for("statistics", || {
        events.lock().unwrap().iter().any(|event| matches!(event, SessionEvent::Stats { stats } if stats.fps > 0.0))
    });
    session.stop();
    assert!(events.lock().unwrap().contains(&SessionEvent::Ended { end: EndReason::Stopped }));

    let platform = NullPlatform::default();
    let (session, again) = Session::connect(
        config(&store, server.address),
        &platform.view(),
        &platform,
        &mut || panic!("the secret must be enough, without a new code"),
        on_event,
    )
    .expect("reconnect with the secret");
    assert_eq!(again.secret, connected.secret);
    wait_for("frames after reconnecting", || platform.frames.load(Ordering::Relaxed) >= 10);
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
        &platform.view(),
        &platform,
        &mut || Some("000000".to_owned()),
        on_event.clone(),
    );
    let pin_was_shown = server.pins.recv_timeout(Duration::from_secs(5)).is_ok();
    assert!(pin_was_shown);
    assert_eq!(refused.err().map(|error| error.code()), Some("wrongPin".to_owned()));

    let (_first, _) = Session::connect(
        config(&store, server.address),
        &platform.view(),
        &platform,
        &mut || server.pins.recv_timeout(Duration::from_secs(5)).ok(),
        on_event.clone(),
    )
    .expect("premier client");
    // Only an authenticated client learns that the host is busy.
    let busy = Session::connect(
        config(&store, server.address),
        &platform.view(),
        &platform,
        &mut || server.pins.recv_timeout(Duration::from_secs(5)).ok(),
        on_event,
    );
    assert!(matches!(busy, Err(SessionError::Refused(ErrorKind::Busy))));
}

#[test]
fn streams_through_the_chosen_interface() {
    let server = start_server();
    let loopback = if_addrs::get_if_addrs()
        .unwrap()
        .into_iter()
        .find(|interface| interface.is_loopback() && interface.ip().is_ipv4())
        .expect("an IPv4 loopback interface")
        .name;
    let store = ClientStore::open(None);
    let missing = SessionConfig { interface: Some("no-such-interface".into()), ..config(&store, server.address) };
    let platform = NullPlatform::default();
    let error = Session::connect(missing, &platform.view(), &platform, &mut || None, Arc::new(|_| {})).err();
    assert!(matches!(error, Some(SessionError::Interface(_))), "{error:?}");

    let chosen = SessionConfig { interface: Some(loopback), ..config(&store, server.address) };
    let (session, _) = Session::connect(
        chosen,
        &platform.view(),
        &platform,
        &mut || server.pins.recv_timeout(Duration::from_secs(5)).ok(),
        Arc::new(|_| {}),
    )
    .expect("pairing and connection through the loopback interface");
    wait_for("frames through the chosen interface", || platform.frames.load(Ordering::Relaxed) >= 10);
    drop(session);
}

/// A host whose next version is ready; installing it fails once if asked.
struct FakeUpdates {
    state: Mutex<HostUpdateState>,
    channel: Mutex<String>,
    checks: Mutex<u32>,
    is_failing: bool,
}

impl HostUpdates for FakeUpdates {
    fn state(&self) -> HostUpdate {
        HostUpdate {
            current: "0.3.1".into(),
            state: self.state.lock().unwrap().clone(),
            channel: Some(self.channel.lock().unwrap().clone()),
        }
    }

    fn check(&self) {
        *self.checks.lock().unwrap() += 1;
    }

    fn install(&self) -> Result<(), String> {
        let (state, result) = if self.is_failing {
            (HostUpdateState::Failed { kind: "installFailed".into() }, Err("disk full".to_owned()))
        } else {
            (HostUpdateState::Installing { version: "0.4.0".into() }, Ok(()))
        };
        *self.state.lock().unwrap() = state;
        result
    }

    fn follow_channel(&self, channel: &str) -> Result<(), String> {
        *self.channel.lock().unwrap() = channel.to_owned();
        Ok(())
    }
}

fn host_updates(events: &Mutex<Vec<SessionEvent>>) -> Vec<HostUpdateState> {
    let events = events.lock().unwrap();
    events
        .iter()
        .filter_map(|event| match event {
            SessionEvent::HostUpdate { update } => Some(update.state.clone()),
            _ => None,
        })
        .collect()
}

fn watch_updating_host(is_failing: bool) -> (Arc<FakeUpdates>, Session, Arc<Mutex<Vec<SessionEvent>>>) {
    let updates = Arc::new(FakeUpdates {
        state: Mutex::new(HostUpdateState::Ready { version: "0.4.0".into() }),
        channel: Mutex::new("stable".into()),
        checks: Mutex::new(0),
        is_failing,
    });
    let server = start_server_with(Some(updates.clone()));
    let store = ClientStore::open(None);
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink = events.clone();
    let platform = NullPlatform::default();
    let (session, _) = Session::connect(
        config(&store, server.address),
        &platform.view(),
        &platform,
        &mut || server.pins.recv_timeout(Duration::from_secs(5)).ok(),
        Arc::new(move |event: SessionEvent| sink.lock().unwrap().push(event)),
    )
    .expect("pairing and connection");
    (updates, session, events)
}

#[test]
fn the_client_follows_and_installs_the_host_update() {
    let (updates, session, events) = watch_updating_host(false);
    wait_for("the host update state", || session.host_update().is_some());
    assert_eq!(host_updates(&events), [HostUpdateState::Ready { version: "0.4.0".into() }]);

    session.check_host_update().unwrap();
    wait_for("the check on the host", || *updates.checks.lock().unwrap() == 1);
    session.install_host_update().unwrap();
    wait_for("the install", || {
        host_updates(&events).contains(&HostUpdateState::Installing { version: "0.4.0".into() })
    });
}

#[test]
fn the_host_follows_the_channel_of_the_client() {
    let (_updates, session, _events) = watch_updating_host(false);
    let channel = || session.host_update().and_then(|update| update.channel);
    wait_for("the host's channel", || channel().as_deref() == Some("stable"));
    session.set_host_channel("beta").unwrap();
    wait_for("the client's channel on the host", || channel().as_deref() == Some("beta"));
}

#[test]
fn a_failed_host_install_keeps_the_stream() {
    let (_updates, session, events) = watch_updating_host(true);
    wait_for("the host update state", || session.host_update().is_some());
    session.install_host_update().unwrap();
    wait_for("the failure", || matches!(host_updates(&events).last(), Some(HostUpdateState::Failed { .. })));
    thread::sleep(Duration::from_millis(1500));
    assert!(!events.lock().unwrap().iter().any(|event| matches!(event, SessionEvent::Ended { .. })));
    drop(session);
    assert!(events.lock().unwrap().contains(&SessionEvent::Ended { end: EndReason::Stopped }));
}

#[test]
fn the_side_bars_hide_by_themselves_then_as_the_client_asks() {
    let server = start_server_showing(TestPatternBackend { side_bars: 960, ..TestPatternBackend::default() }, None);
    let store = ClientStore::open(None);
    let platform = NullPlatform::default();
    let crops = Arc::new(Mutex::new(Vec::new()));
    let sink = crops.clone();
    let (session, _) = Session::connect(
        config(&store, server.address),
        &platform.view(),
        &platform,
        &mut || server.pins.recv_timeout(Duration::from_secs(5)).ok(),
        Arc::new(move |event| {
            if let SessionEvent::Crop { crop } = event {
                sink.lock().unwrap().push(crop);
            }
        }),
    )
    .expect("pairing and connection");
    let has_crops = |expected: &[Crop]| crops.lock().unwrap().as_slice() == expected;
    let (cropped, whole) = (Crop { side: 960, found: 960 }, Crop { side: 0, found: 960 });
    wait_for("the automatic crop", || has_crops(&[cropped]));
    session.set_crop(CropRequest { is_automatic: true, side: Some(0) }).unwrap();
    wait_for("the whole picture", || has_crops(&[cropped, whole]));
    session.set_crop(CropRequest { is_automatic: false, side: Some(960) }).unwrap();
    wait_for("the crop by hand", || has_crops(&[cropped, whole, cropped]));
}

#[test]
fn frames_come_with_the_host_windows_while_the_desktop_is_hidden() {
    let server = start_server();
    let store = ClientStore::open(None);
    let platform = NullPlatform::default();
    let (session, _) = Session::connect(
        SessionConfig { hides_desktop: true, ..config(&store, server.address) },
        &platform.view(),
        &platform,
        &mut || server.pins.recv_timeout(Duration::from_secs(5)).ok(),
        Arc::new(|_| {}),
    )
    .expect("pairing and connection");
    let windows = || platform.last_layout.lock().unwrap().as_ref().map(|layout| layout.windows.clone());
    let is_playing = || {
        let index = platform.last_pattern_index.load(Ordering::Relaxed);
        (1..100_000).contains(&index)
    };
    wait_for("the windows", || windows() == Some(vec![test_pattern::WINDOW]) && is_playing());
    session.hide_desktop(false).unwrap();
    wait_for("the whole picture", || windows().is_none() && is_playing());
    session.hide_desktop(true).unwrap();
    wait_for("the windows again", || windows() == Some(vec![test_pattern::WINDOW]) && is_playing());
    session.tune_desktop(DesktopTuning { corner_radius: 12, ..DesktopTuning::default() }).unwrap();
    let rounder = HostWindow { radius: 12, ..test_pattern::WINDOW };
    wait_for("rounder windows", || windows() == Some(vec![rounder]) && is_playing());
}

#[test]
fn a_host_without_updates_refuses_update_requests() {
    let server = start_server();
    let store = ClientStore::open(None);
    let platform = NullPlatform::default();
    let (session, _) = Session::connect(
        config(&store, server.address),
        &platform.view(),
        &platform,
        &mut || server.pins.recv_timeout(Duration::from_secs(5)).ok(),
        Arc::new(|_| {}),
    )
    .expect("pairing and connection");
    thread::sleep(Duration::from_millis(1500));
    assert_eq!(session.host_update(), None);
    assert_eq!(session.install_host_update().unwrap_err().kind(), std::io::ErrorKind::Unsupported);
}

#[test]
fn forgetting_the_watching_client_ends_its_session() {
    let TestServer { address, pins, server } = start_server();
    let store = ClientStore::open(None);
    let platform = NullPlatform::default();
    let (ended, ends) = mpsc::channel();
    let ended = Mutex::new(ended);
    let (_session, _) = Session::connect(
        config(&store, address),
        &platform.view(),
        &platform,
        &mut || pins.recv_timeout(Duration::from_secs(5)).ok(),
        Arc::new(move |event| {
            if let SessionEvent::Ended { end } = event {
                let _ = ended.lock().unwrap().send(end);
            }
        }),
    )
    .expect("pairing and connection");
    server.forget_client("another client");
    assert!(ends.recv_timeout(Duration::from_millis(500)).is_err());
    server.forget_client(&server.paired_clients()[0].id);
    assert_ne!(ends.recv_timeout(Duration::from_secs(5)), Ok(EndReason::Stopped));
    wait_for("the end of the session", || server.active_session().is_none());
}
