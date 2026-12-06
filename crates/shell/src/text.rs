//! Tiny text drawing for the shell's own bars (clock and so on).
//!
//! Short strings only (no line breaking, no Arabic letter joining yet), which
//! is enough for times and numbers in both Western and Arabic-Indic digits.
//! Real screens will be drawn by the QML toolkit; this keeps the compositor
//! able to show a clock without it.

use ab_glyph::{point, Font, FontVec, PxScale, ScaleFont};

/// Fonts tried in order; for each character the first font that has it wins.
const FONT_CANDIDATES: &[&str] = &[
    "/usr/share/fonts/noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/noto/NotoSansArabic-Regular.ttf",
    "/usr/share/fonts/noto/NotoNaskhArabic-Regular.ttf",
    "/usr/share/fonts/TTF/DejaVuSans.ttf",
    "/usr/share/fonts/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
];

/// A set of fonts with per-character fallback.
pub struct Fonts {
    fonts: Vec<FontVec>,
}

/// A drawn piece of text: 8-bit coverage (0 = empty, 255 = full) per pixel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Coverage {
    /// Width in pixels.
    pub w: usize,
    /// Height in pixels.
    pub h: usize,
    /// `w * h` values, row by row.
    pub data: Vec<u8>,
}

impl Fonts {
    /// Load every candidate font that exists on this system.
    pub fn load_system() -> Self {
        let fonts = FONT_CANDIDATES
            .iter()
            .filter_map(|p| std::fs::read(p).ok())
            .filter_map(|bytes| FontVec::try_from_vec(bytes).ok())
            .collect::<Vec<_>>();
        if fonts.is_empty() {
            tracing::warn!("no fonts found; the clock will not be shown");
        }
        Fonts { fonts }
    }

    /// True when no font could be loaded.
    pub fn is_empty(&self) -> bool {
        self.fonts.is_empty()
    }

    fn font_for(&self, c: char) -> Option<&FontVec> {
        self.fonts.iter().find(|f| f.glyph_id(c).0 != 0)
    }

    /// Draw `text` left to right at `px` pixels high into a buffer exactly
    /// `height` pixels tall, vertically centred. Characters no font has are
    /// skipped.
    pub fn draw(&self, text: &str, px: f32, height: usize) -> Coverage {
        let scale = PxScale::from(px);
        // Lay out the glyphs on one baseline.
        let mut x = 0.0f32;
        let mut glyphs = Vec::new();
        let mut ascent = 0.0f32;
        let mut descent = 0.0f32;
        for c in text.chars() {
            let Some(font) = self.font_for(c) else {
                continue;
            };
            let sf = font.as_scaled(scale);
            ascent = ascent.max(sf.ascent());
            descent = descent.min(sf.descent());
            let id = sf.glyph_id(c);
            glyphs.push((font, id.with_scale_and_position(scale, point(x, 0.0))));
            x += sf.h_advance(id);
        }
        let w = x.ceil().max(0.0) as usize;
        let mut data = vec![0u8; w * height];
        let text_h = ascent - descent;
        let baseline = ((height as f32 - text_h) / 2.0 + ascent).round();
        for (font, mut g) in glyphs {
            g.position.y = baseline;
            if let Some(outline) = font.outline_glyph(g) {
                let b = outline.px_bounds();
                outline.draw(|gx, gy, cov| {
                    let px_x = b.min.x as i32 + gx as i32;
                    let px_y = b.min.y as i32 + gy as i32;
                    if px_x >= 0 && px_y >= 0 && (px_x as usize) < w && (px_y as usize) < height {
                        let i = px_y as usize * w + px_x as usize;
                        let v = (cov.clamp(0.0, 1.0) * 255.0).round() as u8;
                        data[i] = data[i].max(v);
                    }
                });
            }
        }
        Coverage { w, h: height, data }
    }
}

impl Coverage {
    /// Convert to ARGB8888 pixels (bytes B, G, R, A in memory) in one colour,
    /// with premultiplied alpha as the renderer expects.
    pub fn to_argb(&self, rgb: [u8; 3]) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.data.len() * 4);
        for &a in &self.data {
            let pm = |c: u8| ((c as u16 * a as u16 + 127) / 255) as u8;
            out.extend_from_slice(&[pm(rgb[2]), pm(rgb[1]), pm(rgb[0]), a]);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fonts_or_skip() -> Option<Fonts> {
        let f = Fonts::load_system();
        if f.is_empty() {
            eprintln!("no system fonts; skipping");
            None
        } else {
            Some(f)
        }
    }

    #[test]
    fn draws_western_and_arabic_digits() {
        let Some(fonts) = fonts_or_skip() else { return };
        for s in ["12:34", "١٢:٣٤"] {
            let c = fonts.draw(s, 18.0, 32);
            assert_eq!(c.h, 32);
            assert!(c.w > 20, "{s} too narrow: {}", c.w);
            assert!(c.data.iter().any(|&v| v > 200), "{s} drew nothing");
        }
    }

    #[test]
    fn empty_text_is_empty() {
        let Some(fonts) = fonts_or_skip() else { return };
        let c = fonts.draw("", 18.0, 32);
        assert_eq!(c.w, 0);
        assert!(c.data.is_empty());
    }

    #[test]
    fn argb_is_premultiplied() {
        let c = Coverage {
            w: 2,
            h: 1,
            data: vec![0, 255],
        };
        assert_eq!(c.to_argb([255, 128, 0]), vec![0, 0, 0, 0, 0, 128, 255, 255]);
    }
}
