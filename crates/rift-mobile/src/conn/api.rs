//! What the bindings (C ABI for Swift, JNI for Kotlin) share: building a
//! connection from the app's config, and the helpers the app calls without
//! one.

use super::link::{Config, new_identity, parse_pair_link};
use super::runtime::Conn;

/// A connection from the app's config JSON ([`Config`]); not started.
pub fn create(config_json: &str) -> Result<Conn, String> {
    Conn::new(Config::parse(config_json)?.options()?)
}

/// `{"private":…,"public":…}` (base64url), a fresh device key.
pub fn identity_json() -> Option<String> {
    new_identity().and_then(|i| serde_json::to_string(&i).ok())
}

/// A pairing link's parts as JSON, or None when it is not one.
pub fn link_json(link: &str) -> Option<String> {
    parse_pair_link(link).and_then(|l| serde_json::to_string(&l).ok())
}
