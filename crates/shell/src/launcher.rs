//! The home screen's app list and grid, kept free of Smithay so it can be
//! unit tested.
//!
//! Apps come from the standard `.desktop` files in `/usr/share/applications`
//! (the same ones every Linux desktop reads). The grid fills from the top
//! left in English and from the top right in Arabic.

use phoneos_locale::Direction;

use crate::layout::{self, Rect};

pub use phoneos_apps::{load_dir, AppEntry};

/// Grid size settings.
pub const COLUMNS: i32 = 4;
/// Height of one cell (tile plus label).
pub const CELL_H: i32 = 110;
/// Side of the square tile inside a cell.
pub const TILE: i32 = 64;
/// Label height under the tile.
pub const LABEL_H: i32 = 24;

/// Room at the bottom of the home screen for the page dots.
pub const DOTS_H: i32 = 20;
/// Side of one page dot, and the gap between dots.
pub const DOT: i32 = 8;

/// How many app rows fit on a home page.
fn rows(screen_w: i32, screen_h: i32) -> i32 {
    let area = layout::app_area(screen_w, screen_h);
    ((area.h - DOTS_H) / CELL_H).max(0)
}

/// How many apps fit on one home page.
pub fn per_page(screen_w: i32, screen_h: i32) -> usize {
    usize::try_from(rows(screen_w, screen_h) * COLUMNS).unwrap_or(0)
}

/// How many home pages `count` apps need (at least one).
pub fn pages(count: usize, screen_w: i32, screen_h: i32) -> usize {
    let per = per_page(screen_w, screen_h);
    if per == 0 {
        return 1;
    }
    count.div_ceil(per).max(1)
}

/// Where the `i`-th place on a page sits on a screen of the given size, or
/// `None` when the page has no such place.
pub fn cell_rect(i: usize, screen_w: i32, screen_h: i32, dir: Direction) -> Option<Rect> {
    let area = layout::app_area(screen_w, screen_h);
    let cell_w = area.w / COLUMNS;
    let i = i32::try_from(i).ok()?;
    if cell_w <= 0 || i >= rows(screen_w, screen_h) * COLUMNS {
        return None;
    }
    let r = Rect {
        x: area.x + (i % COLUMNS) * cell_w,
        y: area.y + (i / COLUMNS) * CELL_H,
        w: cell_w,
        h: CELL_H,
    };
    Some(layout::mirror(r, screen_w, dir))
}

/// The square tile inside a cell, centred, with a gap above.
pub fn tile_rect(cell: Rect) -> Rect {
    Rect {
        x: cell.x + (cell.w - TILE) / 2,
        y: cell.y + 10,
        w: TILE,
        h: TILE,
    }
}

/// Which app (index in the whole list) a tap at (x, y) hits on `page`.
pub fn hit(
    count: usize,
    page: usize,
    x: f64,
    y: f64,
    screen_w: i32,
    screen_h: i32,
    dir: Direction,
) -> Option<usize> {
    let per = per_page(screen_w, screen_h);
    let first = page.checked_mul(per)?;
    let on_page = count.saturating_sub(first).min(per);
    (0..on_page)
        .find(|&i| {
            cell_rect(i, screen_w, screen_h, dir).is_some_and(|c| {
                let t = tile_rect(c);
                x >= f64::from(c.x)
                    && x < f64::from(c.x + c.w)
                    && y >= f64::from(t.y)
                    && y < f64::from(t.y + t.h + LABEL_H)
            })
        })
        .map(|i| first + i)
}

/// Where page dot `i` of `pages` sits: centred under the grid, first page
/// on the left in English and on the right in Arabic.
pub fn dot_rect(i: usize, pages: usize, screen_w: i32, screen_h: i32, dir: Direction) -> Rect {
    let area = layout::app_area(screen_w, screen_h);
    let n = i32::try_from(pages).unwrap_or(1);
    let i = i32::try_from(i).unwrap_or(0);
    let row_w = n * DOT + (n - 1) * DOT;
    let r = Rect {
        x: (screen_w - row_w) / 2 + i * 2 * DOT,
        y: area.y + area.h - DOTS_H + (DOTS_H - DOT) / 2,
        w: DOT,
        h: DOT,
    };
    layout::mirror(r, screen_w, dir)
}

/// A page step asked for by a sideways swipe on the home screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageStep {
    /// To the next page (more apps).
    Next,
    /// Back to the page before.
    Previous,
}

/// Decide whether a finger movement on the home screen turns the page. Like
/// turning a page in a book: in English the next page comes in from the
/// right (swipe left); in Arabic it comes in from the left (swipe right).
pub fn page_swipe(
    start: (f64, f64),
    end: (f64, f64),
    screen_w: i32,
    dir: Direction,
) -> Option<PageStep> {
    let dx = end.0 - start.0;
    let dy = end.1 - start.1;
    let min = (f64::from(screen_w) * 0.15).max(40.0);
    if dx.abs() < min || dx.abs() < dy.abs() {
        return None;
    }
    let leftward = dx < 0.0;
    let next = match dir {
        Direction::Ltr => leftward,
        Direction::Rtl => !leftward,
    };
    Some(if next {
        PageStep::Next
    } else {
        PageStep::Previous
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_mirrors_in_arabic() {
        let ltr = cell_rect(0, 400, 800, Direction::Ltr).expect("fits");
        let rtl = cell_rect(0, 400, 800, Direction::Rtl).expect("fits");
        assert_eq!(ltr.x, 0);
        assert_eq!(rtl.x + rtl.w, 400);
        assert_eq!(ltr.y, layout::STATUS_BAR);
    }

    #[test]
    fn taps_hit_the_right_app() {
        let c = cell_rect(5, 400, 800, Direction::Ltr).expect("fits");
        let t = tile_rect(c);
        let (x, y) = (f64::from(t.x + 5), f64::from(t.y + 5));
        assert_eq!(hit(10, 0, x, y, 400, 800, Direction::Ltr), Some(5));
        assert_eq!(
            hit(3, 0, x, y, 400, 800, Direction::Ltr),
            None,
            "only 3 apps"
        );
        assert_eq!(
            hit(10, 0, 1.0, 1.0, 400, 800, Direction::Ltr),
            None,
            "status bar"
        );
    }

    #[test]
    fn more_apps_than_fit_go_on_more_pages() {
        // 400x800: app area 748 high, 6 rows of 4 after the dots.
        assert_eq!(per_page(400, 800), 24);
        assert_eq!(pages(0, 400, 800), 1);
        assert_eq!(pages(24, 400, 800), 1);
        assert_eq!(pages(25, 400, 800), 2);
        assert!(cell_rect(24, 400, 800, Direction::Ltr).is_none());
        // The first place on page 2 is app 24, where app 0 is on page 1.
        let t = tile_rect(cell_rect(0, 400, 800, Direction::Ltr).expect("fits"));
        let (x, y) = (f64::from(t.x + 5), f64::from(t.y + 5));
        assert_eq!(hit(30, 1, x, y, 400, 800, Direction::Ltr), Some(24));
        assert_eq!(
            hit(24, 1, x, y, 400, 800, Direction::Ltr),
            None,
            "page 2 empty"
        );
        // The phone (432x960 logical) shows 8 rows.
        assert_eq!(per_page(432, 960), 32);
    }

    #[test]
    fn swipes_turn_pages_and_mirror_in_arabic() {
        let left = ((300.0, 400.0), (100.0, 410.0));
        let right = ((100.0, 400.0), (300.0, 410.0));
        assert_eq!(
            page_swipe(left.0, left.1, 400, Direction::Ltr),
            Some(PageStep::Next)
        );
        assert_eq!(
            page_swipe(right.0, right.1, 400, Direction::Ltr),
            Some(PageStep::Previous)
        );
        assert_eq!(
            page_swipe(left.0, left.1, 400, Direction::Rtl),
            Some(PageStep::Previous)
        );
        assert_eq!(
            page_swipe(right.0, right.1, 400, Direction::Rtl),
            Some(PageStep::Next)
        );
        assert_eq!(
            page_swipe((200.0, 400.0), (195.0, 402.0), 400, Direction::Ltr),
            None,
            "a tap"
        );
        assert_eq!(
            page_swipe((200.0, 100.0), (150.0, 400.0), 400, Direction::Ltr),
            None,
            "mostly down"
        );
    }

    #[test]
    fn page_dots_are_centred_and_mirror() {
        let a = dot_rect(0, 3, 400, 800, Direction::Ltr);
        let c = dot_rect(2, 3, 400, 800, Direction::Ltr);
        assert_eq!(a.x + (c.x + c.w), 400, "centred");
        assert!(a.x < c.x, "first page on the left in English");
        let ar = dot_rect(0, 3, 400, 800, Direction::Rtl);
        assert_eq!(ar.x, c.x, "first page on the right in Arabic");
        assert!(a.y > tile_rect(cell_rect(23, 400, 800, Direction::Ltr).unwrap()).y);
    }
}
