//! PNG and SVG exporters.

use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use thiserror::Error;
use xhair_core::{BracketStyle, CrosshairSpec, DotShape, ReticleLayer, Rgba, TShape};

use crate::raster;

#[derive(Debug, Error)]
pub enum ExportError {
    #[error("png encoding failed: {0}")]
    Png(String),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

/// Encode the rendered crosshair as PNG bytes.
pub fn png_bytes(spec: &CrosshairSpec) -> Result<Vec<u8>, ExportError> {
    raster::render(spec)
        .encode_png()
        .map_err(|error| ExportError::Png(error.to_string()))
}

/// Render and write a PNG file.
pub fn export_png(spec: &CrosshairSpec, path: impl AsRef<Path>) -> Result<(), ExportError> {
    raster::render(spec)
        .save_png(path)
        .map_err(|error| ExportError::Png(error.to_string()))
}

/// Write an SVG representation of the crosshair.
pub fn export_svg(spec: &CrosshairSpec, path: impl AsRef<Path>) -> Result<(), ExportError> {
    fs::write(path, to_svg(spec))?;
    Ok(())
}

fn hex(color: Rgba) -> String {
    format!("#{:02x}{:02x}{:02x}", color.r, color.g, color.b)
}

fn opacity_attr(color: Rgba) -> String {
    if color.a == 255 {
        String::new()
    } else {
        format!(" opacity=\"{:.3}\"", color.a as f32 / 255.0)
    }
}

fn stroke_attrs(color: Rgba, width: f32, cap: &str) -> String {
    format!(
        "stroke=\"{}\" stroke-width=\"{width:.2}\" stroke-linecap=\"{cap}\"{}",
        hex(color),
        opacity_attr(color)
    )
}

/// Generate a standalone SVG document for the crosshair.
pub fn to_svg(spec: &CrosshairSpec) -> String {
    let size = spec.canvas_size.clamp(16, 256);
    let center = size as f32 / 2.0;
    let mut svg = String::new();
    let _ = writeln!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{size}\" height=\"{size}\" viewBox=\"0 0 {size} {size}\" fill=\"none\">"
    );
    let _ = writeln!(svg, "<g opacity=\"{:.3}\">", spec.global_opacity);
    for layer in &spec.layers {
        render_layer(&mut svg, layer, center);
    }
    let _ = writeln!(svg, "</g>");
    let _ = writeln!(svg, "</svg>");
    svg
}

fn render_layer(svg: &mut String, layer: &ReticleLayer, center: f32) {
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
            let cap = if *rounded_caps { "round" } else { "butt" };
            let mut segments = Vec::new();
            for base in [0.0_f32, 90.0, 180.0, 270.0] {
                if matches!(t_shape, TShape::Always) && (base - 270.0).abs() < f32::EPSILON {
                    continue;
                }
                let angle = (base + rotation_deg).to_radians();
                let (sin, cos) = angle.sin_cos();
                segments.push((
                    center + cos * gap,
                    center + sin * gap,
                    center + cos * (gap + length),
                    center + sin * (gap + length),
                ));
            }
            write_segments(
                svg,
                &segments,
                *color,
                *thickness,
                *outline_thickness,
                *outline_color,
                cap,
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
                write_dot(
                    svg,
                    center,
                    radius + outline_thickness,
                    *shape,
                    *outline_color,
                );
            }
            write_dot(svg, center, *radius, *shape, *color);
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
            let count = (*segments).max(1);
            let step = 360.0 / count as f32;
            let gap = (*arc_gap_deg).clamp(0.0, step - 0.5);
            let mut points: Vec<(f32, f32)> = Vec::new();
            for index in 0..count {
                let start = index as f32 * step + gap / 2.0 + rotation_deg;
                let end = (index + 1) as f32 * step - gap / 2.0 + rotation_deg;
                let steps = (((end - start) / 4.0).ceil() as usize).max(2);
                for sample in 0..=steps {
                    let t = sample as f32 / steps as f32;
                    let angle = (start + (end - start) * t).to_radians();
                    points.push((center + radius * angle.cos(), center + radius * angle.sin()));
                }
            }
            let polyline: Vec<String> = points
                .iter()
                .map(|(x, y)| format!("{x:.2},{y:.2}"))
                .collect();
            if *outline_thickness > 0.0 {
                let _ = writeln!(
                    svg,
                    "<polyline points=\"{}\" fill=\"none\" {}/>",
                    polyline.join(" "),
                    stroke_attrs(*outline_color, thickness + outline_thickness * 2.0, "round")
                );
            }
            let _ = writeln!(
                svg,
                "<polyline points=\"{}\" fill=\"none\" {}/>",
                polyline.join(" "),
                stroke_attrs(*color, *thickness, "round")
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
            let mut lines: Vec<(f32, f32, f32, f32)> = Vec::new();
            match style {
                BracketStyle::SquareCorner => {
                    for (sx, sy) in [(-1.0_f32, -1.0_f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                        let x = center + sx * distance;
                        let y = center + sy * distance;
                        lines.push((x, y, x - sx * arm_length, y));
                        lines.push((x, y, x, y - sy * arm_length));
                    }
                }
                BracketStyle::AngledChevron => {
                    let inner = arm_length * 0.707;
                    for (sx, sy) in [(-1.0_f32, 0.0_f32), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)] {
                        let x = center + sx * distance;
                        let y = center + sy * distance;
                        if sx != 0.0 {
                            lines.push((x, y, x - sx * inner, y - inner));
                            lines.push((x, y, x - sx * inner, y + inner));
                        } else {
                            lines.push((x, y, x - inner, y - sy * inner));
                            lines.push((x, y, x + inner, y - sy * inner));
                        }
                    }
                }
                BracketStyle::RangefinderTicks => {
                    for (dx, dy) in [(0.0_f32, -1.0_f32), (0.0, 1.0), (-1.0, 0.0), (1.0, 0.0)] {
                        let x = center + dx * distance;
                        let y = center + dy * distance;
                        lines.push((x, y, x + dx * arm_length, y + dy * arm_length));
                    }
                }
            }
            write_segments(
                svg,
                &lines,
                *color,
                *thickness,
                *outline_thickness,
                *outline_color,
                "round",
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
            let mut lines = Vec::new();
            for base in [45.0_f32, 135.0, 225.0, 315.0] {
                let angle = base.to_radians();
                let (sin, cos) = angle.sin_cos();
                lines.push((
                    center + cos * gap,
                    center + sin * gap,
                    center + cos * (gap + length),
                    center + sin * (gap + length),
                ));
            }
            write_segments(
                svg,
                &lines,
                *color,
                *thickness,
                *outline_thickness,
                *outline_color,
                "round",
            );
        }
        ReticleLayer::CustomImage {
            base64_png_or_svg,
            scale,
            tint_color,
        } => {
            let mime = if base64_png_or_svg.contains("<svg") || base64_png_or_svg.contains("PHN2Zw")
            {
                "image/svg+xml"
            } else {
                "image/png"
            };
            let side = (center * scale.clamp(0.05, 8.0)).clamp(4.0, center * 2.0);
            let tint = tint_color
                .map(|c| format!(" style=\"color:{}\"", hex(c)))
                .unwrap_or_default();
            let _ = writeln!(
                svg,
                "<image x=\"{:.2}\" y=\"{:.2}\" width=\"{side:.2}\" height=\"{side:.2}\" href=\"data:{mime};base64,{base64_png_or_svg}\"{tint}/>",
                center - side / 2.0,
                center - side / 2.0
            );
        }
    }
}

fn write_segments(
    svg: &mut String,
    segments: &[(f32, f32, f32, f32)],
    color: Rgba,
    width: f32,
    outline_width: f32,
    outline_color: Rgba,
    cap: &str,
) {
    if outline_width > 0.0 {
        for &(x0, y0, x1, y1) in segments {
            let _ = writeln!(
                svg,
                "<line x1=\"{x0:.2}\" y1=\"{y0:.2}\" x2=\"{x1:.2}\" y2=\"{y1:.2}\" {}/>",
                stroke_attrs(outline_color, width + outline_width * 2.0, cap)
            );
        }
    }
    for &(x0, y0, x1, y1) in segments {
        let _ = writeln!(
            svg,
            "<line x1=\"{x0:.2}\" y1=\"{y0:.2}\" x2=\"{x1:.2}\" y2=\"{y1:.2}\" {}/>",
            stroke_attrs(color, width, cap)
        );
    }
}

fn write_dot(svg: &mut String, center: f32, radius: f32, shape: DotShape, color: Rgba) {
    if radius <= 0.0 {
        return;
    }
    match shape {
        DotShape::Circle => {
            let _ = writeln!(
                svg,
                "<circle cx=\"{center:.2}\" cy=\"{center:.2}\" r=\"{radius:.2}\" fill=\"{}\"{} />",
                hex(color),
                opacity_attr(color)
            );
        }
        DotShape::Square => {
            let _ = writeln!(
                svg,
                "<rect x=\"{:.2}\" y=\"{:.2}\" width=\"{:.2}\" height=\"{:.2}\" fill=\"{}\"{} />",
                center - radius,
                center - radius,
                radius * 2.0,
                radius * 2.0,
                hex(color),
                opacity_attr(color)
            );
        }
        DotShape::Diamond => {
            let points = format!(
                "{center:.2},{:.2} {:.2},{center:.2} {center:.2},{:.2} {:.2},{center:.2}",
                center - radius,
                center + radius,
                center + radius,
                center - radius
            );
            let _ = writeln!(
                svg,
                "<polygon points=\"{points}\" fill=\"{}\"{} />",
                hex(color),
                opacity_attr(color)
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use xhair_core::presets;

    #[test]
    fn png_export_has_png_signature() {
        let spec = presets::by_id("valorant-tenz").unwrap();
        let bytes = png_bytes(&spec).unwrap();
        assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
    }

    #[test]
    fn svg_export_is_well_formed_enough() {
        for spec in presets::all_presets() {
            let svg = to_svg(&spec);
            assert!(svg.starts_with("<svg"));
            assert!(svg.trim_end().ends_with("</svg>"));
        }
    }

    #[test]
    fn writes_files() {
        let spec = presets::by_id("universal-xhair-signature").unwrap();
        let dir = std::env::temp_dir().join(format!("xhair-export-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let png = dir.join("crosshair.png");
        let svg = dir.join("crosshair.svg");
        export_png(&spec, &png).unwrap();
        export_svg(&spec, &svg).unwrap();
        assert!(fs::metadata(&png).unwrap().len() > 100);
        assert!(fs::metadata(&svg).unwrap().len() > 100);
        let _ = fs::remove_dir_all(&dir);
    }
}
