//! TOML configuration persistence.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::profile::GameProfile;

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("could not determine a configuration directory")]
    NoConfigDir,
    #[error("io error: {0}")]
    Io(#[from] io::Error),
    #[error("toml decode error: {0}")]
    Decode(#[from] toml::de::Error),
    #[error("toml encode error: {0}")]
    Encode(#[from] toml::ser::Error),
}

fn project_dirs() -> Option<ProjectDirs> {
    ProjectDirs::from("io", "xhair", "X-Hair")
}

/// Directory containing `config.toml`.
pub fn config_dir() -> PathBuf {
    project_dirs()
        .map(|dirs| dirs.config_dir().to_path_buf())
        .unwrap_or_else(|| PathBuf::from(".xhair"))
}

/// Directory used for the community ETag cache.
pub fn cache_dir() -> PathBuf {
    project_dirs()
        .map(|dirs| dirs.cache_dir().to_path_buf())
        .unwrap_or_else(|| PathBuf::from(".xhair/cache"))
}

pub fn config_path() -> PathBuf {
    config_dir().join("config.toml")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct XHairConfig {
    pub active_profile: String,
    pub overlay_visible: bool,
    pub keep_above_fullscreen: bool,
    pub start_with_os: bool,
    pub notifications: bool,
    pub last_crosshair: String,
    pub favorites: Vec<String>,
    pub recent: Vec<String>,
    pub profiles: Vec<GameProfile>,
}

impl Default for XHairConfig {
    fn default() -> Self {
        Self {
            active_profile: "Fortnite Tactical".to_string(),
            overlay_visible: true,
            keep_above_fullscreen: true,
            start_with_os: false,
            notifications: true,
            last_crosshair: "fortnite-bugha".to_string(),
            favorites: Vec::new(),
            recent: Vec::new(),
            profiles: GameProfile::builtin(),
        }
    }
}

impl XHairConfig {
    pub fn load() -> Result<Self, ConfigError> {
        Self::load_from(&config_path())
    }

    pub fn load_from(path: &Path) -> Result<Self, ConfigError> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let text = fs::read_to_string(path)?;
        Ok(toml::from_str(&text)?)
    }

    pub fn save(&self) -> Result<(), ConfigError> {
        self.save_to(&config_path())
    }

    pub fn save_to(&self, path: &Path) -> Result<(), ConfigError> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let text = toml::to_string_pretty(self)?;
        let temporary = path.with_extension("toml.tmp");
        fs::write(&temporary, text)?;
        fs::rename(&temporary, path)?;
        Ok(())
    }

    pub fn active_game_profile(&self) -> Option<&GameProfile> {
        self.profiles
            .iter()
            .find(|profile| profile.name == self.active_profile)
            .or_else(|| self.profiles.first())
    }

    pub fn active_game_profile_mut(&mut self) -> Option<&mut GameProfile> {
        let name = self.active_profile.clone();
        if let Some(index) = self.profiles.iter().position(|p| p.name == name) {
            Some(&mut self.profiles[index])
        } else {
            self.profiles.first_mut()
        }
    }

    pub fn push_recent(&mut self, id: &str) {
        self.recent.retain(|existing| existing != id);
        self.recent.insert(0, id.to_string());
        self.recent.truncate(10);
    }

    /// Returns the new favorite state.
    pub fn toggle_favorite(&mut self, id: &str) -> bool {
        if let Some(index) = self.favorites.iter().position(|existing| existing == id) {
            self.favorites.remove(index);
            false
        } else {
            self.favorites.push(id.to_string());
            true
        }
    }

    pub fn is_favorite(&self, id: &str) -> bool {
        self.favorites.iter().any(|existing| existing == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("xhair-test-{}-{}", std::process::id(), name));
        let _ = fs::create_dir_all(&dir);
        dir.join("config.toml")
    }

    #[test]
    fn defaults_are_sane() {
        let config = XHairConfig::default();
        assert!(config.overlay_visible);
        assert_eq!(config.profiles.len(), 4);
        assert_eq!(
            config.active_game_profile().unwrap().name,
            "Fortnite Tactical"
        );
    }

    #[test]
    fn round_trips_through_toml() {
        let path = temp_path("roundtrip");
        let mut config = XHairConfig::default();
        config.push_recent("valorant-tenz");
        config.push_recent("cs2-s1mple");
        config.push_recent("valorant-tenz");
        assert_eq!(config.recent, vec!["valorant-tenz", "cs2-s1mple"]);
        assert!(config.toggle_favorite("valorant-tenz"));
        config.save_to(&path).unwrap();

        let loaded = XHairConfig::load_from(&path).unwrap();
        assert_eq!(loaded.favorites, vec!["valorant-tenz"]);
        assert_eq!(loaded.recent, config.recent);
        assert_eq!(loaded.profiles.len(), 4);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn missing_file_uses_defaults() {
        let path = std::env::temp_dir().join("xhair-does-not-exist/config.toml");
        let config = XHairConfig::load_from(&path).unwrap();
        assert_eq!(config.active_profile, "Fortnite Tactical");
    }
}
