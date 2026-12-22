//! The windows seen on the captured display, for [`crate::desktop_layout`], read on a thread of their own:
//! listing them takes a moment that the frames must not wait for.
//!
//! `EnumWindows` leaves out the system's own surfaces above the others (Start, search, notifications),
//! which `FindWindowExW` goes through: both are read. The secure desktop's windows are not listed, and
//! the client then shows the whole picture.

use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use miroar_protocol::layout::HostWindow;
use miroar_protocol::now_us;
use miroar_protocol::video::Resolution;
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::{
    DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DWMWA_VISIBLE_FRAME_BORDER_THICKNESS, DWMWINDOWATTRIBUTE,
    DwmGetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, HMONITOR, MONITORINFO};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow, SetThreadDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowExW, GWL_EXSTYLE, GWL_STYLE, GetClassNameW, GetLayeredWindowAttributes, GetWindowLongW,
    IsIconic, IsWindowVisible, IsZoomed, LWA_ALPHA, WS_CAPTION, WS_EX_LAYERED, WS_EX_TRANSPARENT, WS_THICKFRAME,
};
use windows::core::{BOOL, PCWSTR};

use super::desktop;
use crate::desktop_layout::{Bounds, DesktopWindow, History, Projection, is_snapped};

/// Without a new frame: a window's last move, or one that opened, is seen after this at most.
const IDLE_INTERVAL: Duration = Duration::from_millis(16);
/// The desktop itself, and its icons.
const DESKTOP_CLASSES: [&str; 2] = ["Progman", "WorkerW"];
const MENU_CLASS: &str = "#32768";
const TOOLTIP_CLASS: &str = "tooltips_class32";
/// What Windows 11 rounds, at 100 %.
const WINDOW_RADIUS: u32 = 8;
const TOOLTIP_RADIUS: u32 = 4;
const DEFAULT_DPI: u32 = 96;

#[derive(Default)]
struct State {
    history: History,
    has_new_frame: bool,
    is_stopped: bool,
}

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    changed: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// `false` once stopped.
    fn wait(&self) -> bool {
        let is_idle = |state: &mut State| !state.has_new_frame && !state.is_stopped;
        let (mut state, _) =
            self.changed.wait_timeout_while(self.lock(), IDLE_INTERVAL, is_idle).unwrap_or_else(|e| e.into_inner());
        state.has_new_frame = false;
        !state.is_stopped
    }
}

/// Follows the windows until dropped.
pub struct WindowTracker {
    shared: Arc<Shared>,
    handle: Option<JoinHandle<()>>,
}

impl WindowTracker {
    /// `monitor`: the captured display's HMONITOR; `stream`: the size it is sent at.
    pub fn start(monitor: isize, stream: Resolution) -> std::io::Result<Self> {
        let shared = Arc::new(Shared::default());
        let thread_shared = shared.clone();
        let handle = thread::Builder::new()
            .name("miroar-windows".to_owned())
            .spawn(move || follow(&thread_shared, WindowReader::new(monitor, stream)))?;
        Ok(Self { shared, handle: Some(handle) })
    }

    /// The desktop was just composed: the windows are read now, for the next frame.
    pub fn frame_shown(&self) {
        self.shared.lock().has_new_frame = true;
        self.shared.changed.notify_one();
    }

    /// The windows of the frame shown at `time_us` on the server clock, or the latest ones.
    pub fn windows(&self, time_us: Option<u64>) -> Option<Vec<HostWindow>> {
        let state = self.shared.lock();
        let windows = match time_us {
            Some(time_us) => state.history.at(time_us),
            None => state.history.latest(),
        };
        windows.map(<[HostWindow]>::to_vec)
    }
}

impl Drop for WindowTracker {
    fn drop(&mut self) {
        self.shared.lock().is_stopped = true;
        self.shared.changed.notify_one();
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn follow(shared: &Shared, mut reader: WindowReader) {
    // SAFETY: only changes this thread's DPI awareness, so that every rectangle is in physical pixels.
    unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let mut times = ReadTimes::default();
    while shared.wait() {
        let start = Instant::now();
        let at_us = now_us();
        let windows = reader.read();
        times.record(start.elapsed());
        shared.lock().history.record(at_us, windows);
    }
    times.log();
}

#[derive(Default)]
struct ReadTimes {
    count: u32,
    total: Duration,
    longest: Duration,
}

impl ReadTimes {
    fn record(&mut self, length: Duration) {
        self.count = self.count.saturating_add(1);
        self.total += length;
        self.longest = self.longest.max(length);
    }

    fn log(&self) {
        log::info!(
            "Desktop shown again after {} readings of the windows, {:.2} ms each on average, {:.2} ms at most",
            self.count,
            self.total.as_secs_f64() * 1000.0 / f64::from(self.count.max(1)),
            self.longest.as_secs_f64() * 1000.0
        );
    }
}

struct WindowReader {
    monitor: isize,
    stream: Resolution,
    /// Windows 11: older versions draw square windows.
    has_rounded_corners: Option<bool>,
    is_attached: bool,
    is_logged: bool,
}

impl WindowReader {
    fn new(monitor: isize, stream: Resolution) -> Self {
        Self { monitor, stream, has_rounded_corners: None, is_attached: false, is_logged: false }
    }

    /// From front to back; `None` when they cannot be read, or on the secure desktop.
    fn read(&mut self) -> Option<Vec<HostWindow>> {
        if !desktop::is_user_desktop_shown() {
            self.is_attached = false;
            return None;
        }
        if !self.is_attached {
            desktop::attach_to_input_desktop();
            self.is_attached = true;
        }
        let (display, work_area) = self.monitor_bounds()?;
        let mut desktop = Vec::new();
        for window in visible_windows()? {
            let class = class_name(window);
            let Some(bounds) = shown_bounds(window, &class).filter(|bounds| bounds.intersects(&display)) else {
                continue;
            };
            if !self.is_logged {
                log::info!("Window kept while the desktop is hidden: {class:?} at {bounds:?}");
            }
            desktop.push(DesktopWindow { bounds, radius: self.radius(window, &class, &bounds, &work_area) });
        }
        self.is_logged = true;
        Some(Projection::new(display, self.stream).windows(&desktop))
    }

    /// The display, and what the taskbar leaves of it.
    fn monitor_bounds(&self) -> Option<(Bounds, Bounds)> {
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        // SAFETY: `info` is writable and tells its size; a display unplugged meanwhile only fails.
        let is_read = unsafe { GetMonitorInfoW(HMONITOR(self.monitor as *mut _), &mut info) };
        is_read.as_bool().then(|| (to_bounds(&info.rcMonitor), to_bounds(&info.rcWork)))
    }

    fn radius(&mut self, window: HWND, class: &str, bounds: &Bounds, work_area: &Bounds) -> u32 {
        let has_rounded_corners = *self
            .has_rounded_corners
            .get_or_insert_with(|| attribute::<u32>(window, DWMWA_VISIBLE_FRAME_BORDER_THICKNESS).is_some());
        let radius = match class {
            MENU_CLASS => WINDOW_RADIUS,
            TOOLTIP_CLASS => TOOLTIP_RADIUS,
            _ if has_frame(window) && !is_snapped(bounds, work_area) => WINDOW_RADIUS,
            _ => 0,
        };
        // SAFETY: no pointer involved; 0 for a window closed meanwhile.
        let dpi = unsafe { GetDpiForWindow(window) }.max(DEFAULT_DPI);
        if has_rounded_corners { radius * dpi / DEFAULT_DPI } else { 0 }
    }
}

/// Every visible top-level window, from front to back.
fn visible_windows() -> Option<Vec<HWND>> {
    let mut listed: Vec<HWND> = Vec::new();
    // SAFETY: `add_window` only receives this vector, which outlives the call.
    unsafe { EnumWindows(Some(add_window), LPARAM((&raw mut listed) as isize)) }.ok()?;
    let mut known: Vec<isize> = listed.iter().map(|window| window.0 as isize).collect();
    known.sort_unstable();
    let mut windows: Vec<HWND> = system_windows()
        .filter(|window| known.binary_search(&(window.0 as isize)).is_err() && is_visible(*window))
        .collect();
    windows.extend(listed.into_iter().filter(|window| is_visible(*window)));
    Some(windows)
}

/// Stops early if a window closes meanwhile: the next reading has the rest.
fn system_windows() -> impl Iterator<Item = HWND> {
    // SAFETY: no pointer is passed; an invalid previous window only ends the list.
    let next = |previous| unsafe { FindWindowExW(None, previous, PCWSTR::null(), PCWSTR::null()) }.ok();
    std::iter::successors(next(None), move |previous| next(Some(*previous)))
}

unsafe extern "system" fn add_window(window: HWND, windows: LPARAM) -> BOOL {
    // SAFETY: `visible_windows` passes its vector, borrowed by nothing else during the enumeration.
    unsafe { &mut *(windows.0 as *mut Vec<HWND>) }.push(window);
    BOOL::from(true)
}

fn is_visible(window: HWND) -> bool {
    // SAFETY: no pointer involved; a window closed meanwhile is not visible.
    unsafe { IsWindowVisible(window).as_bool() && !IsIconic(window).as_bool() }
}

/// What shows of the window on the desktop; `None` for the desktop itself, and for what only seems open:
/// apps kept in the background, and the empty surfaces that programs lay over the screen.
fn shown_bounds(window: HWND, class: &str) -> Option<Bounds> {
    let is_cloaked = attribute::<u32>(window, DWMWA_CLOAKED).is_some_and(|reason| reason != 0);
    if is_cloaked || DESKTOP_CLASSES.contains(&class) || is_see_through(window) {
        return None;
    }
    let bounds = to_bounds(&attribute::<RECT>(window, DWMWA_EXTENDED_FRAME_BOUNDS)?);
    (!bounds.is_empty()).then_some(bounds)
}

fn is_see_through(window: HWND) -> bool {
    // SAFETY: no pointer involved; 0 for a window closed meanwhile.
    let style = unsafe { GetWindowLongW(window, GWL_EXSTYLE) } as u32;
    if style & WS_EX_LAYERED.0 == 0 {
        return false;
    }
    let (mut alpha, mut flags) = (u8::MAX, LWA_ALPHA);
    // SAFETY: both outputs are writable; fails for a window that draws its own transparency.
    let has_alpha = unsafe { GetLayeredWindowAttributes(window, None, Some(&mut alpha), Some(&mut flags)) }.is_ok();
    style & WS_EX_TRANSPARENT.0 != 0 || (has_alpha && flags.contains(LWA_ALPHA) && alpha == 0)
}

fn has_frame(window: HWND) -> bool {
    // SAFETY: no pointer involved; 0 for a window closed meanwhile.
    let (style, is_maximized) = unsafe { (GetWindowLongW(window, GWL_STYLE) as u32, IsZoomed(window).as_bool()) };
    !is_maximized && (style & WS_THICKFRAME.0 != 0 || style & WS_CAPTION.0 == WS_CAPTION.0)
}

fn class_name(window: HWND) -> String {
    let mut name = [0u16; 128];
    // SAFETY: `name` is writable for its length.
    let len = unsafe { GetClassNameW(window, &mut name) };
    String::from_utf16_lossy(&name[..usize::try_from(len).unwrap_or(0)])
}

/// `T` must be the attribute's type.
fn attribute<T: Copy + Default>(window: HWND, kind: DWMWINDOWATTRIBUTE) -> Option<T> {
    let mut value = T::default();
    // SAFETY: `value` is writable for the size given; DWM refuses a size that is not the attribute's.
    unsafe { DwmGetWindowAttribute(window, kind, (&raw mut value).cast(), size_of::<T>() as u32) }.ok()?;
    Some(value)
}

fn to_bounds(rect: &RECT) -> Bounds {
    Bounds { left: rect.left, top: rect.top, right: rect.right, bottom: rect.bottom }
}
