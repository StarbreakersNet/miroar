//! The statistics panel at the top left of the stream: the main figures, or every step from host
//! to client. Its rows change with each second's statistics, so it is rebuilt each time while shown.
//! Everything here runs on the main thread.

use std::cell::{Cell, RefCell};
use std::ptr::{self, NonNull};

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::{MainThreadMarker, MainThreadOnly, Message};
use objc2_app_kit::{
    NSAnimatablePropertyContainer, NSAnimationContext, NSAppearance, NSAppearanceCustomization,
    NSAppearanceNameDarkAqua, NSBox, NSBoxType, NSColor, NSFont, NSFontWeight, NSFontWeightMedium, NSImageScaling,
    NSLayoutAttribute, NSStackView, NSStackViewDistribution, NSStackViewGravity, NSTextField,
    NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_core_foundation::{CGFloat, CGPoint, CGRect, CGSize};
use objc2_foundation::NSEdgeInsets;

use super::menu::{fade, fix_height, fix_width, label, material, semibold, symbol_view};
use super::stage::Glide;
use crate::platform::{LoaderTexts, StatsTexts, WindowOptions};
use crate::stats::{Quality, StatsRow, StatsSection, StreamFormat, StreamStats, stats_panel};

const MARGIN: CGFloat = 12.0;
const RADIUS: CGFloat = 16.0;
const PADDING_X: CGFloat = 16.0;
const PADDING_Y: CGFloat = 12.0;
const DOT: CGFloat = 8.0;
const NAME_SIZE: CGFloat = 13.0;
const LATENCY_SIZE: CGFloat = 22.0;
const TEXT_SIZE: CGFloat = 12.0;
const SMALL_SIZE: CGFloat = 11.0;
const ROW_SPACING: CGFloat = 3.0;
const COLUMN_SPACING: CGFloat = 16.0;
const SECTION_SPACING: CGFloat = 14.0;
const SECTION_COLUMNS: usize = 2;

#[derive(Clone, Copy)]
struct Figures {
    stats: StreamStats,
    stream: StreamFormat,
    quality: Option<Quality>,
}

pub struct StatsView {
    material: Retained<NSView>,
    content: Retained<NSStackView>,
    texts: RefCell<StatsTexts>,
    quality_names: RefCell<[String; 3]>,
    is_shown: Cell<bool>,
    is_detailed: Cell<bool>,
    /// The latest ones, kept while the panel is hidden to build it as soon as it shows.
    figures: Cell<Option<Figures>>,
    content_size: Cell<CGSize>,
    /// The panel only widens while the stream plays, so that it does not shift with its figures.
    width: Cell<CGFloat>,
    /// See [`Self::glide`].
    inset: Cell<CGFloat>,
}

impl StatsView {
    /// Adds the panel, empty until the first statistics, to `parent`.
    pub fn new(mtm: MainThreadMarker, parent: &NSView, texts: &LoaderTexts, options: &WindowOptions) -> Self {
        let content = NSStackView::new(mtm);
        content.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        content.setAlignment(NSLayoutAttribute::Leading);
        content.setSpacing(8.0);
        content.setEdgeInsets(NSEdgeInsets { top: PADDING_Y, left: PADDING_X, bottom: PADDING_Y, right: PADDING_X });
        let material = material(mtm, &content, RADIUS);
        // SAFETY: an AppKit constant, valid for the whole run.
        let dark = NSAppearance::appearanceNamed(unsafe { NSAppearanceNameDarkAqua });
        material.setAppearance(dark.as_deref());
        material.setAlphaValue(0.0);
        parent.addSubview(&material);
        let view = Self {
            material,
            content,
            texts: RefCell::new(texts.stats.clone()),
            quality_names: RefCell::new(texts.menu.quality.clone()),
            is_shown: Cell::new(false),
            is_detailed: Cell::new(false),
            figures: Cell::new(None),
            content_size: Cell::new(parent.bounds().size),
            width: Cell::new(0.0),
            inset: Cell::new(0.0),
        };
        view.show_options(options);
        view
    }

    /// Follows the window's content: the panel stays at its top left.
    pub fn layout(&self, size: CGSize) {
        self.content_size.set(size);
        self.inset.set(0.0);
        self.material.setFrameOrigin(self.origin(0.0));
    }

    fn origin(&self, inset: CGFloat) -> CGPoint {
        CGPoint::new(MARGIN + inset, self.content_size.get().height - MARGIN - self.material.frame().size.height)
    }

    /// Stays at the top left of what the crop leaves visible while the window has not followed yet.
    pub fn glide(&self, glide: Glide) {
        self.inset.set(glide.to);
        self.material.setFrameOrigin(self.origin(glide.from));
        let (material, end) = (self.material.retain(), self.origin(glide.to));
        let changes = RcBlock::new(move |context: NonNull<NSAnimationContext>| {
            // SAFETY: AppKit hands a valid context for the duration of the call.
            unsafe { context.as_ref() }.setDuration(glide.duration_s);
            material.animator().setFrameOrigin(end);
        });
        NSAnimationContext::runAnimationGroup_completionHandler(&changes, None);
    }

    /// From the next statistics on.
    pub fn show_texts(&self, texts: &LoaderTexts) {
        self.texts.replace(texts.stats.clone());
        self.quality_names.replace(texts.menu.quality.clone());
        self.width.set(0.0);
    }

    pub fn show_options(&self, options: &WindowOptions) {
        if self.is_detailed.replace(options.show_detailed_stats) != options.show_detailed_stats {
            self.width.set(0.0);
        }
        let was_shown = self.is_shown.replace(options.show_stats);
        if !was_shown {
            self.build();
        }
        self.fade();
    }

    pub fn show(&self, stats: &StreamStats, stream: &StreamFormat, quality: Option<Quality>) {
        self.figures.set(Some(Figures { stats: *stats, stream: *stream, quality }));
        self.build();
        self.fade();
    }

    /// Does nothing while the panel is hidden: laying it out delays the display's next frame.
    fn build(&self) {
        if !self.is_shown.get() {
            return;
        }
        let Some(Figures { stats, stream, quality }) = self.figures.get() else { return };
        let panel = stats_panel(&stats, &stream, &self.texts.borrow());
        let mtm = self.content.mtm();
        for view in self.content.arrangedSubviews() {
            view.removeFromSuperview();
        }
        let quality_names = self.quality_names.borrow();
        let name = quality.map_or("", |quality| quality_names[quality.index()].as_str());
        let dot_color = match quality {
            Some(Quality::Good) => NSColor::systemGreenColor(),
            Some(Quality::Fair) => NSColor::systemOrangeColor(),
            Some(Quality::Poor) => NSColor::systemRedColor(),
            None => NSColor::tertiaryLabelColor(),
        };
        let views: Vec<Retained<NSView>> = if self.is_detailed.get() {
            let headline = [name, panel.latency.as_str()].into_iter().filter(|part| !part.is_empty());
            vec![
                header(mtm, &dot_color, &headline.collect::<Vec<_>>().join(" · "), None),
                small(mtm, &panel.detailed_format),
                separator(mtm),
                sections(mtm, &panel.sections),
            ]
        } else {
            vec![
                header(mtm, &dot_color, name, Some(&panel.latency)),
                separator(mtm),
                rows(mtm, &panel.rows),
                small(mtm, &panel.format),
            ]
        };
        for view in &views {
            self.content.addView_inGravity(view, NSStackViewGravity::Top);
        }
        self.fit(&views);
    }

    /// Gives every part the width of the widest one, and the panel the width it ever needed, so
    /// that nothing moves when the figures change.
    fn fit(&self, views: &[Retained<NSView>]) {
        let widest = views.iter().map(|view| view.fittingSize().width).fold(0.0, CGFloat::max);
        let width = (widest + 2.0 * PADDING_X).ceil().max(self.width.get());
        self.width.set(width);
        for view in views {
            view.widthAnchor().constraintEqualToConstant(width - 2.0 * PADDING_X).setActive(true);
        }
        let bounds = CGRect::new(CGPoint::ZERO, CGSize::new(width, self.content.fittingSize().height.ceil()));
        self.material.setFrameSize(bounds.size);
        // SAFETY: the content's superview, read on the main thread while the panel holds it.
        let holder = unsafe { self.content.superview() };
        if let Some(holder) = holder.filter(|holder| !ptr::eq::<NSView>(&**holder, &*self.material)) {
            holder.setFrame(bounds);
        }
        self.content.setFrame(bounds);
        self.content.layoutSubtreeIfNeeded();
        self.material.setFrameOrigin(self.origin(self.inset.get()));
    }

    fn fade(&self) {
        let alpha = if self.is_shown.get() && self.figures.get().is_some() { 1.0 } else { 0.0 };
        if self.material.alphaValue() != alpha {
            fade(&self.material, alpha, None);
        }
    }
}

impl Drop for StatsView {
    fn drop(&mut self) {
        self.material.removeFromSuperview();
    }
}

/// The connection's quality and latency: the latency large in the compact panel.
fn header(mtm: MainThreadMarker, dot_color: &NSColor, title: &str, latency: Option<&str>) -> Retained<NSView> {
    let dot = symbol_view(mtm, "circle.fill", dot_color);
    dot.setImageScaling(NSImageScaling::ScaleProportionallyUpOrDown);
    fix_width(&dot, DOT);
    fix_height(&dot, DOT);
    let name = label(mtm, title, NAME_SIZE, &NSColor::labelColor());
    name.setFont(Some(&NSFont::systemFontOfSize_weight(NAME_SIZE, semibold())));
    let row = NSStackView::new(mtm);
    row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    row.setSpacing(8.0);
    row.addView_inGravity(&dot, NSStackViewGravity::Leading);
    row.addView_inGravity(&name, NSStackViewGravity::Leading);
    if let Some(latency) = latency.filter(|latency| !latency.is_empty()) {
        let (number, unit) = latency.rsplit_once(' ').unwrap_or((latency, ""));
        let number = figure(mtm, number, LATENCY_SIZE, semibold(), &NSColor::labelColor());
        let unit = figure(mtm, unit, TEXT_SIZE, medium(), &NSColor::secondaryLabelColor());
        let value = NSStackView::new(mtm);
        value.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        value.setAlignment(NSLayoutAttribute::FirstBaseline);
        value.setSpacing(3.0);
        value.addView_inGravity(&number, NSStackViewGravity::Trailing);
        value.addView_inGravity(&unit, NSStackViewGravity::Trailing);
        row.addView_inGravity(&value, NSStackViewGravity::Trailing);
        row.setSpacing(COLUMN_SPACING);
        row.setCustomSpacing_afterView(8.0, &dot);
    }
    Retained::into_super(row)
}

/// Labels on the left, figures on the right edge, whatever the list's width.
fn rows(mtm: MainThreadMarker, rows: &[StatsRow]) -> Retained<NSView> {
    let list = NSStackView::new(mtm);
    list.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    list.setAlignment(NSLayoutAttribute::Leading);
    list.setSpacing(ROW_SPACING);
    for row in rows {
        let name = label(mtm, &row.label, TEXT_SIZE, &NSColor::secondaryLabelColor());
        let color = if row.is_warning { NSColor::systemOrangeColor() } else { NSColor::labelColor() };
        let value = figure(mtm, &row.value, TEXT_SIZE, medium(), &color);
        let line = NSStackView::new(mtm);
        line.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        line.setSpacing(COLUMN_SPACING);
        line.addView_inGravity(&name, NSStackViewGravity::Leading);
        line.addView_inGravity(&value, NSStackViewGravity::Trailing);
        list.addView_inGravity(&line, NSStackViewGravity::Top);
        line.widthAnchor().constraintEqualToAnchor(&list.widthAnchor()).setActive(true);
    }
    Retained::into_super(list)
}

/// The stream's steps, two by two, each with its title over its rows.
fn sections(mtm: MainThreadMarker, sections: &[StatsSection]) -> Retained<NSView> {
    let list = NSStackView::new(mtm);
    list.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    list.setAlignment(NSLayoutAttribute::Leading);
    list.setSpacing(SECTION_SPACING);
    for line in sections.chunks(SECTION_COLUMNS) {
        let row = NSStackView::new(mtm);
        row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        row.setAlignment(NSLayoutAttribute::Top);
        row.setDistribution(NSStackViewDistribution::FillEqually);
        row.setSpacing(SECTION_SPACING * 2.0);
        let mut cells: Vec<Retained<NSView>> = line.iter().map(|section| section_view(mtm, section)).collect();
        cells.resize_with(SECTION_COLUMNS, || NSView::new(mtm));
        for cell in &cells {
            row.addView_inGravity(cell, NSStackViewGravity::Leading);
        }
        list.addView_inGravity(&row, NSStackViewGravity::Top);
        row.widthAnchor().constraintEqualToAnchor(&list.widthAnchor()).setActive(true);
    }
    Retained::into_super(list)
}

fn section_view(mtm: MainThreadMarker, section: &StatsSection) -> Retained<NSView> {
    let title = label(mtm, &section.title.to_uppercase(), SMALL_SIZE, &NSColor::tertiaryLabelColor());
    title.setFont(Some(&NSFont::systemFontOfSize_weight(SMALL_SIZE, semibold())));
    let stack = NSStackView::new(mtm);
    stack.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    stack.setAlignment(NSLayoutAttribute::Leading);
    stack.setSpacing(5.0);
    let list = rows(mtm, &section.rows);
    stack.addView_inGravity(&title, NSStackViewGravity::Top);
    stack.addView_inGravity(&list, NSStackViewGravity::Top);
    list.widthAnchor().constraintEqualToAnchor(&stack.widthAnchor()).setActive(true);
    Retained::into_super(stack)
}

fn small(mtm: MainThreadMarker, text: &str) -> Retained<NSView> {
    Retained::into_super(Retained::into_super(label(mtm, text, SMALL_SIZE, &NSColor::secondaryLabelColor())))
}

fn separator(mtm: MainThreadMarker) -> Retained<NSView> {
    let separator = NSBox::new(mtm);
    separator.setBoxType(NSBoxType::Separator);
    Retained::into_super(separator)
}

/// Digits of the same width, so that the figures do not move from one second to the next.
fn figure(mtm: MainThreadMarker, text: &str, size: CGFloat, weight: NSFontWeight, color: &NSColor) -> Retained<NSView> {
    let field: Retained<NSTextField> = label(mtm, text, size, color);
    field.setFont(Some(&NSFont::monospacedDigitSystemFontOfSize_weight(size, weight)));
    Retained::into_super(Retained::into_super(field))
}

fn medium() -> NSFontWeight {
    // SAFETY: an AppKit constant, valid for the whole run.
    unsafe { NSFontWeightMedium }
}
