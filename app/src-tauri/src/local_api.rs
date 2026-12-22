//! Answers the commands of other apps (`miroar watch …`, see `cli`) in client mode, as the window's
//! buttons would.

use std::net::SocketAddr;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use miroar_client_core::actions::Point;
use miroar_client_core::hosts::{self, FoundHost, LookupError};
use miroar_client_core::local_api::{
    self, HostLine, LocalApi, LocateRequest, Reply, Request, Status, WatchRequest, WatchedHost,
};
use miroar_client_core::store::HostEntry;
use tauri::{AppHandle, Manager};

use crate::commands::Store;
use crate::discovery::{self, LocalNetwork};
use crate::session::{self, WatchOptions};

const DISCOVERY_WAIT: Duration = Duration::from_secs(3);
const DISCOVERY_POLL: Duration = Duration::from_millis(250);

const REPLY_WAIT: Duration = Duration::from_secs(2);

pub fn start(app: &AppHandle) {
    let Some(path) = local_api::default_path() else {
        log::warn!("Commands from other apps unavailable: no data folder");
        return;
    };
    let handle = app.clone();
    match local_api::serve(&path, Arc::new(move |request| answer(&handle, request))) {
        Ok(api) => {
            app.manage(api);
        }
        Err(error) => log::warn!("Commands from other apps unavailable: {error}"),
    }
}

/// Before quitting: the command that ended the session gets its reply.
pub fn wait_replies(app: &AppHandle) {
    if let Some(api) = app.try_state::<LocalApi>() {
        api.wait_replies(REPLY_WAIT);
    }
}

fn answer(app: &AppHandle, request: Request) -> Reply {
    log::info!("Command from another app: {request:?}");
    let reply = match request {
        Request::Watch(watch) => watch_host(app, &watch),
        Request::Locate(request) => return locate(app, &request),
        Request::Stop => {
            session::stop(app);
            Ok(Reply::Done)
        }
        Request::Status => Ok(Reply::Status(status(app))),
        Request::Hosts => Ok(Reply::Hosts { hosts: host_lines(app) }),
    };
    reply.unwrap_or_else(|message| {
        log::warn!("Command failed: {message}");
        Reply::Failed { message }
    })
}

fn watch_host(app: &AppHandle, watch: &WatchRequest) -> Result<Reply, String> {
    let address = resolve_host(app, &watch.host)?;
    let display = match &watch.display {
        Some(query) => Some(resolve_display(app, address, query)?),
        None => None,
    };
    let is_watched = session::watched(app).is_some_and(|info| info.address == address);
    if is_watched && display.is_none() && watch.window.is_none() {
        return Ok(Reply::Done);
    }
    let options = WatchOptions { display, window: watch.window };
    session::watch(app, address, &options).map(|_| Reply::Done).map_err(|error| error.message().to_owned())
}

/// Having no answer is ordinary: the tool asks each time it comes back, stream or not.
fn locate(app: &AppHandle, request: &LocateRequest) -> Reply {
    find_point(app, request).unwrap_or_else(|message| {
        log::debug!("No point to give: {message}");
        Reply::Failed { message }
    })
}

fn find_point(app: &AppHandle, request: &LocateRequest) -> Result<Reply, String> {
    let info = session::watched(app).ok_or("no host is watched")?;
    let host = saved_host(app, info.address);
    if let Some(query) = &request.host
        && !host.as_ref().is_some_and(|host| hosts::is_named(query, host))
    {
        return Err(format!("the watched host is not {query:?}"));
    }
    if let (Some(query), Some(watched)) = (&request.display, &info.display) {
        let displays = host.map(|host| host.displays).unwrap_or_default();
        let id = hosts::find_display(query, &displays).map_or(query, |display| &display.id);
        if id != watched {
            return Err(format!("display {query:?} is not the one watched"));
        }
    }
    let view = session::stream_view(app).ok_or("no host is watched")?;
    let point = view
        .screen_point(Point { x: request.x, y: request.y })
        .ok_or("this point of the stream is not visible on this client")?;
    Ok(Reply::Point { x: point.at.x, y: point.at.y, display: point.display })
}

/// An announced host not saved yet is saved, as the window's "Add" button does.
fn resolve_host(app: &AppHandle, query: &str) -> Result<SocketAddr, String> {
    match find_host(app, query).map_err(|error| error.to_string())? {
        FoundHost::Saved(address) => Ok(address),
        FoundHost::Announced(host) => {
            let store = app.state::<Store>();
            let mut store = store.lock();
            store.add_host(&host.name, host.address, Some(&host.server_id));
            discovery::relay_hosts(app, store.hosts());
            Ok(host.address)
        }
    }
}

/// Hosts are heard a moment after the app starts, when a command has just started it.
fn find_host(app: &AppHandle, query: &str) -> Result<FoundHost, LookupError> {
    let deadline = Instant::now() + DISCOVERY_WAIT;
    loop {
        let saved = app.state::<Store>().lock().hosts();
        let announced = app.state::<LocalNetwork>().hosts();
        match hosts::find(query, &saved, &announced) {
            Err(LookupError::Unknown(_)) if Instant::now() < deadline => thread::sleep(DISCOVERY_POLL),
            result => return result,
        }
    }
}

fn resolve_display(app: &AppHandle, address: SocketAddr, query: &str) -> Result<String, String> {
    let displays = saved_host(app, address).map(|host| host.displays).unwrap_or_default();
    if displays.is_empty() {
        return Err("the host's displays are known after a first connection: watch it once without --display".into());
    }
    hosts::find_display(query, &displays).map(|display| display.id.clone()).ok_or_else(|| {
        let names: Vec<String> = displays
            .iter()
            .enumerate()
            .map(|(index, display)| match display.name.as_str() {
                "" => (index + 1).to_string(),
                name => format!("{} {name:?}", index + 1),
            })
            .collect();
        format!("no display {query:?} on this host; its displays: {}", names.join(", "))
    })
}

fn saved_host(app: &AppHandle, address: SocketAddr) -> Option<HostEntry> {
    app.state::<Store>().lock().hosts().into_iter().find(|host| host.address == address)
}

fn status(app: &AppHandle) -> Status {
    let watching = session::watched(app).map(|info| {
        let host = saved_host(app, info.address);
        let display = info.display.as_ref().and_then(|id| {
            let displays = host.as_ref()?.displays.as_slice();
            displays.iter().find(|display| &display.id == id).map(|display| display.name.clone())
        });
        WatchedHost {
            name: host.map_or(info.server_name, |host| host.name),
            address: info.address,
            display: display.or(info.display),
        }
    });
    Status { watching, connecting: session::connecting(app) }
}

fn host_lines(app: &AppHandle) -> Vec<HostLine> {
    let saved = app.state::<Store>().lock().hosts();
    let announced = app.state::<LocalNetwork>().hosts();
    let is_announced = |host: &HostEntry| {
        announced.iter().any(|found| Some(&found.server_id) == host.server_id.as_ref() || found.address == host.address)
    };
    let mut lines: Vec<HostLine> = saved
        .iter()
        .map(|host| HostLine {
            name: host.name.clone(),
            address: host.address,
            id: host.server_id.clone(),
            is_saved: true,
            is_paired: host.is_paired,
            is_on_local_network: is_announced(host),
        })
        .collect();
    let is_saved = |found: &&miroar_client_core::discovery::DiscoveredHost| {
        saved.iter().any(|host| host.server_id.as_ref() == Some(&found.server_id) || host.address == found.address)
    };
    lines.extend(announced.iter().filter(|found| !is_saved(found)).map(|found| HostLine {
        name: found.name.clone(),
        address: found.address,
        id: Some(found.server_id.clone()),
        is_saved: false,
        is_paired: false,
        is_on_local_network: true,
    }));
    lines
}
