//! Per-game profiles: weapon-slot bindings, ADS behavior and hotkeys.

use serde::{Deserialize, Serialize};

use crate::schema::Rgba;

/// A keyboard key identified by a stable name (`Digit1`, `A`, `F1`, …).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct KeyCode(pub String);

impl KeyCode {
    pub fn new(name: impl Into<String>) -> Self {
        KeyCode(name.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<&str> for KeyCode {
    fn from(value: &str) -> Self {
        KeyCode(value.to_string())
    }
}

impl std::fmt::Display for KeyCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MouseButton {
    Left,
    Right,
    Middle,
    Button4,
    Button5,
}

impl MouseButton {
    pub const fn label(self) -> &'static str {
        match self {
            MouseButton::Left => "Left",
            MouseButton::Right => "Right",
            MouseButton::Middle => "Middle",
            MouseButton::Button4 => "Mouse4",
            MouseButton::Button5 => "Mouse5",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Modifier {
    Alt,
    Shift,
    Ctrl,
    Super,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HotkeyCombo {
    pub modifiers: Vec<Modifier>,
    pub key: KeyCode,
}

impl HotkeyCombo {
    pub fn new(modifiers: &[Modifier], key: impl Into<KeyCode>) -> Self {
        Self {
            modifiers: modifiers.to_vec(),
            key: key.into(),
        }
    }
}

impl Default for HotkeyCombo {
    fn default() -> Self {
        Self::new(&[Modifier::Alt, Modifier::Shift], "X")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Trigger {
    Key(KeyCode),
    Mouse(MouseButton),
    WheelUp,
    WheelDown,
}

impl Trigger {
    pub fn label(&self) -> String {
        match self {
            Trigger::Key(key) => key.to_string(),
            Trigger::Mouse(button) => button.label().to_string(),
            Trigger::WheelUp => "Wheel Up".to_string(),
            Trigger::WheelDown => "Wheel Down".to_string(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BindingMode {
    Switch,
    Hide,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlotBinding {
    pub trigger: Trigger,
    pub crosshair_id: Option<String>,
    pub mode: BindingMode,
}

impl SlotBinding {
    pub fn switch(trigger: Trigger, crosshair_id: impl Into<String>) -> Self {
        Self {
            trigger,
            crosshair_id: Some(crosshair_id.into()),
            mode: BindingMode::Switch,
        }
    }

    pub fn hide(trigger: Trigger) -> Self {
        Self {
            trigger,
            crosshair_id: None,
            mode: BindingMode::Hide,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AdsBehavior {
    #[default]
    None,
    HideOnHold,
    SwitchCrosshair(String),
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FireBehavior {
    #[default]
    None,
    Bloom,
    HideTopArm,
    FlashColor(Rgba),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MouseTriggerConfig {
    pub ads_button: MouseButton,
    pub fire_button: MouseButton,
    pub switch_buttons: Vec<MouseButton>,
}

impl Default for MouseTriggerConfig {
    fn default() -> Self {
        Self {
            ads_button: MouseButton::Right,
            fire_button: MouseButton::Left,
            switch_buttons: vec![MouseButton::Button4, MouseButton::Button5],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GameProfile {
    pub name: String,
    pub process_names: Vec<String>,
    pub default_crosshair_id: String,
    pub slot_bindings: Vec<SlotBinding>,
    pub ads_behavior: AdsBehavior,
    pub fire_behavior: FireBehavior,
    pub build_mode_keys: Vec<KeyCode>,
    pub master_toggle_hotkey: HotkeyCombo,
    pub mouse_trigger: MouseTriggerConfig,
}

impl GameProfile {
    pub fn matches_process(&self, process: &str) -> bool {
        let process = process.to_ascii_lowercase();
        self.process_names
            .iter()
            .any(|name| name.eq_ignore_ascii_case(&process))
    }

    pub fn binding_for(&self, trigger: &Trigger) -> Option<&SlotBinding> {
        self.slot_bindings
            .iter()
            .find(|binding| &binding.trigger == trigger)
    }

    /// The four profiles shipped out of the box.
    pub fn builtin() -> Vec<GameProfile> {
        vec![
            GameProfile {
                name: "Fortnite Tactical".to_string(),
                process_names: vec![
                    "FortniteClient-Win64-Shipping.exe".to_string(),
                    "FortniteClient-Win64-Shipping_EAC.exe".to_string(),
                ],
                default_crosshair_id: "fortnite-bugha".to_string(),
                slot_bindings: vec![
                    SlotBinding::switch(
                        Trigger::Key(KeyCode::from("Digit1")),
                        "universal-ads-micro-dot",
                    ),
                    SlotBinding::switch(Trigger::Key(KeyCode::from("Digit2")), "fortnite-bugha"),
                    SlotBinding::switch(
                        Trigger::Key(KeyCode::from("Digit3")),
                        "fortnite-tactical-shotgun",
                    ),
                    SlotBinding::switch(
                        Trigger::Key(KeyCode::from("Digit4")),
                        "fortnite-tactical-smg-ring",
                    ),
                    SlotBinding::switch(
                        Trigger::Key(KeyCode::from("Digit5")),
                        "fortnite-tactical-sniper-mildot",
                    ),
                ],
                ads_behavior: AdsBehavior::SwitchCrosshair("universal-ads-micro-dot".to_string()),
                fire_behavior: FireBehavior::Bloom,
                build_mode_keys: vec![
                    KeyCode::from("F1"),
                    KeyCode::from("F2"),
                    KeyCode::from("F3"),
                    KeyCode::from("F4"),
                ],
                master_toggle_hotkey: HotkeyCombo::default(),
                mouse_trigger: MouseTriggerConfig::default(),
            },
            GameProfile {
                name: "Valorant Competitive".to_string(),
                process_names: vec!["VALORANT-Win64-Shipping.exe".to_string()],
                default_crosshair_id: "valorant-tenz".to_string(),
                slot_bindings: vec![
                    SlotBinding::switch(Trigger::Key(KeyCode::from("Digit1")), "valorant-tenz"),
                    SlotBinding::switch(Trigger::Key(KeyCode::from("Digit2")), "valorant-scream"),
                    SlotBinding::hide(Trigger::Key(KeyCode::from("Digit3"))),
                ],
                ads_behavior: AdsBehavior::None,
                fire_behavior: FireBehavior::None,
                build_mode_keys: Vec::new(),
                master_toggle_hotkey: HotkeyCombo::default(),
                mouse_trigger: MouseTriggerConfig::default(),
            },
            GameProfile {
                name: "CS2 Competitive".to_string(),
                process_names: vec!["cs2.exe".to_string()],
                default_crosshair_id: "cs2-s1mple".to_string(),
                slot_bindings: vec![
                    SlotBinding::switch(Trigger::Key(KeyCode::from("Digit1")), "cs2-s1mple"),
                    SlotBinding::switch(Trigger::Key(KeyCode::from("Digit2")), "cs2-niko"),
                    SlotBinding::hide(Trigger::Key(KeyCode::from("Digit3"))),
                ],
                ads_behavior: AdsBehavior::None,
                fire_behavior: FireBehavior::None,
                build_mode_keys: Vec::new(),
                master_toggle_hotkey: HotkeyCombo::default(),
                mouse_trigger: MouseTriggerConfig::default(),
            },
            GameProfile {
                name: "Apex Legends".to_string(),
                process_names: vec!["r5apex.exe".to_string(), "r5apex_dx12.exe".to_string()],
                default_crosshair_id: "apex-imperialhal".to_string(),
                slot_bindings: vec![
                    SlotBinding::switch(Trigger::Key(KeyCode::from("Digit1")), "apex-imperialhal"),
                    SlotBinding::switch(Trigger::Key(KeyCode::from("Digit2")), "apex-imperialhal"),
                    SlotBinding::switch(
                        Trigger::Mouse(MouseButton::Button4),
                        "fortnite-tactical-shotgun",
                    ),
                ],
                ads_behavior: AdsBehavior::HideOnHold,
                fire_behavior: FireBehavior::None,
                build_mode_keys: Vec::new(),
                master_toggle_hotkey: HotkeyCombo::default(),
                mouse_trigger: MouseTriggerConfig::default(),
            },
        ]
    }

    pub fn default_profile() -> GameProfile {
        GameProfile::builtin()
            .into_iter()
            .next()
            .expect("at least one built-in profile")
    }
}

impl Default for GameProfile {
    fn default() -> Self {
        GameProfile::default_profile()
    }
}

/// Find the profile whose process matcher covers `process`.
pub fn profile_for_process<'a>(
    profiles: &'a [GameProfile],
    process: &str,
) -> Option<&'a GameProfile> {
    profiles
        .iter()
        .find(|profile| profile.matches_process(process))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::presets;

    #[test]
    fn every_profile_references_real_presets() {
        let ids: std::collections::HashSet<_> = presets::all_presets()
            .into_iter()
            .map(|spec| spec.id)
            .collect();
        for profile in GameProfile::builtin() {
            assert!(
                ids.contains(&profile.default_crosshair_id),
                "{} default id is missing",
                profile.name
            );
            for binding in &profile.slot_bindings {
                if let Some(id) = &binding.crosshair_id {
                    assert!(ids.contains(id), "{} references unknown {id}", profile.name);
                }
            }
            if let AdsBehavior::SwitchCrosshair(id) = &profile.ads_behavior {
                assert!(
                    ids.contains(id),
                    "{} ADS references unknown {id}",
                    profile.name
                );
            }
        }
    }

    #[test]
    fn process_matching_is_case_insensitive() {
        let profiles = GameProfile::builtin();
        assert!(profile_for_process(&profiles, "CS2.EXE").is_some());
        assert!(profile_for_process(&profiles, "notepad.exe").is_none());
    }
}
