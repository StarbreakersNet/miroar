//! The stream's picture in the window's content, and the crop that hides its side bars.
//!
//! The Metal layer always holds the whole picture: cropping only narrows the window around the
//! picture's center, or enlarges the picture in fullscreen, so clicks still fall where they should.
//!
//! The bars close like a curtain. The window keeps its size meanwhile, see-through where the curtain
//! has passed, and is resized once, when its sides are already empty: whoever films it, such as a
//! shared window, sees one change of size. The way back does the reverse.
//! Everything here runs on the main thread.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use block2::RcBlock;
use miroar_protocol::video::Resolution;
use objc2::rc::Retained;
use objc2_app_kit::{NSColor, NSWindow, NSWorkspace};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_core_graphics::CGColor;
use objc2_foundation::{NSNumber, NSPoint, NSString, NSValue};
use objc2_quartz_core::{
    CABasicAnimation, CALayer, CAMediaTiming, CAMediaTimingFunction, CAMetalLayer, CATransaction, kCAFilterNearest,
    kCAMediaTimingFunctionEaseInEaseOut,
};

use super::render::Output;
use super::window::{has_shadow, ns_rect, rect};
use crate::actions::Point;
use crate::placement::{self, Narrowed, Rect};
use crate::platform::{Scaling, WindowOptions};

const CLOSE_S: f64 = 0.3;
/// Quicker: something new is waiting to be seen.
const OPEN_S: f64 = 0.2;

struct Picture {
    layer: Retained<CAMetalLayer>,
    output: Output,
}

/// How far the visible part of the window is from its left edge, before and after an animation.
#[derive(Clone, Copy)]
pub struct Glide {
    pub from: f64,
    pub to: f64,
    pub duration_s: f64,
}

pub struct Stage {
    window: Retained<NSWindow>,
    options: Rc<Cell<WindowOptions>>,
    root: Retained<CALayer>,
    /// Black behind the curtain, so that what it uncovers stays black until the window lets it go.
    backdrop: Retained<CALayer>,
    /// Clips the picture. Its bounds start where it does, which leaves the picture in place.
    curtain: Retained<CALayer>,
    inset: Cell<f64>,
    picture: RefCell<Option<Picture>>,
    /// Stream pixels to hide on each side, and those the last animation went for.
    wanted: Cell<u32>,
    followed: Cell<u32>,
    /// The window hides this many stream pixels on each side.
    narrowed: Cell<Option<(u32, Narrowed)>>,
    is_fullscreen: Cell<bool>,
    /// Nothing covers the stream anymore.
    is_uncovered: Cell<bool>,
    /// Tells an animation's end whether another one has started since.
    turn: Cell<u32>,
}

impl Stage {
    pub fn new(window: &NSWindow, options: Rc<Cell<WindowOptions>>, bounds: CGRect) -> Rc<Self> {
        let (root, backdrop, curtain) = (CALayer::new(), CALayer::new(), CALayer::new());
        let black = CGColor::new_srgb(0.0, 0.0, 0.0, 1.0);
        root.setFrame(bounds);
        root.setMasksToBounds(true);
        for layer in [&backdrop, &curtain] {
            layer.setFrame(bounds);
            layer.setBackgroundColor(Some(&black));
            root.addSublayer(layer);
        }
        curtain.setMasksToBounds(true);
        Rc::new(Self {
            window: window.into(),
            options,
            root,
            backdrop,
            curtain,
            inset: Cell::new(0.0),
            picture: RefCell::new(None),
            wanted: Cell::new(0),
            followed: Cell::new(0),
            narrowed: Cell::new(None),
            is_fullscreen: Cell::new(false),
            is_uncovered: Cell::new(false),
            turn: Cell::new(0),
        })
    }

    pub fn layer(&self) -> &CALayer {
        &self.root
    }

    pub fn attach(&self, layer: &Retained<CAMetalLayer>, output: Output) {
        if matches!(self.scaling(), Scaling::Integer | Scaling::Native) {
            // SAFETY: Core Animation constant, valid for the whole run.
            let nearest = unsafe { kCAFilterNearest };
            layer.setMagnificationFilter(nearest);
            layer.setMinificationFilter(nearest);
        }
        self.curtain.addSublayer(layer);
        *self.picture.borrow_mut() = Some(Picture { layer: layer.clone(), output });
        self.layout();
    }

    /// Follows the window's content and its display's scale.
    pub fn layout(&self) {
        without_animation(|| self.place());
    }

    fn place(&self) {
        let content = self.content();
        let size = CGSize::new(content.width, content.height);
        self.backdrop.setFrame(CGRect::new(CGPoint::ZERO, size));
        self.place_curtain(content);
        if let Some(picture) = self.picture.borrow().as_ref() {
            let Output { width, height, .. } = picture.output;
            let image = placement::cropped_image_rect(
                (content.width, content.height),
                self.window.backingScaleFactor(),
                (width, height),
                self.shown_side(),
                self.scaling(),
            );
            picture.layer.setFrame(ns_rect(image));
            // The drawable keeps the stream's pixels, whatever the layer's size.
            picture.layer.setDrawableSize(CGSize::new(f64::from(width), f64::from(height)));
        }
    }

    fn place_curtain(&self, content: Rect) {
        let inset = self.inset.get();
        self.curtain.setPosition(CGPoint::new(content.width / 2.0, content.height / 2.0));
        self.curtain.setBounds(CGRect::new(
            CGPoint::new(inset, 0.0),
            CGSize::new((content.width - 2.0 * inset).max(0.0), content.height),
        ));
    }

    fn scaling(&self) -> Scaling {
        self.options.get().scaling
    }

    /// The window's content, on the desktop.
    fn content(&self) -> Rect {
        rect(self.window.contentRectForFrameRect(self.window.frame()))
    }

    fn set_content(&self, content: Rect) {
        self.window.setFrame_display(self.window.frameRectForContentRect(ns_rect(content)), true);
    }

    fn image(&self) -> Option<Rect> {
        self.picture.borrow().as_ref().map(|picture| rect(picture.layer.frame()))
    }

    pub fn options(&self) -> &Rc<Cell<WindowOptions>> {
        &self.options
    }

    /// The stream's size, once it plays.
    pub fn stream_size(&self) -> Option<Resolution> {
        let picture = self.picture.borrow();
        picture.as_ref().map(|picture| Resolution { width: picture.output.width, height: picture.output.height })
    }

    /// Where `point`, in the content's coordinates, falls on the host's picture.
    pub fn point_at(&self, point: NSPoint) -> Option<Point> {
        self.image().map(|image| placement::point_in_image(image, point.x, point.y))
    }

    /// The reverse of [`Self::point_at`]; `None` where the window cuts the picture.
    pub fn place_of(&self, point: Point) -> Option<NSPoint> {
        let point = placement::shown_point(point, self.stream_size()?.width, self.shown_side());
        let content = self.content();
        let (x, y) = placement::point_in_view(self.image()?, content.width, content.height, point)?;
        Some(NSPoint::new(x, y))
    }

    /// Stream pixels hidden on each side now.
    pub fn shown_side(&self) -> u32 {
        if self.is_fullscreen.get() { self.followed.get() } else { self.narrowed.get().map_or(0, |(side, _)| side) }
    }

    /// The window is narrower than the one to remember.
    pub fn is_narrowed(&self) -> bool {
        self.narrowed.get().is_some()
    }

    /// The stream shows, without the connection's progress over it: the crop can follow.
    pub fn uncover(&self) {
        self.is_uncovered.set(true);
    }

    /// `side`: stream pixels to hide on each side; [`Self::follow`] applies it.
    pub fn want_side(&self, side: u32) {
        let limit = self.stream_size().map_or(0, |size| size.width / 2);
        self.wanted.set(if side < limit { side } else { 0 });
    }

    /// Brings the window, or the picture in fullscreen, to the wanted crop. Returns where the visible
    /// part of the window goes, if it moves.
    pub fn follow(self: &Rc<Self>) -> Option<Glide> {
        let side = self.wanted.get();
        if !self.is_uncovered.get() || self.followed.replace(side) == side {
            return None;
        }
        if self.is_fullscreen.get() {
            self.zoom();
            return None;
        }
        let from = self.widen();
        let to = self.cut(self.content(), side);
        self.draw_curtain(from, to)
    }

    fn zoom(&self) {
        if is_motion_reduced() {
            return self.layout();
        }
        CATransaction::begin();
        CATransaction::setAnimationDuration(if self.followed.get() > 0 { CLOSE_S } else { OPEN_S });
        CATransaction::setAnimationTimingFunction(Some(&ease()));
        self.place();
        CATransaction::commit();
    }

    /// The window takes its whole width back at once, its sides still see-through. Returns the inset
    /// of what it shows.
    fn widen(&self) -> f64 {
        if let Some((_, narrowed)) = self.narrowed.take() {
            let shown = self.content();
            let full = self.widened(&narrowed, shown);
            self.inset.set((full.width - shown.width) / 2.0);
            self.set_see_through(true);
            self.keep_aspect(0);
            self.set_content(full);
        }
        self.inset.get()
    }

    fn widened(&self, narrowed: &Narrowed, shown: Rect) -> Rect {
        let screen = self.window.screen().map_or(narrowed.full, |screen| rect(screen.frame()));
        narrowed.widened(shown, self.scaling(), screen)
    }

    /// What hiding `side` takes off each side of a window showing the whole picture in `content`.
    fn cut(&self, content: Rect, side: u32) -> f64 {
        let Some(size) = self.stream_size().filter(|_| side > 0) else {
            return 0.0;
        };
        let scale = self.window.backingScaleFactor();
        let image =
            placement::image_rect(content.width, content.height, scale, size.width, size.height, self.scaling());
        placement::side_cut(image, size.width, side)
    }

    fn draw_curtain(self: &Rc<Self>, from: f64, to: f64) -> Option<Glide> {
        let turn = self.turn.get().wrapping_add(1);
        self.turn.set(turn);
        if from == to {
            self.settle();
            return None;
        }
        let duration_s = if to > from { CLOSE_S } else { OPEN_S };
        let is_fading = is_motion_reduced();
        self.set_see_through(true);
        if is_fading && to > from {
            self.inset.set(to);
            self.layout();
        } else {
            without_animation(|| self.backdrop.setOpacity(0.0));
        }
        let stage = Rc::downgrade(self);
        let done = RcBlock::new(move || {
            if let Some(stage) = stage.upgrade().filter(|stage| stage.turn.get() == turn) {
                stage.settle();
            }
        });
        CATransaction::begin();
        // SAFETY: the block holds only a weak reference to the stage, and Core Animation calls it on
        // the main thread, where the transaction is committed.
        unsafe { CATransaction::setCompletionBlock(Some(&done)) };
        if is_fading {
            let opacity = if to > from { 0.0 } else { 1.0 };
            let read = |layer: &CALayer| NSNumber::new_f32(layer.opacity()).into_super();
            animate(&self.backdrop, "opacity", duration_s, read, || self.backdrop.setOpacity(opacity));
        } else {
            self.inset.set(to);
            let content = self.content();
            let read = |layer: &CALayer| NSValue::new(layer.bounds());
            animate(&self.curtain, "bounds", duration_s, read, || self.place_curtain(content));
        }
        CATransaction::commit();
        Some(Glide { from, to, duration_s })
    }

    /// The end of an animation: the window hides what the curtain does, and is opaque again.
    fn settle(&self) {
        let side = self.followed.get();
        if side > 0 && self.narrowed.get().is_none() {
            self.narrow(side);
        }
        self.inset.set(0.0);
        self.layout();
        without_animation(|| self.backdrop.setOpacity(1.0));
        self.set_see_through(false);
    }

    fn narrow(&self, side: u32) {
        let full = self.content();
        let narrowed = Narrowed::new(full, self.cut(full, side));
        self.narrowed.set(Some((side, narrowed)));
        self.inset.set(0.0);
        self.keep_aspect(side);
        self.set_content(narrowed.shown);
        // As AppKit rounded it, to tell later whether the user moved it.
        self.narrowed.set(Some((side, Narrowed { shown: self.content(), ..narrowed })));
    }

    /// Fit keeps the window to the proportions of what it shows.
    fn keep_aspect(&self, side: u32) {
        if let (Scaling::Fit, Some(size)) = (self.scaling(), self.stream_size()) {
            self.window.setContentAspectRatio(CGSize::new(f64::from(size.width - 2 * side), f64::from(size.height)));
        }
    }

    /// The shadow would keep the shape the window had when it was last drawn.
    fn set_see_through(&self, is_see_through: bool) {
        let options = self.options.get();
        let background = if is_see_through { NSColor::clearColor() } else { NSColor::blackColor() };
        self.window.setOpaque(!is_see_through);
        self.window.setBackgroundColor(Some(&background));
        self.window.setHasShadow(!is_see_through && has_shadow(options.mode, &options));
    }

    /// The content to give the window so that it shows the whole stream at `full`, minus its hidden sides.
    pub fn content_at(&self, full: Rect) -> Rect {
        let Some((side, _)) = self.narrowed.get() else {
            return full;
        };
        let narrowed = Narrowed::new(full, self.cut(full, side));
        self.narrowed.set(Some((side, narrowed)));
        narrowed.shown
    }

    pub fn enter_fullscreen(&self) {
        self.turn.set(self.turn.get().wrapping_add(1));
        self.is_fullscreen.set(true);
        self.inset.set(0.0);
        self.layout();
        without_animation(|| self.backdrop.setOpacity(1.0));
        self.set_see_through(false);
    }

    /// The window comes back as it was: the crop may have changed meanwhile.
    pub fn exit_fullscreen(&self) {
        self.is_fullscreen.set(false);
        if self.shown_side() != self.followed.get() {
            self.widen();
        }
        self.settle();
    }

    /// Before the window closes: its whole frame is the one to remember.
    pub fn widen_for_good(&self) {
        if !self.is_fullscreen.get()
            && let Some((_, narrowed)) = self.narrowed.take()
        {
            let full = self.widened(&narrowed, self.content());
            self.window.setFrame_display(self.window.frameRectForContentRect(ns_rect(full)), false);
        }
    }
}

fn is_motion_reduced() -> bool {
    NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}

/// Animates `key` of `layer` from what it shows to what `change` sets, over `duration_s`.
/// Explicitly: an implicit animation may start from the value shown before one just set without animation.
fn animate(
    layer: &CALayer,
    key: &str,
    duration_s: f64,
    read: impl Fn(&CALayer) -> Retained<NSValue>,
    change: impl FnOnce(),
) {
    let key = NSString::from_str(key);
    // SAFETY: called on the main thread, which alone changes this layer; the presentation layer is
    // only read, at once.
    let shown = unsafe { layer.animationForKey(&key).and_then(|_| layer.presentationLayer()) };
    let from = read(shown.as_deref().unwrap_or(layer));
    without_animation(change);
    let animation = CABasicAnimation::animationWithKeyPath(Some(&key));
    animation.setDuration(duration_s);
    animation.setTimingFunction(Some(&ease()));
    // SAFETY: both values have the type of the property `key` names.
    unsafe {
        animation.setFromValue(Some(&from));
        animation.setToValue(Some(&read(layer)));
    }
    layer.addAnimation_forKey(&animation, Some(&key));
}

fn ease() -> Retained<CAMediaTimingFunction> {
    // SAFETY: Core Animation constant, valid for the whole run.
    let name: &NSString = unsafe { kCAMediaTimingFunctionEaseInEaseOut };
    CAMediaTimingFunction::functionWithName(name)
}

fn without_animation(change: impl FnOnce()) {
    CATransaction::begin();
    CATransaction::setDisableActions(true);
    change();
    CATransaction::commit();
}
