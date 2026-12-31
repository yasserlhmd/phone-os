//! The home screen: a grid of app tiles with names, shown when no app is on
//! screen. Each app shows its icon from the installed icon theme, or a
//! coloured square with its first letter when it has none. When there are
//! more apps than fit, they go on more pages: swipe sideways to turn the
//! page, and dots under the grid show which page is on screen.

use std::path::Path;

use smithay::{
    backend::{
        allocator::Fourcc,
        renderer::{
            element::{
                memory::{MemoryRenderBuffer, MemoryRenderBufferRenderElement},
                solid::{SolidColorBuffer, SolidColorRenderElement},
                Kind,
            },
            ImportMem, Renderer,
        },
    },
    utils::Transform,
};

use crate::bars::{BarElement, Lang};
use crate::launcher::{self, AppEntry};
use crate::text::{Coverage, Fonts};

/// Tile colours, picked by a hash of the app name so each app keeps its colour.
const PALETTE: [[f32; 4]; 6] = [
    [0.13, 0.45, 0.80, 1.0],
    [0.10, 0.60, 0.45, 1.0],
    [0.80, 0.35, 0.20, 1.0],
    [0.55, 0.30, 0.70, 1.0],
    [0.75, 0.55, 0.10, 1.0],
    [0.20, 0.55, 0.65, 1.0],
];
const WHITE: [u8; 3] = [255, 255, 255];

struct Drawn {
    icon: Option<MemoryRenderBuffer>,
    letter: Option<(MemoryRenderBuffer, i32, i32)>,
    label: Option<(MemoryRenderBuffer, i32, i32)>,
    tile: SolidColorBuffer,
}

/// Home screen state.
pub struct Home {
    lang: Lang,
    apps: Vec<AppEntry>,
    fonts: Fonts,
    drawn: Vec<Drawn>,
    /// Width the labels were drawn for; redraw when the screen changes.
    drawn_for: i32,
    /// The page on screen, from 0.
    page: usize,
    /// Screen size the app places were last logged for.
    logged_for: (i32, i32),
    dot_on: SolidColorBuffer,
    dot_off: SolidColorBuffer,
}

fn to_buffer(c: Coverage) -> Option<(MemoryRenderBuffer, i32, i32)> {
    if c.w == 0 {
        return None;
    }
    let (w, h) = (c.w as i32, c.h as i32);
    let buf = MemoryRenderBuffer::from_slice(
        &c.to_argb(WHITE),
        Fourcc::Argb8888,
        (w, h),
        1,
        Transform::Normal,
        None,
    );
    Some((buf, w, h))
}

/// A page dot in a shade of grey (1.0 is white), drawn opaque.
fn dot(shade: f32) -> SolidColorBuffer {
    let mut b = SolidColorBuffer::default();
    b.update((launcher::DOT, launcher::DOT), [shade, shade, shade, 1.0]);
    b
}

fn colour_for(name: &str) -> [f32; 4] {
    let h = name
        .bytes()
        .fold(0u32, |a, b| a.wrapping_mul(31).wrapping_add(u32::from(b)));
    PALETTE[h as usize % PALETTE.len()]
}

impl Home {
    /// Load the app list from `/usr/share/applications` in the given language.
    pub fn new(lang: Lang, lang_tag: &str) -> Self {
        let apps = launcher::load_dir(Path::new("/usr/share/applications"), lang_tag);
        tracing::info!(count = apps.len(), "home screen apps");
        Home {
            lang,
            apps,
            fonts: Fonts::load_system(),
            drawn: Vec::new(),
            drawn_for: 0,
            page: 0,
            logged_for: (0, 0),
            dot_on: dot(1.0),
            dot_off: dot(0.35),
        }
    }

    /// The app a tap at (x, y) hits, if any.
    pub fn hit(&self, x: f64, y: f64, screen_w: i32, screen_h: i32) -> Option<&AppEntry> {
        launcher::hit(
            self.apps.len(),
            self.page,
            x,
            y,
            screen_w,
            screen_h,
            self.lang.dir,
        )
        .map(|i| &self.apps[i])
    }

    /// Turn the page after a sideways swipe from `start` to `end`. Returns
    /// true when the page changed.
    pub fn swipe(
        &mut self,
        start: (f64, f64),
        end: (f64, f64),
        screen_w: i32,
        screen_h: i32,
    ) -> bool {
        let pages = launcher::pages(self.apps.len(), screen_w, screen_h);
        let page = match launcher::page_swipe(start, end, screen_w, self.lang.dir) {
            Some(launcher::PageStep::Next) if self.page + 1 < pages => self.page + 1,
            Some(launcher::PageStep::Previous) if self.page > 0 => self.page - 1,
            _ => return false,
        };
        self.page = page;
        tracing::info!(page = page + 1, pages, "home page");
        true
    }

    /// Log where each app sits (page from 1, screen x/y of its tile), so
    /// tests can turn to its page and tap it by its program.
    fn log_places(&self, screen_w: i32, screen_h: i32) {
        let per = launcher::per_page(screen_w, screen_h).max(1);
        let pages = launcher::pages(self.apps.len(), screen_w, screen_h);
        tracing::info!(pages, per_page = per, "home pages");
        for (i, a) in self.apps.iter().enumerate() {
            if let Some(cell) = launcher::cell_rect(i % per, screen_w, screen_h, self.lang.dir) {
                let t = launcher::tile_rect(cell);
                let program = a.exec.first().map(String::as_str).unwrap_or("");
                let page = i / per + 1;
                tracing::info!(
                    program,
                    page,
                    x = t.x + t.w / 2,
                    y = t.y + t.h / 2,
                    "home app"
                );
            }
        }
    }

    fn redraw(&mut self, screen_w: i32) {
        let cell_w = (screen_w / launcher::COLUMNS).max(1);
        self.drawn = self
            .apps
            .iter()
            .map(|a| {
                let first: String = a.name.chars().take(1).collect::<String>().to_uppercase();
                let letter = to_buffer(self.fonts.draw_shaped(
                    &first,
                    32.0,
                    launcher::TILE as usize,
                ));
                let label = to_buffer(
                    self.fonts
                        .draw_label(
                            &a.name,
                            14.0,
                            launcher::LABEL_H as usize,
                            Some(self.lang.dir == phoneos_locale::Direction::Rtl),
                        )
                        .crop_width((cell_w - 8).max(1) as usize),
                );
                let icon = a
                    .icon
                    .as_deref()
                    .and_then(|n| crate::icons::find_icon(Path::new("/"), n))
                    .and_then(|p| crate::icons::load_icon(&p, launcher::TILE as u32))
                    .map(|px| {
                        MemoryRenderBuffer::from_slice(
                            &px,
                            Fourcc::Argb8888,
                            (launcher::TILE, launcher::TILE),
                            1,
                            Transform::Normal,
                            None,
                        )
                    });
                let mut tile = SolidColorBuffer::default();
                tile.update((launcher::TILE, launcher::TILE), colour_for(&a.name));
                Drawn {
                    icon,
                    letter,
                    label,
                    tile,
                }
            })
            .collect();
        self.drawn_for = screen_w;
        let icons = self.drawn.iter().filter(|d| d.icon.is_some()).count();
        tracing::info!(apps = self.drawn.len(), icons, "home screen drawn");
    }

    /// Render elements for the home screen, front to back.
    pub fn elements<R>(
        &mut self,
        renderer: &mut R,
        screen_w: i32,
        screen_h: i32,
    ) -> Vec<BarElement<R>>
    where
        R: Renderer + ImportMem,
        R::TextureId: Send + Clone + 'static,
    {
        if self.drawn_for != screen_w || self.drawn.len() != self.apps.len() {
            self.redraw(screen_w);
        }
        if self.logged_for != (screen_w, screen_h) {
            self.logged_for = (screen_w, screen_h);
            self.log_places(screen_w, screen_h);
        }
        let per = launcher::per_page(screen_w, screen_h);
        let pages = launcher::pages(self.apps.len(), screen_w, screen_h);
        self.page = self.page.min(pages - 1);
        let mut out = Vec::new();
        let mut tiles = Vec::new();
        if pages > 1 {
            for p in 0..pages {
                let r = launcher::dot_rect(p, pages, screen_w, screen_h, self.lang.dir);
                let buf = if p == self.page {
                    &self.dot_on
                } else {
                    &self.dot_off
                };
                tiles.push(BarElement::Solid(SolidColorRenderElement::from_buffer(
                    buf,
                    (r.x, r.y),
                    1.0,
                    1.0,
                    Kind::Unspecified,
                )));
            }
        }
        let first = self.page * per;
        for (slot, d) in self.drawn.iter().skip(first).take(per).enumerate() {
            let Some(cell) = launcher::cell_rect(slot, screen_w, screen_h, self.lang.dir) else {
                break;
            };
            let t = launcher::tile_rect(cell);
            let mut text = |item: &Option<(MemoryRenderBuffer, i32, i32)>, cx: i32, top: i32| {
                if let Some((buf, w, _)) = item {
                    let x = cx - w / 2;
                    if let Ok(e) = MemoryRenderBufferRenderElement::from_buffer(
                        renderer,
                        (f64::from(x), f64::from(top)),
                        buf,
                        None,
                        None,
                        None,
                        Kind::Unspecified,
                    ) {
                        out.push(BarElement::Text(e));
                    }
                }
            };
            text(&d.label, cell.x + cell.w / 2, t.y + t.h + 4);
            if let Some(icon) = &d.icon {
                if let Ok(e) = MemoryRenderBufferRenderElement::from_buffer(
                    renderer,
                    (f64::from(t.x), f64::from(t.y)),
                    icon,
                    None,
                    None,
                    None,
                    Kind::Unspecified,
                ) {
                    out.push(BarElement::Text(e));
                }
                continue;
            }
            text(&d.letter, t.x + t.w / 2, t.y);
            tiles.push(BarElement::Solid(SolidColorRenderElement::from_buffer(
                &d.tile,
                (t.x, t.y),
                1.0,
                1.0,
                Kind::Unspecified,
            )));
        }
        // Text first so it is drawn on top of the tiles.
        out.extend(tiles);
        out
    }
}
