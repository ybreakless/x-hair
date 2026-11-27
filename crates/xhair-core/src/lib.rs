//! Core data model, presets, profiles and configuration for X-Hair.
//!
//! This crate is intentionally free of windowing, rendering and networking
//! dependencies so it can be reused by the overlay, the CLI and the community
//! pipeline.

pub mod config;
pub mod presets;
pub mod profile;
pub mod schema;
pub mod share_code;
pub mod validate;

pub use config::{cache_dir, config_dir, config_path, ConfigError, XHairConfig};
pub use profile::{
    profile_for_process, AdsBehavior, BindingMode, FireBehavior, GameProfile, HotkeyCombo, KeyCode,
    Modifier, MouseButton, MouseTriggerConfig, SlotBinding, Trigger,
};
pub use schema::{
    BloomConfig, BracketStyle, CrosshairCategory, CrosshairSpec, DotShape, GameTag, ReticleLayer,
    Rgba, TShape,
};
pub use share_code::{decode, encode, ShareCodeError, PREFIX as SHARE_CODE_PREFIX};
pub use validate::{validate_json, validate_spec, ValidationErrors, BUILTIN_SCHEMA};

/// Version of the crosshair schema described by [`CrosshairSpec`].
pub const SCHEMA_VERSION: u8 = 1;

/// Convenience map from preset id to spec for the whole built-in library.
pub fn library() -> std::collections::BTreeMap<String, CrosshairSpec> {
    presets::all_presets()
        .into_iter()
        .map(|spec| (spec.id.clone(), spec))
        .collect()
}
