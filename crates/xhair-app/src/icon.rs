//! Procedural X-Hair tray mark (no third-party image assets).

use xhair_core::{CrosshairCategory, CrosshairSpec, DotShape, GameTag, ReticleLayer, Rgba};
use xhair_render::{render, to_straight_rgba};

const SIZE: u32 = 32;

pub fn tray_icon() -> tray_icon::Icon {
    let spec = CrosshairSpec::new(
        "x-hair-icon",
        "X-Hair",
        "X-Hair",
        GameTag::Universal,
        CrosshairCategory::Community,
    )
    .with_canvas(SIZE)
    .with_layers(vec![
        ReticleLayer::diagonal_x(9.0, 2.4, 2.2, Rgba::CYAN, 0.0, Rgba::BLACK),
        ReticleLayer::center_dot(1.5, DotShape::Circle, Rgba::WHITE, 0.0, Rgba::BLACK),
    ]);
    let pixmap = render(&spec);
    let rgba = to_straight_rgba(&pixmap);
    tray_icon::Icon::from_rgba(rgba, SIZE, SIZE).unwrap_or_else(|_| {
        let transparent = vec![0u8; (SIZE * SIZE * 4) as usize];
        tray_icon::Icon::from_rgba(transparent, SIZE, SIZE).expect("transparent icon")
    })
}
