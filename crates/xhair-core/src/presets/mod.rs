//! The 100 built-in professional and tactical crosshairs.

mod apex;
mod cs2;
mod fortnite;
mod tactical_other;
mod valorant;
mod warzone;

use crate::schema::{
    BracketStyle, CrosshairCategory, CrosshairSpec, DotShape, GameTag, ReticleLayer, Rgba, TShape,
};

/// Every built-in preset, in stable library order.
pub fn all_presets() -> Vec<CrosshairSpec> {
    let mut presets = Vec::with_capacity(100);
    presets.extend(valorant::presets());
    presets.extend(cs2::presets());
    presets.extend(fortnite::presets());
    presets.extend(apex::presets());
    presets.extend(warzone::presets());
    presets.extend(tactical_other::presets());
    presets
}

/// Look up a built-in preset by its stable id.
pub fn by_id(id: &str) -> Option<CrosshairSpec> {
    all_presets().into_iter().find(|spec| spec.id == id)
}

/// All built-in presets for one game.
pub fn by_game(game: GameTag) -> Vec<CrosshairSpec> {
    all_presets()
        .into_iter()
        .filter(|spec| spec.game == game)
        .collect()
}

pub(crate) fn p(
    id: &str,
    name: &str,
    author: &str,
    game: GameTag,
    category: CrosshairCategory,
    tags: &[&str],
    layers: Vec<ReticleLayer>,
) -> CrosshairSpec {
    CrosshairSpec::new(id, name, author, game, category)
        .with_tags(tags)
        .with_layers(layers)
}

pub(crate) fn lines(length: f32, thickness: f32, gap: f32, color: Rgba) -> ReticleLayer {
    ReticleLayer::lines(
        length,
        thickness,
        gap,
        0.0,
        color,
        0.0,
        Rgba::BLACK,
        TShape::Never,
        false,
    )
}

pub(crate) fn lines_o(
    length: f32,
    thickness: f32,
    gap: f32,
    color: Rgba,
    outline: f32,
) -> ReticleLayer {
    ReticleLayer::lines(
        length,
        thickness,
        gap,
        0.0,
        color,
        outline,
        Rgba::BLACK,
        TShape::Never,
        false,
    )
}

pub(crate) fn lines_oo(
    length: f32,
    thickness: f32,
    gap: f32,
    color: Rgba,
    outline: f32,
    outline_color: Rgba,
) -> ReticleLayer {
    ReticleLayer::lines(
        length,
        thickness,
        gap,
        0.0,
        color,
        outline,
        outline_color,
        TShape::Never,
        false,
    )
}

pub(crate) fn lines_round(length: f32, thickness: f32, gap: f32, color: Rgba) -> ReticleLayer {
    ReticleLayer::lines(
        length,
        thickness,
        gap,
        0.0,
        color,
        0.0,
        Rgba::BLACK,
        TShape::Never,
        true,
    )
}

pub(crate) fn lines_t(
    length: f32,
    thickness: f32,
    gap: f32,
    color: Rgba,
    outline: f32,
    t_shape: TShape,
) -> ReticleLayer {
    ReticleLayer::lines(
        length,
        thickness,
        gap,
        0.0,
        color,
        outline,
        Rgba::BLACK,
        t_shape,
        false,
    )
}

pub(crate) fn dot(radius: f32, color: Rgba) -> ReticleLayer {
    ReticleLayer::center_dot(radius, DotShape::Circle, color, 0.0, Rgba::BLACK)
}

pub(crate) fn dot_o(radius: f32, color: Rgba, outline: f32) -> ReticleLayer {
    ReticleLayer::center_dot(radius, DotShape::Circle, color, outline, Rgba::BLACK)
}

pub(crate) fn dot_full(
    radius: f32,
    shape: DotShape,
    color: Rgba,
    outline: f32,
    outline_color: Rgba,
) -> ReticleLayer {
    ReticleLayer::center_dot(radius, shape, color, outline, outline_color)
}

pub(crate) fn ring(
    radius: f32,
    thickness: f32,
    color: Rgba,
    segments: u8,
    arc_gap: f32,
) -> ReticleLayer {
    ReticleLayer::circle_ring(
        radius,
        thickness,
        color,
        0.0,
        Rgba::BLACK,
        segments,
        arc_gap,
        0.0,
    )
}

pub(crate) fn ring_o(
    radius: f32,
    thickness: f32,
    color: Rgba,
    outline: f32,
    segments: u8,
    arc_gap: f32,
) -> ReticleLayer {
    ReticleLayer::circle_ring(
        radius,
        thickness,
        color,
        outline,
        Rgba::BLACK,
        segments,
        arc_gap,
        0.0,
    )
}

pub(crate) fn brackets(
    distance: f32,
    arm: f32,
    thickness: f32,
    style: BracketStyle,
    color: Rgba,
) -> ReticleLayer {
    ReticleLayer::brackets(distance, arm, thickness, style, color, 0.0, Rgba::BLACK)
}

pub(crate) fn brackets_o(
    distance: f32,
    arm: f32,
    thickness: f32,
    style: BracketStyle,
    color: Rgba,
    outline: f32,
) -> ReticleLayer {
    ReticleLayer::brackets(distance, arm, thickness, style, color, outline, Rgba::BLACK)
}

pub(crate) fn x_o(
    length: f32,
    thickness: f32,
    gap: f32,
    color: Rgba,
    outline: f32,
) -> ReticleLayer {
    ReticleLayer::diagonal_x(length, thickness, gap, color, outline, Rgba::BLACK)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn exactly_one_hundred_presets() {
        assert_eq!(all_presets().len(), 100);
    }

    #[test]
    fn preset_ids_are_unique() {
        let presets = all_presets();
        let mut seen = HashSet::new();
        for spec in &presets {
            assert!(
                seen.insert(spec.id.clone()),
                "duplicate preset id: {}",
                spec.id
            );
        }
    }

    #[test]
    fn every_game_roster_is_complete() {
        let counts = [
            (GameTag::Valorant, 20),
            (GameTag::Cs2, 20),
            (GameTag::Fortnite, 20),
            (GameTag::Apex, 15),
            (GameTag::Warzone, 10),
            (GameTag::R6Siege, 4),
            (GameTag::Overwatch2, 4),
            (GameTag::Universal, 7),
        ];
        for (game, expected) in counts {
            assert_eq!(
                by_game(game).len(),
                expected,
                "wrong roster size for {game:?}"
            );
        }
    }

    #[test]
    fn every_preset_has_layers() {
        for spec in all_presets() {
            assert!(!spec.layers.is_empty(), "{} has no layers", spec.id);
            assert!(
                (16..=256).contains(&spec.canvas_size),
                "{} has an invalid canvas",
                spec.id
            );
        }
    }
}
