//! Community catalog: a GitHub-hosted index of contributed crosshairs.
//!
//! The catalog is a single static `index.json` published through GitHub Pages.
//! Each entry embeds the crosshair as an `XHAIR1:` share code plus a SHA-256
//! digest, so the app can validate a contribution without trusting the index
//! blindly. Syncing is a plain outbound HTTPS `GET` with ETag caching; nothing
//! is ever uploaded by this crate.

use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;
use xhair_core::share_code;
use xhair_core::{validate_spec, CrosshairCategory, CrosshairSpec, GameTag};

/// GitHub organization/user that hosts the public catalog.
pub const REPO_OWNER: &str = "ybreakless";
/// Repository name that hosts the public catalog.
pub const REPO_NAME: &str = "x-hair";
/// Default public index URL (GitHub Pages).
pub const DEFAULT_INDEX_URL: &str = "https://ybreakless.github.io/x-hair/index.json";
/// Index document schema version.
pub const INDEX_SCHEMA_VERSION: u32 = 1;
/// Upper bound on an index download. A 100-crosshair catalog is well under it.
pub const MAX_INDEX_BYTES: u64 = 8 * 1024 * 1024;
pub const MAX_CATALOG_ENTRIES: usize = 10_000;

const USER_AGENT: &str = concat!("X-Hair/", env!("CARGO_PKG_VERSION"));
const INDEX_FILE: &str = "community-index.json";
const ETAG_FILE: &str = "community-index.etag";

/// One catalog record. Metadata is duplicated from the spec so browsing does
/// not require decoding every share code.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CatalogEntry {
    pub id: String,
    pub name: String,
    pub author: String,
    pub game: GameTag,
    pub category: CrosshairCategory,
    #[serde(default)]
    pub tags: Vec<String>,
    /// Relative preview path inside the published catalog, e.g. `previews/valorant/tenz.png`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview: Option<String>,
    /// SHA-256 over the canonical JSON of the spec.
    pub sha256: String,
    /// Portable share code containing the full crosshair.
    pub share_code: String,
}

impl CatalogEntry {
    /// Build an entry from a spec, computing the share code and digest.
    pub fn from_spec(spec: &CrosshairSpec, preview: Option<String>) -> Result<Self, CatalogError> {
        let canonical = canonical_json(spec)?;
        Ok(Self {
            id: spec.id.clone(),
            name: spec.name.clone(),
            author: spec.author.clone(),
            game: spec.game,
            category: spec.category,
            tags: spec.tags.clone(),
            preview,
            sha256: hex_digest(&canonical),
            share_code: share_code::encode(spec)?,
        })
    }

    /// Decode, integrity-check and schema-validate the embedded crosshair.
    pub fn to_spec(&self) -> Result<CrosshairSpec, CatalogError> {
        let spec = share_code::decode(&self.share_code)?;
        if spec.id != self.id {
            return Err(CatalogError::Integrity(format!(
                "entry id {} does not match payload id {}",
                self.id, spec.id
            )));
        }
        let digest = hex_digest(&canonical_json(&spec)?);
        if digest != self.sha256 {
            return Err(CatalogError::Integrity(format!(
                "sha256 mismatch for {}",
                self.id
            )));
        }
        validate_spec(&spec).map_err(|errors| CatalogError::Invalid(errors.to_string()))?;
        Ok(spec)
    }

    /// Validate metadata that is used for display or file paths.
    pub fn validate(&self) -> Result<(), CatalogError> {
        if !is_safe_slug(&self.id) {
            return Err(CatalogError::Invalid(format!(
                "unsafe crosshair id: {}",
                self.id
            )));
        }
        if let Some(preview) = &self.preview {
            if !is_safe_relative_path(preview) {
                return Err(CatalogError::Invalid(format!(
                    "unsafe preview path: {preview}"
                )));
            }
        }
        Ok(())
    }
}

/// The published catalog document.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Catalog {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(default)]
    pub generated_at: String,
    #[serde(default)]
    pub entries: Vec<CatalogEntry>,
}

fn default_schema_version() -> u32 {
    INDEX_SCHEMA_VERSION
}

impl Default for Catalog {
    fn default() -> Self {
        Self {
            schema_version: INDEX_SCHEMA_VERSION,
            generated_at: String::new(),
            entries: Vec::new(),
        }
    }
}

impl Catalog {
    pub fn validate(&self) -> Result<(), CatalogError> {
        if self.entries.len() > MAX_CATALOG_ENTRIES {
            return Err(CatalogError::Invalid(format!(
                "catalog has more than {MAX_CATALOG_ENTRIES} entries"
            )));
        }
        let mut seen = std::collections::BTreeSet::new();
        for entry in &self.entries {
            entry.validate()?;
            if !seen.insert(entry.id.as_str()) {
                return Err(CatalogError::Invalid(format!(
                    "duplicate catalog id: {}",
                    entry.id
                )));
            }
        }
        Ok(())
    }

    pub fn games(&self) -> Vec<GameTag> {
        let mut games: Vec<GameTag> = GameTag::ALL
            .into_iter()
            .filter(|game| self.entries.iter().any(|entry| entry.game == *game))
            .collect();
        games.sort_by_key(|game| game.label());
        games
    }

    pub fn by_id(&self, id: &str) -> Option<&CatalogEntry> {
        self.entries.iter().find(|entry| entry.id == id)
    }

    /// Case-insensitive substring search over name, author and tags.
    pub fn search<'a>(&'a self, query: &str) -> Vec<&'a CatalogEntry> {
        let needle = query.trim().to_ascii_lowercase();
        if needle.is_empty() {
            return self.entries.iter().collect();
        }
        self.entries
            .iter()
            .filter(|entry| {
                entry.name.to_ascii_lowercase().contains(&needle)
                    || entry.author.to_ascii_lowercase().contains(&needle)
                    || entry
                        .tags
                        .iter()
                        .any(|tag| tag.to_ascii_lowercase().contains(&needle))
                    || entry.id.contains(&needle)
            })
            .collect()
    }
}

#[derive(Debug, Error)]
pub enum CatalogError {
    #[error("network error: {0}")]
    Network(String),
    #[error("catalog server returned HTTP {0}")]
    Status(u16),
    #[error("io error: {0}")]
    Io(#[from] io::Error),
    #[error("catalog JSON is invalid: {0}")]
    Json(#[from] serde_json::Error),
    #[error("share code error: {0}")]
    ShareCode(#[from] share_code::ShareCodeError),
    #[error("catalog entry is invalid: {0}")]
    Invalid(String),
    #[error("catalog entry failed its integrity check: {0}")]
    Integrity(String),
    #[error("no cached catalog is available")]
    NoCache,
}

/// Outcome of a catalog refresh.
#[derive(Debug, Clone)]
pub struct SyncOutcome {
    pub catalog: Catalog,
    pub from_cache: bool,
    pub not_modified: bool,
    pub etag: Option<String>,
}

fn cache_path(name: &str) -> PathBuf {
    xhair_core::cache_dir().join(name)
}

/// The public index URL, honouring `XHAIR_INDEX_URL` for local testing.
pub fn index_url() -> String {
    std::env::var("XHAIR_INDEX_URL").unwrap_or_else(|_| DEFAULT_INDEX_URL.to_string())
}

fn read_cache() -> Result<Catalog, CatalogError> {
    let text = fs::read_to_string(cache_path(INDEX_FILE))?;
    let catalog: Catalog = serde_json::from_str(&text)?;
    catalog.validate()?;
    Ok(catalog)
}

fn read_etag() -> Option<String> {
    fs::read_to_string(cache_path(ETAG_FILE))
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn write_atomically(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let temporary = path.with_extension("tmp");
    fs::write(&temporary, bytes)?;
    fs::rename(&temporary, path)?;
    Ok(())
}

fn write_cache(catalog: &Catalog, etag: Option<&str>) -> io::Result<()> {
    let bytes = serde_json::to_vec(catalog)?;
    write_atomically(&cache_path(INDEX_FILE), &bytes)?;
    if let Some(etag) = etag {
        write_atomically(&cache_path(ETAG_FILE), etag.as_bytes())?;
    }
    Ok(())
}

/// Load the last synced catalog without touching the network.
pub fn load_cached() -> Result<Catalog, CatalogError> {
    read_cache().map_err(|error| match error {
        CatalogError::Io(_) => CatalogError::NoCache,
        other => other,
    })
}

/// Refresh the catalog from `url`, using the cached ETag when possible.
///
/// If the network is unavailable the last good cache is returned with
/// `from_cache = true`. A `304 Not Modified` keeps the cache and reports
/// `not_modified = true`.
pub fn sync(url: &str) -> Result<SyncOutcome, CatalogError> {
    let etag = read_etag();
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(8))
        .timeout_read(Duration::from_secs(15))
        .user_agent(USER_AGENT)
        .build();

    let mut request = agent.get(url);
    if let Some(etag) = &etag {
        request = request.set("If-None-Match", etag);
    }

    match request.call() {
        Ok(response) => {
            let new_etag = response
                .header("ETag")
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty());
            let mut body = Vec::new();
            response
                .into_reader()
                .take(MAX_INDEX_BYTES + 1)
                .read_to_end(&mut body)
                .map_err(|error| CatalogError::Network(error.to_string()))?;
            if body.len() as u64 > MAX_INDEX_BYTES {
                return Err(CatalogError::Network(
                    "catalog response exceeded the size limit".to_string(),
                ));
            }
            let catalog: Catalog = serde_json::from_slice(&body)?;
            catalog.validate()?;
            // Best-effort caching: a read-only cache directory must not break sync.
            let _ = write_cache(&catalog, new_etag.as_deref());
            Ok(SyncOutcome {
                catalog,
                from_cache: false,
                not_modified: false,
                etag: new_etag,
            })
        }
        Err(ureq::Error::Status(304, _)) => {
            let catalog = read_cache().map_err(|_| CatalogError::NoCache)?;
            Ok(SyncOutcome {
                catalog,
                from_cache: true,
                not_modified: true,
                etag,
            })
        }
        Err(ureq::Error::Status(status, _)) => {
            if let Ok(catalog) = read_cache() {
                Ok(SyncOutcome {
                    catalog,
                    from_cache: true,
                    not_modified: false,
                    etag,
                })
            } else {
                Err(CatalogError::Status(status))
            }
        }
        Err(ureq::Error::Transport(error)) => match read_cache() {
            Ok(catalog) => Ok(SyncOutcome {
                catalog,
                from_cache: true,
                not_modified: false,
                etag,
            }),
            Err(_) => Err(CatalogError::Network(error.to_string())),
        },
    }
}

/// Sync against the default (or overridden) public index.
pub fn sync_default() -> Result<SyncOutcome, CatalogError> {
    sync(&index_url())
}

/// GitHub issue URL prefilled with a share code for a community submission.
pub fn submission_url(spec: &CrosshairSpec) -> Result<String, CatalogError> {
    let code = share_code::encode(spec)?;
    let title = format!("[crosshair] {} ({})", spec.name, spec.game.label());
    let body = format!(
        "### Crosshair submission\n\n\
         **Name:** {}\n\
         **Game:** {}\n\
         **Author:** {}\n\n\
         Paste this share code into X-Hair Studio → Designer → Import to try it:\n\n\
         ```\n{code}\n```\n\n\
         - [ ] I created this crosshair and agree to license it under CC0-1.0.\n",
        spec.name,
        spec.game.label(),
        spec.author
    );
    Ok(format!(
        "https://github.com/{REPO_OWNER}/{REPO_NAME}/issues/new?template=crosshair-submission.yml&title={}&labels=community-submission&body={}",
        percent_encoding::utf8_percent_encode(&title, percent_encoding::NON_ALPHANUMERIC),
        percent_encoding::utf8_percent_encode(&body, percent_encoding::NON_ALPHANUMERIC)
    ))
}

/// GitHub repository URL for the community hub.
pub fn repository_url() -> String {
    format!("https://github.com/{REPO_OWNER}/{REPO_NAME}")
}

/// Join a catalog-relative path onto a trusted root, rejecting traversal.
pub fn safe_join(root: &Path, relative: &str) -> Result<PathBuf, CatalogError> {
    if !is_safe_relative_path(relative) {
        return Err(CatalogError::Invalid(format!(
            "unsafe relative path: {relative}"
        )));
    }
    Ok(root.join(relative))
}

/// Kebab-case identifier check compatible with the crosshair schema.
pub fn is_safe_slug(value: &str) -> bool {
    let bytes = value.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= 64
        && bytes.first() != Some(&b'-')
        && bytes.last() != Some(&b'-')
        && !value.contains("--")
        && bytes
            .iter()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || *byte == b'-')
}

/// True when `path` is relative, uses `/` separators and contains no `..`.
pub fn is_safe_relative_path(path: &str) -> bool {
    !path.is_empty()
        && !path.starts_with('/')
        && !path.contains('\\')
        && !path.starts_with("..")
        && path
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
}

fn canonical_json(spec: &CrosshairSpec) -> Result<Vec<u8>, CatalogError> {
    Ok(serde_json::to_vec(spec)?)
}

fn hex_digest(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

#[cfg(test)]
mod tests {
    use super::*;
    use xhair_core::presets;

    #[test]
    fn entry_round_trips_and_validates() {
        let spec = presets::by_id("valorant-tenz").unwrap();
        let entry =
            CatalogEntry::from_spec(&spec, Some("previews/valorant/valorant-tenz.png".into()))
                .unwrap();
        entry.validate().unwrap();
        let decoded = entry.to_spec().unwrap();
        assert_eq!(decoded, spec);
    }

    #[test]
    fn tampered_payload_is_rejected() {
        let spec = presets::by_id("cs2-s1mple").unwrap();
        let mut entry = CatalogEntry::from_spec(&spec, None).unwrap();
        entry.sha256 = "0".repeat(64);
        assert!(matches!(entry.to_spec(), Err(CatalogError::Integrity(_))));
    }

    #[test]
    fn traversal_paths_are_rejected() {
        assert!(!is_safe_relative_path("../etc/passwd"));
        assert!(!is_safe_relative_path("/etc/passwd"));
        assert!(!is_safe_relative_path("a/../../b"));
        assert!(is_safe_relative_path("previews/valorant/tenz.png"));
        assert!(safe_join(Path::new("/tmp/root"), "../escape").is_err());
    }

    #[test]
    fn slug_rules_match_schema() {
        assert!(is_safe_slug("valorant-tenz"));
        assert!(!is_safe_slug("Valorant Tenz"));
        assert!(!is_safe_slug("-bad"));
        assert!(!is_safe_slug("double--dash"));
        assert!(!is_safe_slug(""));
    }

    #[test]
    fn catalog_search_and_filters() {
        let mut catalog = Catalog::default();
        for id in ["valorant-tenz", "cs2-s1mple"] {
            let spec = presets::by_id(id).unwrap();
            catalog
                .entries
                .push(CatalogEntry::from_spec(&spec, None).unwrap());
        }
        assert_eq!(catalog.search("tenz").len(), 1);
        assert_eq!(catalog.search("").len(), 2);
        assert!(catalog.by_id("cs2-s1mple").is_some());
        assert!(catalog.games().contains(&GameTag::Valorant));

        let duplicate = catalog.entries[0].clone();
        catalog.entries.push(duplicate);
        assert!(catalog.validate().is_err());
    }
}
