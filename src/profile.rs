//! Stable SHA-256 RGB fingerprints; Python JSON profile format is preserved.
use crate::settings::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, fmt::Write};

const DEFAULT_PROFILE: &str = include_str!("../default-profile.json");
const SCHEMA_VERSION: u8 = 1;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CaptureFormat {
    size: usize,
    color_channels: usize,
    draw_offset: i32,
    background_gray: u8,
    background_alpha: u8,
    animation_frame: u32,
    fingerprint_algorithm: String,
}

impl Default for CaptureFormat {
    fn default() -> Self {
        Self {
            size: CAPTURE_SIZE,
            color_channels: RGB_CHANNELS,
            draw_offset: DRAW_OFFSET,
            background_gray: BACKGROUND_GRAY,
            background_alpha: BACKGROUND_ALPHA,
            animation_frame: ANIMATION_FRAME,
            fingerprint_algorithm: "sha256".into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    schema_version: u8,
    capture_format: CaptureFormat,
    positive: BTreeSet<String>,
    negative: BTreeSet<String>,
}

pub fn fingerprint(rgb: &[u8]) -> Result<String, String> {
    if rgb.len() != RGB_LEN {
        return Err("Invalid cursor image dimensions.".into());
    }
    // Encode bytes explicitly: sha2 0.11's digest array does not implement
    // LowerHex. Two lowercase digits per byte preserve Python's hexdigest
    // format, including leading zeroes, without changing the hash algorithm.
    let digest = Sha256::digest(rgb);
    let mut encoded = String::with_capacity(digest.len() * 2);
    for byte in digest.iter() {
        write!(&mut encoded, "{byte:02x}").map_err(|_| "Failed to format SHA-256 digest.")?;
    }
    Ok(encoded)
}

fn valid_hash(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

impl Profile {
    pub fn new(positive: BTreeSet<String>, negative: BTreeSet<String>) -> Result<Self, String> {
        let value = Self {
            schema_version: SCHEMA_VERSION,
            capture_format: CaptureFormat::default(),
            positive,
            negative,
        };
        value.validate()?;
        Ok(value)
    }

    pub fn bundled() -> Result<Self, String> {
        Self::from_json(DEFAULT_PROFILE)
    }

    pub fn from_json(json: &str) -> Result<Self, String> {
        let value: Self = serde_json::from_str(json).map_err(|e| format!("Profile JSON: {e}"))?;
        value.validate()?;
        Ok(value)
    }

    pub fn to_json(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self).map_err(|e| e.to_string())
    }

    fn validate(&self) -> Result<(), String> {
        if self.schema_version != SCHEMA_VERSION || self.capture_format != CaptureFormat::default() {
            return Err("Incompatible profile capture format.".into());
        }
        if self.positive.is_empty() || self.negative.is_empty()
            || !self.positive.is_disjoint(&self.negative)
            || !self.positive.iter().chain(&self.negative).all(|value| valid_hash(value))
        {
            return Err("Invalid or conflicting profile fingerprints.".into());
        }
        Ok(())
    }

    pub fn matches(&self, rgb: &[u8]) -> bool {
        fingerprint(rgb).is_ok_and(|hash| self.positive.contains(&hash))
    }

    pub fn counts(&self) -> (usize, usize) {
        (self.positive.len(), self.negative.len())
    }
}
