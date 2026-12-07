//! App icons for the home screen: find an app's icon in the installed icon
//! themes and turn it into a square of pixels.
//!
//! Follows the freedesktop icon theme layout (hicolor, Adwaita) closely
//! enough for app icons: fixed-size PNGs and scalable SVGs. Symbolic
//! (single-colour) icons are skipped; they look wrong on a coloured screen.

use std::path::{Path, PathBuf};

use resvg::tiny_skia::{FilterQuality, Pixmap, PixmapPaint, Transform};

const THEMES: &[&str] = &["hicolor", "Adwaita", "breeze"];
const SIZES: &[&str] = &["128x128", "96x96", "64x64", "256x256", "48x48", "512x512"];

/// Where to look for the icon called `name` under `root` (normally `/`).
/// An absolute path is used as is.
pub fn find_icon(root: &Path, name: &str) -> Option<PathBuf> {
    if name.is_empty() || name.ends_with("-symbolic") {
        return None;
    }
    if name.starts_with('/') {
        let p = root.join(name.trim_start_matches('/'));
        return p.is_file().then_some(p);
    }
    let icons = root.join("usr/share/icons");
    for theme in THEMES {
        let t = icons.join(theme);
        let scalable = t.join("scalable/apps").join(format!("{name}.svg"));
        if scalable.is_file() {
            return Some(scalable);
        }
        for size in SIZES {
            let p = t.join(size).join("apps").join(format!("{name}.png"));
            if p.is_file() {
                return Some(p);
            }
        }
    }
    let pixmaps = root.join("usr/share/pixmaps");
    ["svg", "png"]
        .iter()
        .map(|ext| pixmaps.join(format!("{name}.{ext}")))
        .find(|p| p.is_file())
}

/// Load an icon file (SVG or PNG) as `size`×`size` pixels in ARGB8888
/// (bytes B, G, R, A, premultiplied), ready for the renderer.
pub fn load_icon(path: &Path, size: u32) -> Option<Vec<u8>> {
    let data = std::fs::read(path).ok()?;
    let pixmap = if path.extension().is_some_and(|e| e == "svg") {
        render_svg(&data, size)?
    } else {
        scale_png(&data, size)?
    };
    Some(rgba_to_argb(pixmap.data()))
}

fn render_svg(data: &[u8], size: u32) -> Option<Pixmap> {
    let tree = resvg::usvg::Tree::from_data(data, &resvg::usvg::Options::default()).ok()?;
    let mut pixmap = Pixmap::new(size, size)?;
    let s = tree.size();
    let scale = (size as f32 / s.width()).min(size as f32 / s.height());
    resvg::render(
        &tree,
        Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    Some(pixmap)
}

fn scale_png(data: &[u8], size: u32) -> Option<Pixmap> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(data));
    decoder.set_transformations(
        png::Transformations::normalize_to_color8() | png::Transformations::ALPHA,
    );
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    let (w, h) = (info.width, info.height);
    let rgba: Vec<u8> = match info.color_type {
        png::ColorType::Rgba => buf[..(w * h * 4) as usize].to_vec(),
        png::ColorType::GrayscaleAlpha => buf[..(w * h * 2) as usize]
            .chunks(2)
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        _ => return None,
    };
    // tiny-skia wants premultiplied alpha.
    let premul: Vec<u8> = rgba
        .chunks(4)
        .flat_map(|p| {
            let a = u16::from(p[3]);
            let m = |c: u8| ((u16::from(c) * a + 127) / 255) as u8;
            [m(p[0]), m(p[1]), m(p[2]), p[3]]
        })
        .collect();
    let src = Pixmap::from_vec(premul, resvg::tiny_skia::IntSize::from_wh(w, h)?)?;
    let mut out = Pixmap::new(size, size)?;
    let scale = (size as f32 / w as f32).min(size as f32 / h as f32);
    let paint = PixmapPaint {
        quality: FilterQuality::Bicubic,
        ..PixmapPaint::default()
    };
    out.draw_pixmap(
        0,
        0,
        src.as_ref(),
        &paint,
        Transform::from_scale(scale, scale),
        None,
    );
    Some(out)
}

/// Premultiplied RGBA (tiny-skia) to premultiplied ARGB8888 bytes (B, G, R, A).
pub fn rgba_to_argb(rgba: &[u8]) -> Vec<u8> {
    rgba.chunks(4)
        .flat_map(|p| [p[2], p[1], p[0], p[3]])
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><rect width="16" height="16" fill="#ff0000"/></svg>"##;

    fn theme_dir() -> tempfile::TempDir {
        let d = tempfile::tempdir().expect("tempdir");
        let apps = d.path().join("usr/share/icons/hicolor/scalable/apps");
        std::fs::create_dir_all(&apps).expect("mkdir");
        std::fs::write(apps.join("demo.svg"), SVG).expect("write");
        d
    }

    #[test]
    fn finds_and_renders_an_svg_icon() {
        let d = theme_dir();
        let p = find_icon(d.path(), "demo").expect("found");
        let px = load_icon(&p, 8).expect("rendered");
        assert_eq!(px.len(), 8 * 8 * 4);
        // Red, fully opaque, in B,G,R,A order.
        assert_eq!(&px[0..4], &[0, 0, 255, 255]);
    }

    #[test]
    fn missing_and_symbolic_icons_are_skipped() {
        let d = theme_dir();
        assert_eq!(find_icon(d.path(), "nope"), None);
        assert_eq!(find_icon(d.path(), "demo-symbolic"), None);
        assert_eq!(find_icon(d.path(), ""), None);
    }

    #[test]
    fn channel_order() {
        assert_eq!(rgba_to_argb(&[1, 2, 3, 4]), vec![3, 2, 1, 4]);
    }
}
