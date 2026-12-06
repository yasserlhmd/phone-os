//! The shell's own bars: the status bar at the top (clock for now) and the
//! gesture handle at the bottom. Both mirror for right-to-left languages.
//!
//! The language comes from `PHONEOS_LANG`, else `LANG`, else English. Arabic
//! uses Arabic-Indic digits in the clock.

use phoneos_locale::{convert_digits, direction_for_language, Digits, Direction};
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

use crate::layout::{self, Rect};
use crate::text::Fonts;

smithay::backend::renderer::element::render_elements! {
    /// Everything the bars draw.
    pub BarElement<R> where R: ImportMem;
    Solid=SolidColorRenderElement,
    Text=MemoryRenderBufferRenderElement<R>,
}

const BAR_COLOR: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
const HANDLE_COLOR: [f32; 4] = [0.75, 0.75, 0.75, 1.0];
const TEXT_RGB: [u8; 3] = [255, 255, 255];
/// Gap between the screen edge and the clock.
const EDGE_GAP: i32 = 12;
const CLOCK_PX: f32 = 18.0;

/// Language settings the bars care about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lang {
    /// Layout direction.
    pub dir: Direction,
    /// Digits to show numbers in.
    pub digits: Digits,
}

impl Lang {
    /// From a language tag such as "ar_KW.UTF-8", "ar" or "en_US".
    pub fn from_tag(tag: &str) -> Self {
        let lang = lang_code(tag);
        let dir = direction_for_language(lang);
        let digits = if lang.eq_ignore_ascii_case("ar") {
            Digits::ArabicIndic
        } else {
            Digits::Western
        };
        Lang { dir, digits }
    }

    /// From `PHONEOS_LANG`, else `LANG`, else English.
    pub fn from_env() -> Self {
        Self::from_tag(&env_tag())
    }
}

/// The language tag from `PHONEOS_LANG`, else `LANG`, else "en".
pub fn env_tag() -> String {
    std::env::var("PHONEOS_LANG")
        .or_else(|_| std::env::var("LANG"))
        .unwrap_or_else(|_| "en".into())
}

/// Just the language code ("ar" from "ar_KW.UTF-8").
pub fn lang_code(tag: &str) -> &str {
    tag.split(['_', '.', '-', '@']).next().unwrap_or("en")
}

/// Where the clock goes on a screen `screen_w` wide, for text `text_w` wide.
pub fn clock_rect(text_w: i32, screen_w: i32, dir: Direction) -> Rect {
    layout::mirror(
        Rect {
            x: EDGE_GAP,
            y: 0,
            w: text_w,
            h: layout::STATUS_BAR,
        },
        screen_w,
        dir,
    )
}

/// The gesture handle: a short bar centred in the gesture area.
pub fn handle_rect(screen_w: i32, screen_h: i32) -> Rect {
    let w = (screen_w / 3).min(120);
    let h = 4;
    Rect {
        x: (screen_w - w) / 2,
        y: screen_h - layout::GESTURE_AREA + (layout::GESTURE_AREA - h) / 2,
        w,
        h,
    }
}

/// Clock text in the given digits, 24-hour.
pub fn clock_text(hour: u32, minute: u32, digits: Digits) -> String {
    convert_digits(&format!("{hour:02}:{minute:02}"), digits)
}

/// State for drawing the bars.
pub struct Bars {
    lang: Lang,
    fonts: Fonts,
    bar: SolidColorBuffer,
    handle: SolidColorBuffer,
    clock: Option<(String, MemoryRenderBuffer, i32)>,
}

impl Bars {
    /// Load fonts and read the language from the environment.
    pub fn new() -> Self {
        let lang = Lang::from_env();
        tracing::info!(?lang, "bars language");
        Bars {
            lang,
            fonts: Fonts::load_system(),
            bar: SolidColorBuffer::default(),
            handle: SolidColorBuffer::default(),
            clock: None,
        }
    }

    /// The language the bars (and gestures) follow.
    pub fn lang(&self) -> Lang {
        self.lang
    }

    fn update_clock(&mut self) {
        // Local time from the system time zone (/etc/localtime).
        let now = jiff::Zoned::now();
        let text = clock_text(now.hour() as u32, now.minute() as u32, self.lang.digits);
        if self.clock.as_ref().is_some_and(|(t, _, _)| *t == text) || self.fonts.is_empty() {
            return;
        }
        let cov = self
            .fonts
            .draw(&text, CLOCK_PX, layout::STATUS_BAR as usize);
        if cov.w == 0 {
            self.clock = None;
            return;
        }
        let w = cov.w as i32;
        let pixels = cov.to_argb(TEXT_RGB);
        let buf = MemoryRenderBuffer::from_slice(
            &pixels,
            Fourcc::Argb8888,
            (w, cov.h as i32),
            1,
            Transform::Normal,
            None,
        );
        self.clock = Some((text, buf, w));
    }

    /// Render elements for a screen of the given size (logical = physical
    /// pixels for now), front to back.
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
        self.update_clock();
        let mut out = Vec::new();

        if let Some((_, buf, w)) = &self.clock {
            let r = clock_rect(*w, screen_w, self.lang.dir);
            match MemoryRenderBufferRenderElement::from_buffer(
                renderer,
                (r.x as f64, r.y as f64),
                buf,
                None,
                None,
                None,
                Kind::Unspecified,
            ) {
                Ok(e) => out.push(BarElement::Text(e)),
                Err(e) => tracing::warn!("could not draw the clock: {e:?}"),
            }
        }

        self.bar.update((screen_w, layout::STATUS_BAR), BAR_COLOR);
        out.push(BarElement::Solid(SolidColorRenderElement::from_buffer(
            &self.bar,
            (0, 0),
            1.0,
            1.0,
            Kind::Unspecified,
        )));

        let h = handle_rect(screen_w, screen_h);
        self.handle.update((h.w, h.h), HANDLE_COLOR);
        out.push(BarElement::Solid(SolidColorRenderElement::from_buffer(
            &self.handle,
            (h.x, h.y),
            1.0,
            1.0,
            Kind::Unspecified,
        )));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_tags() {
        assert_eq!(
            Lang::from_tag("ar_KW.UTF-8"),
            Lang {
                dir: Direction::Rtl,
                digits: Digits::ArabicIndic
            }
        );
        assert_eq!(
            Lang::from_tag("en_US.UTF-8"),
            Lang {
                dir: Direction::Ltr,
                digits: Digits::Western
            }
        );
        assert_eq!(Lang::from_tag("C").dir, Direction::Ltr);
    }

    #[test]
    fn clock_moves_to_the_right_in_arabic() {
        let ltr = clock_rect(50, 400, Direction::Ltr);
        let rtl = clock_rect(50, 400, Direction::Rtl);
        assert_eq!(ltr.x, EDGE_GAP);
        assert_eq!(rtl.x, 400 - EDGE_GAP - 50);
    }

    #[test]
    fn clock_text_digits() {
        assert_eq!(clock_text(9, 5, Digits::Western), "09:05");
        assert_eq!(clock_text(21, 30, Digits::ArabicIndic), "٢١:٣٠");
    }

    #[test]
    fn handle_is_centred_in_gesture_area() {
        let h = handle_rect(360, 720);
        assert_eq!(h.x * 2 + h.w, 360);
        assert!(h.y >= 720 - layout::GESTURE_AREA && h.y + h.h <= 720);
    }
}
