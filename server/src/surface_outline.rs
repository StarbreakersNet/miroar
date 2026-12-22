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

pub trait Element: Sized {
    /// `None` for an element that does not show.
    fn bounds(&self) -> Option<Bounds>;
    fn children(&self) -> Vec<Self>;
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Surface {
    pub bounds: Bounds,
    /// Physical pixels in one of the system's, 1 at 100 %.
    pub scale: f32,
}

impl Surface {
    /// Whether an element is only there to hold others: it goes from edge to edge, except where the taskbar is.
    fn is_filled_by(&self, element: &Bounds) -> bool {
        let gaps = [
            element.left - self.bounds.left,
            element.top - self.bounds.top,
            self.bounds.right - element.right,
            self.bounds.bottom - element.bottom,
        ];
        gaps.into_iter().filter(|gap| *gap < NARROWEST_SHADOW).count() >= 3
    }

    /// What Windows leaves around the elements of a tooltip, a small menu or a panel.
    fn padding(&self, elements: &Bounds) -> i32 {
        let height = (elements.bottom - elements.top) as f32 / self.scale;
        let padding = match height {
            ..32.0 => 8.0,
            32.0..200.0 => 12.0,
            _ => 24.0,
        };
        (padding * self.scale) as i32
    }
}

/// `None` if the elements do not tell.
pub fn outline(root: &impl Element, surface: &Surface) -> Option<Bounds> {
    let mut search = Search { surface, parts: Vec::new(), left: MOST_ELEMENTS };
    search.look_into(root, DEEPEST);
    // Without a panel, only what is on it tells where it is.
    let is_panel = matches!(search.parts.as_slice(), [part] if part.has_children);
    let all = search.parts.iter().map(|part| part.bounds).reduce(|all, part| all.around(&part))?;
    let padded = if is_panel { all } else { all.inside(-surface.padding(&all)) };
    Some(padded.common(&surface.bounds))
}

struct Part {
    bounds: Bounds,
    has_children: bool,
}

struct Search<'a> {
    surface: &'a Surface,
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
        let surface = &self.surface.bounds;
        let Some(bounds) = element.bounds() else {
            return;
        };
        if self.surface.is_filled_by(&bounds) {
            if depth > 0 {
                self.look_into(element, depth - 1);
            }
        } else if bounds.intersects(surface) {
            self.parts.push(Part { bounds: bounds.common(surface), has_children: !element.children().is_empty() });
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
    struct Node(Option<Bounds>, Vec<Node>);

    impl Element for Node {
        fn bounds(&self) -> Option<Bounds> {
            self.0
        }

        fn children(&self) -> Vec<Self> {
            self.1.clone()
        }
    }

    const DISPLAY: Bounds = bounds(0, 0, 3840, 1080);
    const START: Surface = Surface { bounds: DISPLAY, scale: 1.0 };
    const TOOLTIP: Surface = Surface { bounds: bounds(56, 43, 308, 83), scale: 1.0 };

    const fn bounds(left: i32, top: i32, right: i32, bottom: i32) -> Bounds {
        Bounds { left, top, right, bottom }
    }

    fn node(bounds: Bounds, children: &[Node]) -> Node {
        Node(Some(bounds), children.to_vec())
    }

    #[test]
    fn a_panel_is_found_through_its_containers() {
        let panel = bounds(1491, 178, 2349, 1020);
        let search_box = node(bounds(1520, 200, 2320, 240), &[]);
        let work_area = node(bounds(0, 0, 3840, 1032), &[node(panel, &[search_box])]);
        assert_eq!(outline(&node(DISPLAY, &[work_area]), &START), Some(panel));
    }

    #[test]
    fn a_tooltip_loses_the_room_of_its_shadow() {
        let shown = bounds(62, 46, 303, 76);
        let text = node(bounds(71, 52, 294, 68), &[]);
        assert_eq!(outline(&node(TOOLTIP.bounds, &[node(shown, std::slice::from_ref(&text))]), &TOOLTIP), Some(shown));
        let around_text = bounds(63, 44, 302, 76);
        assert_eq!(outline(&node(TOOLTIP.bounds, &[text]), &TOOLTIP), Some(around_text));
    }

    #[test]
    fn elements_without_a_panel_are_taken_together() {
        let hidden = Node(None, vec![node(bounds(0, 0, 50, 50), &[])]);
        let below = node(bounds(1600, 1000, 1700, 1200), &[]);
        let elements = [node(bounds(1500, 200, 1900, 240), &[]), below, hidden];
        assert_eq!(outline(&node(DISPLAY, &elements), &START), Some(bounds(1476, 176, 1924, 1080)));
    }

    #[test]
    fn a_panel_at_the_bottom_of_a_column_is_found_by_its_buttons() {
        let column = Surface { bounds: bounds(48, 8, 432, 1089), scale: 1.0 };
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
