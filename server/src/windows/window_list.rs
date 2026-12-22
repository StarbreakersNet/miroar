//! The windows seen on the captured display, for [`crate::desktop_layout`], read on a thread of their own:
//! listing them takes a moment that the frames must not wait for.
//!
//! `EnumWindows` leaves out the system's own surfaces above the others (Start, search, notifications),
//! which `FindWindowExW` goes through: both are read. The secure desktop's windows are not listed, and
//! the client then shows the whole picture. Some of these surfaces are larger than what they draw:
//! [`super::surfaces`] tells the rest.
//!
//! Windows places the windows of an image when it starts to compose it, up to a whole frame after the last
//! one was captured. While one moves, their places alone, which take no time, are read all along.

use std::collections::HashSet;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use miroar_protocol::desktop_tuning::DesktopTuning;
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
    GetWindowRect, IsIconic, IsWindowVisible, IsZoomed, LWA_ALPHA, WS_CAPTION, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_THICKFRAME,
};
use windows::core::{BOOL, PCWSTR};

use super::desktop;
use super::surfaces::{self, OpenSurface, SurfaceReader};
use crate::desktop_layout::{Bounds, DesktopWindow, History, Projection, is_snapped};
use crate::surface_outline::{Reading, Surface, is_shown_whole};

/// Without a new frame: a window's last move, or one that opened, is seen after this at most.
const IDLE_INTERVAL: Duration = Duration::from_millis(16);
const MOVING_INTERVAL: Duration = Duration::from_millis(1);
/// How long a window that stopped is still followed closely: a hand often pauses.
const MOVING_FOR: Duration = Duration::from_millis(200);
/// The desktop itself, and its icons.
const DESKTOP_CLASSES: [&str; 2] = ["Progman", "WorkerW"];
/// The system's surfaces and the modern apps' popups, larger than what they draw.
const SURFACE_CLASS: &str = "Windows.UI.Core.CoreWindow";
const MENU_CLASS: &str = "#32768";
const TOOLTIP_CLASS: &str = "tooltips_class32";
const DEFAULT_DPI: u32 = 96;
/// Programs give this opacity to a window that must catch the mouse without being seen: with none at all,
/// clicks would go through it.
const INVISIBLE_ALPHA: u8 = 4;
/// The tooltips and menus of modern apps and of the taskbar, with room for their shadow around them.
const POPUP_CLASS: &str = "Xaml_WindowedPopup";
const POPUP_BRIDGE_CLASS: &str = "PopupWindowSiteBridge";
/// Of the system, but as large as what they draw: the taskbar, and the older menus and tooltips.
const FILLED_CLASSES: [&str; 4] = ["Shell_TrayWnd", "Shell_SecondaryTrayWnd", MENU_CLASS, TOOLTIP_CLASS];
/// In pixels at 100 %.
const TALLEST_TOOLTIP: u32 = 48;

#[derive(Default)]
struct State {
    history: History,
    has_new_frame: bool,
    is_stopped: bool,
    tuning: DesktopTuning,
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

    /// Whether a new frame came, or nothing for a while; `None` once stopped.
    fn wait_moving(&self) -> Option<bool> {
        thread::sleep(MOVING_INTERVAL);
        let mut state = self.lock();
        (!state.is_stopped).then(|| std::mem::take(&mut state.has_new_frame))
    }

    /// The same without any window moving: waits for one or the other.
    fn wait_idle(&self) -> Option<bool> {
        let is_idle = |state: &mut State| !state.has_new_frame && !state.is_stopped;
        let (mut state, _) =
            self.changed.wait_timeout_while(self.lock(), IDLE_INTERVAL, is_idle).unwrap_or_else(|e| e.into_inner());
        state.has_new_frame = false;
        (!state.is_stopped).then_some(true)
    }
}

/// Follows the windows until dropped.
pub struct WindowTracker {
    shared: Arc<Shared>,
    handle: Option<JoinHandle<()>>,
}

impl WindowTracker {
    /// `monitor`: the captured display's HMONITOR; `stream`: the size it is sent at.
    pub fn start(monitor: isize, stream: Resolution, tuning: DesktopTuning) -> std::io::Result<Self> {
        let shared = Arc::new(Shared::default());
        shared.lock().tuning = tuning;
        let thread_shared = shared.clone();
        let handle = thread::Builder::new()
            .name("miroar-windows".to_owned())
            .spawn(move || follow(&thread_shared, WindowReader::new(monitor, stream)))?;
        Ok(Self { shared, handle: Some(handle) })
    }

    /// From the next reading of the windows on.
    pub fn tune(&self, tuning: DesktopTuning) {
        self.shared.lock().tuning = tuning;
    }

    /// The desktop was just composed: the windows are read now, for the next frame.
    pub fn frame_shown(&self) {
        self.shared.lock().has_new_frame = true;
        self.shared.changed.notify_one();
    }

    pub fn read(&self, reading: impl FnOnce(&History)) {
        reading(&self.shared.lock().history);
    }

    /// What the windows covered between two moments of the server clock, or the latest ones.
    pub fn windows(&self, between: Option<(u64, u64)>) -> Option<Vec<HostWindow>> {
        let state = self.shared.lock();
        match between {
            Some((from_us, to_us)) => state.history.covered(from_us, to_us),
            None => state.history.latest().map(<[HostWindow]>::to_vec),
        }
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
    let (mut moved_at, mut listed_at): (Option<Instant>, Option<Instant>) = (None, None);
    loop {
        let is_moving = moved_at.is_some_and(|moved_at| moved_at.elapsed() < MOVING_FOR);
        let Some(is_due) = (if is_moving { shared.wait_moving() } else { shared.wait_idle() }) else {
            break;
        };
        let start = Instant::now();
        if is_due || listed_at.is_none_or(|listed_at| listed_at.elapsed() >= IDLE_INTERVAL) {
            reader.tuning = shared.lock().tuning;
            reader.list();
            listed_at = Some(start);
            times.record(start.elapsed());
        }
        let at_us = now_us();
        if reader.follow_places() {
            moved_at = Some(start);
        }
        let windows = reader.windows();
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

struct KeptWindow {
    window: HWND,
    /// The whole window, invisible edges included: what Windows gives at once.
    frame: Bounds,
    shown: DesktopWindow,
}

impl KeptWindow {
    /// While it moves, its other bounds come from DWM, which may still have the former ones.
    fn moved_to(&self, frame: &Bounds) -> DesktopWindow {
        DesktopWindow { bounds: self.shown.bounds.moved(&self.frame, frame), ..self.shown }
    }
}

struct WindowReader {
    monitor: isize,
    stream: Resolution,
    tuning: DesktopTuning,
    /// Windows 11: older versions draw square windows.
    has_rounded_corners: bool,
    is_attached: bool,
    logged_classes: HashSet<String>,
    surfaces: SurfaceReader,
    /// The display and its windows, from front to back; `None` when they cannot be read, or on the secure
    /// desktop.
    listed: Option<(Bounds, Vec<KeptWindow>)>,
}

impl WindowReader {
    fn new(monitor: isize, stream: Resolution) -> Self {
        Self {
            monitor,
            stream,
            tuning: DesktopTuning::default(),
            has_rounded_corners: false,
            is_attached: false,
            logged_classes: HashSet::new(),
            surfaces: SurfaceReader::start(),
            listed: None,
        }
    }

    fn list(&mut self) {
        self.listed = self.read();
    }

    /// Returns whether a window moved since the last reading.
    fn follow_places(&mut self) -> bool {
        let mut has_moved = false;
        for kept in self.listed.iter_mut().flat_map(|(_, windows)| windows) {
            if let Some(frame) = frame_bounds(kept.window).filter(|frame| *frame != kept.frame) {
                kept.shown = kept.moved_to(&frame);
                kept.frame = frame;
                has_moved = true;
            }
        }
        has_moved
    }

    fn windows(&self) -> Option<Vec<HostWindow>> {
        let (display, windows) = self.listed.as_ref()?;
        let desktop: Vec<DesktopWindow> = windows.iter().map(|kept| kept.shown).collect();
        Some(Projection::new(*display, self.stream).windows(&desktop))
    }

    fn read(&mut self) -> Option<(Bounds, Vec<KeptWindow>)> {
        if !desktop::is_user_desktop_shown() {
            self.is_attached = false;
            return None;
        }
        if !self.is_attached {
            desktop::attach_to_input_desktop();
            self.is_attached = true;
        }
        let (display, work_area) = self.monitor_bounds()?;
        let previous = self.listed.take().map(|(_, windows)| windows).unwrap_or_default();
        let (mut kept, mut open, mut places) = (Vec::new(), Vec::new(), Vec::new());
        for window in visible_windows()? {
            let class = class_name(window);
            let Some(frame) = frame_bounds(window) else {
                continue;
            };
            let Some(bounds) = shown_bounds(window, &class).filter(|bounds| bounds.intersects(&display)) else {
                continue;
            };
            let shown = match previous.iter().find(|kept| kept.window == window) {
                Some(kept) if kept.frame != frame && kept.frame.has_size_of(&frame) => kept.moved_to(&frame),
                _ => self.shape(window, &class, bounds, &work_area),
            };
            if self.logged_classes.insert(class.clone()) {
                log::info!("Window kept while the desktop is hidden: {class:?} at {bounds:?}, shown as {shown:?}");
            }
            if let Some(surface) = self.surface(window, &class, bounds, work_area) {
                open.push(OpenSurface { window: window.0 as isize, class, surface });
                places.push(kept.len());
            }
            kept.push(KeptWindow { window, frame, shown });
        }
        self.outline_surfaces(&mut kept, open, &places);
        Some((display, kept))
    }

    /// `None` for a window that draws all of its bounds.
    fn surface(&self, window: HWND, class: &str, bounds: Bounds, work_area: Bounds) -> Option<Surface> {
        // SAFETY: no pointer involved; a window closed meanwhile is not maximized.
        let is_maximized = unsafe { IsZoomed(window).as_bool() };
        if is_maximized || has_frame(window) || FILLED_CLASSES.contains(&class) {
            return None;
        }
        let is_popup = class.starts_with(POPUP_CLASS) || class.contains(POPUP_BRIDGE_CLASS);
        let scale = dpi(window) as f32 / DEFAULT_DPI as f32;
        (is_popup || surfaces::is_from_the_shell(window)).then_some(Surface { bounds, work_area, scale, is_popup })
    }

    /// `places`: those of the `open` surfaces among the `kept` windows.
    fn outline_surfaces(&self, kept: &mut Vec<KeptWindow>, open: Vec<OpenSurface>, places: &[usize]) {
        let surfaces: Vec<Surface> = open.iter().map(|open| open.surface).collect();
        let readings = self.surfaces.follow(open);
        for ((&place, &reading), surface) in places.iter().zip(&readings).zip(&surfaces).rev() {
            if let Reading::Known(outline) = reading {
                kept[place].shown = self.outlined(&kept[place], outline);
            } else if !is_shown_whole(reading, surface.covers_display(), readings.iter().copied()) {
                kept.remove(place);
            } else if !surface.covers_display() {
                kept[place].shown = self.outlined(&kept[place], surface.content());
            }
        }
    }

    fn outlined(&self, window: &KeptWindow, outline: Bounds) -> DesktopWindow {
        let height = (outline.bottom - outline.top) as u32 * DEFAULT_DPI / dpi(window.window);
        let radius = if height < TALLEST_TOOLTIP { self.tooltip_radius() } else { self.tuning.panel_radius };
        let bounds = trimmed(outline, self.tuning.panel_trim.into()).common(&window.shown.bounds);
        DesktopWindow { bounds, radius: self.scaled_radius(window.window, radius) }
    }

    /// Windows rounds them half as much as a menu.
    fn tooltip_radius(&self) -> u8 {
        self.tuning.panel_radius / 2
    }

    fn scaled_radius(&self, window: HWND, radius: u8) -> u32 {
        if self.has_rounded_corners { u32::from(radius) * dpi(window) / DEFAULT_DPI } else { 0 }
    }

    /// The display, and what the taskbar leaves of it.
    fn monitor_bounds(&self) -> Option<(Bounds, Bounds)> {
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        // SAFETY: `info` is writable and tells its size; a display unplugged meanwhile only fails.
        let is_read = unsafe { GetMonitorInfoW(HMONITOR(self.monitor as *mut _), &mut info) };
        is_read.as_bool().then(|| (to_bounds(&info.rcMonitor), to_bounds(&info.rcWork)))
    }

    /// The window without what lets the desktop show: its border, and the outside of its corners.
    fn shape(&mut self, window: HWND, class: &str, bounds: Bounds, work_area: &Bounds) -> DesktopWindow {
        let border = attribute::<u32>(window, DWMWA_VISIBLE_FRAME_BORDER_THICKNESS);
        self.has_rounded_corners |= border.is_some();
        let has_frame = has_frame(window);
        let is_rounded = (has_frame || is_borderless_app(window, class)) && !is_snapped(&bounds, work_area);
        let (radius, trim) = match class {
            MENU_CLASS => (self.tuning.panel_radius, self.tuning.panel_trim),
            TOOLTIP_CLASS => (self.tooltip_radius(), self.tuning.panel_trim),
            _ if is_rounded => (self.tuning.corner_radius, self.tuning.edge_trim),
            _ if has_frame => (0, self.tuning.edge_trim),
            _ => return DesktopWindow { bounds, radius: 0 },
        };
        let border = border.map_or(1, |border| border.clamp(1, 4) as i32);
        let bounds = trimmed(bounds, (border + i32::from(trim)).max(0));
        DesktopWindow { bounds, radius: self.scaled_radius(window, radius) }
    }
}

/// Whole if nothing would be left.
fn trimmed(bounds: Bounds, trim: i32) -> Bounds {
    let inside = bounds.inside(trim);
    if inside.is_empty() { bounds } else { inside }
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
    style & WS_EX_TRANSPARENT.0 != 0 || (has_alpha && flags.contains(LWA_ALPHA) && alpha <= INVISIBLE_ALPHA)
}

fn dpi(window: HWND) -> u32 {
    // SAFETY: no pointer involved; 0 for a window closed meanwhile.
    unsafe { GetDpiForWindow(window) }.max(DEFAULT_DPI)
}

fn has_frame(window: HWND) -> bool {
    // SAFETY: no pointer involved; 0 for a window closed meanwhile.
    let (style, is_maximized) = unsafe { (GetWindowLongW(window, GWL_STYLE) as u32, IsZoomed(window).as_bool()) };
    !is_maximized && (style & WS_THICKFRAME.0 != 0 || style & WS_CAPTION.0 == WS_CAPTION.0)
}

/// An app without any system frame, not a surface laid over the desktop such as a notification. Windows does
/// not tell whether it rounded it: a corner cut for nothing shows less than a point of desktop.
fn is_borderless_app(window: HWND, class: &str) -> bool {
    // SAFETY: no pointer involved; 0 for a window closed meanwhile.
    let (style, is_maximized) = unsafe { (GetWindowLongW(window, GWL_EXSTYLE) as u32, IsZoomed(window).as_bool()) };
    let overlay = WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0 | WS_EX_TOPMOST.0;
    class != SURFACE_CLASS && !is_maximized && style & overlay == 0
}

fn frame_bounds(window: HWND) -> Option<Bounds> {
    let mut frame = RECT::default();
    // SAFETY: `frame` is writable; fails for a window closed meanwhile.
    unsafe { GetWindowRect(window, &mut frame) }.ok()?;
    Some(to_bounds(&frame))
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

pub fn to_bounds(rect: &RECT) -> Bounds {
    Bounds { left: rect.left, top: rect.top, right: rect.right, bottom: rect.bottom }
}
