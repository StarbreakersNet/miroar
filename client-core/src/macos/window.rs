//! Native stream window: windowed, borderless (movable by dragging it) or fullscreen,
//! placed in the center or on one half of the display. It opens as the connection starts, showing
//! its progress over the stream until the stream plays. Everything here runs on the main thread.
//!
//! Borderless, an NSWindow does not become key and ignores ⌘W: `NativeWindow` allows
//! it, so that the app's "Close Window" menu also closes the stream.

use std::cell::{Cell, RefCell};
use std::ptr::NonNull;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use block2::RcBlock;
use miroar_protocol::video::Resolution;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObjectProtocol, ProtocolObject};
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSAutoresizingMaskOptions, NSBackingStoreType, NSColor, NSEvent, NSResponder, NSScreen, NSView, NSWindow,
    NSWindowCollectionBehavior, NSWindowDidChangeBackingPropertiesNotification, NSWindowDidExitFullScreenNotification,
    NSWindowDidMoveNotification, NSWindowDidResizeNotification, NSWindowStyleMask, NSWindowWillCloseNotification,
    NSWindowWillEnterFullScreenNotification,
};
use objc2_core_foundation::{CFString, CGFloat, CGPoint, CGRect, CGSize};
use objc2_core_graphics::CGColor;
use objc2_foundation::{NSNotification, NSNotificationCenter, NSNotificationName, NSObject, NSRect, NSString};
use objc2_quartz_core::{CAAutoresizingMask, CALayer, CAMetalLayer, CATextLayer, CATransaction, kCAFilterNearest};

use super::loader::Loader;
use super::render::{Device, Output, configure_layer};
use crate::placement::{self, Rect, Screen};
use crate::platform::{
    ConnectStep, LoaderInfo, OutputError, Scaling, ViewAction, ViewHandler, WindowMode, WindowOptions, WindowPlacement,
};

/// The stream has no translatable title: it is the app's name.
const TITLE: &str = "Miroar";
const ESCAPE_KEY: u16 = 53;
const FRAME_NAME_WINDOWED: &str = "MiroarStream.windowed";
const FRAME_NAME_BORDERLESS: &str = "MiroarStream.borderless";
const STATS_MARGIN: CGFloat = 8.0;
const STATS_HEIGHT: CGFloat = 66.0;
const STATS_WIDTH: CGFloat = 840.0;
const STATS_FONT_SIZE: CGFloat = 12.0;

define_class!(
    #[unsafe(super(NSWindow, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "MiroarStreamWindow"]
    struct NativeWindow;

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

        /// Viewing only: keys are not sent to the host. Escape leaves fullscreen.
        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            let is_fullscreen = self.styleMask().contains(NSWindowStyleMask::FullScreen);
            if event.keyCode() == ESCAPE_KEY && is_fullscreen {
                self.toggleFullScreen(None);
            }
        }
    }
);

type Observer = Retained<ProtocolObject<dyn NSObjectProtocol>>;

pub struct StreamWindow {
    window: Retained<NativeWindow>,
    options: WindowOptions,
    /// The size the window was opened for, until the stream's is known.
    size: Cell<Resolution>,
    container: Retained<CALayer>,
    stats: Retained<CATextLayer>,
    loader: Rc<Loader>,
    picture: Rc<RefCell<Option<Picture>>>,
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
        let container = CALayer::new();
        container.setFrame(bounds);
        container.setBackgroundColor(Some(&CGColor::new_srgb(0.0, 0.0, 0.0, 1.0)));
        container.setMasksToBounds(true);
        let stats = stats_layer(window.backingScaleFactor(), content.size.height);
        stats.setHidden(!options.show_stats);
        container.addSublayer(&stats);

        let view = NSView::initWithFrame(mtm.alloc(), bounds);
        view.setWantsLayer(true);
        let video = NSView::initWithFrame(mtm.alloc(), bounds);
        video.setLayer(Some(&container));
        video.setWantsLayer(true);
        video.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        view.addSubview(&video);
        let loader = Rc::new(Loader::new(mtm, &view, info, &on_action));
        loader.set_scale(window.backingScaleFactor());
        window.setContentView(Some(&view));

        let frame_name = frame_name(options.mode);
        if let Some(name) = &frame_name
            && options.placement == WindowPlacement::Remembered
        {
            restore_frame(&window, name, options.scaling, size);
        }
        loader.layout(window.contentRectForFrameRect(window.frame()).size);
        log::info!(
            "Stream window frame {:?}, screen {:?} at {}x",
            window.frame(),
            screen.frame().size,
            screen.backingScaleFactor()
        );
        let picture = Rc::new(RefCell::new(None::<Picture>));
        let is_closing = Rc::new(Cell::new(false));
        // SAFETY: AppKit constants, valid for the whole run.
        let resized = unsafe { [NSWindowDidResizeNotification, NSWindowDidChangeBackingPropertiesNotification] };
        // SAFETY: as above.
        let closed = unsafe { NSWindowWillCloseNotification };
        let closing = is_closing.clone();
        let mut observers = vec![observe(&window, closed, move |_| {
            is_closed.store(true, Ordering::Release);
            if !closing.get() {
                on_action(ViewAction::Closed);
            }
        })];
        observers.extend(resized.into_iter().map(|name| {
            let (picture, loader) = (picture.clone(), loader.clone());
            observe(&window, name, move |window| {
                if let Some(picture) = picture.borrow().as_ref() {
                    picture.place(window);
                }
                loader.set_scale(window.backingScaleFactor());
                loader.layout(window.contentRectForFrameRect(window.frame()).size);
            })
        }));
        if let Some(name) = frame_name {
            window.saveFrameUsingName(&name);
            observers.extend(save_frame(&window, name));
        }
        window.makeKeyAndOrderFront(None);
        if options.mode == WindowMode::Fullscreen {
            window.toggleFullScreen(None);
        }
        Ok(Self {
            window,
            options: *options,
            size: Cell::new(size),
            container,
            stats,
            loader,
            picture,
            is_closing,
            observers,
            display_hz,
        })
    }

    /// The stream starts: returns its Metal layer, configured for `output`, under the progress.
    /// The window takes the stream's size if it was opened for another.
    pub fn attach(&self, output: Output, device: &Device) -> Retained<CAMetalLayer> {
        let layer = CAMetalLayer::new();
        configure_layer(&layer, device, output);
        set_filter(&layer, self.options.scaling);
        self.container.insertSublayer_atIndex(&layer, 0);
        let size = Resolution { width: output.width, height: output.height };
        if self.options.scaling == Scaling::Fit {
            self.window.setContentAspectRatio(CGSize::new(f64::from(output.width), f64::from(output.height)));
        }
        if self.size.replace(size) != size {
            self.refit(size);
        }
        let picture = Picture { layer: layer.clone(), output, scaling: self.options.scaling };
        picture.place(&self.window);
        *self.picture.borrow_mut() = Some(picture);
        layer
    }

    pub fn show_step(&self, step: ConnectStep) {
        self.loader.show_step(step);
    }

    pub fn show_failure(&self, title: &str, detail: &str) {
        self.loader.show_failure(title, detail);
    }

    /// The stream plays: the progress fades out over it.
    pub fn hide_loader(&self) {
        self.loader.hide();
    }

    pub fn show_stats(&self, text: &str) {
        let text = NSString::from_str(text);
        let object: &AnyObject = &text;
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        // SAFETY: a CATextLayer's `string` accepts an NSString.
        unsafe { self.stats.setString(Some(object)) };
        if let Some(parent) = self.stats.superlayer() {
            let size = self.stats.preferredFrameSize();
            let top = parent.bounds().size.height - STATS_MARGIN;
            self.stats.setFrame(CGRect::new(CGPoint::new(STATS_MARGIN, top - size.height), size));
        }
        CATransaction::commit();
    }

    pub fn close(&self) {
        self.is_closing.set(true);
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
        let content = content_rect(mtm, &screen, &self.options, size, self.window.styleMask());
        let frame = self.window.frameRectForContentRect(content);
        match (self.options.placement, self.options.scaling) {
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
    }
}

impl Drop for StreamWindow {
    fn drop(&mut self) {
        let center = NSNotificationCenter::defaultCenter();
        for observer in &self.observers {
            // SAFETY: `observer` was returned by `addObserverForName:…` of this same center.
            unsafe { center.removeObserver(observer.as_ref()) };
        }
        self.close();
    }
}

fn style_mask(mode: WindowMode) -> NSWindowStyleMask {
    match mode {
        WindowMode::Borderless => NSWindowStyleMask::Borderless,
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

fn rect(frame: NSRect) -> Rect {
    Rect::new(frame.origin.x, frame.origin.y, frame.size.width, frame.size.height)
}

fn ns_rect(rect: Rect) -> NSRect {
    NSRect::new(CGPoint::new(rect.x, rect.y), CGSize::new(rect.width, rect.height))
}

fn new_window(mtm: MainThreadMarker, content: NSRect, style: NSWindowStyleMask) -> Retained<NativeWindow> {
    // SAFETY: NSWindow's designated initializer, which `NativeWindow` inherits without redefining it.
    unsafe {
        msg_send![
            NativeWindow::alloc(mtm),
            initWithContentRect: content,
            styleMask: style,
            backing: NSBackingStoreType::Buffered,
            defer: false,
        ]
    }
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
    window.setMovableByWindowBackground(options.mode == WindowMode::Borderless);
    window.setHasShadow(options.mode != WindowMode::Borderless);
    window.setCollectionBehavior(NSWindowCollectionBehavior::FullScreenPrimary);
}

/// Statistics at the top left of the stream, above the image.
fn stats_layer(scale: CGFloat, height: CGFloat) -> Retained<CATextLayer> {
    let layer = CATextLayer::new();
    let frame = CGRect::new(
        CGPoint::new(STATS_MARGIN, height - STATS_MARGIN - STATS_HEIGHT),
        CGSize::new(STATS_WIDTH, STATS_HEIGHT),
    );
    layer.setFrame(frame);
    layer.setAutoresizingMask(CAAutoresizingMask::LayerMaxXMargin | CAAutoresizingMask::LayerMinYMargin);
    layer.setContentsScale(scale);
    layer.setFontSize(STATS_FONT_SIZE);
    // SAFETY: a CATextLayer's `font` accepts a font name (CFString).
    unsafe { layer.setFont(Some(&CFString::from_static_str("Menlo"))) };
    layer.setForegroundColor(Some(&CGColor::new_srgb(1.0, 1.0, 1.0, 0.95)));
    let background: &CALayer = &layer;
    background.setBackgroundColor(Some(&CGColor::new_srgb(0.0, 0.0, 0.0, 0.6)));
    background.setCornerRadius(4.0);
    layer
}

/// Sharp pixels when they are shown whole.
fn set_filter(layer: &CAMetalLayer, scaling: Scaling) {
    if matches!(scaling, Scaling::Integer | Scaling::Native) {
        // SAFETY: Core Animation constant, valid for the whole run.
        let nearest = unsafe { kCAFilterNearest };
        layer.setMagnificationFilter(nearest);
        layer.setMinificationFilter(nearest);
    }
}

/// The Metal layer inside the window's content, placed according to the scaling mode.
#[derive(Clone)]
struct Picture {
    layer: Retained<CAMetalLayer>,
    output: Output,
    scaling: Scaling,
}

impl Picture {
    fn place(&self, window: &NSWindow) {
        let content = window.contentRectForFrameRect(window.frame()).size;
        let scale = window.backingScaleFactor();
        let rect = placement::image_rect(
            content.width,
            content.height,
            scale,
            self.output.width,
            self.output.height,
            self.scaling,
        );
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        self.layer.setFrame(CGRect::new(CGPoint::new(rect.x, rect.y), CGSize::new(rect.width, rect.height)));
        // The drawable keeps the stream's pixels, whatever the layer's size.
        self.layer.setDrawableSize(CGSize::new(f64::from(self.output.width), f64::from(self.output.height)));
        CATransaction::commit();
    }
}

/// The frame is saved after every move or resize, except in fullscreen and during its transitions.
fn save_frame(window: &NativeWindow, name: Retained<NSString>) -> [Observer; 4] {
    let in_fullscreen = Rc::new(Cell::new(false));
    let save = {
        let in_fullscreen = in_fullscreen.clone();
        Rc::new(move |window: &NSWindow| {
            if !in_fullscreen.get() {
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

/// Runs `action` on every `name` notification of `window`: the picture follows the window's size and
/// its display's pixel density, the frame is saved, `is_closed` turns true when the window closes.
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
