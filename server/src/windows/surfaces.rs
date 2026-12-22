//! Reads what the system's surfaces draw inside their windows, for [`crate::surface_outline`]. Each question
//! waits for the program that draws the surface: they are asked on a thread of their own, only while one is
//! open.

use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, HWND};
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation8, IUIAutomation2, IUIAutomationElement, IUIAutomationTreeWalker,
};
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext};
use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;
use windows::core::PWSTR;

use super::desktop;
use super::window_list::to_bounds;
use crate::desktop_layout::Bounds;
use crate::surface_outline::{Element, Reading, Surface, outline};

/// A surface that just opened is still laying itself out.
const OPENING_INTERVAL: Duration = Duration::from_millis(30);
const OPENING_FOR: Duration = Duration::from_millis(500);
const OPEN_INTERVAL: Duration = Duration::from_millis(200);
/// For the program that draws the surface to answer.
const ANSWER_TIMEOUT_MS: u32 = 500;
/// Tooltips are windows of their own, opened again and again.
const REMEMBERED: usize = 64;
/// Enough to tell why a surface is badly cut, without filling the log.
const MOST_DESCRIPTIONS: u8 = 3;
const MOST_DESCRIBED: usize = 60;
/// More are never needed to tell where a panel is.
const MOST_CHILDREN: usize = 100;
const SHELL_PROGRAMS: [&str; 7] = [
    "explorer.exe",
    "searchapp.exe",
    "searchhost.exe",
    "shellexperiencehost.exe",
    "shellhost.exe",
    "startmenuexperiencehost.exe",
    "textinputhost.exe",
];

#[derive(Debug, Clone)]
pub struct OpenSurface {
    /// Its HWND.
    pub window: isize,
    pub class: String,
    pub surface: Surface,
}

struct Known {
    bounds: Bounds,
    asked_at: Instant,
    /// `None` until read, then `Some(None)` if the elements do not tell.
    outline: Option<Option<Bounds>>,
}

#[derive(Default)]
struct State {
    open: Vec<OpenSurface>,
    known: HashMap<isize, Known>,
    is_stopped: bool,
}

impl State {
    fn reading(&mut self, open: &OpenSurface) -> Reading {
        let bounds = open.surface.bounds;
        let was_open = self.open.iter().any(|other| other.window == open.window);
        let unread = Known { bounds, asked_at: Instant::now(), outline: None };
        let known = self.known.entry(open.window).or_insert(Known { ..unread });
        let is_outlined = matches!(known.outline, Some(Some(_)));
        if !known.bounds.has_size_of(&bounds) || (!was_open && !is_outlined) {
            *known = unread;
        }
        match known.outline {
            Some(Some(outline)) => Reading::Known(outline.moved(&known.bounds, &bounds)),
            Some(None) => Reading::Unknown,
            None => Reading::Pending(known.asked_at.elapsed()),
        }
    }

    /// Returns whether it tells something new.
    fn learn(&mut self, open: &OpenSurface, outline: Option<Bounds>) -> bool {
        let Some(known) = self.known.get_mut(&open.window) else {
            return false;
        };
        let bounds = open.surface.bounds;
        let is_worse = outline.is_none() && matches!(known.outline, Some(Some(_)));
        if !known.bounds.has_size_of(&bounds) || is_worse {
            return false;
        }
        let is_new = known.outline != Some(outline);
        if is_new {
            log::info!("Surface of the system {:?} at {bounds:?}, draws {outline:?}", open.class);
        }
        (known.bounds, known.outline) = (bounds, Some(outline));
        is_new
    }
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

    /// `None` once stopped.
    fn wait_open(&self) -> Option<Vec<OpenSurface>> {
        let is_idle = |state: &mut State| state.open.is_empty() && !state.is_stopped;
        let state = self.changed.wait_while(self.lock(), is_idle).unwrap_or_else(|e| e.into_inner());
        (!state.is_stopped).then(|| state.open.clone())
    }

    /// Until the next reading, or another surface opens.
    fn pause(&self, length: Duration, read: &[isize]) {
        let has_all =
            |state: &mut State| !state.is_stopped && state.open.iter().all(|surface| read.contains(&surface.window));
        let _ = self.changed.wait_timeout_while(self.lock(), length, has_all);
    }
}

/// Reads the open surfaces until dropped.
pub struct SurfaceReader {
    shared: Arc<Shared>,
}

impl SurfaceReader {
    pub fn start() -> Self {
        let shared = Arc::new(Shared::default());
        let thread_shared = shared.clone();
        // Never joined: it may be waiting for a program that does not answer.
        let started = thread::Builder::new().name("miroar-surfaces".to_owned()).spawn(move || run(&thread_shared));
        if let Err(error) = started {
            log::warn!("The system's surfaces are shown whole: {error}");
        }
        Self { shared }
    }

    /// What is known of each of the `open` surfaces, which are now the ones to read.
    pub fn follow(&self, open: Vec<OpenSurface>) -> Vec<Reading> {
        let mut state = self.shared.lock();
        let readings = open.iter().map(|surface| state.reading(surface)).collect();
        let has_opened = open.iter().any(|new| state.open.iter().all(|old| old.window != new.window));
        state.open = open;
        if state.known.len() > REMEMBERED {
            let State { open, known, .. } = &mut *state;
            known.retain(|window, _| open.iter().any(|surface| surface.window == *window));
        }
        if has_opened {
            self.shared.changed.notify_one();
        }
        readings
    }
}

impl Drop for SurfaceReader {
    fn drop(&mut self) {
        self.shared.lock().is_stopped = true;
        self.shared.changed.notify_one();
    }
}

fn run(shared: &Shared) {
    desktop::attach_to_input_desktop();
    // SAFETY: only changes this thread's DPI awareness, so that every rectangle is in physical pixels.
    unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    // SAFETY: called once at the start of a thread of ours, paired with CoUninitialize below.
    if let Err(error) = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok() {
        return log::warn!("The system's surfaces are shown whole: {error}");
    }
    if let Err(error) = read_surfaces(shared) {
        log::warn!("The system's surfaces are shown whole: {error}");
    }
    // SAFETY: paired with this thread's successful CoInitializeEx; its COM objects are released.
    unsafe { CoUninitialize() };
}

fn read_surfaces(shared: &Shared) -> windows::core::Result<()> {
    // SAFETY: COM is initialized on this thread.
    let automation: IUIAutomation2 = unsafe { CoCreateInstance(&CUIAutomation8, None, CLSCTX_ALL) }?;
    // SAFETY: no pointer involved.
    let walker = unsafe {
        automation.SetConnectionTimeout(ANSWER_TIMEOUT_MS)?;
        automation.SetTransactionTimeout(ANSWER_TIMEOUT_MS)?;
        automation.RawViewWalker()?
    };
    let (mut last_open, mut opened_at) = (Vec::new(), Instant::now());
    let mut descriptions: HashMap<String, u8> = HashMap::new();
    while let Some(open) = shared.wait_open() {
        for surface in &open {
            // SAFETY: no pointer involved; fails for a window closed meanwhile.
            let element = unsafe { automation.ElementFromHandle(HWND(surface.window as *mut _)) };
            let root = element.map(|element| DrawnElement { walker: walker.clone(), element });
            let root = root.inspect_err(|e| log::debug!("Cannot read {:?}: {e}", surface.class)).ok();
            let outline = root.as_ref().and_then(|root| outline(root, &surface.surface));
            let is_new = shared.lock().learn(surface, outline);
            if let Some(root) = root.filter(|_| is_new) {
                let described = descriptions.entry(surface.class.clone()).or_default();
                if *described < MOST_DESCRIPTIONS {
                    *described += 1;
                    log::info!("Elements of {:?}:{}", surface.class, root.description());
                }
            }
        }
        let windows: Vec<isize> = open.iter().map(|surface| surface.window).collect();
        if windows != last_open {
            (last_open, opened_at) = (windows, Instant::now());
        }
        let interval = if opened_at.elapsed() < OPENING_FOR { OPENING_INTERVAL } else { OPEN_INTERVAL };
        shared.pause(interval, &last_open);
    }
    Ok(())
}

struct DrawnElement {
    walker: IUIAutomationTreeWalker,
    element: IUIAutomationElement,
}

impl DrawnElement {
    /// Never their names, which tell what the user has: apps, notifications.
    fn description(&self) -> String {
        let mut description = String::new();
        let mut left = MOST_DESCRIBED;
        self.describe(0, &mut left, &mut description);
        description
    }

    fn describe(&self, depth: usize, left: &mut usize, description: &mut String) {
        if *left == 0 {
            return;
        }
        *left -= 1;
        // SAFETY: no pointer involved; fails for an element gone meanwhile.
        let class = unsafe { self.element.CurrentClassName() }.unwrap_or_default();
        let class = String::from_utf16_lossy(&class);
        let place = self.bounds().map_or_else(
            || "nowhere".to_owned(),
            |bounds| format!("{},{} to {},{}", bounds.left, bounds.top, bounds.right, bounds.bottom),
        );
        let offscreen = if self.is_offscreen() { ", off screen" } else { "" };
        description.push_str(&format!(" [{depth}] {class} {place}{offscreen};"));
        for child in self.children() {
            child.describe(depth + 1, left, description);
        }
    }
}

impl Element for DrawnElement {
    fn bounds(&self) -> Option<Bounds> {
        // SAFETY: no pointer involved; fails for an element gone meanwhile.
        let bounds = to_bounds(&unsafe { self.element.CurrentBoundingRectangle() }.ok()?);
        (!bounds.is_empty()).then_some(bounds)
    }

    fn is_offscreen(&self) -> bool {
        // SAFETY: no pointer involved; fails for an element gone meanwhile.
        unsafe { self.element.CurrentIsOffscreen() }.is_ok_and(|is_offscreen| is_offscreen.as_bool())
    }

    fn children(&self) -> Vec<Self> {
        // SAFETY: no pointer involved; both fail when there is no such element.
        let first = unsafe { self.walker.GetFirstChildElement(&self.element) }.ok();
        // SAFETY: as above.
        let next = |previous: &IUIAutomationElement| unsafe { self.walker.GetNextSiblingElement(previous) }.ok();
        std::iter::successors(first, next)
            .map(|element| Self { walker: self.walker.clone(), element })
            .take(MOST_CHILDREN)
            .collect()
    }
}

/// Whether the window belongs to Windows itself: a game also covers the whole display.
pub fn is_from_the_shell(window: HWND) -> bool {
    program(window).is_some_and(|path| {
        let name = path.rsplit('\\').next().unwrap_or_default().to_ascii_lowercase();
        SHELL_PROGRAMS.contains(&name.as_str())
    })
}

fn program(window: HWND) -> Option<String> {
    let mut id = 0;
    // SAFETY: `id` is writable; it stays 0 for a window closed meanwhile, which OpenProcess refuses.
    unsafe { GetWindowThreadProcessId(window, Some(&mut id)) };
    // SAFETY: no pointer involved; the handle is closed below.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id) }.ok()?;
    let mut path = [0u16; 512];
    let mut len = path.len() as u32;
    // SAFETY: `path` is writable for the length given.
    let read = unsafe { QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut len) };
    // SAFETY: opened above, and no longer used.
    let _ = unsafe { CloseHandle(process) };
    read.ok()?;
    Some(String::from_utf16_lossy(&path[..len as usize]))
}
