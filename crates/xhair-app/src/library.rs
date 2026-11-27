//! Built-in plus user crosshair library shared by the daemon and Studio.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use xhair_core::{presets, validate_spec, CrosshairSpec};

/// Directory that stores crosshairs created or imported by the user.
pub fn user_dir() -> PathBuf {
    xhair_core::config_dir().join("crosshairs")
}

/// Every built-in preset keyed by id.
pub fn builtins() -> BTreeMap<String, CrosshairSpec> {
    presets::all_presets()
        .into_iter()
        .map(|spec| (spec.id.clone(), spec))
        .collect()
}

/// Load user crosshairs, skipping (and reporting) invalid files.
pub fn load_user() -> (BTreeMap<String, CrosshairSpec>, Vec<String>) {
    let mut library = BTreeMap::new();
    let mut errors = Vec::new();
    let directory = user_dir();
    let Ok(entries) = fs::read_dir(&directory) else {
        return (library, errors);
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .collect();
    paths.sort();
    for path in paths {
        match read_spec(&path) {
            Ok(spec) => {
                library.insert(spec.id.clone(), spec);
            }
            Err(error) => errors.push(format!("{}: {error}", path.display())),
        }
    }
    (library, errors)
}

fn read_spec(path: &Path) -> Result<CrosshairSpec, String> {
    let text = fs::read_to_string(path).map_err(|error| error.to_string())?;
    let spec: CrosshairSpec = serde_json::from_str(&text).map_err(|error| error.to_string())?;
    validate_spec(&spec).map_err(|errors| errors.to_string())?;
    Ok(spec)
}

/// Load built-ins overlaid with user crosshairs plus any load errors.
pub fn load() -> (BTreeMap<String, CrosshairSpec>, Vec<String>) {
    let (user, errors) = load_user();
    let mut library = builtins();
    library.extend(user);
    (library, errors)
}

/// Persist a user crosshair, validating it and its id first.
pub fn save_user(spec: &CrosshairSpec) -> Result<PathBuf, String> {
    if !is_safe_id(&spec.id) {
        return Err(format!("unsafe crosshair id: {}", spec.id));
    }
    validate_spec(spec).map_err(|errors| errors.to_string())?;
    let directory = user_dir();
    fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
    let path = directory.join(format!("{}.json", spec.id));
    let temporary = directory.join(format!(".{}.json.tmp", spec.id));
    let json = serde_json::to_string_pretty(spec).map_err(|error| error.to_string())?;
    fs::write(&temporary, json).map_err(|error| error.to_string())?;
    fs::rename(&temporary, &path).map_err(|error| error.to_string())?;
    Ok(path)
}

/// Remove a user crosshair by id. Built-ins are never touched.
pub fn delete_user(id: &str) -> io::Result<bool> {
    if !is_safe_id(id) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "unsafe crosshair id",
        ));
    }
    let path = user_dir().join(format!("{id}.json"));
    match fs::remove_file(path) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

/// Whether `id` can be used as a file name without escaping the user directory.
pub fn is_safe_id(id: &str) -> bool {
    let bytes = id.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= 64
        && !id.starts_with('-')
        && !id.ends_with('-')
        && !id.contains("--")
        && bytes
            .iter()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || *byte == b'-')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_cannot_escape_the_user_directory() {
        assert!(is_safe_id("my-crosshair"));
        assert!(!is_safe_id("../escape"));
        assert!(!is_safe_id("a/b"));
        assert!(!is_safe_id("C:evil"));
        assert!(!is_safe_id("UPPER"));
    }

    #[test]
    fn every_builtin_is_present() {
        assert_eq!(builtins().len(), xhair_core::presets::all_presets().len());
    }
}
