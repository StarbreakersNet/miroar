//! What the stream window shows until the stream plays: the logo's sun rises one notch per
//! connection step above its horizon, with the steps below, then the failure if there is one.
//! Everything here runs on the main thread.
//!
//! Layers use AppKit's coordinates: the origin is at the bottom left, y goes up.

use std::cell::{Cell, RefCell};
use std::f64::consts::PI;
use std::ptr;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send};
use objc2_app_kit::{
    NSAutoresizingMaskOptions, NSCursor, NSEvent, NSFont, NSFontWeight, NSFontWeightMedium, NSFontWeightRegular,
    NSFontWeightSemibold, NSResponder, NSView, NSWorkspace,
};
use objc2_core_foundation::{CFRetained, CFType, CGAffineTransform, CGFloat, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGColor, CGMutablePath, CGPath};
use objc2_foundation::{NSArray, NSDictionary, NSNull, NSNumber, NSObject, NSRect, NSString};
use objc2_quartz_core::{
    CAAction, CABasicAnimation, CAGradientLayer, CALayer, CAMediaTiming, CAMediaTimingFunction, CAShapeLayer,
    CATextLayer, CATransaction, kCAAlignmentCenter, kCAAlignmentLeft, kCALineCapRound,
    kCAMediaTimingFunctionEaseInEaseOut, kCATruncationEnd,
};

use super::main_thread::OnMain;
use crate::pace::{Advance, Pace, STEP_TIME, Stage};
use crate::platform::{ConnectStep, LoaderInfo, LoaderTexts, ViewAction, ViewHandler};

const SKY_WIDTH: CGFloat = 720.0;
const SKY_HEIGHT: CGFloat = 200.0;
const SUN: CGFloat = 120.0;
const HORIZON_HEIGHT: CGFloat = 3.0;
const BAR_WIDTHS: [CGFloat; 3] = [110.0, 74.0, 40.0];
const BAR_OPACITIES: [f32; 3] = [0.7, 0.45, 0.25];
const BAR_OPACITIES_READY: [f32; 3] = [1.0, 0.8, 0.55];
const BAR_HEIGHT: CGFloat = 4.0;
const BAR_GAP: CGFloat = 7.0;
/// From the top of the sky to the bottom of the last bar.
const SCENE_HEIGHT: CGFloat = SKY_HEIGHT + HORIZON_HEIGHT + 10.0 + 3.0 * BAR_HEIGHT + 2.0 * BAR_GAP;
const TITLE_SIZE: CGFloat = 22.0;
const TITLE_HEIGHT: CGFloat = 28.0;
const DETAIL_SIZE: CGFloat = 13.0;
const DETAIL_HEIGHT: CGFloat = 36.0;
const LABEL_SIZE: CGFloat = 14.0;
const LABEL_HEIGHT: CGFloat = 18.0;
const ICON: CGFloat = 20.0;
const ICON_GAP: CGFloat = 8.0;
const CONNECTOR: CGFloat = 56.0;
const CONNECTOR_MARGIN: CGFloat = 14.0;
const BUTTON_HEIGHT: CGFloat = 34.0;
const BUTTON_PADDING: CGFloat = 16.0;
const BUTTON_GAP: CGFloat = 10.0;
const BUTTON_SIZE: CGFloat = 13.0;
const CORNER_MARGIN: CGFloat = 18.0;
const GLOW_OPACITY: f32 = 0.45;
const GLOW_OPACITY_READY: f32 = 1.0;
const MIN_SCALE: CGFloat = 0.4;
/// How far the sun has risen above the horizon, at each step, once ready and after a failure.
const RISE: [CGFloat; 4] = [0.3, 0.45, 0.6, 0.8];
const RISE_READY: CGFloat = 1.0;
const RISE_FAILED: CGFloat = 0.12;

/// Miroar's "Aube" palette, dark theme.
const BACKGROUND: u32 = 0x000000;
const TEXT: u32 = 0xF3ECF0;
const TEXT_SECONDARY: u32 = 0xB2A7AD;
const TEXT_TERTIARY: u32 = 0x8C8388;
const SURFACE: u32 = 0x1A1417;
const BORDER: u32 = 0x352E32;
const DAWN_LIGHT: u32 = 0xF9A8D4;
const DAWN_DEEP: u32 = 0xC026D3;
const ON_PRIMARY: u32 = 0x110B0E;
const ERROR: u32 = 0xF87171;
const SET_SUN: u32 = 0x4A4247;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mark {
    Done,
    Active,
    Pending,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ButtonRole {
    /// Closes the window, which the app hears as [`ViewAction::Closed`].
    Close,
    Retry,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ButtonStyle {
    Primary,
    Secondary,
}

pub struct ButtonIvars {
    role: ButtonRole,
    on_action: ViewHandler,
    background: Retained<CALayer>,
}

define_class!(
    /// A button drawn in Miroar's colors. A view of its own, so that a click on it never moves a
    /// borderless window.
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "MiroarLoaderButton"]
    #[ivars = ButtonIvars]
    struct LoaderButton;

    impl LoaderButton {
        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }

        #[unsafe(method(mouseDownCanMoveWindow))]
        fn mouse_down_can_move_window(&self) -> bool {
            false
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _event: &NSEvent) {
            self.ivars().background.setOpacity(0.75);
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, event: &NSEvent) {
            self.ivars().background.setOpacity(1.0);
            let point = self.convertPoint_fromView(event.locationInWindow(), None);
            if contains(self.bounds(), point) {
                self.press();
            }
        }

        #[unsafe(method(resetCursorRects))]
        fn reset_cursor_rects(&self) {
            self.addCursorRect_cursor(self.bounds(), &NSCursor::pointingHandCursor());
        }
    }
);

impl LoaderButton {
    fn new(mtm: MainThreadMarker, role: ButtonRole, style: ButtonStyle, on_action: ViewHandler) -> Retained<Self> {
        let background = CALayer::new();
        background.setCornerRadius(8.0);
        match style {
            ButtonStyle::Primary => background.setBackgroundColor(Some(&color(DAWN_LIGHT))),
            ButtonStyle::Secondary => {
                background.setBackgroundColor(Some(&color(SURFACE)));
                background.setBorderColor(Some(&color(BORDER)));
                background.setBorderWidth(1.0);
            }
        }
        let this = Self::alloc(mtm).set_ivars(ButtonIvars { role, on_action, background: background.clone() });
        // SAFETY: NSView's designated initializer, which `LoaderButton` inherits without redefining it.
        let this: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: NSRect::ZERO] };
        this.setLayer(Some(&background));
        this.setWantsLayer(true);
        this
    }

    fn press(&self) {
        match self.ivars().role {
            ButtonRole::Close => {
                if let Some(window) = self.window() {
                    window.performClose(None);
                }
            }
            ButtonRole::Retry => (self.ivars().on_action)(ViewAction::Retry),
        }
    }
}

struct Button {
    view: Retained<LoaderButton>,
    label: Retained<CATextLayer>,
}

impl Button {
    fn new(mtm: MainThreadMarker, role: ButtonRole, style: ButtonStyle, text: &str, on_action: ViewHandler) -> Self {
        let view = LoaderButton::new(mtm, role, style, on_action);
        let text_color = if style == ButtonStyle::Primary { ON_PRIMARY } else { TEXT };
        let weight = if style == ButtonStyle::Primary { weight_semibold() } else { weight_medium() };
        let label = text_layer(&NSFont::systemFontOfSize_weight(BUTTON_SIZE, weight), text_color, true);
        view.ivars().background.addSublayer(&label);
        stay_still(&view.ivars().background);
        stay_still(&label);
        let this = Self { view, label };
        this.set_text(text);
        this
    }

    fn set_text(&self, text: &str) {
        set_text(&self.label, text);
        self.label.setFrame(CGRect::new(
            CGPoint::new(BUTTON_PADDING, (BUTTON_HEIGHT - LABEL_HEIGHT) / 2.0 - 1.0),
            CGSize::new(self.size().width - 2.0 * BUTTON_PADDING, LABEL_HEIGHT),
        ));
    }

    fn size(&self) -> CGSize {
        CGSize::new(self.label.preferredFrameSize().width.ceil() + 2.0 * BUTTON_PADDING, BUTTON_HEIGHT)
    }

    fn place(&self, origin: CGPoint) {
        self.view.setFrame(NSRect::new(origin, self.size()));
    }

    fn set_shown(&self, is_shown: bool) {
        self.view.setHidden(!is_shown);
    }
}

/// One step: its mark (a ring that spins while it runs, a check once done, a cross if it failed)
/// and its name.
struct StepRow {
    icon: Retained<CALayer>,
    ring: Retained<CAShapeLayer>,
    arc: Retained<CAShapeLayer>,
    disc: Retained<CAShapeLayer>,
    check: Retained<CAShapeLayer>,
    cross: Retained<CAShapeLayer>,
    label: Retained<CATextLayer>,
}

impl StepRow {
    fn new(text: &str) -> Self {
        let icon = CALayer::new();
        icon.setBounds(CGRect::new(CGPoint::ZERO, CGSize::new(ICON, ICON)));
        let circle = circle_path(ICON, ICON / 2.0 - 1.5);
        let ring = shape(&circle, None, Some(BORDER), 3.0);
        let arc = shape(&circle, None, Some(DAWN_LIGHT), 3.0);
        arc.setStrokeEnd(0.25);
        let disc = shape(&circle_path(ICON, ICON / 2.0), Some(DAWN_LIGHT), None, 0.0);
        let check = shape(&polyline(&[(6.0, 9.6), (8.6, 7.0), (14.0, 12.4)]), None, Some(ON_PRIMARY), 2.0);
        let cross = shape(&cross_path(), None, Some(ON_PRIMARY), 2.0);
        for layer in [&ring, &arc, &disc, &check, &cross] {
            layer.setFrame(CGRect::new(CGPoint::ZERO, CGSize::new(ICON, ICON)));
            icon.addSublayer(layer);
        }
        let label = text_layer(&NSFont::systemFontOfSize_weight(LABEL_SIZE, weight_regular()), TEXT, false);
        set_text(&label, text);
        Self { icon, ring, arc, disc, check, cross, label }
    }

    fn width(&self) -> CGFloat {
        ICON + ICON_GAP + self.label.preferredFrameSize().width.ceil()
    }

    fn mark(&self, mark: Mark) {
        self.ring.setHidden(!matches!(mark, Mark::Active | Mark::Pending));
        self.arc.setHidden(mark != Mark::Active);
        self.disc.setHidden(!matches!(mark, Mark::Done | Mark::Failed));
        self.check.setHidden(mark != Mark::Done);
        self.cross.setHidden(mark != Mark::Failed);
        let fill = if mark == Mark::Failed { ERROR } else { DAWN_LIGHT };
        self.disc.setFillColor(Some(&color(fill)));
        let text = match mark {
            Mark::Done | Mark::Active => TEXT,
            Mark::Pending => TEXT_TERTIARY,
            Mark::Failed => ERROR,
        };
        self.label.setForegroundColor(Some(&color(text)));
        if mark == Mark::Active {
            spin(&self.arc);
        } else {
            self.arc.removeAllAnimations();
        }
    }

    fn layers(&self) -> [&CALayer; 7] {
        [&self.icon, &self.ring, &self.arc, &self.disc, &self.check, &self.cross, &self.label]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Progress(ConnectStep),
    /// Every step is done: the stream is about to show.
    Ready,
    Failed(ConnectStep),
    Hidden,
}

impl State {
    fn mark(self, step: ConnectStep) -> Mark {
        match self {
            Self::Progress(current) if step == current => Mark::Active,
            Self::Failed(current) if step == current => Mark::Failed,
            Self::Progress(current) | Self::Failed(current) if step > current => Mark::Pending,
            _ => Mark::Done,
        }
    }
}

pub struct Loader {
    view: Retained<NSView>,
    group: Retained<CALayer>,
    sky: Retained<CALayer>,
    sun: Retained<CALayer>,
    glow: Retained<CALayer>,
    face: Retained<CAGradientLayer>,
    horizon: Retained<CAGradientLayer>,
    bars: Retained<CALayer>,
    bar_layers: Vec<Retained<CALayer>>,
    title: Retained<CATextLayer>,
    detail: Retained<CATextLayer>,
    corner: Retained<CATextLayer>,
    steps: Vec<StepRow>,
    connectors: Vec<Retained<CALayer>>,
    cancel: Button,
    close: Button,
    retry: Button,
    state: Cell<State>,
    pace: Cell<Pace>,
    /// Called once the progress leaves for the stream.
    on_over: RefCell<Option<Box<dyn FnOnce()>>>,
    size: Cell<CGSize>,
    texts: RefCell<LoaderTexts>,
    host_name: String,
    failure_title: RefCell<String>,
    is_motion_reduced: bool,
}

impl Loader {
    /// Adds itself above everything in `content`, showing the first step.
    pub fn new(
        mtm: MainThreadMarker,
        content: &NSView,
        info: &LoaderInfo,
        ready_pause: Duration,
        on_action: &ViewHandler,
    ) -> Self {
        let root = CALayer::new();
        root.setBackgroundColor(Some(&color(BACKGROUND)));
        let view = NSView::initWithFrame(mtm.alloc(), content.bounds());
        view.setLayer(Some(&root));
        view.setWantsLayer(true);
        view.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        content.addSubview(&view);

        let group = CALayer::new();
        root.addSublayer(&group);
        let sky = CALayer::new();
        sky.setMasksToBounds(true);
        group.addSublayer(&sky);
        let sun = CALayer::new();
        sun.setBounds(CGRect::new(CGPoint::ZERO, CGSize::new(SUN, SUN)));
        let glow = CALayer::new();
        glow.setFrame(CGRect::new(CGPoint::ZERO, CGSize::new(SUN, SUN)));
        glow.setCornerRadius(SUN / 2.0);
        glow.setBackgroundColor(Some(&color(DAWN_LIGHT)));
        glow.setShadowColor(Some(&color(DAWN_LIGHT)));
        glow.setShadowOffset(CGSize::ZERO);
        glow.setShadowRadius(30.0);
        glow.setShadowOpacity(GLOW_OPACITY);
        glow.setShadowPath(Some(&circle_path(SUN, SUN / 2.0)));
        let face = CAGradientLayer::new();
        face.setFrame(CGRect::new(CGPoint::ZERO, CGSize::new(SUN, SUN)));
        face.setCornerRadius(SUN / 2.0);
        face.setMasksToBounds(true);
        face.setStartPoint(CGPoint::new(0.5, 1.0));
        face.setEndPoint(CGPoint::new(0.5, 0.0));
        sun.addSublayer(&glow);
        sun.addSublayer(&face);
        sky.addSublayer(&sun);
        let horizon = CAGradientLayer::new();
        horizon.setCornerRadius(HORIZON_HEIGHT / 2.0);
        horizon.setStartPoint(CGPoint::new(0.0, 0.5));
        horizon.setEndPoint(CGPoint::new(1.0, 0.5));
        group.addSublayer(&horizon);
        let bars = CALayer::new();
        let bar_layers: Vec<_> = BAR_OPACITIES
            .iter()
            .map(|&opacity| {
                let bar = CALayer::new();
                bar.setCornerRadius(BAR_HEIGHT / 2.0);
                bar.setOpacity(opacity);
                bars.addSublayer(&bar);
                bar
            })
            .collect();
        group.addSublayer(&bars);

        let title = text_layer(&NSFont::systemFontOfSize_weight(TITLE_SIZE, weight_semibold()), TEXT, true);
        let detail = text_layer(&NSFont::systemFontOfSize_weight(DETAIL_SIZE, weight_regular()), TEXT_SECONDARY, true);
        detail.setWrapped(true);
        let corner = text_layer(&NSFont::systemFontOfSize_weight(DETAIL_SIZE, weight_regular()), TEXT_SECONDARY, false);
        set_text(&corner, &format!("{} · {}", info.host_name, info.address));
        root.addSublayer(&corner);
        for layer in [&title, &detail] {
            group.addSublayer(layer);
        }
        let steps: Vec<_> = info.texts.steps.iter().map(|text| StepRow::new(text)).collect();
        let connectors: Vec<_> = (1..steps.len())
            .map(|_| {
                let connector = CALayer::new();
                connector.setCornerRadius(1.0);
                group.addSublayer(&connector);
                connector
            })
            .collect();
        for step in &steps {
            group.addSublayer(&step.icon);
            group.addSublayer(&step.label);
        }

        let cancel = Button::new(mtm, ButtonRole::Close, ButtonStyle::Secondary, &info.texts.cancel, on_action.clone());
        let close = Button::new(mtm, ButtonRole::Close, ButtonStyle::Secondary, &info.texts.close, on_action.clone());
        let retry = Button::new(mtm, ButtonRole::Retry, ButtonStyle::Primary, &info.texts.retry, on_action.clone());
        for button in [&cancel, &close, &retry] {
            content.addSubview(&button.view);
        }

        let this = Self {
            view,
            group,
            sky,
            sun,
            glow,
            face,
            horizon,
            bars,
            bar_layers,
            title,
            detail,
            corner,
            steps,
            connectors,
            cancel,
            close,
            retry,
            state: Cell::new(State::Progress(ConnectStep::Host)),
            pace: Cell::new(Pace::new(Instant::now(), ready_pause)),
            on_over: RefCell::new(None),
            size: Cell::new(content.bounds().size),
            texts: RefCell::new(info.texts.clone()),
            host_name: info.host_name.clone(),
            failure_title: RefCell::new(String::new()),
            is_motion_reduced: NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion(),
        };
        without_animation(|| this.render());
        this
    }

    /// Steps before `step` are done. It shows once they have been seen, unless failed or hidden by then.
    pub fn show_step(self: &Rc<Self>, step: ConnectStep) {
        self.change_pace(|pace| pace.reach(step));
        self.advance();
    }

    /// The stream plays: the steps left show, then the progress fades out and `on_over` is called.
    pub fn finish(self: &Rc<Self>, on_over: impl FnOnce() + 'static) {
        *self.on_over.borrow_mut() = Some(Box::new(on_over));
        self.change_pace(Pace::finish);
        self.advance();
    }

    fn change_pace<T>(&self, change: impl FnOnce(&mut Pace) -> T) -> T {
        let mut pace = self.pace.get();
        let result = change(&mut pace);
        self.pace.set(pace);
        result
    }

    fn advance(self: &Rc<Self>) {
        while matches!(self.state.get(), State::Progress(_) | State::Ready) {
            match self.change_pace(|pace| pace.advance(Instant::now())) {
                Advance::Show(Stage::Step(step)) => self.show(State::Progress(step)),
                Advance::Show(Stage::Ready) => self.show(State::Ready),
                Advance::Show(Stage::Over) => self.leave(),
                Advance::Wait(left) => return self.advance_after(left),
                Advance::Idle => return,
            }
        }
    }

    fn advance_after(self: &Rc<Self>, delay: Duration) {
        let loader = Arc::new(OnMain::new(Rc::downgrade(self), self.view.mtm()));
        OnMain::run_after(&loader, delay, |loader| {
            if let Some(loader) = loader.upgrade() {
                loader.advance();
            }
        });
    }

    fn show(&self, state: State) {
        self.state.set(state);
        self.animate(|| self.render());
    }

    fn leave(&self) {
        self.hide();
        let on_over = self.on_over.borrow_mut().take();
        if let Some(on_over) = on_over {
            on_over();
        }
    }

    /// The step that was running fails, at once.
    pub fn show_failure(&self, title: &str, detail: &str) {
        let step = match self.state.get() {
            State::Progress(_) | State::Ready => self.pace.get().current_step(),
            State::Failed(step) => step,
            State::Hidden => return,
        };
        self.on_over.borrow_mut().take();
        *self.failure_title.borrow_mut() = title.to_owned();
        set_text(&self.detail, detail);
        self.show(State::Failed(step));
    }

    /// A failure keeps its own texts.
    pub fn show_texts(&self, texts: &LoaderTexts) {
        self.texts.replace(texts.clone());
        without_animation(|| {
            for (row, text) in self.steps.iter().zip(&texts.steps) {
                set_text(&row.label, text);
            }
            for (button, text) in
                [(&self.cancel, &texts.cancel), (&self.close, &texts.close), (&self.retry, &texts.retry)]
            {
                button.set_text(text);
            }
            self.render();
        });
    }

    /// Fades out over the stream.
    fn hide(&self) {
        self.state.set(State::Hidden);
        for button in [&self.cancel, &self.close, &self.retry] {
            button.set_shown(false);
        }
        // Once gone, nothing is left above the stream's layer.
        let views: Vec<Retained<NSView>> = [&*self.view]
            .into_iter()
            .chain([&self.cancel, &self.close, &self.retry].map(|button| -> &NSView { &button.view }))
            .map(|view| view.retain())
            .collect();
        let done = RcBlock::new(move || {
            for view in &views {
                view.removeFromSuperview();
            }
        });
        CATransaction::begin();
        CATransaction::setAnimationDuration(0.25);
        // SAFETY: the block only removes views, on the main thread where Core Animation calls it.
        unsafe { CATransaction::setCompletionBlock(Some(&done)) };
        if let Some(root) = self.view.layer() {
            root.setOpacity(0.0);
        }
        CATransaction::commit();
    }

    pub fn layout(&self, size: CGSize) {
        self.size.set(size);
        without_animation(|| self.place());
    }

    /// Sharp text and shapes on the window's display.
    pub fn set_scale(&self, scale: CGFloat) {
        let mut layers: Vec<&CALayer> = vec![&self.title, &self.detail, &self.corner];
        layers.extend(self.steps.iter().flat_map(StepRow::layers));
        for button in [&self.cancel, &self.close, &self.retry] {
            layers.push(&button.label);
        }
        without_animation(|| {
            for layer in layers {
                layer.setContentsScale(scale);
            }
        });
    }

    fn animate(&self, change: impl FnOnce()) {
        CATransaction::begin();
        CATransaction::setAnimationDuration(STEP_TIME.as_secs_f64());
        CATransaction::setAnimationTimingFunction(Some(&ease_in_out()));
        change();
        CATransaction::commit();
    }

    fn render(&self) {
        let state = self.state.get();
        if state == State::Hidden {
            return;
        }
        let is_failed = matches!(state, State::Failed(_));
        set_text(&self.title, &self.title_text());
        self.detail.setHidden(!is_failed);
        if is_failed {
            set_colors(&self.face, &[color(SET_SUN), color(SET_SUN)]);
            set_horizon(&self.horizon, ERROR, ERROR, 0.3);
            self.glow.setHidden(true);
            for bar in &self.bar_layers {
                bar.setBackgroundColor(Some(&color(SET_SUN)));
            }
            self.glow.removeAllAnimations();
            self.bars.removeAllAnimations();
        } else {
            set_colors(&self.face, &[color(DAWN_LIGHT), color(DAWN_DEEP)]);
            set_horizon(&self.horizon, DAWN_DEEP, DAWN_LIGHT, 0.25);
            self.glow.setHidden(false);
            for bar in &self.bar_layers {
                bar.setBackgroundColor(Some(&color(DAWN_LIGHT)));
            }
            if state == State::Ready {
                self.glow.setShadowOpacity(GLOW_OPACITY_READY);
                for (bar, opacity) in self.bar_layers.iter().zip(BAR_OPACITIES_READY) {
                    bar.setOpacity(opacity);
                }
            } else if !self.is_motion_reduced {
                pulse(&self.glow, "shadowOpacity", 0.3, 0.6, 1.3);
                pulse(&self.bars, "opacity", 1.0, 0.45, 0.9);
            }
        }
        for (index, row) in self.steps.iter().enumerate() {
            row.mark(state.mark(ConnectStep::ALL[index]));
        }
        for (index, connector) in self.connectors.iter().enumerate() {
            let is_done = state.mark(ConnectStep::ALL[index]) == Mark::Done;
            connector.setBackgroundColor(Some(&color(if is_done { DAWN_LIGHT } else { BORDER })));
        }
        self.cancel.set_shown(!is_failed);
        self.close.set_shown(is_failed);
        self.retry.set_shown(is_failed);
        self.place();
    }

    fn title_text(&self) -> String {
        match self.state.get() {
            State::Ready => self.texts.borrow().ready.clone(),
            State::Failed(_) => self.failure_title.borrow().clone(),
            State::Progress(_) | State::Hidden => self.texts.borrow().title(&self.host_name),
        }
    }

    fn place(&self) {
        let rise = match self.state.get() {
            State::Progress(step) => RISE[step as usize],
            State::Ready => RISE_READY,
            State::Failed(_) => RISE_FAILED,
            State::Hidden => return,
        };
        let is_failed = matches!(self.state.get(), State::Failed(_));
        let size = self.size.get();
        let row_width = self.steps.iter().map(StepRow::width).sum::<CGFloat>()
            + (self.steps.len().saturating_sub(1)) as CGFloat * (CONNECTOR + 2.0 * CONNECTOR_MARGIN);
        let width = SKY_WIDTH.max(row_width);
        let height = if is_failed {
            SCENE_HEIGHT + 22.0 + TITLE_HEIGHT + 8.0 + DETAIL_HEIGHT + 14.0 + ICON + 18.0 + BUTTON_HEIGHT
        } else {
            SCENE_HEIGHT + 22.0 + TITLE_HEIGHT + 18.0 + ICON
        };
        let room = CGSize::new(size.width - 48.0, size.height - 2.0 * (BUTTON_HEIGHT + CORNER_MARGIN));
        let scale = (room.width / width).min(room.height / height).clamp(MIN_SCALE, 1.0);
        self.group.setBounds(CGRect::new(CGPoint::ZERO, CGSize::new(width, height)));
        self.group.setPosition(CGPoint::new(size.width / 2.0, size.height / 2.0));
        self.group.setAffineTransform(CGAffineTransform { a: scale, b: 0.0, c: 0.0, d: scale, tx: 0.0, ty: 0.0 });

        // From the top of the group down.
        let at = |top: CGFloat, item_height: CGFloat| height - top - item_height;
        let center_x = width / 2.0;
        self.sky.setFrame(CGRect::new(
            CGPoint::new(center_x - SKY_WIDTH / 2.0, at(0.0, SKY_HEIGHT)),
            CGSize::new(SKY_WIDTH, SKY_HEIGHT),
        ));
        self.sun.setPosition(CGPoint::new(SKY_WIDTH / 2.0, SUN * rise - SUN / 2.0));
        let mut top = SKY_HEIGHT;
        self.horizon.setFrame(CGRect::new(
            CGPoint::new(center_x - SKY_WIDTH / 2.0, at(top, HORIZON_HEIGHT)),
            CGSize::new(SKY_WIDTH, HORIZON_HEIGHT),
        ));
        top += HORIZON_HEIGHT + 10.0;
        let bars_height = SCENE_HEIGHT - top;
        self.bars.setFrame(CGRect::new(CGPoint::new(0.0, at(top, bars_height)), CGSize::new(width, bars_height)));
        for (index, (bar, bar_width)) in self.bar_layers.iter().zip(BAR_WIDTHS).enumerate() {
            let bar_top = index as CGFloat * (BAR_HEIGHT + BAR_GAP);
            bar.setFrame(CGRect::new(
                CGPoint::new(center_x - bar_width / 2.0, bars_height - bar_top - BAR_HEIGHT),
                CGSize::new(bar_width, BAR_HEIGHT),
            ));
        }
        top = SCENE_HEIGHT + 22.0;
        self.title.setFrame(CGRect::new(CGPoint::new(0.0, at(top, TITLE_HEIGHT)), CGSize::new(width, TITLE_HEIGHT)));
        top += TITLE_HEIGHT;
        if is_failed {
            top += 8.0;
            let detail_width = SKY_WIDTH;
            self.detail.setFrame(CGRect::new(
                CGPoint::new(center_x - detail_width / 2.0, at(top, DETAIL_HEIGHT)),
                CGSize::new(detail_width, DETAIL_HEIGHT),
            ));
            top += DETAIL_HEIGHT + 14.0;
        } else {
            top += 18.0;
        }
        let mut x = center_x - row_width / 2.0;
        for (index, row) in self.steps.iter().enumerate() {
            if index > 0 {
                x += CONNECTOR_MARGIN;
                self.connectors[index - 1].setFrame(CGRect::new(
                    CGPoint::new(x, at(top + ICON / 2.0 - 1.0, 2.0)),
                    CGSize::new(CONNECTOR, 2.0),
                ));
                x += CONNECTOR + CONNECTOR_MARGIN;
            }
            row.icon.setPosition(CGPoint::new(x + ICON / 2.0, at(top, ICON) + ICON / 2.0));
            let label_width = row.width() - ICON - ICON_GAP;
            row.label.setFrame(CGRect::new(
                CGPoint::new(x + ICON + ICON_GAP, at(top + (ICON - LABEL_HEIGHT) / 2.0, LABEL_HEIGHT)),
                CGSize::new(label_width, LABEL_HEIGHT),
            ));
            x += row.width();
        }
        top += ICON + 18.0;

        let corner_width = (size.width / 2.0 - 2.0 * CORNER_MARGIN).max(0.0);
        self.corner.setFrame(CGRect::new(CGPoint::new(24.0, CORNER_MARGIN), CGSize::new(corner_width, LABEL_HEIGHT)));
        // The buttons under the steps, where the scaled group puts them.
        let (close, retry) = (self.close.size(), self.retry.size());
        let buttons_width = close.width + BUTTON_GAP + retry.width;
        let buttons_y = size.height / 2.0 + (at(top, BUTTON_HEIGHT) - height / 2.0) * scale;
        let left = size.width / 2.0 - buttons_width / 2.0;
        // They appear in place: only the picture above them moves.
        without_animation(|| {
            self.cancel.place(CGPoint::new(size.width - CORNER_MARGIN - self.cancel.size().width, 12.0));
            self.close.place(CGPoint::new(left, buttons_y));
            self.retry.place(CGPoint::new(left + close.width + BUTTON_GAP, buttons_y));
        });
    }
}

impl Drop for Loader {
    fn drop(&mut self) {
        for button in [&self.cancel, &self.close, &self.retry] {
            button.view.removeFromSuperview();
        }
        self.view.removeFromSuperview();
    }
}

/// AppKit gives a view's own layer its place and size when it likes, outside [`without_animation`]: Core
/// Animation would then animate them, the button growing or shrinking as it appears.
fn stay_still(layer: &CALayer) {
    let keys = ["bounds", "position", "contents", "contentsScale", "hidden", "onOrderIn"].map(NSString::from_str);
    let none = NSNull::null();
    let none: &ProtocolObject<dyn CAAction> = ProtocolObject::from_ref(&*none);
    let keys = keys.each_ref().map(|key| &**key);
    layer.setActions(Some(&NSDictionary::from_slices(&keys, &[none; 6])));
}

fn without_animation(change: impl FnOnce()) {
    CATransaction::begin();
    CATransaction::setDisableActions(true);
    change();
    CATransaction::commit();
}

fn contains(rect: NSRect, point: CGPoint) -> bool {
    point.x >= rect.origin.x
        && point.y >= rect.origin.y
        && point.x < rect.origin.x + rect.size.width
        && point.y < rect.origin.y + rect.size.height
}

fn color(rgb: u32) -> CFRetained<CGColor> {
    color_alpha(rgb, 1.0)
}

fn color_alpha(rgb: u32, alpha: CGFloat) -> CFRetained<CGColor> {
    let channel = |shift: u32| CGFloat::from(((rgb >> shift) & 0xFF) as u8) / 255.0;
    CGColor::new_srgb(channel(16), channel(8), channel(0), alpha)
}

/// `edge` at `fade` from each end, fading out toward it like the logo's horizon; `middle` in the center.
fn set_horizon(horizon: &CAGradientLayer, edge: u32, middle: u32, fade: f64) {
    set_colors(horizon, &[color_alpha(edge, 0.0), color(edge), color(middle), color(edge), color_alpha(edge, 0.0)]);
    horizon.setLocations(Some(&numbers(&[0.0, fade, 0.5, 1.0 - fade, 1.0])));
}

fn set_colors(gradient: &CAGradientLayer, colors: &[CFRetained<CGColor>]) {
    let objects: Vec<&AnyObject> = colors
        .iter()
        .map(|color| {
            let color: &CGColor = color;
            // SAFETY: Core Foundation objects are Objective-C objects, which an NSArray can hold.
            unsafe { &*ptr::from_ref(color).cast::<AnyObject>() }
        })
        .collect();
    let array = NSArray::from_slice(&objects);
    // SAFETY: a gradient layer's colors are CGColors.
    unsafe { gradient.setColors(Some(&array)) };
}

fn numbers(values: &[f64]) -> Retained<NSArray<NSNumber>> {
    let numbers: Vec<_> = values.iter().map(|&value| NSNumber::new_f64(value)).collect();
    NSArray::from_retained_slice(&numbers)
}

fn text_layer(font: &NSFont, rgb: u32, is_centered: bool) -> Retained<CATextLayer> {
    let layer = CATextLayer::new();
    let font_object: &NSFont = font;
    // SAFETY: NSFont is toll-free bridged with CTFont, which a CATextLayer's `font` accepts.
    unsafe { layer.setFont(Some(&*ptr::from_ref(font_object).cast::<CFType>())) };
    layer.setFontSize(font.pointSize());
    layer.setForegroundColor(Some(&color(rgb)));
    // SAFETY: Core Animation constants, valid for the whole run.
    let alignment = unsafe { if is_centered { kCAAlignmentCenter } else { kCAAlignmentLeft } };
    layer.setAlignmentMode(alignment);
    // SAFETY: as above.
    layer.setTruncationMode(unsafe { kCATruncationEnd });
    layer
}

fn set_text(layer: &CATextLayer, text: &str) {
    let text = NSString::from_str(text);
    let object: &AnyObject = &text;
    // SAFETY: a CATextLayer's `string` accepts an NSString.
    unsafe { layer.setString(Some(object)) };
}

fn weight_regular() -> NSFontWeight {
    // SAFETY: AppKit constant, valid for the whole run.
    unsafe { NSFontWeightRegular }
}

fn weight_medium() -> NSFontWeight {
    // SAFETY: as above.
    unsafe { NSFontWeightMedium }
}

fn weight_semibold() -> NSFontWeight {
    // SAFETY: as above.
    unsafe { NSFontWeightSemibold }
}

fn ease_in_out() -> Retained<CAMediaTimingFunction> {
    // SAFETY: Core Animation constant, valid for the whole run.
    CAMediaTimingFunction::functionWithName(unsafe { kCAMediaTimingFunctionEaseInEaseOut })
}

/// A circle centered in a square layer of side `size`.
fn circle_path(size: CGFloat, radius: CGFloat) -> CFRetained<CGPath> {
    let center = size / 2.0;
    let rect = CGRect::new(CGPoint::new(center - radius, center - radius), CGSize::new(2.0 * radius, 2.0 * radius));
    // SAFETY: a null transform is allowed.
    unsafe { CGPath::with_ellipse_in_rect(rect, ptr::null()) }
}

fn polyline(points: &[(CGFloat, CGFloat)]) -> CFRetained<CGMutablePath> {
    let path = CGMutablePath::new();
    for (index, &(x, y)) in points.iter().enumerate() {
        // SAFETY: a null transform is allowed.
        unsafe {
            if index == 0 {
                CGMutablePath::move_to_point(Some(&path), ptr::null(), x, y);
            } else {
                CGMutablePath::add_line_to_point(Some(&path), ptr::null(), x, y);
            }
        }
    }
    path
}

fn cross_path() -> CFRetained<CGMutablePath> {
    let path = CGMutablePath::new();
    // SAFETY: a null transform is allowed.
    unsafe {
        CGMutablePath::move_to_point(Some(&path), ptr::null(), 7.0, 7.0);
        CGMutablePath::add_line_to_point(Some(&path), ptr::null(), 13.0, 13.0);
        CGMutablePath::move_to_point(Some(&path), ptr::null(), 13.0, 7.0);
        CGMutablePath::add_line_to_point(Some(&path), ptr::null(), 7.0, 13.0);
    }
    path
}

fn shape(path: &CGPath, fill: Option<u32>, stroke: Option<u32>, line_width: CGFloat) -> Retained<CAShapeLayer> {
    let layer = CAShapeLayer::new();
    layer.setPath(Some(path));
    layer.setFillColor(fill.map(color).as_deref());
    layer.setStrokeColor(stroke.map(color).as_deref());
    layer.setLineWidth(line_width);
    // SAFETY: Core Animation constant, valid for the whole run.
    layer.setLineCap(unsafe { kCALineCapRound });
    layer
}

fn is_animated(layer: &CALayer, key: &NSString) -> bool {
    // SAFETY: the animation is only checked for presence, never changed.
    unsafe { layer.animationForKey(key) }.is_some()
}

fn spin(layer: &CALayer) {
    let key = NSString::from_str("spin");
    if is_animated(layer, &key) {
        return;
    }
    let animation = CABasicAnimation::animationWithKeyPath(Some(&NSString::from_str("transform.rotation.z")));
    let (from, to) = (NSNumber::new_f64(0.0), NSNumber::new_f64(-2.0 * PI));
    // SAFETY: a rotation takes NSNumbers.
    unsafe {
        animation.setFromValue(Some(&from));
        animation.setToValue(Some(&to));
    }
    animation.setDuration(0.9);
    animation.setRepeatCount(f32::INFINITY);
    layer.addAnimation_forKey(&animation, Some(&key));
}

fn pulse(layer: &CALayer, key_path: &str, from: f64, to: f64, duration: f64) {
    let key = NSString::from_str(key_path);
    if is_animated(layer, &key) {
        return;
    }
    let animation = CABasicAnimation::animationWithKeyPath(Some(&key));
    let (from, to) = (NSNumber::new_f64(from), NSNumber::new_f64(to));
    // SAFETY: opacities take NSNumbers.
    unsafe {
        animation.setFromValue(Some(&from));
        animation.setToValue(Some(&to));
    }
    animation.setDuration(duration);
    animation.setAutoreverses(true);
    animation.setRepeatCount(f32::INFINITY);
    animation.setTimingFunction(Some(&ease_in_out()));
    layer.addAnimation_forKey(&animation, Some(&key));
}
