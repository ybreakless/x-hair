//! Pure-Rust CPU rendering and export for X-Hair crosshairs.

pub mod export;
pub mod raster;

pub use export::{export_png, export_svg, png_bytes, to_svg, ExportError};
pub use raster::{render, render_with, RenderContext};

/// Convert a rendered pixmap into straight-alpha RGBA bytes.
///
/// Useful for UI toolkits and platform blitters that expect un-premultiplied
/// data. The returned buffer is `width * height * 4` bytes.
pub fn to_straight_rgba(pixmap: &tiny_skia::Pixmap) -> Vec<u8> {
    let mut out = Vec::with_capacity(pixmap.data().len());
    for pixel in pixmap.pixels() {
        let color = pixel.demultiply();
        out.extend_from_slice(&[color.red(), color.green(), color.blue(), color.alpha()]);
    }
    out
}

/// Convert a rendered pixmap into straight-alpha RGBA bytes, respecting
/// tiny-skia's premultiplied storage.
pub fn to_bgra_premultiplied(pixmap: &tiny_skia::Pixmap) -> Vec<u8> {
    let mut out = Vec::with_capacity(pixmap.data().len());
    for pixel in pixmap.pixels() {
        out.extend_from_slice(&[pixel.blue(), pixel.green(), pixel.red(), pixel.alpha()]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use xhair_core::presets;

    #[test]
    fn straight_rgba_is_full_sized() {
        let pixmap = render(&presets::all_presets()[0]);
        let bytes = to_straight_rgba(&pixmap);
        assert_eq!(bytes.len(), (pixmap.width() * pixmap.height() * 4) as usize);
    }

    #[test]
    fn bgra_conversion_is_full_sized() {
        let pixmap = render(&presets::all_presets()[0]);
        let bytes = to_bgra_premultiplied(&pixmap);
        assert_eq!(bytes.len(), (pixmap.width() * pixmap.height() * 4) as usize);
    }
}
