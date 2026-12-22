//! Whether the stream window takes the pointer or lets it go through to what is behind, while the host's
//! desktop is hidden. No system dependency: tested on Linux, used by `macos::window`, which asks several
//! times per second, since the windows under a still pointer can change.

use std::time::{Duration, Instant};

/// Over the void, the menu waits this long: the pointer may only be crossing its place.
const MENU_DWELL: Duration = Duration::from_millis(400);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spot {
    Outside,
    /// Over one of the host's windows.
    HostWindow,
    Void {
        /// Where the pointer shows the stream window's menu.
        is_menu_zone: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Answer {
    pub takes_pointer: bool,
    /// The menu is to be shown: the system does not tell a window that ignores the pointer that it came.
    pub shows_menu: bool,
}

#[derive(Debug, Default)]
pub struct PassThrough {
    in_menu_zone_since: Option<Instant>,
}

impl PassThrough {
    pub fn follow(&mut self, spot: Spot, is_menu_shown: bool, now: Instant) -> Answer {
        if spot != (Spot::Void { is_menu_zone: true }) {
            self.in_menu_zone_since = None;
            return Answer { takes_pointer: spot == Spot::HostWindow, shows_menu: false };
        }
        let since = *self.in_menu_zone_since.get_or_insert(now);
        let shows_menu = is_menu_shown || now.saturating_duration_since(since) >= MENU_DWELL;
        Answer { takes_pointer: shows_menu, shows_menu }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MENU_ZONE: Spot = Spot::Void { is_menu_zone: true };
    const VOID: Spot = Spot::Void { is_menu_zone: false };

    fn takes_pointer(answer: Answer) -> bool {
        assert!(!answer.shows_menu);
        answer.takes_pointer
    }

    #[test]
    fn only_the_host_windows_take_the_pointer() {
        let (mut pass, now) = (PassThrough::default(), Instant::now());
        assert!(takes_pointer(pass.follow(Spot::HostWindow, false, now)));
        assert!(!takes_pointer(pass.follow(VOID, false, now)));
        assert!(!takes_pointer(pass.follow(VOID, true, now)));
        assert!(!takes_pointer(pass.follow(Spot::Outside, false, now)));
    }

    #[test]
    fn the_menu_waits_for_a_pointer_that_stays() {
        let (mut pass, now) = (PassThrough::default(), Instant::now());
        let shown = Answer { takes_pointer: true, shows_menu: true };
        assert!(!takes_pointer(pass.follow(MENU_ZONE, false, now)));
        assert!(!takes_pointer(pass.follow(MENU_ZONE, false, now + MENU_DWELL / 2)));
        assert_eq!(pass.follow(MENU_ZONE, false, now + MENU_DWELL), shown);
        pass.follow(VOID, true, now + MENU_DWELL);
        assert!(!takes_pointer(pass.follow(MENU_ZONE, false, now + MENU_DWELL * 2)));
    }

    #[test]
    fn a_menu_already_shown_keeps_the_pointer() {
        let (mut pass, now) = (PassThrough::default(), Instant::now());
        assert_eq!(pass.follow(MENU_ZONE, true, now), Answer { takes_pointer: true, shows_menu: true });
    }
}
