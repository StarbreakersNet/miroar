//! A short message over the stream, under its menu, that goes away by itself: a command that failed, or
//! nothing to show.
//! Everything here runs on the main thread.

use std::cell::{Cell, RefCell};
use std::ptr::NonNull;

use block2::RcBlock;
use objc2::MainThreadMarker;
use objc2::rc::{Retained, Weak};
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization, NSAppearanceNameDarkAqua, NSColor, NSImageView, NSStackView,
    NSStackViewGravity, NSTextField, NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_core_foundation::{CGFloat, CGPoint, CGRect, CGSize};
use objc2_foundation::{NSEdgeInsets, NSString, NSTimer};

use super::menu::{fade, label, material, symbol_image, symbol_view};

const HEIGHT: CGFloat = 36.0;
const RADIUS: CGFloat = 18.0;
const PADDING: CGFloat = 14.0;
/// Below the menu's zone, so that both can show at once.
const TOP: CGFloat = 64.0;
const TEXT_SIZE: CGFloat = 13.0;
const SHOWN_S: f64 = 5.0;
const WARNING_SYMBOL: &str = "exclamationmark.triangle.fill";
const INFORMATION_SYMBOL: &str = "macwindow";

pub struct Notice {
    view: Retained<NSView>,
    material: Retained<NSView>,
    row: Retained<NSStackView>,
    icon: Retained<NSImageView>,
    text: Retained<NSTextField>,
    content_size: Cell<CGSize>,
    timer: RefCell<Option<Retained<NSTimer>>>,
}

impl Notice {
    /// Adds the notice, hidden, over `content`.
    pub fn new(mtm: MainThreadMarker, content: &NSView) -> Self {
        let icon = symbol_view(mtm, WARNING_SYMBOL, &NSColor::systemOrangeColor());
        let text = label(mtm, "", TEXT_SIZE, &NSColor::labelColor());
        let row = NSStackView::new(mtm);
        row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        row.setSpacing(8.0);
        row.setEdgeInsets(NSEdgeInsets { top: 0.0, left: PADDING, bottom: 0.0, right: PADDING });
        for view in [&*icon as &NSView, &text] {
            row.addView_inGravity(view, NSStackViewGravity::Leading);
        }
        let material = material(mtm, &row, RADIUS);
        let view = NSView::new(mtm);
        view.addSubview(&material);
        // SAFETY: an AppKit constant, valid for the whole run.
        let dark = NSAppearance::appearanceNamed(unsafe { NSAppearanceNameDarkAqua });
        view.setAppearance(dark.as_deref());
        view.setHidden(true);
        view.setAlphaValue(0.0);
        content.addSubview(&view);
        let content_size = Cell::new(content.bounds().size);
        Self { view, material, row, icon, text, content_size, timer: RefCell::new(None) }
    }

    pub fn show_warning(&self, text: &str) {
        self.show(text, WARNING_SYMBOL, &NSColor::systemOrangeColor());
    }

    pub fn show_information(&self, text: &str) {
        self.show(text, INFORMATION_SYMBOL, &NSColor::secondaryLabelColor());
    }

    fn show(&self, text: &str, symbol: &str, color: &NSColor) {
        self.icon.setImage(symbol_image(symbol, "").as_deref());
        self.icon.setContentTintColor(Some(color));
        self.text.setStringValue(&NSString::from_str(text));
        let fitting = self.row.fittingSize();
        let size = CGSize::new(fitting.width.ceil(), HEIGHT);
        self.view.setFrameSize(size);
        self.material.setFrame(CGRect::new(CGPoint::ZERO, size));
        self.row.setFrame(CGRect::new(CGPoint::new(0.0, ((HEIGHT - fitting.height) / 2.0).round()), fitting));
        self.layout(self.content_size.get());
        self.view.setHidden(false);
        fade(&self.view, 1.0, None);
        self.hide_later();
    }

    /// Follows the window's content: the notice stays at its top center.
    pub fn layout(&self, size: CGSize) {
        self.content_size.set(size);
        let own = self.view.frame().size;
        let origin = CGPoint::new(((size.width - own.width) / 2.0).round(), (size.height - TOP - own.height).max(0.0));
        self.view.setFrameOrigin(origin);
    }

    fn hide_later(&self) {
        if let Some(timer) = self.timer.borrow_mut().take() {
            timer.invalidate();
        }
        let view = Weak::from(&*self.view);
        let block = RcBlock::new(move |_timer: NonNull<NSTimer>| {
            if let Some(view) = view.load() {
                let hidden = view.clone();
                let done = RcBlock::new(move || {
                    if hidden.alphaValue() < 0.01 {
                        hidden.setHidden(true);
                    }
                });
                fade(&view, 0.0, Some(&done));
            }
        });
        // SAFETY: the block holds only a weak reference to the view and runs once, on the main thread.
        let timer = unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(SHOWN_S, false, &block) };
        *self.timer.borrow_mut() = Some(timer);
    }
}

impl Drop for Notice {
    fn drop(&mut self) {
        if let Some(timer) = self.timer.borrow_mut().take() {
            timer.invalidate();
        }
        self.view.removeFromSuperview();
    }
}
