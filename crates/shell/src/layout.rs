//! Phone layout rules, kept free of Smithay so they can be unit tested.
//!
//! The screen has a status bar at the top and a gesture area at the bottom.
//! Apps fill everything in between, one at a time, like on any phone.

use phoneos_locale::Direction;

/// Height of the status bar (clock, battery, signal), in logical pixels.
pub const STATUS_BAR: i32 = 32;
/// Height of the gesture area at the bottom (swipe up for home), in logical pixels.
pub const GESTURE_AREA: i32 = 20;

/// A rectangle in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    /// Left edge.
    pub x: i32,
    /// Top edge.
    pub y: i32,
    /// Width.
    pub w: i32,
    /// Height.
    pub h: i32,
}

/// The area an app gets on a screen of the given size.
pub fn app_area(screen_w: i32, screen_h: i32) -> Rect {
    let h = (screen_h - STATUS_BAR - GESTURE_AREA).max(0);
    Rect {
        x: 0,
        y: STATUS_BAR.min(screen_h),
        w: screen_w.max(0),
        h,
    }
}

/// Gap around a notification pop-up, in logical pixels.
pub const POPUP_MARGIN: i32 = 8;

/// Where a notification pop-up goes: just under the status bar, as wide as
/// the screen less a margin. Its height is the pop-up's own (`h` is 0).
pub fn popup_area(screen_w: i32) -> Rect {
    Rect {
        x: POPUP_MARGIN,
        y: STATUS_BAR + POPUP_MARGIN,
        w: (screen_w - 2 * POPUP_MARGIN).max(1),
        h: 0,
    }
}

/// Mirror a rectangle for right-to-left layouts (Arabic). Elements placed
/// from the left in English are placed from the right in Arabic.
pub fn mirror(rect: Rect, screen_w: i32, dir: Direction) -> Rect {
    match dir {
        Direction::Ltr => rect,
        Direction::Rtl => Rect {
            x: screen_w - rect.x - rect.w,
            ..rect
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_fills_between_bars() {
        // SHIFTphone 8 panel is 1080x2400 at scale 2.5 -> 432x960 logical.
        let a = app_area(432, 960);
        assert_eq!(
            a,
            Rect {
                x: 0,
                y: 32,
                w: 432,
                h: 908
            }
        );
    }

    #[test]
    fn popup_sits_under_the_status_bar() {
        let p = popup_area(432);
        assert_eq!((p.x, p.y, p.w), (8, 40, 416));
        assert_eq!(popup_area(4).w, 1, "never zero or negative");
    }

    #[test]
    fn tiny_screen_does_not_go_negative() {
        let a = app_area(10, 40);
        assert_eq!(a.h, 0);
        assert!(a.y <= 40);
    }

    #[test]
    fn mirror_for_arabic() {
        let back_button = Rect {
            x: 8,
            y: 0,
            w: 24,
            h: 24,
        };
        assert_eq!(mirror(back_button, 432, Direction::Ltr), back_button);
        assert_eq!(mirror(back_button, 432, Direction::Rtl).x, 432 - 8 - 24);
    }
}
