//! Tiny text drawing for the shell's own bars (clock and so on).
//!
//! Short strings only (no line breaking). `draw` places characters one by
//! one (enough for times and digits); `draw_shaped` runs the text through a
//! shaping engine (harfrust, from the HarfBuzz project) so Arabic letters join and run right to left.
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
        // Lay out the glyphs on one baseline.
        let mut x = 0.0f32;
        let mut glyphs = Vec::new();
        let mut ascent = 0.0f32;
        let mut descent = 0.0f32;
        for c in text.chars() {
            let Some(font) = self.font_for(c) else {
                continue;
            };
            let scale = em_scale(font, px);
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

/// One shaped glyph, in pixels: which font, glyph, offsets and advance.
struct Placed {
    font: usize,
    glyph: ab_glyph::GlyphId,
    x_off: f32,
    y_off: f32,
    advance: f32,
}

impl Fonts {
    /// Draw a label with proper shaping: Arabic letters joined, and mixed
    /// Arabic and Latin text ("IBus تفضيلات") put in the right visual order
    /// by the Unicode bidirectional algorithm. Each same-direction run uses
    /// the first font that has all its characters; when no font has them,
    /// falls back to `draw`.
    pub fn draw_shaped(&self, text: &str, px: f32, height: usize) -> Coverage {
        self.draw_label(text, px, height, None)
    }

    /// Like `draw_shaped`, with the paragraph direction given by the user's
    /// language (`Some(true)` for Arabic) instead of guessed from the first
    /// letter: in an Arabic interface "IBus تفضيلات" reads with IBus on the right.
    pub fn draw_label(
        &self,
        text: &str,
        px: f32,
        height: usize,
        base_rtl: Option<bool>,
    ) -> Coverage {
        let mut placed = Vec::new();
        for (run, rtl) in visual_runs(text, base_rtl) {
            match self.shape_run(run, rtl, px) {
                Some(glyphs) => placed.extend(glyphs),
                None => return self.draw(text, px, height),
            }
        }
        if placed.is_empty() {
            return self.draw(text, px, height);
        }
        // One baseline for the whole label, from the tallest font used.
        let (mut ascent, mut descent) = (0.0f32, 0.0f32);
        for p in &placed {
            let sf = self.fonts[p.font].as_scaled(em_scale(&self.fonts[p.font], px));
            ascent = ascent.max(sf.ascent());
            descent = descent.min(sf.descent());
        }
        let total: f32 = placed.iter().map(|p| p.advance).sum();
        let w = total.ceil().max(0.0) as usize;
        let mut data = vec![0u8; w * height];
        let baseline = ((height as f32 - (ascent - descent)) / 2.0 + ascent).round();
        let mut x = 0.0f32;
        for p in &placed {
            let font = &self.fonts[p.font];
            let scale = em_scale(font, px);
            let g = p
                .glyph
                .with_scale_and_position(scale, point(x + p.x_off, baseline - p.y_off));
            if let Some(outline) = font.outline_glyph(g) {
                let b = outline.px_bounds();
                outline.draw(|ox, oy, cov| {
                    let px_x = b.min.x as i32 + ox as i32;
                    let px_y = b.min.y as i32 + oy as i32;
                    if px_x >= 0 && px_y >= 0 && (px_x as usize) < w && (px_y as usize) < height {
                        let i = px_y as usize * w + px_x as usize;
                        let v = (cov.clamp(0.0, 1.0) * 255.0).round() as u8;
                        data[i] = data[i].max(v);
                    }
                });
            }
            x += p.advance;
        }
        Coverage { w, h: height, data }
    }

    /// Shape one same-direction run; glyphs come back in visual (left to
    /// right) order. None when no font has every character of the run.
    fn shape_run(&self, run: &str, rtl: bool, px: f32) -> Option<Vec<Placed>> {
        let index = self.fonts.iter().position(|f| {
            run.chars()
                .filter(|c| !c.is_whitespace())
                .all(|c| f.glyph_id(c).0 != 0)
        })?;
        let font = &self.fonts[index];
        let face = harfrust::FontRef::from_index(font.as_slice(), 0).ok()?;
        let data = harfrust::ShaperData::new(&face);
        let shaper = data.shaper(&face).build();
        let mut buf = harfrust::UnicodeBuffer::new();
        buf.push_str(run);
        buf.guess_segment_properties();
        buf.set_direction(if rtl {
            harfrust::Direction::RightToLeft
        } else {
            harfrust::Direction::LeftToRight
        });
        let shaped = shaper.shape(buf, &[]);
        let k = font.as_scaled(em_scale(font, px)).h_scale_factor();
        Some(
            shaped
                .glyph_infos()
                .iter()
                .zip(shaped.glyph_positions())
                .map(|(info, pos)| Placed {
                    font: index,
                    glyph: ab_glyph::GlyphId(info.glyph_id as u16),
                    x_off: pos.x_offset as f32 * k,
                    y_off: pos.y_offset as f32 * k,
                    advance: pos.x_advance as f32 * k,
                })
                .collect(),
        )
    }
}

/// Split a one-line label into runs of one direction, in visual order
/// (left to right on screen), with whether each run is right to left.
fn visual_runs(text: &str, base_rtl: Option<bool>) -> Vec<(&str, bool)> {
    let base = base_rtl.map(|rtl| {
        if rtl {
            unicode_bidi::Level::rtl()
        } else {
            unicode_bidi::Level::ltr()
        }
    });
    let bidi = unicode_bidi::BidiInfo::new(text, base);
    let Some(para) = bidi.paragraphs.first() else {
        return Vec::new();
    };
    let (levels, runs) = bidi.visual_runs(para, para.range.clone());
    runs.into_iter()
        .filter(|r| !r.is_empty())
        .map(|r| (&text[r.clone()], levels[r.start].is_rtl()))
        .collect()
}

/// Noto Sans' line height (ascent + descent) per em.
const LATIN_LINE_PER_EM: f32 = 1.362;

/// The scale that gives every font the same letter size: `px` is the line
/// height Noto Sans would have. Scaling each font by its own line height made
/// Arabic letters small, because Arabic fonts keep tall lines for stacked marks.
fn em_scale(font: &FontVec, px: f32) -> PxScale {
    // pt_to_px_scale assumes 96 dpi: one pt is 4/3 px per em.
    font.pt_to_px_scale(px / LATIN_LINE_PER_EM * 0.75)
        .unwrap_or(PxScale::from(px))
}

impl Coverage {
    /// Keep at most `max_w` pixels of width, cut evenly from both sides.
    pub fn crop_width(self, max_w: usize) -> Coverage {
        if self.w <= max_w {
            return self;
        }
        let start = (self.w - max_w) / 2;
        let mut data = Vec::with_capacity(max_w * self.h);
        for row in self.data.chunks(self.w) {
            data.extend_from_slice(&row[start..start + max_w]);
        }
        Coverage {
            w: max_w,
            h: self.h,
            data,
        }
    }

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
    fn shapes_arabic_labels() {
        let Some(fonts) = fonts_or_skip() else { return };
        let joined = fonts.draw_shaped("مرحبا", 18.0, 24);
        assert!(joined.w > 10 && joined.data.iter().any(|&v| v > 200));
        let latin = fonts.draw_shaped("Files", 18.0, 24);
        assert!(latin.w > 10);
    }

    #[test]
    fn mixed_direction_runs_in_visual_order() {
        // Latin first in an Arabic label: the paragraph is left to right
        // (first strong letter), so "IBus" comes first and the Arabic run is
        // marked right to left.
        let runs = visual_runs("IBus تفضيلات", None);
        assert_eq!(runs.len(), 2, "{runs:?}");
        assert!(!runs[0].1 && runs[0].0.starts_with("IBus"));
        assert!(runs[1].1 && runs[1].0.contains("تفضيلات"));
        // Arabic first: right-to-left paragraph, so the Latin word is on the left.
        let runs = visual_runs("تفضيلات IBus", None);
        assert!(
            runs.first().is_some_and(|r| !r.1 && r.0.contains("IBus")),
            "{runs:?}"
        );
        assert!(visual_runs("", None).is_empty());
        // Arabic interface: same label, IBus on the right (last on screen).
        let runs = visual_runs("IBus تفضيلات", Some(true));
        assert!(
            runs.last().is_some_and(|r| !r.1 && r.0.contains("IBus")),
            "{runs:?}"
        );
    }

    #[test]
    fn crop_keeps_the_middle() {
        let c = Coverage {
            w: 4,
            h: 2,
            data: vec![1, 2, 3, 4, 5, 6, 7, 8],
        };
        assert_eq!(
            c.crop_width(2),
            Coverage {
                w: 2,
                h: 2,
                data: vec![2, 3, 6, 7]
            }
        );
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
