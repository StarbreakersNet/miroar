//! What a surface of the system draws inside its window: Start covers the whole display to draw a panel,
//! quick settings its whole height, a tooltip leaves room for its shadow. Windows gives no such bounds; the
//! tree of elements that assistive technologies read does.

use std::time::Duration;

use crate::desktop_layout::Bounds;

/// Until then, a surface that just opened is left out rather than shown with the desktop around it.
const PATIENCE: Duration = Duration::from_millis(300);
/// Enough to reach the panel; a surface with more levels around it is shown whole.
const DEEPEST: u32 = 12;
const MOST_ELEMENTS: usize = 400;
const NARROWEST_SHADOW: i32 = 3;
/// The room that Windows leaves for a shadow, measured on Windows 11 in pixels at 100 %: left, top, right,
/// bottom.
const TOOLTIP_SHADOW: [f32; 4] = [5.0, 2.0, 5.0, 7.0];
const MENU_SHADOW: [f32; 4] = [10.0, 2.0, 10.0, 18.0];
/// With its shadow, in pixels at 100 %. Both have the same kind of window: this one holds five lines of a
/// tooltip, or two items of a menu.
const TALLEST_TOOLTIP: f32 = 110.0;

pub trait Element: Sized {
    fn bounds(&self) -> Option<Bounds>;
    fn is_offscreen(&self) -> bool;
    fn children(&self) -> Vec<Self>;
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Surface {
    pub bounds: Bounds,
    /// What the taskbar leaves of the display.
    pub work_area: Bounds,
    /// Physical pixels in one of the system's, 1 at 100 %.
    pub scale: f32,
    /// A tooltip or a menu, with room for its shadow.
    pub is_popup: bool,
}

impl Surface {
    /// The most that it may draw.
    pub fn content(&self) -> Bounds {
        if !self.is_popup {
            return self.bounds;
        }
        let Bounds { left: x, top: y, right: end_x, bottom: end_y } = self.bounds;
        let is_tooltip = (end_y - y) as f32 <= TALLEST_TOOLTIP * self.scale;
        let shadow = if is_tooltip { TOOLTIP_SHADOW } else { MENU_SHADOW };
        let [left, top, right, bottom] = shadow.map(|shadow| (shadow * self.scale) as i32);
        let content = Bounds { left: x + left, top: y + top, right: end_x - right, bottom: end_y - bottom };
        if content.is_empty() { self.bounds } else { content }
    }

    pub fn covers_display(&self) -> bool {
        self.bounds.contains(&self.work_area)
    }

    /// Whether an element is only there to hold others: it goes from edge to edge, except where the taskbar is.
    fn is_filled_by(&self, element: &Bounds) -> bool {
        gaps(&self.bounds, element).into_iter().filter(|gap| *gap < NARROWEST_SHADOW).count() >= 3
    }

    /// Whether an element starts from a corner of the display. The panels of Windows never touch its edges: this
    /// one holds a panel, with the room that it keeps around it.
    fn has_in_a_corner(&self, element: &Bounds) -> bool {
        let is_reached = |gap: i32| gap.abs() < NARROWEST_SHADOW;
        let [left, top, right, bottom] = gaps(&self.work_area, element).map(is_reached);
        self.covers_display() && (left || right) && (top || bottom)
    }

    /// What Windows leaves around the elements of a tooltip, a small menu or a panel: beside, then above and
    /// below.
    fn padding(&self, elements: &Bounds) -> (i32, i32) {
        let height = (elements.bottom - elements.top) as f32 / self.scale;
        let (beside, above) = match height {
            ..32.0 => (8.0, 8.0),
            32.0..200.0 => (12.0, 12.0),
            _ if self.covers_display() => (24.0, 16.0),
            _ => (24.0, 24.0),
        };
        ((beside * self.scale) as i32, (above * self.scale) as i32)
    }
}

/// From each edge of `outer` to the same one of `inner`: left, top, right, bottom.
fn gaps(outer: &Bounds, inner: &Bounds) -> [i32; 4] {
    [inner.left - outer.left, inner.top - outer.top, outer.right - inner.right, outer.bottom - inner.bottom]
}

/// `None` if the elements do not tell.
pub fn outline(root: &impl Element, surface: &Surface) -> Option<Bounds> {
    let mut search = Search { surface, has_offscreen: false, parts: Vec::new(), left: MOST_ELEMENTS };
    search.look_into(root, DEEPEST);
    // A popup out of the window that opened it may be told off screen while it shows.
    if search.parts.is_empty() && surface.is_popup {
        search = Search { has_offscreen: true, left: MOST_ELEMENTS, ..search };
        search.look_into(root, DEEPEST);
    }
    // Without a panel, only what is on it tells where it is.
    let is_panel = matches!(search.parts.as_slice(), [part] if part.is_panel);
    let all = search.parts.iter().map(|part| part.bounds).reduce(|all, part| all.around(&part))?;
    let (beside, above) = if is_panel { (0, 0) } else { surface.padding(&all) };
    let padded =
        Bounds { left: all.left - beside, top: all.top - above, right: all.right + beside, bottom: all.bottom + above };
    let shown = padded.common(&surface.content());
    (!shown.is_empty()).then_some(shown)
}

struct Part {
    bounds: Bounds,
    is_panel: bool,
}

struct Search<'a> {
    surface: &'a Surface,
    has_offscreen: bool,
    parts: Vec<Part>,
    left: usize,
}

impl Search<'_> {
    fn look_into(&mut self, container: &impl Element, depth: u32) {
        for element in container.children() {
            if self.left == 0 {
                return;
            }
            self.left -= 1;
            self.look_at(&element, depth);
        }
    }

    fn look_at(&mut self, element: &impl Element, depth: u32) {
        let surface = self.surface;
        let is_shown = self.has_offscreen || !element.is_offscreen();
        let Some(bounds) = element.bounds().filter(|_| is_shown) else {
            return;
        };
        let is_filled = surface.is_filled_by(&bounds);
        let is_container = is_filled || surface.has_in_a_corner(&bounds);
        let found = self.parts.len();
        if depth > 0 && is_container {
            self.look_into(element, depth - 1);
        }
        if !is_filled && self.parts.len() == found && bounds.intersects(&surface.bounds) {
            let is_panel = is_container || !element.children().is_empty();
            self.parts.push(Part { bounds: bounds.common(&surface.bounds), is_panel });
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reading {
    /// Asked for this long ago.
    Pending(Duration),
    /// The elements do not tell.
    Unknown,
    Known(Bounds),
}

/// Whether to show the whole window of a surface whose outline is not known: too much rather than a
/// notification left out. The system also opens empty ones over the whole display along with those that draw
/// something: they only matter if nothing else does.
pub fn is_shown_whole(reading: Reading, covers_display: bool, others: impl IntoIterator<Item = Reading>) -> bool {
    let is_given_up = match reading {
        Reading::Pending(since) => since > PATIENCE,
        Reading::Unknown => true,
        Reading::Known(_) => false,
    };
    let is_needed = !covers_display || !others.into_iter().any(|other| matches!(other, Reading::Known(_)));
    is_given_up && is_needed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone)]
    struct Node(Option<Bounds>, bool, Vec<Node>);

    impl Element for Node {
        fn bounds(&self) -> Option<Bounds> {
            self.0
        }

        fn is_offscreen(&self) -> bool {
            self.1
        }

        fn children(&self) -> Vec<Self> {
            self.2.clone()
        }
    }

    const DISPLAY: Bounds = bounds(0, 0, 3840, 1080);
    /// Beside a taskbar on the left.
    const WORK_AREA: Bounds = bounds(48, 0, 3840, 1080);
    const START: Surface = Surface { bounds: DISPLAY, work_area: WORK_AREA, scale: 1.0, is_popup: false };
    const TOOLTIP: Surface = Surface { bounds: bounds(56, 43, 308, 83), is_popup: true, ..START };

    const fn bounds(left: i32, top: i32, right: i32, bottom: i32) -> Bounds {
        Bounds { left, top, right, bottom }
    }

    fn node(bounds: Bounds, children: &[Node]) -> Node {
        Node(Some(bounds), false, children.to_vec())
    }

    #[test]
    fn a_panel_is_found_through_its_containers() {
        let panel = bounds(1491, 178, 2349, 1020);
        let search_box = node(bounds(1520, 200, 2320, 240), &[]);
        let work_area = node(bounds(0, 0, 3840, 1032), &[node(panel, &[search_box])]);
        assert_eq!(outline(&node(DISPLAY, &[work_area]), &START), Some(panel));
    }

    #[test]
    fn a_container_in_a_corner_is_not_the_panel() {
        let panel = bounds(60, 13, 702, 739);
        let search_box = node(bounds(93, 30, 668, 62), &[]);
        let power = node(bounds(613, 690, 645, 722), &[]);
        let container = |children: &[Node]| node(DISPLAY, &[node(bounds(48, 0, 884, 775), children)]);
        let with_panel = container(&[node(panel, &[search_box.clone(), power.clone()])]);
        assert_eq!(outline(&with_panel, &START), Some(panel));
        let without = outline(&container(&[search_box, power]), &START).unwrap();
        assert!(panel.contains(&without), "no desktop around it: {without:?}");
        assert_eq!(outline(&container(&[]), &START), Some(bounds(48, 0, 884, 775)), "all that is known");
    }

    #[test]
    fn a_popup_told_off_screen_is_read_all_the_same() {
        let text = Node(Some(bounds(71, 52, 294, 68)), true, Vec::new());
        assert!(outline(&node(TOOLTIP.bounds, std::slice::from_ref(&text)), &TOOLTIP).is_some());
        assert_eq!(outline(&node(DISPLAY, &[text]), &START), None);
    }

    #[test]
    fn a_popup_never_shows_its_shadow() {
        let language = Surface { bounds: bounds(56, 53, 384, 158), ..TOOLTIP };
        let shown = bounds(61, 55, 379, 151);
        assert_eq!(language.content(), shown);
        let text = node(bounds(70, 62, 372, 140), &[]);
        assert_eq!(outline(&node(language.bounds, &[text]), &language), Some(shown));
        let menu = Surface { bounds: bounds(312, 149, 507, 367), ..TOOLTIP };
        assert_eq!(menu.content(), bounds(322, 151, 497, 349));
        assert_eq!(START.content(), DISPLAY);
    }

    #[test]
    fn a_tooltip_loses_the_room_of_its_shadow() {
        let shown = bounds(62, 46, 303, 76);
        let text = node(bounds(71, 52, 294, 68), &[]);
        assert_eq!(outline(&node(TOOLTIP.bounds, &[node(shown, std::slice::from_ref(&text))]), &TOOLTIP), Some(shown));
        let around_text = bounds(63, 45, 302, 76);
        assert_eq!(outline(&node(TOOLTIP.bounds, &[text]), &TOOLTIP), Some(around_text));
    }

    #[test]
    fn elements_without_a_panel_are_taken_together() {
        let hidden = Node(Some(bounds(0, 0, 50, 50)), true, Vec::new());
        let below = node(bounds(1600, 1000, 1700, 1200), &[]);
        let elements = [node(bounds(1500, 200, 1900, 240), &[]), below, hidden];
        assert_eq!(outline(&node(DISPLAY, &elements), &START), Some(bounds(1476, 184, 1924, 1080)));
    }

    #[test]
    fn a_panel_at_the_bottom_of_a_column_is_found_by_its_buttons() {
        let column = Surface { bounds: bounds(48, 8, 432, 1089), ..START };
        let buttons = [node(bounds(84, 765, 180, 813), &[]), node(bounds(300, 765, 396, 1053), &[])];
        let content = node(column.bounds, &buttons);
        assert_eq!(outline(&node(column.bounds, &[content]), &column), Some(bounds(60, 741, 420, 1077)));
    }

    #[test]
    fn containers_alone_tell_nothing() {
        let empty = node(DISPLAY, &[node(DISPLAY, &[])]);
        assert_eq!(outline(&empty, &START), None);
        let mut endless = empty;
        for _ in 0..50 {
            endless = node(DISPLAY, &[endless]);
        }
        assert_eq!(outline(&endless, &START), None);
    }

    #[test]
    fn a_surface_is_shown_whole_only_as_a_last_resort() {
        let (recent, long) = (Reading::Pending(PATIENCE), Reading::Pending(PATIENCE * 2));
        let known = Reading::Known(DISPLAY);
        assert!(!is_shown_whole(recent, true, []) && !is_shown_whole(known, false, []));
        assert!(is_shown_whole(long, true, [recent]) && is_shown_whole(Reading::Unknown, true, [Reading::Unknown]));
        assert!(!is_shown_whole(Reading::Unknown, true, [known]));
        assert!(is_shown_whole(Reading::Unknown, false, [known]), "a notification is never left out");
    }
}
