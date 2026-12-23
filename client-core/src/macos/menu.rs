//! The stream window's menu: a bar at the top center of the stream, shown while the pointer is near
//! it and hidden 2.5 s after the pointer leaves. Its grip and host name are the only place that moves
//! the window. The bar's rarer choices are in a native menu behind "…".
//! Everything here runs on the main thread.
//!
//! Views use AppKit's coordinates: the origin is at the bottom left, y goes up.

use std::cell::{Cell, RefCell};
use std::ptr::{self, NonNull};
use std::rc::Rc;

use block2::RcBlock;
use objc2::rc::{Retained, Weak};
use objc2::runtime::{AnyClass, AnyObject};
use objc2::{AllocAnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAnimatablePropertyContainer, NSAnimationContext, NSAppearance, NSAppearanceCustomization,
    NSAppearanceNameDarkAqua, NSAutoresizingMaskOptions, NSBezelStyle, NSBox, NSBoxType, NSButton, NSColor,
    NSControlBorderShape, NSControlSize, NSControlStateValueOff, NSControlStateValueOn, NSCursor, NSEvent, NSFont,
    NSFontWeight, NSFontWeightSemibold, NSGlassEffectView, NSGlassEffectViewStyle, NSImage, NSImageScaling,
    NSImageView, NSLayoutConstraintOrientation, NSLayoutPriorityRequired, NSMenu, NSMenuItem, NSResponder, NSSlider,
    NSStackView, NSStackViewGravity, NSTextField, NSTintProminence, NSTrackingArea, NSTrackingAreaOptions,
    NSUserInterfaceLayoutOrientation, NSView, NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState,
    NSVisualEffectView, NSWindow, NSWindowButton, NSWindowStyleMask,
};
use objc2_core_foundation::{CGFloat, CGPoint, CGRect, CGSize};
use objc2_foundation::{NSEdgeInsets, NSInteger, NSObject, NSPoint, NSRect, NSString, NSTimer};
use objc2_quartz_core::CATransaction;

use crate::placement;
use crate::platform::{MenuTexts, PresentTiming, WindowMode, WindowOptions};
use crate::stats::Quality;

const BAR_HEIGHT: CGFloat = 44.0;
const BAR_PADDING: CGFloat = 8.0;
const BAR_RADIUS: CGFloat = 18.0;
const SPACING: CGFloat = 4.0;
const LIGHTS_SPACING: CGFloat = 8.0;
const LIGHTS_PADDING: CGFloat = 6.0;
const ICON_BUTTON: CGFloat = 32.0;
const HANDLE_HEIGHT: CGFloat = 34.0;
const HANDLE_PADDING: CGFloat = 10.0;
const DOT: CGFloat = 8.0;
const QUALITY_WIDTH: CGFloat = 124.0;
const SLIDER_WIDTH: CGFloat = 96.0;
const VOLUME_LABEL_WIDTH: CGFloat = 44.0;
const VOLUME_SPACING: CGFloat = 10.0;
const DIVIDER_HEIGHT: CGFloat = 18.0;
const NAME_SIZE: CGFloat = 13.0;
const DETAIL_SIZE: CGFloat = 12.0;
const HIDE_DELAY_S: f64 = 2.5;
const FADE_S: f64 = 0.15;

/// Miroar's accent, on what is turned on.
const DAWN_LIGHT: u32 = 0xF9A8D4;
const TAKE_SYMBOL: &str = "cursorarrow.rays";
const CROP_SYMBOL: &str = "rectangle.arrowtriangle.2.inward";
const DESKTOP_SYMBOL: &str = "square.on.square.dashed";
/// With ⌘, as in every macOS app.
pub(super) const SETTINGS_KEY: &str = ",";
const TOGGLED_ALPHA: CGFloat = 0.22;

/// What a control of the menu asks for: its tag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuCommand {
    Close,
    Minimize,
    /// The green light: in or out of fullscreen.
    ToggleFullscreen,
    ToggleStats,
    ToggleMute,
    /// The slider moved: [`Menu::volume`] has its value.
    Volume,
    Reconnect,
    Stop,
    More,
    Mode(WindowMode),
    ToggleAlwaysOnTop,
    ResetPosition,
    ToggleDetailedStats,
    TakeControl,
    ToggleCrop,
    ToggleAutoCrop,
    ToggleDesktop,
    OpenSettings,
    Timing(PresentTiming),
}

impl MenuCommand {
    const ALL: [Self; 23] = [
        Self::Close,
        Self::Minimize,
        Self::ToggleFullscreen,
        Self::ToggleStats,
        Self::ToggleMute,
        Self::Volume,
        Self::Reconnect,
        Self::Stop,
        Self::More,
        Self::Mode(WindowMode::Windowed),
        Self::Mode(WindowMode::Borderless),
        Self::Mode(WindowMode::Fullscreen),
        Self::ToggleAlwaysOnTop,
        Self::ResetPosition,
        Self::ToggleDetailedStats,
        Self::TakeControl,
        Self::ToggleCrop,
        Self::ToggleAutoCrop,
        Self::ToggleDesktop,
        Self::OpenSettings,
        Self::Timing(PresentTiming::Synced),
        Self::Timing(PresentTiming::Immediate),
        Self::Timing(PresentTiming::WithWindow),
    ];

    fn tag(self) -> NSInteger {
        let index = Self::ALL.iter().position(|command| *command == self).expect("every command is listed");
        NSInteger::try_from(index).expect("a handful of commands") + 1
    }

    fn of_tag(tag: NSInteger) -> Option<Self> {
        let index = usize::try_from(tag).ok()?.checked_sub(1)?;
        Self::ALL.get(index).copied()
    }
}

/// The button that hides the host's desktop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesktopButton {
    /// Not now: no stream yet, or fullscreen.
    Off,
    NeedsUpdate,
    On {
        is_hidden: bool,
    },
}

pub type CommandHandler = Rc<dyn Fn(MenuCommand)>;

pub struct TargetIvars {
    handler: CommandHandler,
}

define_class!(
    /// Receives the actions of every control of the menu, told apart by their tag.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "MiroarMenuTarget"]
    #[ivars = TargetIvars]
    struct MenuTarget;

    impl MenuTarget {
        #[unsafe(method(perform:))]
        fn perform(&self, sender: Option<&AnyObject>) {
            let Some(sender) = sender else {
                return;
            };
            // SAFETY: every sender is an NSControl or an NSMenuItem, which both answer `tag`.
            let tag: NSInteger = unsafe { msg_send![sender, tag] };
            if let Some(command) = MenuCommand::of_tag(tag) {
                (self.ivars().handler)(command);
            }
        }
    }
);

impl MenuTarget {
    fn new(mtm: MainThreadMarker, handler: CommandHandler) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(TargetIvars { handler });
        // SAFETY: NSObject's designated initializer.
        unsafe { msg_send![super(this), init] }
    }
}

pub struct ZoneIvars {
    bar: Retained<NSView>,
    is_shown: Cell<bool>,
    hide_timer: RefCell<Option<Retained<NSTimer>>>,
}

define_class!(
    /// The area at the top of the stream where the pointer shows the bar. Clicks go through it
    /// while the bar is hidden.
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "MiroarMenuZone"]
    #[ivars = ZoneIvars]
    struct MenuZone;

    impl MenuZone {
        #[unsafe(method(mouseEntered:))]
        fn mouse_entered(&self, _event: &NSEvent) {
            self.show();
        }

        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, _event: &NSEvent) {
            self.hide_later();
        }

        #[unsafe(method(mouseDownCanMoveWindow))]
        fn mouse_down_can_move_window(&self) -> bool {
            false
        }

        #[unsafe(method(hitTest:))]
        fn hit_test(&self, point: NSPoint) -> *mut NSView {
            if !self.ivars().is_shown.get() {
                return ptr::null_mut();
            }
            // SAFETY: NSView's own `hitTest:`, with the point it was given.
            let hit: Option<Retained<NSView>> = unsafe { msg_send![super(self), hitTest: point] };
            let me: &NSView = self;
            hit.filter(|view| !ptr::eq(&**view, me)).map_or(ptr::null_mut(), Retained::autorelease_return)
        }
    }
);

impl MenuZone {
    fn new(mtm: MainThreadMarker, bar: Retained<NSView>) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(ZoneIvars {
            bar: bar.clone(),
            is_shown: Cell::new(false),
            hide_timer: RefCell::new(None),
        });
        // SAFETY: NSView's designated initializer, which `MenuZone` inherits without redefining it.
        let this: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: NSRect::ZERO] };
        this.addSubview(&bar);
        bar.setHidden(true);
        bar.setAlphaValue(0.0);
        let options = NSTrackingAreaOptions::MouseEnteredAndExited
            | NSTrackingAreaOptions::ActiveAlways
            | NSTrackingAreaOptions::InVisibleRect;
        let owner: &AnyObject = &this;
        // SAFETY: the zone owns its tracking area and outlives it; no user info.
        let area = unsafe {
            NSTrackingArea::initWithRect_options_owner_userInfo(
                NSTrackingArea::alloc(),
                NSRect::ZERO,
                options,
                Some(owner),
                None,
            )
        };
        this.addTrackingArea(&area);
        this
    }

    fn show(&self) {
        self.cancel_hide();
        let bar = &self.ivars().bar;
        if !self.ivars().is_shown.replace(true) {
            // Hidden, its controls may not have their final size yet: they would take it during the fade.
            CATransaction::begin();
            CATransaction::setDisableActions(true);
            bar.setHidden(false);
            bar.layoutSubtreeIfNeeded();
            CATransaction::commit();
            fade(bar, 1.0, None);
        }
    }

    fn hide_later(&self) {
        self.cancel_hide();
        let zone = Weak::from(self);
        let block = RcBlock::new(move |_timer: NonNull<NSTimer>| {
            if let Some(zone) = zone.load() {
                zone.hide();
            }
        });
        // SAFETY: the block holds only a weak reference to the zone and runs once, on the main thread.
        let timer = unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(HIDE_DELAY_S, false, &block) };
        *self.ivars().hide_timer.borrow_mut() = Some(timer);
    }

    fn hide(&self) {
        self.ivars().hide_timer.borrow_mut().take();
        if self.ivars().is_shown.replace(false) {
            let bar = self.ivars().bar.clone();
            let is_shown = Weak::from(self);
            let done = RcBlock::new(move || {
                if is_shown.load().is_some_and(|zone| !zone.ivars().is_shown.get()) {
                    bar.setHidden(true);
                }
            });
            fade(&self.ivars().bar, 0.0, Some(&done));
        }
    }

    fn cancel_hide(&self) {
        if let Some(timer) = self.ivars().hide_timer.borrow_mut().take() {
            timer.invalidate();
        }
    }
}

define_class!(
    /// The grip and the host's name: dragging it moves the window, the only place that does.
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "MiroarMenuHandle"]
    struct MenuHandle;

    impl MenuHandle {
        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }

        #[unsafe(method(mouseDownCanMoveWindow))]
        fn mouse_down_can_move_window(&self) -> bool {
            true
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            if let Some(window) = self.window() {
                window.performWindowDragWithEvent(event);
            }
        }

        /// Its labels and icon would take the click otherwise.
        #[unsafe(method(hitTest:))]
        fn hit_test(&self, point: NSPoint) -> *mut NSView {
            // SAFETY: NSView's own `hitTest:`, with the point it was given.
            let hit: Option<Retained<NSView>> = unsafe { msg_send![super(self), hitTest: point] };
            hit.map_or(ptr::null_mut(), |_| Retained::autorelease_return(Retained::into_super(self.retain())))
        }

        #[unsafe(method(resetCursorRects))]
        fn reset_cursor_rects(&self) {
            self.addCursorRect_cursor(self.bounds(), &NSCursor::openHandCursor());
        }
    }
);

impl MenuHandle {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(());
        // SAFETY: NSView's designated initializer, which `MenuHandle` inherits without redefining it.
        unsafe { msg_send![super(this), initWithFrame: NSRect::ZERO] }
    }
}

define_class!(
    /// Holds the window's lights, which light up with their symbols while the pointer is over any of
    /// them, as in a title bar. Not a stack view, which puts private views between itself and the lights.
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "MiroarMenuLights"]
    #[ivars = Cell<bool>]
    struct MenuLights;

    impl MenuLights {
        /// AppKit's lights ask their superview through this private method whether to draw as hovered.
        #[unsafe(method(_mouseInGroup:))]
        fn mouse_in_group(&self, _button: Option<&NSButton>) -> bool {
            self.ivars().get()
        }

        #[unsafe(method(mouseEntered:))]
        fn mouse_entered(&self, _event: &NSEvent) {
            self.set_hovered(true);
        }

        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, _event: &NSEvent) {
            self.set_hovered(false);
        }
    }
);

impl MenuLights {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Cell::new(false));
        // SAFETY: NSView's designated initializer, which `MenuLights` inherits without redefining it.
        let this: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: NSRect::ZERO] };
        let options = NSTrackingAreaOptions::MouseEnteredAndExited
            | NSTrackingAreaOptions::ActiveAlways
            | NSTrackingAreaOptions::InVisibleRect;
        let owner: &AnyObject = &this;
        // SAFETY: the view owns its tracking area and outlives it; no user info.
        let area = unsafe {
            NSTrackingArea::initWithRect_options_owner_userInfo(
                NSTrackingArea::alloc(),
                NSRect::ZERO,
                options,
                Some(owner),
                None,
            )
        };
        this.addTrackingArea(&area);
        this
    }

    fn set_hovered(&self, is_hovered: bool) {
        self.ivars().set(is_hovered);
        for button in self.subviews() {
            button.setNeedsDisplay(true);
        }
    }
}

type Tip = fn(&MenuTexts) -> &str;

/// The bar and its controls, whose look follows the window's options.
pub struct Menu {
    zone: Retained<MenuZone>,
    /// Clips the top corners of `material`, which go past the stream's top edge.
    bar: Retained<NSView>,
    material: Retained<NSView>,
    row: Retained<NSStackView>,
    lights: Retained<NSView>,
    lights_divider: Retained<NSView>,
    stats: Retained<NSButton>,
    crop: Retained<NSButton>,
    desktop: Retained<NSButton>,
    /// The window has no title bar meanwhile.
    is_desktop_hidden: Cell<bool>,
    mute: Retained<NSButton>,
    slider: Retained<NSSlider>,
    volume_label: Retained<NSTextField>,
    more: Retained<NSButton>,
    dot: Retained<NSImageView>,
    quality: Retained<NSTextField>,
    take: Retained<NSButton>,
    stop: Retained<NSButton>,
    /// The tooltips that never change but with the language.
    tips: Vec<(Retained<NSView>, Tip)>,
    target: Retained<MenuTarget>,
    texts: RefCell<MenuTexts>,
    /// The bar and the "…" menu offer to take control of the host.
    can_take_control: bool,
    content_size: Cell<CGSize>,
}

impl Menu {
    /// Adds the menu, hidden, at the top of `content`.
    pub fn new(
        mtm: MainThreadMarker,
        content: &NSView,
        host_name: &str,
        texts: &MenuTexts,
        options: &WindowOptions,
        can_take_control: bool,
        handler: CommandHandler,
    ) -> Self {
        let target = MenuTarget::new(mtm, handler);
        let lights = traffic_lights(mtm, &target, texts);
        let lights_divider = divider(mtm);
        let (handle, dot, quality) = handle(mtm, host_name, &texts.move_hint);
        let stats = icon_button(mtm, &target, "chart.bar.xaxis", &texts.stats, MenuCommand::ToggleStats);
        let crop = icon_button(mtm, &target, CROP_SYMBOL, &texts.crop, MenuCommand::ToggleCrop);
        crop.setEnabled(false);
        let desktop = icon_button(mtm, &target, DESKTOP_SYMBOL, &texts.hide_desktop, MenuCommand::ToggleDesktop);
        desktop.setEnabled(false);
        let mute = icon_button(mtm, &target, "speaker.wave.2.fill", &texts.mute, MenuCommand::ToggleMute);
        let slider = volume_slider(mtm, &target, options, &texts.volume);
        let volume_label = label(mtm, "", DETAIL_SIZE, &NSColor::secondaryLabelColor());
        fix_width(&volume_label, VOLUME_LABEL_WIDTH);
        let take = take_button(mtm, &target, texts);
        take.setHidden(!can_take_control);
        let reconnect = icon_button(mtm, &target, "arrow.clockwise", &texts.reconnect, MenuCommand::Reconnect);
        let stop = stop_button(mtm, &target, &texts.stop);
        let more = icon_button(mtm, &target, "ellipsis", &texts.more, MenuCommand::More);

        let views: [&NSView; 16] = [
            &lights,
            &lights_divider,
            &handle,
            &divider(mtm),
            &stats,
            &crop,
            &desktop,
            &mute,
            &slider,
            &volume_label,
            &divider(mtm),
            &take,
            &reconnect,
            &stop,
            &more,
            &spacer(mtm),
        ];
        let row = NSStackView::new(mtm);
        row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        row.setSpacing(SPACING);
        for view in views {
            row.addView_inGravity(view, NSStackViewGravity::Leading);
        }
        row.setCustomSpacing_afterView(LIGHTS_SPACING, &lights);
        row.setCustomSpacing_afterView(VOLUME_SPACING, &slider);

        let mut tips: Vec<(Retained<NSView>, Tip)> = vec![
            (view(&handle), |texts| &texts.move_hint),
            (view(&stats), |texts| &texts.stats),
            (view(&slider), |texts| &texts.volume),
            (view(&take), |texts| &texts.take_control_long),
            (view(&reconnect), |texts| &texts.reconnect),
            (view(&more), |texts| &texts.more),
        ];
        let light_tips: [Tip; 3] = [|texts| &texts.close, |texts| &texts.minimize, |texts| &texts.fullscreen];
        tips.extend(lights.subviews().iter().zip(light_tips));

        let material = material(mtm, &row, BAR_RADIUS);
        let bar = NSView::new(mtm);
        bar.setWantsLayer(true);
        if let Some(layer) = bar.layer() {
            layer.setMasksToBounds(true);
        }
        bar.addSubview(&material);

        let zone = MenuZone::new(mtm, bar.clone());
        // SAFETY: an AppKit constant, valid for the whole run.
        let dark = NSAppearance::appearanceNamed(unsafe { NSAppearanceNameDarkAqua });
        zone.setAppearance(dark.as_deref());
        content.addSubview(&zone);

        let menu = Self {
            zone,
            bar,
            material,
            row,
            lights,
            lights_divider,
            stats,
            crop,
            desktop,
            is_desktop_hidden: Cell::new(false),
            mute,
            slider,
            volume_label,
            more,
            dot,
            quality,
            take,
            stop,
            tips,
            target,
            texts: RefCell::new(texts.clone()),
            can_take_control,
            content_size: Cell::new(content.bounds().size),
        };
        menu.show_options(options);
        menu.show_quality(None, None);
        menu
    }

    /// Whether `point`, in the content's coordinates, is where the pointer shows the bar.
    pub fn covers(&self, point: NSPoint) -> bool {
        let zone = self.zone.frame();
        (zone.origin.x..=zone.origin.x + zone.size.width).contains(&point.x)
            && (zone.origin.y..=zone.origin.y + zone.size.height).contains(&point.y)
    }

    /// Follows the window's content: the bar stays at its top center.
    pub fn layout(&self, size: CGSize) {
        self.content_size.set(size);
        self.fit_bar();
    }

    fn place(&self) {
        let size = self.content_size.get();
        let bar = self.bar.frame().size;
        let zone = placement::menu_zone(size.width, size.height, bar.width, bar.height);
        self.zone.setFrame(CGRect::new(CGPoint::new(zone.x, zone.y), CGSize::new(zone.width, zone.height)));
        let origin = CGPoint::new(((zone.width - bar.width) / 2.0).round(), zone.height - bar.height);
        self.bar.setFrameOrigin(origin);
    }

    /// [`Self::show_options`], [`Self::show_crop`] and [`Self::show_desktop`] follow, for their buttons.
    pub fn show_texts(&self, texts: &MenuTexts) {
        for (view, tip) in &self.tips {
            view.setToolTip(Some(&NSString::from_str(tip(texts))));
        }
        self.take.setTitle(&NSString::from_str(&texts.take_control));
        self.stop.setTitle(&NSString::from_str(&texts.stop));
        self.texts.replace(texts.clone());
    }

    pub fn show_options(&self, options: &WindowOptions) {
        let texts = self.texts.borrow();
        let has_lights = options.mode != WindowMode::Windowed || self.is_desktop_hidden.get();
        self.lights.setHidden(!has_lights);
        self.lights_divider.setHidden(!has_lights);
        set_toggled(&self.stats, options.show_stats);
        let (symbol, tip) =
            if options.is_muted { ("speaker.slash.fill", &texts.unmute) } else { ("speaker.wave.2.fill", &texts.mute) };
        self.mute.setImage(symbol_image(symbol, tip).as_deref());
        self.mute.setToolTip(Some(&NSString::from_str(tip)));
        set_toggled(&self.mute, options.is_muted);
        self.slider.setDoubleValue(f64::from(options.volume));
        let volume = if options.is_muted { "—".to_owned() } else { format!("{} %", options.volume) };
        self.volume_label.setStringValue(&NSString::from_str(&volume));
        self.fit_bar();
    }

    /// `can_crop`: the button has bars to hide, or hides some.
    pub fn show_crop(&self, is_cropped: bool, can_crop: bool) {
        let texts = self.texts.borrow();
        let tip = if is_cropped { &texts.uncrop } else { &texts.crop };
        self.crop.setToolTip(Some(&NSString::from_str(tip)));
        self.crop.setEnabled(can_crop);
        set_toggled(&self.crop, is_cropped);
    }

    /// [`Self::show_options`] follows, for the window's lights.
    pub fn show_desktop(&self, button: DesktopButton) {
        let is_hidden = button == DesktopButton::On { is_hidden: true };
        let texts = self.texts.borrow();
        let tip = match button {
            DesktopButton::NeedsUpdate => &texts.hide_desktop_needs_update,
            _ if is_hidden => &texts.show_desktop,
            _ => &texts.hide_desktop,
        };
        self.is_desktop_hidden.set(is_hidden);
        self.desktop.setToolTip(Some(&NSString::from_str(tip)));
        self.desktop.setEnabled(matches!(button, DesktopButton::On { .. }));
        set_toggled(&self.desktop, is_hidden);
    }

    pub fn is_shown(&self) -> bool {
        self.zone.ivars().is_shown.get()
    }

    pub fn show(&self) {
        self.zone.show();
    }

    pub fn hide_later(&self) {
        self.zone.hide_later();
    }

    /// `None` until the stream has a latency to show.
    pub fn show_quality(&self, quality: Option<Quality>, latency_ms: Option<f64>) {
        let color = match quality {
            Some(Quality::Good) => NSColor::systemGreenColor(),
            Some(Quality::Fair) => NSColor::systemOrangeColor(),
            Some(Quality::Poor) => NSColor::systemRedColor(),
            None => NSColor::tertiaryLabelColor(),
        };
        self.dot.setContentTintColor(Some(&color));
        let text = match (quality, latency_ms) {
            (Some(quality), Some(latency)) => {
                format!("{} · {latency:.0} ms", self.texts.borrow().quality[quality.index()])
            }
            _ => String::new(),
        };
        self.quality.setStringValue(&NSString::from_str(&text));
    }

    /// The slider's value, in %.
    pub fn volume(&self) -> u8 {
        u8::try_from(self.slider.integerValue().clamp(0, 100)).unwrap_or(100)
    }

    /// The rarer choices, in a native menu under "…", checked as `options` has them.
    pub fn pop_more(&self, options: &WindowOptions) {
        let mtm = self.zone.mtm();
        // Not borrowed: the texts may change while the menu is open.
        let texts = self.texts.borrow().clone();
        let menu = NSMenu::new(mtm);
        if self.can_take_control {
            let take = self.item(&texts.take_control_long, TAKE_SYMBOL, MenuCommand::TakeControl, false);
            take.setKeyEquivalent(&NSString::from_str("\r"));
            menu.addItem(&take);
            menu.addItem(&NSMenuItem::separatorItem(mtm));
        }
        let header = NSMenuItem::sectionHeaderWithTitle(&NSString::from_str(&texts.display), mtm);
        menu.addItem(&header);
        let modes = [
            (WindowMode::Windowed, "macwindow", &texts.windowed),
            (WindowMode::Borderless, "rectangle", &texts.borderless),
            (WindowMode::Fullscreen, "arrow.up.left.and.arrow.down.right", &texts.fullscreen),
        ];
        for (mode, symbol, title) in modes {
            menu.addItem(&self.item(title, symbol, MenuCommand::Mode(mode), options.mode == mode));
        }
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        let on_top = &texts.always_on_top;
        menu.addItem(&self.item(on_top, "pin", MenuCommand::ToggleAlwaysOnTop, options.is_always_on_top));
        let auto_crop = &texts.auto_crop;
        menu.addItem(&self.item(auto_crop, CROP_SYMBOL, MenuCommand::ToggleAutoCrop, options.has_auto_crop));
        menu.addItem(&self.item(&texts.reset_position, "scope", MenuCommand::ResetPosition, false));
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        let detailed = &texts.detailed_stats;
        let is_detailed = options.show_stats && options.show_detailed_stats;
        menu.addItem(&self.item(detailed, "list.bullet.rectangle", MenuCommand::ToggleDetailedStats, is_detailed));
        if options.mode != WindowMode::Fullscreen {
            self.add_timings(&menu, &texts, options.present_timing);
        }
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        let settings = self.item(&texts.settings, "gearshape", MenuCommand::OpenSettings, false);
        settings.setKeyEquivalent(&NSString::from_str(SETTINGS_KEY));
        menu.addItem(&settings);
        let below = if self.more.isFlipped() { self.more.bounds().size.height + 4.0 } else { -4.0 };
        set_toggled(&self.more, true);
        menu.popUpMenuPositioningItem_atLocation_inView(None, NSPoint::new(0.0, below), Some(&self.more));
        set_toggled(&self.more, false);
    }

    fn add_timings(&self, menu: &NSMenu, texts: &MenuTexts, current: PresentTiming) {
        let mtm = self.zone.mtm();
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        let title = NSString::from_str(&texts.present_timing);
        menu.addItem(&NSMenuItem::sectionHeaderWithTitle(&title, mtm));
        let timings = [
            (PresentTiming::Synced, "display", &texts.present_synced),
            (PresentTiming::Immediate, "bolt", &texts.present_immediate),
            (PresentTiming::WithWindow, "bolt.square", &texts.present_with_window),
        ];
        for (timing, symbol, title) in timings {
            menu.addItem(&self.item(title, symbol, MenuCommand::Timing(timing), current == timing));
        }
    }

    fn item(&self, title: &str, symbol: &str, command: MenuCommand, is_checked: bool) -> Retained<NSMenuItem> {
        let mtm = self.zone.mtm();
        // SAFETY: NSMenuItem's designated initializer; `perform:` is a method of the target set below.
        let item = unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(mtm),
                &NSString::from_str(title),
                Some(sel!(perform:)),
                &NSString::new(),
            )
        };
        let target: &AnyObject = &self.target;
        // SAFETY: the target lives as long as the menu, which owns it.
        unsafe { item.setTarget(Some(target)) };
        item.setTag(command.tag());
        item.setImage(symbol_image(symbol, title).as_deref());
        item.setState(if is_checked { NSControlStateValueOn } else { NSControlStateValueOff });
        item
    }

    /// The bar takes the size of its controls, some of which hide or show. The volume, which the sound
    /// button also cuts, goes first in a narrow window.
    fn fit_bar(&self) {
        self.show_volume(true);
        if self.bar_width() > self.content_size.get().width {
            self.show_volume(false);
        }
        let (fitting, width) = (self.row.fittingSize(), self.bar_width());
        self.bar.setFrameSize(CGSize::new(width, BAR_HEIGHT));
        self.material.setFrame(CGRect::new(CGPoint::ZERO, CGSize::new(width, BAR_HEIGHT + BAR_RADIUS)));
        self.row
            .setFrame(CGRect::new(CGPoint::new(BAR_PADDING, ((BAR_HEIGHT - fitting.height) / 2.0).round()), fitting));
        self.place();
    }

    fn show_volume(&self, is_shown: bool) {
        self.slider.setHidden(!is_shown);
        self.volume_label.setHidden(!is_shown);
    }

    fn bar_width(&self) -> CGFloat {
        (self.row.fittingSize().width + 2.0 * BAR_PADDING).ceil()
    }
}

impl Drop for Menu {
    fn drop(&mut self) {
        self.zone.cancel_hide();
        self.zone.removeFromSuperview();
    }
}

fn view(control: &NSView) -> Retained<NSView> {
    control.retain()
}

/// Liquid Glass where the system has it (macOS 26), a blurred backdrop before, around `row`.
pub(super) fn material(mtm: MainThreadMarker, row: &NSView, radius: CGFloat) -> Retained<NSView> {
    if has_glass() {
        let glass = NSGlassEffectView::new(mtm);
        glass.setStyle(NSGlassEffectViewStyle::Regular);
        glass.setCornerRadius(radius);
        let content = NSView::new(mtm);
        content.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        content.addSubview(row);
        glass.setContentView(Some(&content));
        Retained::into_super(glass)
    } else {
        let blur = NSVisualEffectView::new(mtm);
        blur.setMaterial(NSVisualEffectMaterial::HUDWindow);
        blur.setBlendingMode(NSVisualEffectBlendingMode::WithinWindow);
        blur.setState(NSVisualEffectState::Active);
        blur.setWantsLayer(true);
        if let Some(layer) = blur.layer() {
            layer.setCornerRadius(radius);
            layer.setMasksToBounds(true);
        }
        blur.addSubview(row);
        Retained::into_super(blur)
    }
}

/// Liquid Glass, and the controls drawn with it, exist from macOS 26.
fn has_glass() -> bool {
    AnyClass::get(c"NSGlassEffectView").is_some()
}

fn traffic_lights(mtm: MainThreadMarker, target: &MenuTarget, texts: &MenuTexts) -> Retained<NSView> {
    let style = NSWindowStyleMask::Titled
        | NSWindowStyleMask::Closable
        | NSWindowStyleMask::Miniaturizable
        | NSWindowStyleMask::Resizable;
    let group = MenuLights::new(mtm);
    let lights = [
        (NSWindowButton::CloseButton, MenuCommand::Close, &texts.close),
        (NSWindowButton::MiniaturizeButton, MenuCommand::Minimize, &texts.minimize),
        (NSWindowButton::ZoomButton, MenuCommand::ToggleFullscreen, &texts.fullscreen),
    ];
    let mut size = CGSize::new(LIGHTS_PADDING, 0.0);
    for (kind, command, tip) in lights {
        if let Some(button) = NSWindow::standardWindowButton_forStyleMask(kind, style, mtm) {
            target_button(&button, target, command);
            button.setToolTip(Some(&NSString::from_str(tip)));
            // The group only takes its size at its first layout: the lights must not move with it.
            button.setAutoresizingMask(NSAutoresizingMaskOptions::ViewNotSizable);
            if !group.subviews().is_empty() {
                size.width += LIGHTS_SPACING;
            }
            button.setFrameOrigin(CGPoint::new(size.width, 0.0));
            let light = button.frame().size;
            size = CGSize::new(size.width + light.width, size.height.max(light.height));
            group.addSubview(&button);
        }
    }
    fix_width(&group, size.width);
    fix_height(&group, size.height);
    Retained::into_super(group)
}

fn handle(
    mtm: MainThreadMarker,
    host_name: &str,
    hint: &str,
) -> (Retained<MenuHandle>, Retained<NSImageView>, Retained<NSTextField>) {
    let grip = symbol_view(mtm, "circle.grid.2x3.fill", &NSColor::tertiaryLabelColor());
    let name = label(mtm, host_name, NAME_SIZE, &NSColor::labelColor());
    name.setFont(Some(&NSFont::systemFontOfSize_weight(NAME_SIZE, semibold())));
    let dot = symbol_view(mtm, "circle.fill", &NSColor::tertiaryLabelColor());
    dot.setImageScaling(NSImageScaling::ScaleProportionallyUpOrDown);
    fix_width(&dot, DOT);
    fix_height(&dot, DOT);
    let quality = label(mtm, "", DETAIL_SIZE, &NSColor::secondaryLabelColor());
    fix_width(&quality, QUALITY_WIDTH);

    let row = NSStackView::new(mtm);
    row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    row.setSpacing(8.0);
    for view in [&*grip as &NSView, &name, &dot, &quality] {
        row.addView_inGravity(view, NSStackViewGravity::Leading);
    }
    row.setCustomSpacing_afterView(10.0, &name);
    row.setCustomSpacing_afterView(6.0, &dot);
    row.setEdgeInsets(NSEdgeInsets { top: 0.0, left: HANDLE_PADDING, bottom: 0.0, right: HANDLE_PADDING });

    let handle = MenuHandle::new(mtm);
    handle.setToolTip(Some(&NSString::from_str(hint)));
    row.setTranslatesAutoresizingMaskIntoConstraints(false);
    handle.addSubview(&row);
    for constraint in [
        row.leadingAnchor().constraintEqualToAnchor(&handle.leadingAnchor()),
        row.trailingAnchor().constraintEqualToAnchor(&handle.trailingAnchor()),
        row.centerYAnchor().constraintEqualToAnchor(&handle.centerYAnchor()),
    ] {
        constraint.setActive(true);
    }
    fix_height(&handle, HANDLE_HEIGHT);
    (handle, dot, quality)
}

pub(super) fn symbol_view(mtm: MainThreadMarker, symbol: &str, color: &NSColor) -> Retained<NSImageView> {
    let view = NSImageView::new(mtm);
    view.setImage(symbol_image(symbol, "").as_deref());
    view.setContentTintColor(Some(color));
    view
}

fn icon_button(
    mtm: MainThreadMarker,
    target: &MenuTarget,
    symbol: &str,
    tip: &str,
    command: MenuCommand,
) -> Retained<NSButton> {
    let image = symbol_image(symbol, tip).unwrap_or_default();
    let object: &AnyObject = target;
    // SAFETY: the target lives as long as the menu, which owns it; `perform:` is one of its methods.
    let button = unsafe { NSButton::buttonWithImage_target_action(&image, Some(object), Some(sel!(perform:)), mtm) };
    button.setTag(command.tag());
    button.setToolTip(Some(&NSString::from_str(tip)));
    if has_glass() {
        button.setBezelStyle(NSBezelStyle::Glass);
        button.setBorderShape(NSControlBorderShape::Circle);
        button.setControlSize(NSControlSize::Large);
    } else {
        button.setBordered(false);
        button.setWantsLayer(true);
        if let Some(layer) = button.layer() {
            layer.setCornerRadius(ICON_BUTTON / 2.0);
        }
    }
    set_toggled(&button, false);
    fix_width(&button, ICON_BUTTON);
    fix_height(&button, ICON_BUTTON);
    button
}

fn stop_button(mtm: MainThreadMarker, target: &MenuTarget, title: &str) -> Retained<NSButton> {
    let image = symbol_image("stop.fill", title).unwrap_or_default();
    let object: &AnyObject = target;
    // SAFETY: as in `icon_button`.
    let button = unsafe {
        NSButton::buttonWithTitle_image_target_action(
            &NSString::from_str(title),
            &image,
            Some(object),
            Some(sel!(perform:)),
            mtm,
        )
    };
    button.setTag(MenuCommand::Stop.tag());
    button.setBezelColor(Some(&NSColor::systemRedColor()));
    if has_glass() {
        button.setBezelStyle(NSBezelStyle::Glass);
        button.setTintProminence(NSTintProminence::Primary);
        button.setBorderShape(NSControlBorderShape::Capsule);
        button.setControlSize(NSControlSize::Large);
        fix_height(&button, ICON_BUTTON);
    } else {
        button.setControlSize(NSControlSize::Small);
    }
    button
}

/// A capsule with its title, like "Stop" but in the bar's own color.
fn take_button(mtm: MainThreadMarker, target: &MenuTarget, texts: &MenuTexts) -> Retained<NSButton> {
    let image = symbol_image(TAKE_SYMBOL, &texts.take_control).unwrap_or_default();
    let object: &AnyObject = target;
    // SAFETY: as in `icon_button`.
    let button = unsafe {
        NSButton::buttonWithTitle_image_target_action(
            &NSString::from_str(&texts.take_control),
            &image,
            Some(object),
            Some(sel!(perform:)),
            mtm,
        )
    };
    button.setTag(MenuCommand::TakeControl.tag());
    button.setToolTip(Some(&NSString::from_str(&texts.take_control_long)));
    if has_glass() {
        button.setBezelStyle(NSBezelStyle::Glass);
        button.setBorderShape(NSControlBorderShape::Capsule);
        button.setControlSize(NSControlSize::Large);
        fix_height(&button, ICON_BUTTON);
    } else {
        button.setControlSize(NSControlSize::Small);
    }
    button
}

fn volume_slider(mtm: MainThreadMarker, target: &MenuTarget, options: &WindowOptions, tip: &str) -> Retained<NSSlider> {
    let object: &AnyObject = target;
    // SAFETY: as in `icon_button`.
    let slider = unsafe {
        NSSlider::sliderWithValue_minValue_maxValue_target_action(
            f64::from(options.volume),
            0.0,
            100.0,
            Some(object),
            Some(sel!(perform:)),
            mtm,
        )
    };
    slider.setTag(MenuCommand::Volume.tag());
    slider.setContinuous(true);
    slider.setControlSize(NSControlSize::Small);
    slider.setTrackFillColor(Some(&nscolor(DAWN_LIGHT)));
    slider.setToolTip(Some(&NSString::from_str(tip)));
    fix_width(&slider, SLIDER_WIDTH);
    slider
}

fn target_button(button: &NSButton, target: &MenuTarget, command: MenuCommand) {
    let object: &AnyObject = target;
    // SAFETY: the target lives as long as the menu, which owns it; `perform:` is one of its methods.
    unsafe {
        button.setTarget(Some(object));
        button.setAction(Some(sel!(perform:)));
    }
    button.setTag(command.tag());
}

/// Turned on, an icon takes the accent, on a tint of it.
fn set_toggled(button: &NSButton, is_on: bool) {
    let accent = nscolor(DAWN_LIGHT);
    if has_glass() {
        button.setBezelColor(is_on.then_some(&*accent));
        button.setTintProminence(if is_on { NSTintProminence::Secondary } else { NSTintProminence::None });
        button.setContentTintColor(is_on.then_some(&*accent));
    } else {
        let tint = if is_on { accent.clone() } else { NSColor::labelColor() };
        button.setContentTintColor(Some(&tint));
        if let Some(layer) = button.layer() {
            let fill = accent.colorWithAlphaComponent(if is_on { TOGGLED_ALPHA } else { 0.0 });
            layer.setBackgroundColor(Some(&fill.CGColor()));
        }
    }
}

fn divider(mtm: MainThreadMarker) -> Retained<NSView> {
    let separator = NSBox::new(mtm);
    separator.setBoxType(NSBoxType::Separator);
    fix_width(&separator, 1.0);
    fix_height(&separator, DIVIDER_HEIGHT);
    Retained::into_super(separator)
}

/// Keeps the last control off the bar's edge.
fn spacer(mtm: MainThreadMarker) -> Retained<NSView> {
    let view = NSView::new(mtm);
    fix_width(&view, 0.0);
    view
}

pub(super) fn label(mtm: MainThreadMarker, text: &str, size: CGFloat, color: &NSColor) -> Retained<NSTextField> {
    let label = NSTextField::labelWithString(&NSString::from_str(text), mtm);
    label.setFont(Some(&NSFont::systemFontOfSize(size)));
    label.setTextColor(Some(color));
    label.setContentCompressionResistancePriority_forOrientation(
        NSLayoutPriorityRequired,
        NSLayoutConstraintOrientation::Horizontal,
    );
    label
}

pub(super) fn fix_width(view: &NSView, width: CGFloat) {
    view.widthAnchor().constraintEqualToConstant(width).setActive(true);
}

pub(super) fn fix_height(view: &NSView, height: CGFloat) {
    view.heightAnchor().constraintEqualToConstant(height).setActive(true);
}

pub(super) fn symbol_image(symbol: &str, description: &str) -> Option<Retained<NSImage>> {
    NSImage::imageWithSystemSymbolName_accessibilityDescription(
        &NSString::from_str(symbol),
        Some(&NSString::from_str(description)),
    )
}

fn nscolor(rgb: u32) -> Retained<NSColor> {
    let channel = |shift: u32| CGFloat::from(((rgb >> shift) & 0xFF) as u8) / 255.0;
    NSColor::colorWithSRGBRed_green_blue_alpha(channel(16), channel(8), channel(0), 1.0)
}

pub(super) fn semibold() -> NSFontWeight {
    // SAFETY: an AppKit constant, valid for the whole run.
    unsafe { NSFontWeightSemibold }
}

pub(super) fn fade(view: &NSView, alpha: CGFloat, done: Option<&block2::DynBlock<dyn Fn()>>) {
    let view = view.retain();
    let changes = RcBlock::new(move |context: NonNull<NSAnimationContext>| {
        // SAFETY: AppKit hands a valid context for the duration of the call.
        unsafe { context.as_ref() }.setDuration(FADE_S);
        view.animator().setAlphaValue(alpha);
    });
    NSAnimationContext::runAnimationGroup_completionHandler(&changes, done);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_command_has_its_own_tag() {
        for command in MenuCommand::ALL {
            assert_eq!(MenuCommand::of_tag(command.tag()), Some(command));
        }
        assert_eq!(MenuCommand::of_tag(0), None);
        assert_eq!(MenuCommand::of_tag(99), None);
    }
}
