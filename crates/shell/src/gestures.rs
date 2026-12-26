//! Phone gestures on the screen edges, kept free of Smithay so they can be
//! unit tested.
//!
//! - Swipe down from the status bar: open the notifications panel.
//! - Swipe up from the gesture area: go home (and close the panel).
//! - Swipe sideways along the gesture area: previous or next app. The
//!   direction mirrors in right-to-left languages, like the rest of the screen.
//! - Tap the end of the gesture bar (right in English, left in Arabic): show
//!   or hide the on-screen keyboard.
//!
//! A touch that starts anywhere else goes to the app as usual.

use phoneos_locale::Direction;

use crate::layout::{GESTURE_AREA, STATUS_BAR};

/// Extra pixels above the gesture area that still start a gesture, so a
/// thumb doesn't have to hit the thin strip exactly.
pub const EDGE_SLOP: i32 = 12;

/// What a finished gesture asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gesture {
    /// Hide apps and show the home screen.
    Home,
    /// The app opened before the current one.
    PreviousApp,
    /// The app opened after the current one.
    NextApp,
    /// Pull the notifications panel down.
    OpenPanel,
    /// Show or hide the on-screen keyboard.
    ToggleKeyboard,
}

/// Most a finger may move and still count as a tap, in logical pixels.
pub const TAP_SLOP: f64 = 20.0;
/// Share of the screen width, at the end of the gesture bar, where a tap
/// toggles the keyboard.
pub const KEYBOARD_TAP_SHARE: f64 = 0.2;

/// Follows one finger that started on the bottom edge. `S` identifies the
/// finger (the touch slot).
#[derive(Debug, Default)]
pub struct Tracker<S> {
    active: Option<Track<S>>,
}

#[derive(Debug)]
struct Track<S> {
    slot: S,
    /// Started on the status bar (top edge) rather than the bottom edge.
    from_top: bool,
    start: (f64, f64),
    last: (f64, f64),
}

/// True when a touch at height `y` on a screen `screen_h` tall starts a gesture.
pub fn starts_gesture(y: f64, screen_h: i32) -> bool {
    y >= f64::from(screen_h - GESTURE_AREA - EDGE_SLOP)
}

/// True when a touch at height `y` starts a gesture on the top edge: on the
/// status bar itself, so apps keep every touch in their own area.
pub fn starts_top_gesture(y: f64) -> bool {
    y < f64::from(STATUS_BAR)
}

/// Decide what a finger movement that started on the top edge means.
pub fn classify_top(start: (f64, f64), end: (f64, f64), screen_h: i32) -> Option<Gesture> {
    let down = end.1 - start.1;
    let min_down = (f64::from(screen_h) * 0.12).max(60.0);
    (down >= min_down && down >= (end.0 - start.0).abs()).then_some(Gesture::OpenPanel)
}

/// Decide what a finger movement from `start` to `end` means.
pub fn classify(
    start: (f64, f64),
    end: (f64, f64),
    screen_w: i32,
    screen_h: i32,
    dir: Direction,
) -> Option<Gesture> {
    let up = start.1 - end.1;
    let dx = end.0 - start.0;
    let min_up = (f64::from(screen_h) * 0.12).max(60.0);
    let min_side = (f64::from(screen_w) * 0.2).max(60.0);
    if up >= min_up && up >= dx.abs() {
        return Some(Gesture::Home);
    }
    if up.abs() < TAP_SLOP && dx.abs() < TAP_SLOP {
        let edge = f64::from(screen_w) * KEYBOARD_TAP_SHARE;
        let at_end = match dir {
            Direction::Ltr => start.0 >= f64::from(screen_w) - edge,
            Direction::Rtl => start.0 <= edge,
        };
        return at_end.then_some(Gesture::ToggleKeyboard);
    }
    if dx.abs() >= min_side && dx.abs() > up {
        // Left to right: a swipe to the right brings back the previous app.
        // Right to left: mirrored.
        let rightward = dx > 0.0;
        let previous = match dir {
            Direction::Ltr => rightward,
            Direction::Rtl => !rightward,
        };
        return Some(if previous {
            Gesture::PreviousApp
        } else {
            Gesture::NextApp
        });
    }
    None
}

impl<S: Copy + PartialEq> Tracker<S> {
    /// A finger touched down. Returns true when the shell takes this finger
    /// (it started on the bottom or top edge), so the app must not get it.
    pub fn down(&mut self, slot: S, pos: (f64, f64), screen_h: i32) -> bool {
        if self.active.is_some() {
            return false;
        }
        let from_top = if starts_gesture(pos.1, screen_h) {
            false
        } else if starts_top_gesture(pos.1) {
            true
        } else {
            return false;
        };
        self.active = Some(Track {
            slot,
            from_top,
            start: pos,
            last: pos,
        });
        true
    }

    /// A finger moved. Returns true when it is the finger we follow.
    pub fn motion(&mut self, slot: S, pos: (f64, f64)) -> bool {
        match &mut self.active {
            Some(t) if t.slot == slot => {
                t.last = pos;
                true
            }
            _ => false,
        }
    }

    /// A finger lifted. Returns `Some(result)` when it was our finger, where
    /// the result is the gesture it made (if any).
    pub fn up(
        &mut self,
        slot: S,
        screen_w: i32,
        screen_h: i32,
        dir: Direction,
    ) -> Option<Option<Gesture>> {
        match &self.active {
            Some(t) if t.slot == slot => {
                let g = if t.from_top {
                    classify_top(t.start, t.last, screen_h)
                } else {
                    classify(t.start, t.last, screen_w, screen_h, dir)
                };
                self.active = None;
                Some(g)
            }
            _ => None,
        }
    }

    /// The touch was cancelled (for example the screen turned off).
    pub fn cancel(&mut self) {
        self.active = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: i32 = 360;
    const H: i32 = 720;

    #[test]
    fn only_the_bottom_edge_starts_a_gesture() {
        assert!(starts_gesture(f64::from(H - 1), H));
        assert!(starts_gesture(f64::from(H - GESTURE_AREA - EDGE_SLOP), H));
        assert!(!starts_gesture(f64::from(H / 2), H));
    }

    #[test]
    fn swipe_up_goes_home() {
        let g = classify((180.0, 715.0), (185.0, 500.0), W, H, Direction::Ltr);
        assert_eq!(g, Some(Gesture::Home));
    }

    #[test]
    fn short_moves_are_taps() {
        assert_eq!(
            classify((180.0, 715.0), (190.0, 700.0), W, H, Direction::Ltr),
            None
        );
    }

    #[test]
    fn sideways_swipes_switch_apps_and_mirror_in_arabic() {
        let right = ((60.0, 712.0), (300.0, 708.0));
        assert_eq!(
            classify(right.0, right.1, W, H, Direction::Ltr),
            Some(Gesture::PreviousApp)
        );
        assert_eq!(
            classify(right.0, right.1, W, H, Direction::Rtl),
            Some(Gesture::NextApp)
        );
        let left = ((300.0, 712.0), (60.0, 708.0));
        assert_eq!(
            classify(left.0, left.1, W, H, Direction::Ltr),
            Some(Gesture::NextApp)
        );
        assert_eq!(
            classify(left.0, left.1, W, H, Direction::Rtl),
            Some(Gesture::PreviousApp)
        );
    }

    #[test]
    fn tap_at_the_end_of_the_bar_toggles_the_keyboard() {
        let right = (350.0, 712.0);
        let left = (10.0, 712.0);
        assert_eq!(
            classify(right, right, W, H, Direction::Ltr),
            Some(Gesture::ToggleKeyboard)
        );
        assert_eq!(classify(left, left, W, H, Direction::Ltr), None);
        assert_eq!(
            classify(left, (14.0, 709.0), W, H, Direction::Rtl),
            Some(Gesture::ToggleKeyboard),
            "mirrored in Arabic"
        );
        assert_eq!(classify(right, right, W, H, Direction::Rtl), None);
    }

    #[test]
    fn tracker_follows_one_finger() {
        let mut t = Tracker::default();
        assert!(
            !t.down(1, (100.0, 300.0), H),
            "middle of screen goes to the app"
        );
        assert!(t.down(2, (180.0, 715.0), H));
        assert!(!t.down(3, (100.0, 715.0), H), "second finger is not taken");
        assert!(!t.motion(3, (100.0, 600.0)));
        assert!(t.motion(2, (180.0, 450.0)));
        assert_eq!(t.up(3, W, H, Direction::Ltr), None);
        assert_eq!(t.up(2, W, H, Direction::Ltr), Some(Some(Gesture::Home)));
        assert_eq!(t.up(2, W, H, Direction::Ltr), None, "already finished");
    }

    #[test]
    fn swipe_down_from_the_top_opens_the_panel() {
        assert!(starts_top_gesture(5.0));
        assert!(!starts_top_gesture(f64::from(H / 2)));
        assert_eq!(
            classify_top((180.0, 10.0), (175.0, 300.0), H),
            Some(Gesture::OpenPanel)
        );
        assert_eq!(
            classify_top((180.0, 10.0), (180.0, 40.0), H),
            None,
            "too short"
        );
        assert_eq!(
            classify_top((20.0, 10.0), (340.0, 120.0), H),
            None,
            "mostly sideways"
        );
        let mut t = Tracker::default();
        assert!(t.down(1, (180.0, 10.0), H));
        assert!(t.motion(1, (180.0, 400.0)));
        assert_eq!(
            t.up(1, W, H, Direction::Rtl),
            Some(Some(Gesture::OpenPanel))
        );
        // A swipe up that started at the top is not "home".
        assert!(t.down(2, (180.0, 30.0), H));
        assert!(t.motion(2, (180.0, 0.0)));
        assert_eq!(t.up(2, W, H, Direction::Ltr), Some(None));
    }
}
