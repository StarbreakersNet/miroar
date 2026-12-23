//! The stream's picture in the window's content, and the crop that hides its side bars.
//!
//! The Metal layer always holds the whole picture: cropping only narrows the window around the
//! picture's center, or enlarges the picture in fullscreen, so clicks still fall where they should.
//!
//! The bars close like a curtain. The window keeps its size meanwhile, see-through where the curtain
//! has passed, and is resized once, when its sides are already empty: whoever films it, such as a
//! shared window, sees one change of size. The way back does the reverse.
//!
//! While the host's desktop is hidden, nothing here has a background: the window only shows what the
//! renderer draws.
//! Everything here runs on the main thread.

use std::cell::{Cell, RefCell};
use std::ptr::{self, NonNull};
use std::rc::Rc;
use std::time::Duration;

use block2::RcBlock;
use miroar_protocol::video::Resolution;
use objc2::rc::Retained;
use objc2_app_kit::{NSColor, NSWindow, NSWorkspace};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGColor, CGPath};
use objc2_foundation::{NSArray, NSNumber, NSPoint, NSString, NSTimer, NSValue};
use objc2_quartz_core::{
    CABasicAnimation, CALayer, CAMediaTiming, CAMediaTimingFunction, CAMetalLayer, CAShapeLayer, CATransaction,
    kCAFilterNearest, kCAMediaTimingFunctionEaseInEaseOut,
};

use super::render::{self, Output};
use super::window::{has_shadow, ns_rect, rect};
use crate::actions::Point;
use crate::curtain::{CLOSE, OPEN};
use crate::placement::{self, Narrowed, Rect};
use crate::platform::{Scaling, WindowOptions};

const CLOSE_S: f64 = CLOSE.as_millis() as f64 / 1000.0;
const OPEN_S: f64 = OPEN.as_millis() as f64 / 1000.0;
/// For the host to send its whole picture again, on top of the curtain's own time.
const HOST_ANSWER: Duration = Duration::from_millis(400);
const FRAME_DASH: isize = 6;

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
    /// Shows the window's edges while its menu does: nothing else tells them with the desktop hidden.
    frame: Retained<CAShapeLayer>,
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
    is_curtain_moving: Cell<bool>,
    is_desktop_hidden: Cell<bool>,
    /// The window stays see-through until then, while the desktop comes back.
    desktop_timer: RefCell<Option<Retained<NSTimer>>>,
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
        let frame = dashed_frame();
        root.addSublayer(&frame);
        Rc::new(Self {
            window: window.into(),
            options,
            root,
            backdrop,
            curtain,
            frame,
            inset: Cell::new(0.0),
            picture: RefCell::new(None),
            wanted: Cell::new(0),
            followed: Cell::new(0),
            narrowed: Cell::new(None),
            is_fullscreen: Cell::new(false),
            is_uncovered: Cell::new(false),
            turn: Cell::new(0),
            is_curtain_moving: Cell::new(false),
            is_desktop_hidden: Cell::new(false),
            desktop_timer: RefCell::new(None),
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
        self.follow_timing();
        self.layout();
    }

    pub fn follow_timing(&self) {
        if let Some(picture) = self.picture.borrow().as_ref() {
            render::set_timing(&picture.layer, self.options.get().present_timing());
        }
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
        let edges = CGRect::new(CGPoint::new(0.5, 0.5), CGSize::new(content.width - 1.0, content.height - 1.0));
        // SAFETY: a null transform leaves the rectangle as it is.
        let path = unsafe { CGPath::with_rect(edges, ptr::null()) };
        self.frame.setPath(Some(&path));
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

    /// The pixel of the stream shown at `point`, in the content's coordinates.
    pub fn pixel_at(&self, point: NSPoint) -> Option<(f64, f64)> {
        let (size, image) = (self.stream_size()?, self.image()?);
        let at = placement::point_in_image(image, point.x, point.y);
        image.contains(point.x, point.y).then(|| (at.x * f64::from(size.width), at.y * f64::from(size.height)))
    }

    /// The content, in its own coordinates.
    pub fn bounds(&self) -> Rect {
        let content = self.content();
        Rect::new(0.0, 0.0, content.width, content.height)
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
        self.dress();
    }

    pub fn is_uncovered(&self) -> bool {
        self.is_uncovered.get()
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
            self.is_curtain_moving.set(true);
            self.dress();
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
        self.is_curtain_moving.set(true);
        self.dress();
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
        self.is_curtain_moving.set(false);
        self.dress();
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

    /// Lets what is behind the window show where the host's desktop was, or stops.
    pub fn hide_desktop(self: &Rc<Self>, is_hidden: bool) {
        if let Some(timer) = self.desktop_timer.take() {
            timer.invalidate();
        }
        if is_hidden || self.is_fullscreen.get() || !self.is_uncovered.get() {
            return self.set_desktop_hidden(is_hidden);
        }
        if !self.is_desktop_hidden.get() {
            return;
        }
        let stage = Rc::downgrade(self);
        let block = RcBlock::new(move |_timer: NonNull<NSTimer>| {
            if let Some(stage) = stage.upgrade() {
                stage.set_desktop_hidden(false);
            }
        });
        let delay_s = (OPEN + HOST_ANSWER).as_secs_f64();
        // SAFETY: the block holds only a weak reference to the stage and runs once, on the main thread.
        let timer = unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(delay_s, false, &block) };
        *self.desktop_timer.borrow_mut() = Some(timer);
    }

    fn set_desktop_hidden(&self, is_hidden: bool) {
        if self.is_desktop_hidden.replace(is_hidden) != is_hidden {
            if let Some(picture) = self.picture.borrow().as_ref() {
                render::set_see_through(&picture.layer, picture.output, is_hidden);
            }
            self.dress();
        }
    }

    pub fn show_frame(&self, is_shown: bool) {
        self.frame.setOpacity(if is_shown { 1.0 } else { 0.0 });
    }

    /// The window lets what is behind it show, or not. The shadow would keep the shape the window had when
    /// it was last drawn.
    pub fn dress(&self) {
        let is_desktop_hidden = self.is_desktop_hidden.get() && self.is_uncovered.get();
        let is_see_through = is_desktop_hidden || self.is_curtain_moving.get();
        let black = (!is_desktop_hidden).then(|| CGColor::new_srgb(0.0, 0.0, 0.0, 1.0));
        without_animation(|| {
            for layer in [&self.backdrop, &self.curtain] {
                layer.setBackgroundColor(black.as_deref());
            }
        });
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
        self.is_curtain_moving.set(false);
        self.dress();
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

pub fn is_motion_reduced() -> bool {
    NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}

fn dashed_frame() -> Retained<CAShapeLayer> {
    let frame = CAShapeLayer::new();
    let dash = NSNumber::new_isize(FRAME_DASH);
    frame.setFillColor(None);
    frame.setStrokeColor(Some(&CGColor::new_srgb(1.0, 1.0, 1.0, 0.6)));
    frame.setLineWidth(1.0);
    frame.setLineDashPattern(Some(&NSArray::from_slice(&[&*dash, &*dash])));
    frame.setOpacity(0.0);
    frame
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
