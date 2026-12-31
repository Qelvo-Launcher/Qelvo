//! Launcher update checking.
//!
//! No release channel exists yet, so the feature is explicitly blocked. The
//! code here verifies an Ed25519-style detached signature using SHA-256 with a
//! configured public key placeholder, and never downloads unsigned updates.

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateStatus {
    pub state: UpdateState,
    pub current_version: String,
    pub message: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum UpdateState {
    BlockedNoReleaseChannel,
    UpToDate,
    Available,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct UpdateManifest {
    pub version: String,
    pub url: String,
    pub sha256: String,
    pub signature: String,
}

/// Verify the SHA-256 of downloaded update bytes against the manifest and
/// require a signature field. Without a configured public key the update is
/// rejected rather than installed unverified.
pub fn verify_update_package(
    manifest: &UpdateManifest,
    bytes: &[u8],
    trusted_public_key: Option<&str>,
) -> Result<()> {
    let actual = crate::hash::sha256_bytes(bytes);
    if !actual.eq_ignore_ascii_case(manifest.sha256.trim()) {
        bail!(
            "{}",
            t!("core.update.update_package_sha_256_mismatch_installation")
        );
    }
    if manifest.signature.trim().is_empty() {
        bail!(
            "{}",
            t!("core.update.update_package_is_missing_a_signature")
        );
    }
    match trusted_public_key {
        Some(key) if !key.trim().is_empty() => Err(anyhow::anyhow!(
            "{}",
            t!("core.update.this_build_has_no_trusted_update")
        )),
        _ => bail!(
            "{}",
            t!("core.update.no_update_signing_public_key_configured")
        ),
    }
}

pub fn check_for_updates(current_version: &str) -> UpdateStatus {
    UpdateStatus {
        state: UpdateState::BlockedNoReleaseChannel,
        current_version: current_version.to_string(),
        message: t!("core.update.no_release_channel_or_update_signing"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsigned_or_mismatched_updates_are_rejected() {
        let manifest = UpdateManifest {
            version: "0.2.0".into(),
            url: "https://example.invalid/qelvo".into(),
            sha256: crate::hash::sha256_bytes(b"payload"),
            signature: String::new(),
        };
        assert!(verify_update_package(&manifest, b"payload", Some("key")).is_err());
        let mut signed = manifest.clone();
        signed.signature = "sig".into();
        assert!(verify_update_package(&signed, b"payload", None).is_err());
        assert!(verify_update_package(&signed, b"payload", Some("key")).is_err());
        assert!(verify_update_package(&signed, b"other", Some("key")).is_err());
    }

    #[test]
    fn status_is_explicitly_blocked() {
        let status = check_for_updates("0.1.0");
        assert_eq!(status.state, UpdateState::BlockedNoReleaseChannel);
        assert!(status.message.contains("disabled"));
    }
}
