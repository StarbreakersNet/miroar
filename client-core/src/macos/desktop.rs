//! The host's desktop, hidden: what is behind the stream window shows between the host's windows, and
//! takes the clicks there. The renderer draws the windows, [`Stage`] lets the rest through, and this
//! follows the pointer: macOS lets a window ignore it as a whole or not at all, so the choice is made
//! again each time the pointer goes over a host window or leaves it.
//! Everything here runs on the main thread.

use std::cell::{Cell, RefCell};
use std::ptr::NonNull;
use std::rc::Rc;
use std::time::Instant;

use block2::RcBlock;
use miroar_protocol::layout::HostWindow;
use objc2::MainThreadOnly;
use objc2::rc::Retained;
use objc2_app_kit::{NSEvent, NSTitlebarSeparatorStyle, NSWindow, NSWindowButton, NSWindowTitleVisibility};
use objc2_foundation::NSTimer;

use super::menu::{DesktopButton, Menu};
use super::notice::Notice;
use super::stage::Stage;
use super::window::NativeWindow;
use crate::pass_through::{PassThrough, Spot};
use crate::platform::{ViewAction, ViewHandler, WindowMode, WindowOptions};

/// The system does not tell a window that ignores the pointer where it goes.
const POINTER_INTERVAL_S: f64 = 1.0 / 60.0;

pub struct Desktop {
    window: Retained<NativeWindow>,
    stage: Rc<Stage>,
    menu: Rc<Menu>,
    notice: Rc<Notice>,
    no_window: RefCell<String>,
    on_action: ViewHandler,
    /// Whether the host tells where its windows are, once known.
    is_allowed: Cell<Option<bool>>,
    /// What the host was last asked for.
    is_hidden: Cell<bool>,
    /// `None` while the whole picture shows.
    windows: RefCell<Option<Vec<HostWindow>>>,
    pass_through: RefCell<PassThrough>,
    was_over_menu: Cell<bool>,
    timer: RefCell<Option<Retained<NSTimer>>>,
}

impl Desktop {
    pub fn new(
        window: &Retained<NativeWindow>,
        stage: &Rc<Stage>,
        menu: &Rc<Menu>,
        notice: &Rc<Notice>,
        no_window: &str,
        on_action: ViewHandler,
    ) -> Rc<Self> {
        let options = stage.options().get();
        Rc::new(Self {
            window: window.clone(),
            stage: stage.clone(),
            menu: menu.clone(),
            notice: notice.clone(),
            no_window: RefCell::new(no_window.to_owned()),
            on_action,
            is_allowed: Cell::new(None),
            is_hidden: Cell::new(options.hides_desktop && options.can_hide_desktop()),
            windows: RefCell::new(None),
            pass_through: RefCell::default(),
            was_over_menu: Cell::new(false),
            timer: RefCell::new(None),
        })
    }

    pub fn allow(&self, is_allowed: bool) {
        self.is_allowed.set(Some(is_allowed));
        if !is_allowed {
            self.is_hidden.set(false);
        }
    }

    /// Brings the host, the window and its menu to what `options` ask for.
    pub fn follow(self: &Rc<Self>, options: &WindowOptions) {
        let is_allowed = self.is_allowed.get();
        let can_hide = is_allowed == Some(true) && options.can_hide_desktop();
        let is_hidden = can_hide && options.hides_desktop;
        self.menu.show_desktop(match (is_allowed, can_hide) {
            (Some(false), _) => DesktopButton::NeedsUpdate,
            (_, false) => DesktopButton::Off,
            (_, true) => DesktopButton::On { is_hidden },
        });
        if is_allowed.is_none() {
            return;
        }
        if self.is_hidden.replace(is_hidden) != is_hidden {
            (self.on_action)(ViewAction::HideDesktop(is_hidden));
        }
        self.stage.hide_desktop(is_hidden);
        self.show_title_bar(options.mode == WindowMode::Windowed && is_hidden);
        self.follow_pointer(is_hidden && self.stage.is_uncovered());
    }

    pub fn show_texts(&self, no_window: &str) {
        self.no_window.replace(no_window.to_owned());
    }

    pub fn show_windows(&self, windows: Option<Vec<HostWindow>>) {
        let is_empty = windows.as_ref().is_some_and(Vec::is_empty);
        self.windows.replace(windows);
        if is_empty && self.stage.is_uncovered() {
            self.notice.show_information(&self.no_window.borrow());
        }
    }

    /// The window keeps its style, and so its frame and the way it resizes: only what the bar shows goes.
    /// The menu has the same buttons meanwhile.
    fn show_title_bar(&self, is_hidden: bool) {
        let window = &self.window;
        window.setTitlebarAppearsTransparent(is_hidden);
        let (title, separator) = if is_hidden {
            (NSWindowTitleVisibility::Hidden, NSTitlebarSeparatorStyle::None)
        } else {
            (NSWindowTitleVisibility::Visible, NSTitlebarSeparatorStyle::Automatic)
        };
        window.setTitleVisibility(title);
        window.setTitlebarSeparatorStyle(separator);
        for kind in [NSWindowButton::CloseButton, NSWindowButton::MiniaturizeButton, NSWindowButton::ZoomButton] {
            if let Some(button) = window.standardWindowButton(kind) {
                button.setHidden(is_hidden);
            }
        }
    }

    fn follow_pointer(self: &Rc<Self>, is_followed: bool) {
        if !is_followed {
            self.stop();
        } else if self.timer.borrow().is_none() {
            let desktop = Rc::downgrade(self);
            let block = RcBlock::new(move |_timer: NonNull<NSTimer>| {
                if let Some(desktop) = desktop.upgrade() {
                    desktop.check_pointer();
                }
            });
            // SAFETY: the block holds only a weak reference to the desktop and runs on the main thread.
            let timer =
                unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(POINTER_INTERVAL_S, true, &block) };
            *self.timer.borrow_mut() = Some(timer);
        }
    }

    /// Before the window closes, too: the timer would outlive it.
    pub fn stop(&self) {
        if let Some(timer) = self.timer.take() {
            timer.invalidate();
            self.window.setIgnoresMouseEvents(false);
            self.stage.show_frame(false);
        }
    }

    /// A drag goes on in the window where it started.
    fn check_pointer(&self) {
        if NSEvent::pressedMouseButtons() != 0 {
            return;
        }
        let spot = self.spot();
        let is_shown = self.menu.is_shown();
        let answer = self.pass_through.borrow_mut().follow(spot, is_shown, Instant::now());
        let is_ignored = self.window.ignoresMouseEvents();
        if is_ignored == answer.takes_pointer {
            self.window.setIgnoresMouseEvents(!answer.takes_pointer);
            if !answer.takes_pointer {
                self.window.stop_cursor_timer();
            }
        } else if answer.shows_menu && !is_shown && self.is_in_front() {
            self.menu.show();
        }
        self.stage.show_frame(is_shown);
    }

    fn spot(&self) -> Spot {
        let point = self.window.convertPointFromScreen(NSEvent::mouseLocation());
        let is_inside = self.stage.bounds().contains(point.x, point.y);
        let is_menu_zone = is_inside && self.menu.covers(point);
        if self.was_over_menu.replace(is_menu_zone) != is_menu_zone && self.menu.is_shown() {
            if is_menu_zone { self.menu.show() } else { self.menu.hide_later() }
        }
        if !is_inside {
            return Spot::Outside;
        }
        let windows = self.windows.borrow();
        let is_over_window = self.stage.pixel_at(point).is_some_and(|(x, y)| {
            windows.as_ref().is_none_or(|windows| windows.iter().any(|window| window.contains(x, y)))
        });
        if is_over_window { Spot::HostWindow } else { Spot::Void { is_menu_zone } }
    }

    /// No other window covers this one under the pointer. Only true once it takes the pointer.
    fn is_in_front(&self) -> bool {
        let front =
            NSWindow::windowNumberAtPoint_belowWindowWithWindowNumber(NSEvent::mouseLocation(), 0, self.window.mtm());
        front == self.window.windowNumber()
    }
}

impl Drop for Desktop {
    fn drop(&mut self) {
        self.stop();
    }
}
