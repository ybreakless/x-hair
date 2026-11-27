//! Crosshair data model shared by the overlay, renderer, CLI and community tooling.

use serde::{Deserialize, Serialize};

/// 8-bit sRGB color with straight (non-premultiplied) alpha.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const TRANSPARENT: Rgba = Rgba::new(0, 0, 0, 0);
    pub const WHITE: Rgba = Rgba::rgb(255, 255, 255);
    pub const BLACK: Rgba = Rgba::rgb(0, 0, 0);
    pub const CYAN: Rgba = Rgba::rgb(0, 240, 255);
    pub const GREEN: Rgba = Rgba::rgb(0, 255, 0);
    pub const YELLOW: Rgba = Rgba::rgb(255, 230, 0);
    pub const RED: Rgba = Rgba::rgb(255, 48, 48);
    pub const ORANGE: Rgba = Rgba::rgb(255, 77, 0);
    pub const MAGENTA: Rgba = Rgba::rgb(255, 0, 255);
    pub const LIME: Rgba = Rgba::rgb(170, 255, 0);
    pub const BLUE: Rgba = Rgba::rgb(0, 170, 255);
    pub const PINK: Rgba = Rgba::rgb(255, 64, 180);

    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    pub const fn with_alpha(self, a: u8) -> Self {
        Self { a, ..self }
    }

    pub const fn to_array(self) -> [u8; 4] {
        [self.r, self.g, self.b, self.a]
    }
}

impl Default for Rgba {
    fn default() -> Self {
        Rgba::WHITE
    }
}

/// Game a crosshair was designed for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GameTag {
    Valorant,
    Cs2,
    Fortnite,
    Apex,
    Warzone,
    R6Siege,
    #[serde(rename = "overwatch-2")]
    Overwatch2,
    Universal,
}

impl GameTag {
    pub const ALL: [GameTag; 8] = [
        GameTag::Valorant,
        GameTag::Cs2,
        GameTag::Fortnite,
        GameTag::Apex,
        GameTag::Warzone,
        GameTag::R6Siege,
        GameTag::Overwatch2,
        GameTag::Universal,
    ];

    pub const fn slug(self) -> &'static str {
        match self {
            GameTag::Valorant => "valorant",
            GameTag::Cs2 => "cs2",
            GameTag::Fortnite => "fortnite",
            GameTag::Apex => "apex",
            GameTag::Warzone => "warzone",
            GameTag::R6Siege => "r6-siege",
            GameTag::Overwatch2 => "overwatch-2",
            GameTag::Universal => "universal",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            GameTag::Valorant => "Valorant",
            GameTag::Cs2 => "CS2",
            GameTag::Fortnite => "Fortnite",
            GameTag::Apex => "Apex Legends",
            GameTag::Warzone => "Warzone",
            GameTag::R6Siege => "R6 Siege",
            GameTag::Overwatch2 => "Overwatch 2",
            GameTag::Universal => "Universal",
        }
    }
}

/// Coarse classification used by the library filters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CrosshairCategory {
    Pro,
    TacticalShotgun,
    TacticalSniper,
    TacticalAr,
    TacticalSmg,
    Community,
}

impl CrosshairCategory {
    pub const ALL: [CrosshairCategory; 6] = [
        CrosshairCategory::Pro,
        CrosshairCategory::TacticalShotgun,
        CrosshairCategory::TacticalSniper,
        CrosshairCategory::TacticalAr,
        CrosshairCategory::TacticalSmg,
        CrosshairCategory::Community,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            CrosshairCategory::Pro => "Pro",
            CrosshairCategory::TacticalShotgun => "Tactical Shotgun",
            CrosshairCategory::TacticalSniper => "Tactical Sniper",
            CrosshairCategory::TacticalAr => "Tactical AR",
            CrosshairCategory::TacticalSmg => "Tactical SMG",
            CrosshairCategory::Community => "Community",
        }
    }
}

/// When the top arm of a cross is suppressed, producing a T-shaped reticle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TShape {
    #[default]
    Never,
    Always,
    OnFire,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DotShape {
    #[default]
    Circle,
    Square,
    Diamond,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BracketStyle {
    #[default]
    SquareCorner,
    AngledChevron,
    RangefinderTicks,
}

/// A single composable drawing primitive. Layers are painted bottom-to-top.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum ReticleLayer {
    Lines {
        length: f32,
        thickness: f32,
        gap: f32,
        rotation_deg: f32,
        color: Rgba,
        outline_thickness: f32,
        outline_color: Rgba,
        t_shape: TShape,
        rounded_caps: bool,
    },
    CenterDot {
        radius: f32,
        shape: DotShape,
        color: Rgba,
        outline_thickness: f32,
        outline_color: Rgba,
    },
    CircleRing {
        radius: f32,
        thickness: f32,
        color: Rgba,
        outline_thickness: f32,
        outline_color: Rgba,
        segments: u8,
        arc_gap_deg: f32,
        rotation_deg: f32,
    },
    Brackets {
        distance: f32,
        arm_length: f32,
        thickness: f32,
        style: BracketStyle,
        color: Rgba,
        outline_thickness: f32,
        outline_color: Rgba,
    },
    DiagonalX {
        length: f32,
        thickness: f32,
        gap: f32,
        color: Rgba,
        outline_thickness: f32,
        outline_color: Rgba,
    },
    CustomImage {
        base64_png_or_svg: String,
        scale: f32,
        tint_color: Option<Rgba>,
    },
}

impl ReticleLayer {
    #[allow(clippy::too_many_arguments)]
    pub fn lines(
        length: f32,
        thickness: f32,
        gap: f32,
        rotation_deg: f32,
        color: Rgba,
        outline_thickness: f32,
        outline_color: Rgba,
        t_shape: TShape,
        rounded_caps: bool,
    ) -> Self {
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
        }
    }

    pub fn center_dot(
        radius: f32,
        shape: DotShape,
        color: Rgba,
        outline_thickness: f32,
        outline_color: Rgba,
    ) -> Self {
        ReticleLayer::CenterDot {
            radius,
            shape,
            color,
            outline_thickness,
            outline_color,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn circle_ring(
        radius: f32,
        thickness: f32,
        color: Rgba,
        outline_thickness: f32,
        outline_color: Rgba,
        segments: u8,
        arc_gap_deg: f32,
        rotation_deg: f32,
    ) -> Self {
        ReticleLayer::CircleRing {
            radius,
            thickness,
            color,
            outline_thickness,
            outline_color,
            segments,
            arc_gap_deg,
            rotation_deg,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn brackets(
        distance: f32,
        arm_length: f32,
        thickness: f32,
        style: BracketStyle,
        color: Rgba,
        outline_thickness: f32,
        outline_color: Rgba,
    ) -> Self {
        ReticleLayer::Brackets {
            distance,
            arm_length,
            thickness,
            style,
            color,
            outline_thickness,
            outline_color,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn diagonal_x(
        length: f32,
        thickness: f32,
        gap: f32,
        color: Rgba,
        outline_thickness: f32,
        outline_color: Rgba,
    ) -> Self {
        ReticleLayer::DiagonalX {
            length,
            thickness,
            gap,
            color,
            outline_thickness,
            outline_color,
        }
    }

    pub fn custom_image(base64_png_or_svg: impl Into<String>, scale: f32) -> Self {
        ReticleLayer::CustomImage {
            base64_png_or_svg: base64_png_or_svg.into(),
            scale,
            tint_color: None,
        }
    }
}

/// Dynamic spread applied while the fire button is held.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BloomConfig {
    pub trigger_ms: u32,
    pub max_scale: f32,
    pub expand_px: f32,
    pub fade_ms: u32,
}

impl Default for BloomConfig {
    fn default() -> Self {
        Self {
            trigger_ms: 120,
            max_scale: 1.6,
            expand_px: 6.0,
            fade_ms: 150,
        }
    }
}

/// The complete, portable description of one crosshair.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CrosshairSpec {
    pub schema_version: u8,
    pub id: String,
    pub name: String,
    pub author: String,
    pub game: GameTag,
    pub category: CrosshairCategory,
    pub tags: Vec<String>,
    pub canvas_size: u32,
    pub offset_x: i32,
    pub offset_y: i32,
    pub global_opacity: f32,
    pub layers: Vec<ReticleLayer>,
    pub bloom: Option<BloomConfig>,
}

impl CrosshairSpec {
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        author: impl Into<String>,
        game: GameTag,
        category: CrosshairCategory,
    ) -> Self {
        Self {
            schema_version: 1,
            id: id.into(),
            name: name.into(),
            author: author.into(),
            game,
            category,
            tags: Vec::new(),
            canvas_size: 128,
            offset_x: 0,
            offset_y: 0,
            global_opacity: 1.0,
            layers: Vec::new(),
            bloom: None,
        }
    }

    pub fn with_tags(mut self, tags: &[&str]) -> Self {
        self.tags = tags.iter().map(|t| (*t).to_string()).collect();
        self
    }

    pub fn with_layers(mut self, layers: Vec<ReticleLayer>) -> Self {
        self.layers = layers;
        self
    }

    pub fn with_bloom(mut self, bloom: BloomConfig) -> Self {
        self.bloom = Some(bloom);
        self
    }

    pub fn with_canvas(mut self, size: u32) -> Self {
        self.canvas_size = size;
        self
    }
}
