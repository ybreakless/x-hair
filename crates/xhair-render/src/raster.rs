//! Software rasterizer: `CrosshairSpec` -> premultiplied RGBA [`Pixmap`].

use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD};
use base64::Engine as _;
use tiny_skia::{
    BlendMode, Color, FillRule, FilterQuality, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap,
    PixmapPaint, Rect, Stroke, Transform,
};
use xhair_core::{BracketStyle, CrosshairSpec, DotShape, ReticleLayer, Rgba, TShape};

/// Live state that modulates a crosshair without mutating its spec.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RenderContext {
    /// Fire button currently held (drives T-shape suppression and flash).
    pub on_fire: bool,
    /// Normalized bloom amount, 0.0 = static, 1.0 = maximum spread.
    pub bloom: f32,
    /// When set, main reticle colors are replaced (muzzle flash).
    pub flash: Option<Rgba>,
}

impl Default for RenderContext {
    fn default() -> Self {
        Self {
            on_fire: false,
            bloom: 0.0,
            flash: None,
        }
    }
}

/// Render a crosshair at rest.
pub fn render(spec: &CrosshairSpec) -> Pixmap {
    render_with(spec, RenderContext::default())
}

/// Render a crosshair with live modulation.
pub fn render_with(spec: &CrosshairSpec, ctx: RenderContext) -> Pixmap {
    let size = spec.canvas_size.clamp(16, 256);
    let mut canvas = Pixmap::new(size, size).expect("non-zero canvas");
    let center = size as f32 / 2.0;
    let opacity = spec.global_opacity.clamp(0.0, 1.0);
    let spread = ctx.bloom.clamp(0.0, 1.0) * 10.0;

    for layer in &spec.layers {
        draw_layer(&mut canvas, layer, center, opacity, &ctx, spread);
    }
    canvas
}

fn tinted(color: Rgba, ctx: &RenderContext) -> Rgba {
    ctx.flash.unwrap_or(color)
}

fn rgba(color: Rgba, opacity: f32) -> Color {
    let alpha = (color.a as f32 * opacity.clamp(0.0, 1.0)).round() as u8;
    Color::from_rgba8(color.r, color.g, color.b, alpha)
}

fn paint(color: Rgba, opacity: f32) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color(rgba(color, opacity));
    paint.anti_alias = true;
    paint
}

fn stroke(canvas: &mut Pixmap, path: &Path, color: Rgba, width: f32, cap: LineCap, opacity: f32) {
    if width <= 0.0 {
        return;
    }
    let stroke = Stroke {
        width,
        line_cap: cap,
        line_join: LineJoin::Round,
        ..Stroke::default()
    };
    let paint = paint(color, opacity);
    canvas.stroke_path(path, &paint, &stroke, Transform::identity(), None);
}

fn fill(canvas: &mut Pixmap, path: &Path, color: Rgba, opacity: f32) {
    let paint = paint(color, opacity);
    canvas.fill_path(path, &paint, FillRule::Winding, Transform::identity(), None);
}

type Seg = (f32, f32, f32, f32);

fn path_from_segments(segments: &[Seg]) -> Option<Path> {
    if segments.is_empty() {
        return None;
    }
    let mut builder = PathBuilder::new();
    for &(x0, y0, x1, y1) in segments {
        builder.move_to(x0, y0);
        builder.line_to(x1, y1);
    }
    builder.finish()
}

#[allow(clippy::too_many_arguments)]
fn draw_segments(
    canvas: &mut Pixmap,
    segments: &[Seg],
    main: Rgba,
    outline: Rgba,
    width: f32,
    outline_width: f32,
    cap: LineCap,
    opacity: f32,
) {
    if let Some(path) = path_from_segments(segments) {
        if outline_width > 0.0 {
            stroke(
                canvas,
                &path,
                outline,
                width + outline_width * 2.0,
                cap,
                opacity,
            );
        }
        stroke(canvas, &path, main, width, cap, opacity);
    }
}

fn draw_layer(
    canvas: &mut Pixmap,
    layer: &ReticleLayer,
    center: f32,
    opacity: f32,
    ctx: &RenderContext,
    spread: f32,
) {
    match layer {
        ReticleLayer::Lines {
            length,
            thickness,
            gap,
            rotation_deg,
            color,
            outline_thickness,
            outline_color,
            t_shape,
            rounded_caps,
        } => {
            let suppress_top = match t_shape {
                TShape::Never => false,
                TShape::Always => true,
                TShape::OnFire => ctx.on_fire,
            };
            let gap = gap + spread;
            let mut segments = Vec::with_capacity(4);
            for base in [0.0_f32, 90.0, 180.0, 270.0] {
                if suppress_top && (base - 270.0).abs() < f32::EPSILON {
                    continue;
                }
                let angle = (base + rotation_deg).to_radians();
                let (sin, cos) = angle.sin_cos();
                let start = gap;
                let end = gap + length;
                segments.push((
                    center + cos * start,
                    center + sin * start,
                    center + cos * end,
                    center + sin * end,
                ));
            }
            let cap = if *rounded_caps {
                LineCap::Round
            } else {
                LineCap::Butt
            };
            draw_segments(
                canvas,
                &segments,
                tinted(*color, ctx),
                *outline_color,
                *thickness,
                *outline_thickness,
                cap,
                opacity,
            );
        }
        ReticleLayer::CenterDot {
            radius,
            shape,
            color,
            outline_thickness,
            outline_color,
        } => {
            if *outline_thickness > 0.0 {
                if let Some(outer) = dot_path(center, center, radius + outline_thickness, *shape) {
                    fill(canvas, &outer, *outline_color, opacity);
                }
            }
            if let Some(inner) = dot_path(center, center, *radius, *shape) {
                fill(canvas, &inner, tinted(*color, ctx), opacity);
            }
        }
        ReticleLayer::CircleRing {
            radius,
            thickness,
            color,
            outline_thickness,
            outline_color,
            segments,
            arc_gap_deg,
            rotation_deg,
        } => {
            let segments = arc_segments(
                center,
                radius + spread,
                *segments,
                *arc_gap_deg,
                *rotation_deg,
            );
            draw_segments(
                canvas,
                &segments,
                tinted(*color, ctx),
                *outline_color,
                *thickness,
                *outline_thickness,
                LineCap::Round,
                opacity,
            );
        }
        ReticleLayer::Brackets {
            distance,
            arm_length,
            thickness,
            style,
            color,
            outline_thickness,
            outline_color,
        } => {
            let segments = bracket_segments(center, *distance + spread, *arm_length, *style);
            draw_segments(
                canvas,
                &segments,
                tinted(*color, ctx),
                *outline_color,
                *thickness,
                *outline_thickness,
                LineCap::Round,
                opacity,
            );
        }
        ReticleLayer::DiagonalX {
            length,
            thickness,
            gap,
            color,
            outline_thickness,
            outline_color,
        } => {
            let gap = gap + spread;
            let mut segments = Vec::with_capacity(4);
            for base in [45.0_f32, 135.0, 225.0, 315.0] {
                let angle = base.to_radians();
                let (sin, cos) = angle.sin_cos();
                segments.push((
                    center + cos * gap,
                    center + sin * gap,
                    center + cos * (gap + length),
                    center + sin * (gap + length),
                ));
            }
            draw_segments(
                canvas,
                &segments,
                tinted(*color, ctx),
                *outline_color,
                *thickness,
                *outline_thickness,
                LineCap::Round,
                opacity,
            );
        }
        ReticleLayer::CustomImage {
            base64_png_or_svg,
            scale,
            tint_color,
        } => draw_custom_image(canvas, base64_png_or_svg, *scale, *tint_color, opacity),
    }
}

fn dot_path(cx: f32, cy: f32, radius: f32, shape: DotShape) -> Option<Path> {
    if radius <= 0.0 {
        return None;
    }
    match shape {
        DotShape::Circle => PathBuilder::from_circle(cx, cy, radius),
        DotShape::Square => {
            let rect = Rect::from_ltrb(cx - radius, cy - radius, cx + radius, cy + radius)?;
            Some(PathBuilder::from_rect(rect))
        }
        DotShape::Diamond => {
            let mut builder = PathBuilder::new();
            builder.move_to(cx, cy - radius);
            builder.line_to(cx + radius, cy);
            builder.line_to(cx, cy + radius);
            builder.line_to(cx - radius, cy);
            builder.close();
            builder.finish()
        }
    }
}

fn arc_segments(
    center: f32,
    radius: f32,
    count: u8,
    arc_gap_deg: f32,
    rotation_deg: f32,
) -> Vec<Seg> {
    let count = count.max(1);
    let step = 360.0 / count as f32;
    let gap = arc_gap_deg.clamp(0.0, step - 0.5);
    let mut segments = Vec::new();
    for index in 0..count {
        let start = index as f32 * step + gap / 2.0 + rotation_deg;
        let end = (index + 1) as f32 * step - gap / 2.0 + rotation_deg;
        let steps = (((end - start) / 3.0).ceil() as usize).max(2);
        let mut previous: Option<(f32, f32)> = None;
        for sample in 0..=steps {
            let t = sample as f32 / steps as f32;
            let angle = (start + (end - start) * t).to_radians();
            let point = (center + radius * angle.cos(), center + radius * angle.sin());
            if let Some(prev) = previous {
                segments.push((prev.0, prev.1, point.0, point.1));
            }
            previous = Some(point);
        }
    }
    segments
}

fn bracket_segments(center: f32, distance: f32, arm: f32, style: BracketStyle) -> Vec<Seg> {
    let mut segments = Vec::with_capacity(8);
    match style {
        BracketStyle::SquareCorner => {
            for (sx, sy) in [(-1.0_f32, -1.0_f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                let corner_x = center + sx * distance;
                let corner_y = center + sy * distance;
                segments.push((corner_x, corner_y, corner_x - sx * arm, corner_y));
                segments.push((corner_x, corner_y, corner_x, corner_y - sy * arm));
            }
        }
        BracketStyle::AngledChevron => {
            let inner = arm * 0.707;
            for (sx, sy) in [(-1.0_f32, 0.0_f32), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)] {
                let tip_x = center + sx * distance;
                let tip_y = center + sy * distance;
                if sx != 0.0 {
                    segments.push((tip_x, tip_y, tip_x - sx * inner, tip_y - inner));
                    segments.push((tip_x, tip_y, tip_x - sx * inner, tip_y + inner));
                } else {
                    segments.push((tip_x, tip_y, tip_x - inner, tip_y - sy * inner));
                    segments.push((tip_x, tip_y, tip_x + inner, tip_y - sy * inner));
                }
            }
        }
        BracketStyle::RangefinderTicks => {
            for (dx, dy) in [(0.0_f32, -1.0_f32), (0.0, 1.0), (-1.0, 0.0), (1.0, 0.0)] {
                let x0 = center + dx * distance;
                let y0 = center + dy * distance;
                segments.push((x0, y0, x0 + dx * arm, y0 + dy * arm));
            }
        }
    }
    segments
}

fn decode_image_data(text: &str) -> Option<Vec<u8>> {
    let trimmed = text.trim();
    URL_SAFE_NO_PAD
        .decode(trimmed)
        .or_else(|_| URL_SAFE.decode(trimmed))
        .or_else(|_| STANDARD.decode(trimmed))
        .or_else(|_| STANDARD_NO_PAD.decode(trimmed))
        .ok()
}

fn looks_like_svg(bytes: &[u8]) -> bool {
    let head = &bytes[..bytes.len().min(256)];
    let head = String::from_utf8_lossy(head);
    head.contains("<svg") || head.contains("<?xml")
}

fn draw_custom_image(
    canvas: &mut Pixmap,
    encoded: &str,
    scale: f32,
    tint: Option<Rgba>,
    opacity: f32,
) {
    let Some(bytes) = decode_image_data(encoded) else {
        return;
    };
    if looks_like_svg(&bytes) {
        draw_svg(canvas, &bytes, scale, tint, opacity);
    } else {
        draw_png(canvas, &bytes, scale, tint, opacity);
    }
}

fn premultiplied_pixel(r: u8, g: u8, b: u8, a: u8) -> [u8; 4] {
    if a == 0 {
        return [0, 0, 0, 0];
    }
    [
        ((r as u16 * a as u16 + 127) / 255) as u8,
        ((g as u16 * a as u16 + 127) / 255) as u8,
        ((b as u16 * a as u16 + 127) / 255) as u8,
        a,
    ]
}

fn draw_png(canvas: &mut Pixmap, bytes: &[u8], scale: f32, tint: Option<Rgba>, opacity: f32) {
    let Ok(decoded) = image::load_from_memory_with_format(bytes, image::ImageFormat::Png) else {
        return;
    };
    let rgba = decoded.to_rgba8();
    let (width, height) = rgba.dimensions();
    if width == 0 || height == 0 {
        return;
    }
    let scale = scale.clamp(0.05, 8.0);
    let target_w = ((width as f32 * scale).round() as u32).max(1);
    let target_h = ((height as f32 * scale).round() as u32).max(1);
    let scaled = scale_rgba(rgba.as_raw(), width, height, target_w, target_h);
    let mut data = Vec::with_capacity((target_w * target_h * 4) as usize);
    for pixel in scaled.as_chunks::<4>().0 {
        let a = (pixel[3] as f32 * opacity).round().clamp(0.0, 255.0) as u8;
        let (r, g, b) = match tint {
            Some(tint) => (tint.r, tint.g, tint.b),
            None => (pixel[0], pixel[1], pixel[2]),
        };
        data.extend_from_slice(&premultiplied_pixel(r, g, b, a));
    }
    let Some(size) = tiny_skia::IntSize::from_wh(target_w, target_h) else {
        return;
    };
    let Some(source) = Pixmap::from_vec(data, size) else {
        return;
    };
    blit_centered(canvas, &source);
}

fn draw_svg(canvas: &mut Pixmap, bytes: &[u8], scale: f32, tint: Option<Rgba>, opacity: f32) {
    let options = usvg::Options::default();
    let Ok(tree) = usvg::Tree::from_data(bytes, &options) else {
        return;
    };
    let scale = scale.clamp(0.05, 8.0);
    let size = tree.size();
    let target_w = (size.width() * scale).round().max(1.0) as u32;
    let target_h = (size.height() * scale).round().max(1.0) as u32;
    let Some(mut pixmap) = Pixmap::new(target_w, target_h) else {
        return;
    };
    {
        let mut target = pixmap.as_mut();
        resvg::render(&tree, Transform::from_scale(scale, scale), &mut target);
    }
    if tint.is_some() || opacity < 1.0 {
        let tint = tint.unwrap_or(Rgba::WHITE);
        let mut data = Vec::with_capacity((target_w * target_h * 4) as usize);
        for pixel in pixmap.pixels() {
            let alpha = (pixel.alpha() as f32 * opacity).round().clamp(0.0, 255.0) as u8;
            if tint == Rgba::WHITE && opacity < 1.0 {
                data.extend_from_slice(&[
                    ((pixel.red() as f32 * opacity).round()) as u8,
                    ((pixel.green() as f32 * opacity).round()) as u8,
                    ((pixel.blue() as f32 * opacity).round()) as u8,
                    alpha,
                ]);
            } else {
                data.extend_from_slice(&premultiplied_pixel(tint.r, tint.g, tint.b, alpha));
            }
        }
        if let Some(size) = tiny_skia::IntSize::from_wh(target_w, target_h) {
            if let Some(tinted) = Pixmap::from_vec(data, size) {
                blit_centered(canvas, &tinted);
                return;
            }
        }
    }
    blit_centered(canvas, &pixmap);
}

fn blit_centered(canvas: &mut Pixmap, source: &Pixmap) {
    let canvas_size = canvas.width() as i32;
    let x = (canvas_size - source.width() as i32) / 2;
    let y = (canvas_size - source.height() as i32) / 2;
    let paint = PixmapPaint {
        opacity: 1.0,
        blend_mode: BlendMode::SourceOver,
        quality: FilterQuality::Bilinear,
    };
    canvas.draw_pixmap(x, y, source.as_ref(), &paint, Transform::identity(), None);
}

fn scale_rgba(src: &[u8], sw: u32, sh: u32, dw: u32, dh: u32) -> Vec<u8> {
    if sw == dw && sh == dh {
        return src.to_vec();
    }
    let mut out = vec![0u8; (dw * dh * 4) as usize];
    let x_ratio = sw as f32 / dw as f32;
    let y_ratio = sh as f32 / dh as f32;
    for y in 0..dh {
        for x in 0..dw {
            let sx = ((x as f32 + 0.5) * x_ratio - 0.5).clamp(0.0, sw as f32 - 1.0);
            let sy = ((y as f32 + 0.5) * y_ratio - 0.5).clamp(0.0, sh as f32 - 1.0);
            let x0 = sx.floor() as u32;
            let y0 = sy.floor() as u32;
            let x1 = (x0 + 1).min(sw - 1);
            let y1 = (y0 + 1).min(sh - 1);
            let fx = sx - x0 as f32;
            let fy = sy - y0 as f32;
            let at = |px: u32, py: u32, channel: usize| -> f32 {
                src[((py * sw + px) * 4) as usize + channel] as f32
            };
            let index = ((y * dw + x) * 4) as usize;
            for channel in 0..4 {
                let top = at(x0, y0, channel) * (1.0 - fx) + at(x1, y0, channel) * fx;
                let bottom = at(x0, y1, channel) * (1.0 - fx) + at(x1, y1, channel) * fx;
                out[index + channel] = (top * (1.0 - fy) + bottom * fy).round() as u8;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use xhair_core::presets;

    #[test]
    fn every_preset_renders_something() {
        for spec in presets::all_presets() {
            let pixmap = render(&spec);
            assert_eq!(pixmap.width(), spec.canvas_size);
            assert_eq!(pixmap.height(), spec.canvas_size);
            assert!(
                pixmap.pixels().iter().any(|pixel| pixel.alpha() > 0),
                "{} rendered an empty pixmap",
                spec.id
            );
        }
    }

    #[test]
    fn renders_bloom_and_flash_without_panicking() {
        let spec = presets::by_id("fortnite-tactical-smg-ring").unwrap();
        let pixmap = render_with(
            &spec,
            RenderContext {
                on_fire: true,
                bloom: 1.0,
                flash: Some(Rgba::RED),
            },
        );
        assert!(pixmap.pixels().iter().any(|pixel| pixel.alpha() > 0));
    }

    #[test]
    fn empty_canvas_is_transparent() {
        let mut spec = presets::all_presets()[0].clone();
        spec.layers.clear();
        let pixmap = render(&spec);
        assert!(pixmap.pixels().iter().all(|pixel| pixel.alpha() == 0));
    }
}
