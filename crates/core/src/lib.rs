//! bodever-core: platform-independent launcher logic (no Android or UI code in here).

pub mod auth;
pub mod hash;
pub mod install;
pub mod installer;
pub mod json;
pub mod launch;
pub mod meta;
pub mod version;

use json::Json;
use version::Version;

/// Parse a version JSON string.
pub fn parse_version(text: &str) -> Result<Version, String> {
    Version::parse(&Json::parse(text)?)
}

/// Parse a vanilla version JSON and overlay a Fabric profile JSON on it.
pub fn parse_fabric(vanilla: &str, fabric_profile: &str) -> Result<Version, String> {
    let parent = parse_version(vanilla)?;
    let child = parse_version(fabric_profile)?;
    if let Some(p) = &child.inherits_from {
        if p != &parent.id {
            return Err(format!("fabric profile inherits from {p}, but vanilla JSON is {}", parent.id));
        }
    }
    Ok(parent.merge(&child))
}
