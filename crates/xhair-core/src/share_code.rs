//! Compact `XHAIR1:` share codes: base64url(deflate(json)).

use std::io::{Read, Write};

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;
use flate2::Compression;
use thiserror::Error;

use crate::schema::CrosshairSpec;

pub const PREFIX: &str = "XHAIR1:";

#[derive(Debug, Error)]
pub enum ShareCodeError {
    #[error("share code is missing the {PREFIX} prefix")]
    MissingPrefix,
    #[error("share code is not valid base64url: {0}")]
    Base64(#[from] base64::DecodeError),
    #[error("share code payload is not a valid deflate stream: {0}")]
    Inflate(#[from] std::io::Error),
    #[error("share code JSON is invalid: {0}")]
    Json(#[from] serde_json::Error),
}

/// Encode a crosshair into a compact, URL-safe share string.
pub fn encode(spec: &CrosshairSpec) -> Result<String, ShareCodeError> {
    let json = serde_json::to_vec(spec)?;
    let mut encoder = DeflateEncoder::new(Vec::new(), Compression::best());
    encoder.write_all(&json)?;
    let compressed = encoder.finish()?;
    Ok(format!("{PREFIX}{}", URL_SAFE_NO_PAD.encode(compressed)))
}

/// Decode a share string produced by [`encode`].
pub fn decode(code: &str) -> Result<CrosshairSpec, ShareCodeError> {
    let payload = code
        .trim()
        .strip_prefix(PREFIX)
        .ok_or(ShareCodeError::MissingPrefix)?;
    let compressed = URL_SAFE_NO_PAD.decode(payload)?;
    let mut decoder = DeflateDecoder::new(compressed.as_slice());
    let mut json = Vec::new();
    decoder.read_to_end(&mut json)?;
    Ok(serde_json::from_slice(&json)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::presets;

    #[test]
    fn prefix_is_stable() {
        assert!(encode(&presets::all_presets()[0])
            .unwrap()
            .starts_with(PREFIX));
    }

    #[test]
    fn rejects_foreign_prefix() {
        assert!(matches!(
            decode("NOPE:123"),
            Err(ShareCodeError::MissingPrefix)
        ));
    }

    #[test]
    fn round_trips_every_builtin_preset() {
        for spec in presets::all_presets() {
            let code = encode(&spec).unwrap();
            let decoded = decode(&code).unwrap();
            assert_eq!(
                spec, decoded,
                "share code round-trip failed for {}",
                spec.id
            );
        }
    }
}
