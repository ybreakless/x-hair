//! Ten Call of Duty / Warzone professional crosshairs.

use super::*;
use crate::schema::{CrosshairCategory as C, GameTag as G, Rgba};

pub(super) fn presets() -> Vec<CrosshairSpec> {
    vec![
        p(
            "warzone-aydan",
            "Aydan",
            "Aydan",
            G::Warzone,
            C::Pro,
            &["white", "dot", "ring"],
            vec![
                dot_o(1.7, Rgba::WHITE, 0.7),
                ring(5.5, 0.7, Rgba::WHITE, 1, 0.0),
            ],
        ),
        p(
            "warzone-joewo",
            "JoeWo",
            "JoeWo",
            G::Warzone,
            C::Pro,
            &["cyan", "movement", "micro"],
            vec![lines(2.4, 1.0, 0.8, Rgba::CYAN)],
        ),
        p(
            "warzone-swagg",
            "Swagg",
            "Swagg",
            G::Warzone,
            C::Pro,
            &["green", "hipfire", "clean"],
            vec![lines(4.5, 1.2, 2.5, Rgba::GREEN)],
        ),
        p(
            "warzone-biffle",
            "Biffle",
            "Biffle",
            G::Warzone,
            C::Pro,
            &["white", "dot", "outline"],
            vec![dot_o(1.8, Rgba::WHITE, 1.0)],
        ),
        p(
            "warzone-huskerrs",
            "Huskerrs",
            "Huskerrs",
            G::Warzone,
            C::Pro,
            &["cyan", "long-range", "precision"],
            vec![
                lines_o(5.5, 1.0, 2.0, Rgba::CYAN, 0.6),
                dot(0.7, Rgba::CYAN),
            ],
        ),
        p(
            "warzone-scump",
            "Scump",
            "Scump",
            G::Warzone,
            C::Pro,
            &["red", "red-dot", "classic"],
            vec![dot_full(
                2.0,
                crate::schema::DotShape::Circle,
                Rgba::RED,
                0.8,
                Rgba::BLACK,
            )],
        ),
        p(
            "warzone-shotzzy",
            "Shotzzy",
            "Shotzzy",
            G::Warzone,
            C::Pro,
            &["lime", "smg", "tight"],
            vec![lines(2.2, 1.1, 0.7, Rgba::LIME), dot(0.7, Rgba::LIME)],
        ),
        p(
            "warzone-symfuhny",
            "Symfuhny",
            "Symfuhny",
            G::Warzone,
            C::Pro,
            &["white", "flick", "mini"],
            vec![lines(2.6, 1.0, 1.0, Rgba::WHITE)],
        ),
        p(
            "warzone-metaphor",
            "Metaphor",
            "Metaphor",
            G::Warzone,
            C::Pro,
            &["yellow", "outline", "precision"],
            vec![
                lines_o(3.4, 1.1, 1.5, Rgba::YELLOW, 0.8),
                dot(0.8, Rgba::YELLOW),
            ],
        ),
        p(
            "warzone-teepee",
            "TeePee",
            "TeePee",
            G::Warzone,
            C::Pro,
            &["green", "balanced", "tactical"],
            vec![lines(4.0, 1.1, 2.0, Rgba::GREEN), dot(0.8, Rgba::GREEN)],
        ),
    ]
}
