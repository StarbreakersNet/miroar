//! Native stream window: windowed, borderless or fullscreen, placed in the center or on one half of
//! the display. It opens as the connection starts, showing its progress over the stream until the
//! stream plays. Its menu, at the top of the stream, moves it and changes its mode, statistics and
//! volume. Everything here runs on the main thread.
//!
//! Borderless, an NSWindow does not become key and ignores ⌘W: `NativeWindow` allows
//! it, so that the app's "Close Window" menu also closes the stream. AppKit's fullscreen needs a
//! title bar: a borderless window takes one for the time of fullscreen.

use std::cell::{Cell, RefCell};
use std::ptr::NonNull;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use block2::RcBlock;
use miroar_protocol::crop::{self, Crop, CropRequest};
use miroar_protocol::layout::HostWindow;
use miroar_protocol::video::Resolution;
use objc2::rc::{Retained, Weak as ObjcWeak};
use objc2::runtime::{AnyObject, NSObjectProtocol, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSApplication, NSApplicationPresentationOptions, NSAutoresizingMaskOptions, NSBackingStoreType, NSColor, NSCursor,
    NSEvent, NSEventModifierFlags, NSEventType, NSFloatingWindowLevel, NSNormalWindowLevel, NSResponder, NSScreen,
    NSView, NSWindow, NSWindowCollectionBehavior, NSWindowDelegate, NSWindowDidChangeBackingPropertiesNotification,
    NSWindowDidExitFullScreenNotification, NSWindowDidMoveNotification, NSWindowDidResizeNotification,
    NSWindowOcclusionState, NSWindowStyleMask, NSWindowWillCloseNotification, NSWindowWillEnterFullScreenNotification,
};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{
    NSNotification, NSNotificationCenter, NSNotificationName, NSNumber, NSObject, NSRect, NSString, NSTimer,
};
use objc2_quartz_core::CAMetalLayer;

use super::audio;
use super::desktop::Desktop;
use super::loader::Loader;
use super::menu::{Menu, MenuCommand, SETTINGS_KEY};
use super::notice::Notice;
use super::render::{Device, Output, configure_layer};
use super::stage::Stage;
use super::stats_view::StatsView;
use super::surface::{ClickHandler, StreamSurface};
use crate::actions::{self, ActionTrigger, Point, TakeTrigger};
use crate::placement::{self, Rect, Screen};
use crate::platform::{
    ConnectStep, LoaderInfo, LoaderTexts, OutputError, Scaling, ScreenPoint, ViewAction, ViewHandler, WindowMode,
    WindowOptions, WindowPlacement,
};
use crate::stats::{Quality, StreamFormat, StreamStats};

/// The stream has no translatable title: it is the app's name.
const TITLE: &str = "Miroar";
const RETURN_KEYS: [u16; 2] = [36, 76];
const FRAME_NAME_WINDOWED: &str = "MiroarStream.windowed";
const FRAME_NAME_BORDERLESS: &str = "MiroarStream.borderless";
const CURSOR_HIDE_DELAY_S: f64 = 2.5;

#[derive(Default)]
pub struct NativeIvars {
    cursor_timer: RefCell<Option<Retained<NSTimer>>>,
    /// ⌘↩, when the window offers to take control of the host.
    on_take_shortcut: RefCell<Option<Rc<dyn Fn()>>>,
    /// ⌘, opens the app's settings.
    on_settings_shortcut: RefCell<Option<Rc<dyn Fn()>>>,
}

define_class!(
    #[unsafe(super(NSWindow, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "MiroarStreamWindow"]
    #[ivars = NativeIvars]
    pub struct NativeWindow;

    impl NativeWindow {
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key_window(&self) -> bool {
            true
        }

        #[unsafe(method(canBecomeMainWindow))]
        fn can_become_main_window(&self) -> bool {
            true
        }

        /// Without a close button, `performClose:` would only beep.
        #[unsafe(method(performClose:))]
        fn perform_close(&self, _sender: Option<&AnyObject>) {
            self.close();
        }

        /// Viewing only: keys are not sent to the host. ⌘↩ takes control, ⌘, opens the settings.
        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            let shortcut = if is_take_shortcut(event) {
                self.ivars().on_take_shortcut.borrow().clone()
            } else if is_settings_shortcut(event) {
                self.ivars().on_settings_shortcut.borrow().clone()
            } else {
                None
            };
            if let Some(shortcut) = shortcut {
                shortcut();
            }
        }

        /// The pointer hides over the stream once it stops moving.
        #[unsafe(method(mouseMoved:))]
        fn mouse_moved(&self, _event: &NSEvent) {
            self.hide_cursor_later();
        }
    }

    unsafe impl NSObjectProtocol for NativeWindow {}

    unsafe impl NSWindowDelegate for NativeWindow {
        /// Fullscreen, the system's menu bar would slide over the stream's menu. AppKit proposes to hide it
        /// until the pointer comes near: with both, it raises an exception and never leaves fullscreen.
        #[unsafe(method(window:willUseFullScreenPresentationOptions:))]
        fn full_screen_options(
            &self,
            _window: &NSWindow,
            _proposed: NSApplicationPresentationOptions,
        ) -> NSApplicationPresentationOptions {
            NSApplicationPresentationOptions::FullScreen
                | NSApplicationPresentationOptions::HideDock
                | NSApplicationPresentationOptions::HideMenuBar
        }
    }
);

impl NativeWindow {
    fn hide_cursor_later(&self) {
        let mut timer = self.ivars().cursor_timer.borrow_mut();
        if let Some(timer) = timer.take() {
            timer.invalidate();
        }
        let window = ObjcWeak::from(self);
        let block = RcBlock::new(move |_timer: NonNull<NSTimer>| {
            if window.load().is_some_and(|window| window.isKeyWindow()) {
                NSCursor::setHiddenUntilMouseMoves(true);
            }
        });
        // SAFETY: the block holds only a weak reference to the window and runs once, on the main thread.
        *timer =
            Some(unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(CURSOR_HIDE_DELAY_S, false, &block) });
    }

    pub fn stop_cursor_timer(&self) {
        if let Some(timer) = self.ivars().cursor_timer.borrow_mut().take() {
            timer.invalidate();
        }
    }
}

type Observer = Retained<ProtocolObject<dyn NSObjectProtocol>>;

pub struct StreamWindow {
    window: Retained<NativeWindow>,
    controls: Rc<Controls>,
    /// The size the window was opened for, until the stream's is known.
    size: Cell<Resolution>,
    surface: Retained<StreamSurface>,
    stage: Rc<Stage>,
    loader: Rc<Loader>,
    /// Closed by the app rather than the user: no [`ViewAction::Closed`].
    is_closing: Rc<Cell<bool>>,
    observers: Vec<Observer>,
    /// Maximum refresh rate of the display at opening.
    pub display_hz: Option<u32>,
}

impl StreamWindow {
    /// Opens the window for a stream of `size`, showing the connection's progress until [`Self::attach`].
    pub fn open(
        mtm: MainThreadMarker,
        options: &WindowOptions,
        size: Resolution,
        info: &LoaderInfo,
        on_action: ViewHandler,
        is_closed: Arc<AtomicBool>,
    ) -> Result<Self, OutputError> {
        let screen = NSScreen::mainScreen(mtm).ok_or_else(|| OutputError::Failed("no display".to_owned()))?;
        let display_hz = u32::try_from(screen.maximumFramesPerSecond()).ok().filter(|&hz| hz > 0);
        let style = style_mask(options.mode);
        let content = content_rect(mtm, &screen, options, size, style);
        let window = new_window(mtm, content, style);
        configure_window(&window, options, size);

        let bounds = CGRect::new(CGPoint::ZERO, content.size);
        let stage = Stage::new(&window, Rc::new(Cell::new(*options)), bounds);
        let view = NSView::initWithFrame(mtm.alloc(), bounds);
        view.setWantsLayer(true);
        let video = StreamSurface::new(mtm, bounds);
        video.setLayer(Some(stage.layer()));
        video.setWantsLayer(true);
        video.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        view.addSubview(&video);
        let stats = StatsView::new(mtm, &view, &info.texts, options);
        let loader = Rc::new(Loader::new(mtm, &view, info, options.ready_pause(), &on_action));
        loader.set_scale(window.backingScaleFactor());
        window.setContentView(Some(&view));

        if let Some(name) = &frame_name(options.mode)
            && options.placement == WindowPlacement::Remembered
        {
            restore_frame(&window, name, options.scaling, size);
        }
        let controls = Controls::new(mtm, &window, &view, &stage, info, stats, on_action.clone());
        let notice = controls.notice.clone();
        let content_size = window.contentRectForFrameRect(window.frame()).size;
        loader.layout(content_size);
        controls.menu.layout(content_size);
        controls.stats.layout(content_size);
        notice.layout(content_size);
        log::info!(
            "Stream window frame {:?}, screen {:?} at {}x",
            window.frame(),
            screen.frame().size,
            screen.backingScaleFactor()
        );
        if let Some(trigger) = info.take_control {
            video.set_handler(take_on_click(trigger, &controls));
            let shortcut = Rc::downgrade(&controls);
            *window.ivars().on_take_shortcut.borrow_mut() = Some(Rc::new(move || {
                if let Some(controls) = shortcut.upgrade() {
                    controls.take_control(ActionTrigger::Shortcut, None);
                }
            }));
        }
        let settings = on_action.clone();
        *window.ivars().on_settings_shortcut.borrow_mut() = Some(Rc::new(move || settings(ViewAction::OpenSettings)));
        let is_closing = Rc::new(Cell::new(false));
        let mut observers = vec![closed_observer(&window, &stage, is_closed, is_closing.clone(), on_action)];
        // SAFETY: AppKit constants, valid for the whole run.
        let resized = unsafe { [NSWindowDidResizeNotification, NSWindowDidChangeBackingPropertiesNotification] };
        observers.extend(resized.into_iter().map(|name| {
            let (stage, loader, controls, notice) = (stage.clone(), loader.clone(), controls.clone(), notice.clone());
            observe(&window, name, move |window| {
                stage.layout();
                let size = window.contentRectForFrameRect(window.frame()).size;
                loader.set_scale(window.backingScaleFactor());
                loader.layout(size);
                controls.menu.layout(size);
                controls.stats.layout(size);
                notice.layout(size);
            })
        }));
        observers.extend(fullscreen_observers(&window, &controls));
        if let Some(name) = frame_name(options.mode) {
            window.saveFrameUsingName(&name);
        }
        observers.extend(save_frame(&window, &stage, controls.options.clone()));
        window.makeKeyAndOrderFront(None);
        if options.mode == WindowMode::Fullscreen {
            window.toggleFullScreen(None);
        }
        Ok(Self {
            window,
            controls,
            size: Cell::new(size),
            surface: video,
            stage,
            loader,
            is_closing,
            observers,
            display_hz,
        })
    }

    /// The stream starts: returns its Metal layer, configured for `output`, under the progress.
    /// The window takes the stream's size if it was opened for another.
    pub fn attach(&self, output: Output, device: &Device) -> Retained<CAMetalLayer> {
        let scaling = self.controls.options.get().scaling;
        let layer = CAMetalLayer::new();
        configure_layer(&layer, device, output);
        let size = Resolution { width: output.width, height: output.height };
        if scaling == Scaling::Fit {
            self.window.setContentAspectRatio(CGSize::new(f64::from(output.width), f64::from(output.height)));
        }
        if self.size.replace(size) != size {
            self.refit(size);
        }
        self.stage.attach(&layer, output);
        self.controls.show_crop(self.controls.crop.get());
        layer
    }

    pub fn show_step(&self, step: ConnectStep) {
        self.loader.show_step(step);
    }

    pub fn show_failure(&self, title: &str, detail: &str) {
        self.loader.show_failure(title, detail);
    }

    /// The stream plays: the progress fades out over it, once it has shown its last steps.
    pub fn hide_loader(&self) {
        self.controls.is_playing.set(true);
        let controls = self.controls.clone();
        self.loader.finish(move || controls.uncover());
    }

    pub fn show_texts(&self, texts: &LoaderTexts) {
        self.loader.show_texts(texts);
        self.controls.show_texts(texts);
    }

    pub fn show_notice(&self, text: &str) {
        self.controls.notice.show_warning(text);
    }

    /// See [`StreamView::screen_point`](crate::platform::StreamView::screen_point).
    pub fn screen_point(&self, point: Point) -> Option<ScreenPoint> {
        let is_visible =
            self.window.isVisible() && self.window.occlusionState().contains(NSWindowOcclusionState::Visible);
        if !is_visible || !self.controls.is_playing.get() {
            return None;
        }
        let in_window = self.surface.convertPoint_toView(self.stage.place_of(point)?, None);
        let on_desktop = self.window.convertPointToScreen(in_window);
        NSScreen::screens(self.window.mtm()).iter().find_map(|screen| {
            let at = placement::point_on_screen(rect(screen.frame()), on_desktop.x, on_desktop.y)?;
            Some(ScreenPoint { at, display: display_number(&screen)? })
        })
    }

    /// The statistics panel, shown if the menu says so, and the menu's connection quality.
    pub fn show_stats(&self, stats: &StreamStats, stream: &StreamFormat, quality: Option<Quality>) {
        self.controls.menu.show_quality(quality, stats.headline_latency_ms());
        let stream = StreamFormat { crop_side: self.stage.shown_side(), ..*stream };
        self.controls.stats.show(stats, &stream, quality);
    }

    pub fn show_crop(&self, crop: Crop) {
        self.controls.show_crop(crop);
    }

    pub fn allow_hiding_desktop(&self, is_allowed: bool) {
        self.controls.desktop.allow(is_allowed);
        self.controls.follow_desktop();
    }

    pub fn show_host_windows(&self, windows: Option<Vec<HostWindow>>) {
        self.controls.desktop.show_windows(windows);
    }

    pub fn close(&self) {
        self.is_closing.set(true);
        self.controls.desktop.stop();
        self.stage.widen_for_good();
        self.window.stop_cursor_timer();
        self.window.close();
    }

    /// The stream's size differs from the one the window was opened for: the window follows the
    /// stream as it would have at opening, without moving away from where it is.
    fn refit(&self, size: Resolution) {
        if self.window.styleMask().contains(NSWindowStyleMask::FullScreen) {
            return;
        }
        let Some(screen) = self.window.screen() else {
            return;
        };
        let mtm = self.window.mtm();
        let options = self.controls.options.get();
        let content = content_rect(mtm, &screen, &options, size, self.window.styleMask());
        let frame = self.window.frameRectForContentRect(content);
        match (options.placement, options.scaling) {
            (WindowPlacement::Remembered, Scaling::Fit) => keep_aspect(&self.window, size),
            (WindowPlacement::Remembered, Scaling::Fill | Scaling::Stretch) => {}
            (WindowPlacement::Remembered, Scaling::Integer | Scaling::Native) => {
                let anchored = placement::anchored_frame(
                    rect(self.window.frame()),
                    frame.size.width,
                    frame.size.height,
                    &screen_of(&screen),
                );
                self.window.setFrame_display(ns_rect(anchored), true);
            }
            _ => self.window.setFrame_display(frame, true),
        }
        self.controls.opening.set(self.window.contentRectForFrameRect(self.window.frame()));
    }
}

impl Drop for StreamWindow {
    fn drop(&mut self) {
        self.stage.widen_for_good();
        let center = NSNotificationCenter::defaultCenter();
        for observer in &self.observers {
            // SAFETY: `observer` was returned by `addObserverForName:…` of this same center.
            unsafe { center.removeObserver(observer.as_ref()) };
        }
        self.close();
    }
}

/// Takes the stream window out of the Dock. `false`: it was not there.
pub fn restore_minimized(mtm: MainThreadMarker) -> bool {
    let windows = NSApplication::sharedApplication(mtm).windows();
    let minimized =
        windows.iter().find(|window| window.isMiniaturized() && window.downcast_ref::<NativeWindow>().is_some());
    if let Some(window) = &minimized {
        window.deminiaturize(None);
        window.makeKeyAndOrderFront(None);
    }
    minimized.is_some()
}

/// Borderless can still go to the Dock, from the menu's yellow light.
fn style_mask(mode: WindowMode) -> NSWindowStyleMask {
    match mode {
        WindowMode::Borderless => NSWindowStyleMask::Borderless | NSWindowStyleMask::Miniaturizable,
        WindowMode::Windowed | WindowMode::Fullscreen => {
            NSWindowStyleMask::Titled
                | NSWindowStyleMask::Closable
                | NSWindowStyleMask::Miniaturizable
                | NSWindowStyleMask::Resizable
        }
    }
}

fn content_rect(
    mtm: MainThreadMarker,
    screen: &NSScreen,
    options: &WindowOptions,
    size: Resolution,
    style: NSWindowStyleMask,
) -> NSRect {
    let probe = NSRect::new(CGPoint::ZERO, CGSize::new(100.0, 100.0));
    let title_bar = NSWindow::frameRectForContentRect_styleMask(probe, style, mtm).size.height - probe.size.height;
    let content = placement::content_rect(
        &screen_of(screen),
        size.width,
        size.height,
        options.mode,
        options.placement,
        options.scaling,
        title_bar,
    );
    ns_rect(content)
}

fn screen_of(screen: &NSScreen) -> Screen {
    Screen { frame: rect(screen.frame()), visible: rect(screen.visibleFrame()), scale: screen.backingScaleFactor() }
}

/// The display's `CGDirectDisplayID`.
fn display_number(screen: &NSScreen) -> Option<String> {
    let number = screen.deviceDescription().objectForKey(&NSString::from_str("NSScreenNumber"))?;
    Some(number.downcast::<NSNumber>().ok()?.unsignedIntValue().to_string())
}

/// The frame (position, size, screen) is saved in the user defaults under one name per style: the
/// same content does not have the same frame with and without a title bar. Not with
/// `setFrameAutosaveName`, which also restores the saved frame over the chosen placement.
fn frame_name(mode: WindowMode) -> Option<Retained<NSString>> {
    match mode {
        WindowMode::Fullscreen => None,
        WindowMode::Windowed => Some(NSString::from_str(FRAME_NAME_WINDOWED)),
        WindowMode::Borderless => Some(NSString::from_str(FRAME_NAME_BORDERLESS)),
    }
}

/// The saved frame replaces the computed one. Its size may come from another scaling mode or stream:
/// fit keeps its width, integer and 1:1 keep the computed size and only take its position.
fn restore_frame(window: &NSWindow, name: &NSString, scaling: Scaling, size: Resolution) {
    let computed = window.frame().size;
    // `force`: without it, AppKit only restores the position of a window that cannot be resized.
    if !window.setFrameUsingName_force(name, true) {
        return;
    }
    match scaling {
        Scaling::Fit => keep_aspect(window, size),
        Scaling::Fill | Scaling::Stretch => {}
        Scaling::Integer | Scaling::Native => {
            if let Some(screen) = window.screen() {
                let frame = placement::anchored_frame(
                    rect(window.frame()),
                    computed.width,
                    computed.height,
                    &screen_of(&screen),
                );
                window.setFrame_display(ns_rect(frame), true);
            }
        }
    }
}

/// The saved frame may come from a stream with other proportions: keep its width and top edge.
fn keep_aspect(window: &NSWindow, size: Resolution) {
    let content = window.contentRectForFrameRect(window.frame());
    let height = (content.size.width * f64::from(size.height) / f64::from(size.width.max(1))).round();
    if (height - content.size.height).abs() >= 1.0 {
        let top = content.origin.y + content.size.height;
        let content =
            NSRect::new(CGPoint::new(content.origin.x, top - height), CGSize::new(content.size.width, height));
        window.setFrame_display(window.frameRectForContentRect(content), true);
    }
}

pub(super) fn rect(frame: NSRect) -> Rect {
    Rect::new(frame.origin.x, frame.origin.y, frame.size.width, frame.size.height)
}

pub(super) fn ns_rect(rect: Rect) -> NSRect {
    NSRect::new(CGPoint::new(rect.x, rect.y), CGSize::new(rect.width, rect.height))
}

fn new_window(mtm: MainThreadMarker, content: NSRect, style: NSWindowStyleMask) -> Retained<NativeWindow> {
    let this = NativeWindow::alloc(mtm).set_ivars(NativeIvars::default());
    // SAFETY: NSWindow's designated initializer, which `NativeWindow` inherits without redefining it.
    let window: Retained<NativeWindow> = unsafe {
        msg_send![
            super(this),
            initWithContentRect: content,
            styleMask: style,
            backing: NSBackingStoreType::Buffered,
            defer: false,
        ]
    };
    window.setDelegate(Some(ProtocolObject::from_ref(&*window)));
    window
}

/// Fit keeps the window to the stream's proportions; the other modes let it take any shape.
fn configure_window(window: &NSWindow, options: &WindowOptions, size: Resolution) {
    // SAFETY: the window is kept by `StreamWindow`; AppKit must not release it on close.
    unsafe { window.setReleasedWhenClosed(false) };
    window.setTitle(&NSString::from_str(TITLE));
    window.setBackgroundColor(Some(&NSColor::blackColor()));
    if options.scaling == Scaling::Fit {
        window.setContentAspectRatio(CGSize::new(f64::from(size.width), f64::from(size.height)));
    }
    window.setMovableByWindowBackground(false);
    window.setHasShadow(has_shadow(options.mode, options));
    window.setCollectionBehavior(NSWindowCollectionBehavior::FullScreenPrimary);
    window.setLevel(level(options));
    window.setAcceptsMouseMovedEvents(true);
    audio::set_gain(options.gain());
}

pub(super) fn has_shadow(mode: WindowMode, options: &WindowOptions) -> bool {
    mode != WindowMode::Borderless || options.has_outline
}

fn level(options: &WindowOptions) -> isize {
    if options.is_always_on_top { NSFloatingWindowLevel } else { NSNormalWindowLevel }
}

/// The frame is saved after every move or resize, under the current mode's name, except in fullscreen
/// and during its transitions, nor while the crop narrows the window.
fn save_frame(window: &NativeWindow, stage: &Rc<Stage>, options: Rc<Cell<WindowOptions>>) -> [Observer; 4] {
    let in_fullscreen = Rc::new(Cell::new(false));
    let save = {
        let (in_fullscreen, stage) = (in_fullscreen.clone(), stage.clone());
        Rc::new(move |window: &NSWindow| {
            let mode = options.get().mode;
            if !in_fullscreen.get()
                && !stage.is_narrowed()
                && window.styleMask() == style_mask(mode)
                && let Some(name) = frame_name(mode)
            {
                window.saveFrameUsingName(&name);
            }
        })
    };
    let entered = in_fullscreen.clone();
    let (moved, resized, exited) = (save.clone(), save.clone(), save);
    // SAFETY: AppKit constants, valid for the whole run.
    unsafe {
        [
            observe(window, NSWindowWillEnterFullScreenNotification, move |_| entered.set(true)),
            observe(window, NSWindowDidExitFullScreenNotification, move |window| {
                in_fullscreen.set(false);
                exited(window);
            }),
            observe(window, NSWindowDidMoveNotification, move |window| moved(window)),
            observe(window, NSWindowDidResizeNotification, move |window| resized(window)),
        ]
    }
}

/// `is_closed` turns true when the window closes, and the app hears it unless it closed it.
fn closed_observer(
    window: &NativeWindow,
    stage: &Rc<Stage>,
    is_closed: Arc<AtomicBool>,
    is_closing: Rc<Cell<bool>>,
    on_action: ViewHandler,
) -> Observer {
    // SAFETY: an AppKit constant, valid for the whole run.
    let closed = unsafe { NSWindowWillCloseNotification };
    let stage = stage.clone();
    observe(window, closed, move |_| {
        stage.widen_for_good();
        is_closed.store(true, Ordering::Release);
        if !is_closing.get() {
            on_action(ViewAction::Closed);
        }
    })
}

/// Whichever way fullscreen starts or ends (menu, green light, shortcut), the mode follows.
fn fullscreen_observers(window: &NativeWindow, controls: &Rc<Controls>) -> [Observer; 2] {
    let (entered, exited) = (controls.clone(), controls.clone());
    // SAFETY: AppKit constants, valid for the whole run.
    unsafe {
        [
            observe(window, NSWindowWillEnterFullScreenNotification, move |_| entered.entered_fullscreen()),
            observe(window, NSWindowDidExitFullScreenNotification, move |_| exited.exited_fullscreen()),
        ]
    }
}

/// What the stream window's menu changes, shared with the menu's actions.
struct Controls {
    window: Retained<NativeWindow>,
    options: Rc<Cell<WindowOptions>>,
    /// The mode fullscreen goes back to.
    windowed_mode: Cell<WindowMode>,
    /// The mode of the next streams: the last one chosen by name, not with the green light, which is
    /// easy to hit by accident.
    kept_mode: Cell<WindowMode>,
    stats: StatsView,
    menu: Rc<Menu>,
    notice: Rc<Notice>,
    desktop: Rc<Desktop>,
    /// The stream's place when the window opened, where "Reset position" puts it back.
    opening: Cell<NSRect>,
    /// The stream shows: the progress is gone.
    is_playing: Cell<bool>,
    stage: Rc<Stage>,
    crop: Cell<Crop>,
    on_action: ViewHandler,
}

impl Controls {
    fn new(
        mtm: MainThreadMarker,
        window: &Retained<NativeWindow>,
        content: &NSView,
        stage: &Rc<Stage>,
        info: &LoaderInfo,
        stats: StatsView,
        on_action: ViewHandler,
    ) -> Rc<Self> {
        let options = stage.options().get();
        let windowed_mode =
            if options.mode == WindowMode::Borderless { WindowMode::Borderless } else { WindowMode::Windowed };
        Rc::new_cyclic(|this: &std::rc::Weak<Self>| {
            let this = this.clone();
            let handler = Rc::new(move |command| {
                if let Some(controls) = this.upgrade() {
                    controls.run(command);
                }
            });
            let texts = &info.texts.menu;
            let can_take_control = info.take_control.is_some();
            let menu = Rc::new(Menu::new(mtm, content, &info.host_name, texts, &options, can_take_control, handler));
            let notice = Rc::new(Notice::new(mtm, content));
            let desktop = Desktop::new(window, stage, &menu, &notice, &texts.no_host_window, on_action.clone());
            Self {
                window: window.clone(),
                options: stage.options().clone(),
                windowed_mode: Cell::new(windowed_mode),
                kept_mode: Cell::new(options.mode),
                stats,
                menu,
                notice,
                desktop,
                opening: Cell::new(window.contentRectForFrameRect(window.frame())),
                is_playing: Cell::new(false),
                stage: stage.clone(),
                crop: Cell::new(Crop::default()),
                on_action,
            }
        })
    }

    fn run(&self, command: MenuCommand) {
        let mut options = self.options.get();
        match command {
            MenuCommand::Close | MenuCommand::Stop => self.window.performClose(None),
            MenuCommand::Minimize => self.window.miniaturize(None),
            MenuCommand::ToggleFullscreen if self.is_fullscreen() => self.set_mode(self.windowed_mode.get()),
            MenuCommand::ToggleFullscreen => self.set_mode(WindowMode::Fullscreen),
            MenuCommand::Mode(mode) => {
                self.kept_mode.set(mode);
                self.set_mode(mode);
                self.change(self.options.get(), true);
            }
            MenuCommand::ToggleStats => {
                options.show_stats = !options.show_stats;
                self.change(options, true);
            }
            MenuCommand::ToggleDetailedStats => {
                options.show_detailed_stats = !(options.show_stats && options.show_detailed_stats);
                options.show_stats = true;
                self.change(options, true);
            }
            MenuCommand::ToggleMute => {
                options.is_muted = !options.is_muted;
                self.change(options, true);
            }
            MenuCommand::Volume => {
                options.volume = self.menu.volume();
                options.is_muted = false;
                self.change(options, !self.is_dragging());
            }
            MenuCommand::ToggleAlwaysOnTop => {
                options.is_always_on_top = !options.is_always_on_top;
                self.window.setLevel(level(&options));
                self.change(options, true);
            }
            MenuCommand::ToggleCrop => self.ask_crop(Some(self.next_side())),
            MenuCommand::ToggleAutoCrop => {
                options.has_auto_crop = !options.has_auto_crop;
                self.change(options, true);
                self.ask_crop(None);
            }
            MenuCommand::ToggleDesktop => {
                options.hides_desktop = !options.hides_desktop;
                self.change(options, true);
            }
            MenuCommand::Timing(timing) => {
                options.present_timing = timing;
                self.change(options, true);
            }
            MenuCommand::ResetPosition => self.reset_position(),
            MenuCommand::OpenSettings => (self.on_action)(ViewAction::OpenSettings),
            MenuCommand::Reconnect => (self.on_action)(ViewAction::Reconnect),
            MenuCommand::More => self.menu.pop_more(&options),
            MenuCommand::TakeControl => self.take_control(ActionTrigger::Button, None),
        }
    }

    /// Hides the bars last found in the stream, those of a 16:9 picture otherwise; or shows it whole again.
    fn next_side(&self) -> u32 {
        match (self.crop.get(), self.stage.stream_size()) {
            (Crop { side: 1.., .. }, _) | (_, None) => 0,
            (Crop { found: found @ 1.., .. }, _) => found,
            (_, Some(size)) => crop::widescreen_side(size),
        }
    }

    fn ask_crop(&self, side: Option<u32>) {
        let is_automatic = self.options.get().has_auto_crop;
        (self.on_action)(ViewAction::Crop(CropRequest { is_automatic, side }));
    }

    fn show_crop(&self, crop: Crop) {
        self.crop.set(crop);
        self.show_crop_button();
        self.stage.want_side(crop.side);
        self.follow_crop();
    }

    fn show_crop_button(&self) {
        let is_cropped = self.crop.get().side > 0;
        self.menu.show_crop(is_cropped, is_cropped || self.next_side() > 0);
    }

    fn show_texts(&self, texts: &LoaderTexts) {
        self.menu.show_texts(&texts.menu);
        self.stats.show_texts(texts);
        self.desktop.show_texts(&texts.menu.no_host_window);
        self.show_crop_button();
        self.follow_desktop();
    }

    fn uncover(&self) {
        self.stage.uncover();
        self.follow_desktop();
        self.follow_crop();
    }

    fn follow_desktop(&self) {
        let options = self.options.get();
        self.desktop.follow(&options);
        self.menu.show_options(&options);
    }

    fn follow_crop(&self) {
        if let Some(glide) = self.stage.follow() {
            self.stats.glide(glide);
        }
    }

    /// Nothing to control before the stream shows.
    fn take_control(&self, trigger: ActionTrigger, point: Option<Point>) {
        if self.is_playing.get() {
            (self.on_action)(ViewAction::TakeControl { trigger, point });
        }
    }

    /// Applies `options` to the menu and the sound; the app keeps them for the next streams if `is_final`.
    fn change(&self, options: WindowOptions, is_final: bool) {
        self.options.set(options);
        audio::set_gain(options.gain());
        self.stage.follow_timing();
        self.follow_desktop();
        self.stats.show_options(&options);
        if is_final {
            (self.on_action)(ViewAction::Changed(WindowOptions { mode: self.kept_mode.get(), ..options }));
        }
    }

    /// Fullscreen goes through AppKit's transition; the mode follows once it starts or ends.
    fn set_mode(&self, mode: WindowMode) {
        let current = self.options.get().mode;
        if self.is_fullscreen() {
            if mode != WindowMode::Fullscreen {
                self.windowed_mode.set(mode);
                self.window.toggleFullScreen(None);
            }
        } else if mode == WindowMode::Fullscreen {
            if current != WindowMode::Fullscreen {
                self.windowed_mode.set(current);
            }
            if current == WindowMode::Borderless {
                self.apply_style(WindowMode::Windowed);
            }
            self.window.toggleFullScreen(None);
        } else if mode != current {
            self.apply_style(mode);
            self.change(WindowOptions { mode, ..self.options.get() }, false);
            self.stage.dress();
        }
    }

    fn entered_fullscreen(&self) {
        self.stage.enter_fullscreen();
        let options = self.options.get();
        if options.mode != WindowMode::Fullscreen {
            self.windowed_mode.set(options.mode);
            self.change(WindowOptions { mode: WindowMode::Fullscreen, ..options }, false);
        }
    }

    fn exited_fullscreen(&self) {
        let mode = self.windowed_mode.get();
        self.apply_style(mode);
        self.change(WindowOptions { mode, ..self.options.get() }, false);
        self.stage.exit_fullscreen();
    }

    /// The stream keeps its size and place: the title bar comes or goes above it.
    fn apply_style(&self, mode: WindowMode) {
        let window = &self.window;
        let content = window.contentRectForFrameRect(window.frame());
        window.setStyleMask(style_mask(mode));
        let frame = window.frameRectForContentRect(content);
        window.setFrame_display(window.constrainFrameRect_toScreen(frame, window.screen().as_deref()), true);
    }

    fn reset_position(&self) {
        if !self.is_fullscreen() {
            let content = self.stage.content_at(rect(self.opening.get()));
            let frame = self.window.frameRectForContentRect(ns_rect(content));
            self.window.setFrame_display_animate(frame, true, true);
        }
    }

    fn is_fullscreen(&self) -> bool {
        self.window.styleMask().contains(NSWindowStyleMask::FullScreen)
    }

    /// The volume slider is being dragged: the app keeps its value once released.
    fn is_dragging(&self) -> bool {
        NSApplication::sharedApplication(self.window.mtm())
            .currentEvent()
            .is_some_and(|event| event.r#type() == NSEventType::LeftMouseDragged)
    }
}

/// A click on the picture takes control if it is the one the settings chose, away from the menu.
fn take_on_click(trigger: TakeTrigger, controls: &Rc<Controls>) -> ClickHandler {
    let controls = Rc::downgrade(controls);
    Rc::new(move |point, count, modifiers| {
        let Some(controls) = controls.upgrade() else {
            return;
        };
        if actions::is_take_click(trigger, count, modifiers) && !controls.menu.covers(point) {
            controls.take_control(ActionTrigger::Click, controls.stage.point_at(point));
        }
    })
}

/// ⌘↩, with no other modifier.
fn is_take_shortcut(event: &NSEvent) -> bool {
    RETURN_KEYS.contains(&event.keyCode()) && flags(event) == NSEventModifierFlags::Command
}

/// ⌘ and the comma, by its character: its key changes with the keyboard's layout.
fn is_settings_shortcut(event: &NSEvent) -> bool {
    flags(event) == NSEventModifierFlags::Command
        && event.charactersIgnoringModifiers().is_some_and(|characters| characters.to_string() == SETTINGS_KEY)
}

fn flags(event: &NSEvent) -> NSEventModifierFlags {
    event.modifierFlags() & NSEventModifierFlags::DeviceIndependentFlagsMask
}

fn observe(window: &NativeWindow, name: &NSNotificationName, action: impl Fn(&NSWindow) + 'static) -> Observer {
    let block = RcBlock::new(move |notification: NonNull<NSNotification>| {
        // SAFETY: AppKit hands a valid notification for the duration of the call.
        let notification = unsafe { notification.as_ref() };
        if let Some(window) = notification.object().and_then(|object| object.downcast::<NSWindow>().ok()) {
            action(&window);
        }
    });
    let object: &AnyObject = window;
    // SAFETY: the actions only touch the window, its layers and an atomic boolean, on the main queue
    // where AppKit posts window notifications; the observer is removed in `StreamWindow::drop`.
    unsafe {
        NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
            Some(name),
            Some(object),
            None,
            &block,
        )
    }
}
