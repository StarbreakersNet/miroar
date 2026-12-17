//! Fenêtre native du flux : fenêtrée, sans bordure (déplaçable en la tirant) ou plein écran,
//! posée au centre ou sur une moitié de l'écran. Tout ici tourne sur le thread principal.
//!
//! Sans bordure, une NSWindow ne devient pas fenêtre clé et ignore ⌘W : `NativeWindow` le
//! permet, pour que le menu « Fermer la fenêtre » de l'app ferme aussi le flux.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObjectProtocol, ProtocolObject};
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSBackingStoreType, NSColor, NSEvent, NSResponder, NSScreen, NSView, NSWindow, NSWindowCollectionBehavior,
    NSWindowStyleMask, NSWindowWillCloseNotification,
};
use objc2_core_foundation::{CFString, CGFloat, CGPoint, CGRect, CGSize};
use objc2_core_graphics::CGColor;
use objc2_foundation::{NSNotification, NSNotificationCenter, NSObject, NSRect, NSString};
use objc2_quartz_core::{CAAutoresizingMask, CALayer, CAMetalLayer, CATextLayer, CATransaction};

use super::render::{Device, Output, configure_layer};
use crate::placement::{self, Rect, Screen};
use crate::platform::{OutputError, WindowMode, WindowOptions, WindowPlacement};

/// Le flux n'a pas de titre traduisible : c'est le nom de l'app.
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

        /// Sans bouton de fermeture, `performClose:` ne ferait que biper.
        #[unsafe(method(performClose:))]
        fn perform_close(&self, _sender: Option<&AnyObject>) {
            self.close();
        }

        /// Visionnage seul : les touches ne partent pas vers le PC. Échap quitte le plein écran.
        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            let is_fullscreen = self.styleMask().contains(NSWindowStyleMask::FullScreen);
            if event.keyCode() == ESCAPE_KEY && is_fullscreen {
                self.toggleFullScreen(None);
            }
        }
    }
);

pub struct StreamWindow {
    window: Retained<NativeWindow>,
    stats: Retained<CATextLayer>,
    observer: Retained<ProtocolObject<dyn NSObjectProtocol>>,
    /// Fréquence maximale de l'écran à l'ouverture.
    pub display_hz: Option<u32>,
}

impl StreamWindow {
    /// Ouvre la fenêtre et rend son calque Metal, déjà configuré pour `output`.
    pub fn open(
        mtm: MainThreadMarker,
        options: &WindowOptions,
        output: Output,
        device: &Device,
        is_closed: Arc<AtomicBool>,
    ) -> Result<(Self, Retained<CAMetalLayer>), OutputError> {
        let screen = NSScreen::mainScreen(mtm).ok_or_else(|| OutputError::Failed("no display".to_owned()))?;
        let display_hz = u32::try_from(screen.maximumFramesPerSecond()).ok().filter(|&hz| hz > 0);
        let style = style_mask(options.mode);
        let content = content_rect(mtm, &screen, options, output, style);
        let window = new_window(mtm, content, style);
        configure_window(&window, options.mode, output);

        let layer = CAMetalLayer::new();
        configure_layer(&layer, device, output);
        layer.setFrame(CGRect::new(CGPoint::ZERO, content.size));
        layer.setAutoresizingMask(CAAutoresizingMask::LayerWidthSizable | CAAutoresizingMask::LayerHeightSizable);
        let stats = stats_layer(window.backingScaleFactor(), content.size.height);
        stats.setHidden(!options.show_stats);
        layer.addSublayer(&stats);

        let view = NSView::initWithFrame(mtm.alloc(), NSRect::new(CGPoint::ZERO, content.size));
        view.setLayer(Some(&layer));
        view.setWantsLayer(true);
        window.setContentView(Some(&view));

        remember_frame(&window, options, output);
        let observer = observe_close(&window, is_closed);
        window.makeKeyAndOrderFront(None);
        if options.mode == WindowMode::Fullscreen {
            window.toggleFullScreen(None);
        }
        Ok((Self { window, stats, observer, display_hz }, layer))
    }

    pub fn show_stats(&self, text: &str) {
        let text = NSString::from_str(text);
        let object: &AnyObject = &text;
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        // SAFETY: `string` d'un CATextLayer accepte une NSString.
        unsafe { self.stats.setString(Some(object)) };
        if let Some(parent) = self.stats.superlayer() {
            let size = self.stats.preferredFrameSize();
            let top = parent.bounds().size.height - STATS_MARGIN;
            self.stats.setFrame(CGRect::new(CGPoint::new(STATS_MARGIN, top - size.height), size));
        }
        CATransaction::commit();
    }

    pub fn close(&self) {
        self.window.close();
    }
}

impl Drop for StreamWindow {
    fn drop(&mut self) {
        let center = NSNotificationCenter::defaultCenter();
        // SAFETY: `observer` a été rendu par `addObserverForName:…` de ce même centre.
        unsafe { center.removeObserver(self.observer.as_ref()) };
        self.window.close();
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
    output: Output,
    style: NSWindowStyleMask,
) -> NSRect {
    let probe = NSRect::new(CGPoint::ZERO, CGSize::new(100.0, 100.0));
    let title_bar = NSWindow::frameRectForContentRect_styleMask(probe, style, mtm).size.height - probe.size.height;
    let screen = Screen {
        frame: rect(screen.frame()),
        visible: rect(screen.visibleFrame()),
        scale: screen.backingScaleFactor(),
    };
    let content =
        placement::content_rect(&screen, output.width, output.height, options.mode, options.placement, title_bar);
    NSRect::new(CGPoint::new(content.x, content.y), CGSize::new(content.width, content.height))
}

/// AppKit saves the frame (position, size, screen) in the user defaults on every move or resize.
/// One name per style: the same content does not have the same frame with and without a title bar.
fn remember_frame(window: &NSWindow, options: &WindowOptions, output: Output) {
    let name = match options.mode {
        WindowMode::Fullscreen => return,
        WindowMode::Windowed => FRAME_NAME_WINDOWED,
        WindowMode::Borderless => FRAME_NAME_BORDERLESS,
    };
    let name = NSString::from_str(name);
    if options.placement == WindowPlacement::Remembered && window.setFrameUsingName(&name) {
        keep_aspect(window, output);
    }
    window.setFrameAutosaveName(&name);
}

/// The saved frame may come from a stream with other proportions: keep its width and top edge.
fn keep_aspect(window: &NSWindow, output: Output) {
    let content = window.contentRectForFrameRect(window.frame());
    let height = (content.size.width * f64::from(output.height) / f64::from(output.width.max(1))).round();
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

fn new_window(mtm: MainThreadMarker, content: NSRect, style: NSWindowStyleMask) -> Retained<NativeWindow> {
    // SAFETY: initialiseur désigné de NSWindow, que `NativeWindow` hérite sans le redéfinir.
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

fn configure_window(window: &NSWindow, mode: WindowMode, output: Output) {
    // SAFETY: la fenêtre est gardée par `StreamWindow` ; AppKit ne doit pas la libérer à la fermeture.
    unsafe { window.setReleasedWhenClosed(false) };
    window.setTitle(&NSString::from_str(TITLE));
    window.setBackgroundColor(Some(&NSColor::blackColor()));
    window.setContentAspectRatio(CGSize::new(f64::from(output.width), f64::from(output.height)));
    window.setMovableByWindowBackground(mode == WindowMode::Borderless);
    window.setHasShadow(mode != WindowMode::Borderless);
    window.setCollectionBehavior(NSWindowCollectionBehavior::FullScreenPrimary);
}

/// Statistiques en haut à gauche du flux, au-dessus de l'image.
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
    // SAFETY: `font` d'un CATextLayer accepte le nom d'une police (CFString).
    unsafe { layer.setFont(Some(&CFString::from_static_str("Menlo"))) };
    layer.setForegroundColor(Some(&CGColor::new_srgb(1.0, 1.0, 1.0, 0.95)));
    let background: &CALayer = &layer;
    background.setBackgroundColor(Some(&CGColor::new_srgb(0.0, 0.0, 0.0, 0.6)));
    background.setCornerRadius(4.0);
    layer
}

/// `is_closed` passe à vrai quand la fenêtre se ferme, par l'utilisateur ou par l'app.
fn observe_close(window: &NativeWindow, is_closed: Arc<AtomicBool>) -> Retained<ProtocolObject<dyn NSObjectProtocol>> {
    let block = RcBlock::new(move |_: std::ptr::NonNull<NSNotification>| {
        is_closed.store(true, Ordering::Release);
    });
    let object: &AnyObject = window;
    // SAFETY: le bloc ne touche qu'un booléen atomique ; il est retiré dans `StreamWindow::drop`.
    unsafe {
        NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
            Some(NSWindowWillCloseNotification),
            Some(object),
            None,
            &block,
        )
    }
}
