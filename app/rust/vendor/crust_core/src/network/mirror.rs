//! Optional mirror rewriting for users in mainland China.
//!
//! The launcher enables this at runtime; only well-known Mojang download
//! hosts are rewritten, so authentication and third-party APIs are untouched.

use std::sync::atomic::{AtomicBool, Ordering};

static ENABLED: AtomicBool = AtomicBool::new(false);

pub fn set_enabled(enabled: bool) {
    ENABLED.store(enabled, Ordering::Relaxed);
}

pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

const BMCLAPI: &str = "https://bmclapi2.bangbang93.com";

pub fn rewrite_url(url: &str) -> String {
    if !enabled() {
        return url.to_owned();
    }
    if let Some(rest) = url.strip_prefix("https://libraries.minecraft.net/") {
        return format!("{BMCLAPI}/maven/{rest}");
    }
    if let Some(rest) = url.strip_prefix("http://libraries.minecraft.net/") {
        return format!("{BMCLAPI}/maven/{rest}");
    }
    if let Some(rest) = url.strip_prefix("https://resources.download.minecraft.net/") {
        return format!("{BMCLAPI}/assets/{rest}");
    }
    if url == "https://launchermeta.mojang.com/mc/game/version_manifest_v2.json" {
        return format!("{BMCLAPI}/mc/game/version_manifest_v2.json");
    }
    if let Some(rest) = url.strip_prefix("https://launchermeta.mojang.com/v1/products/java-runtime/") {
        return format!("{BMCLAPI}/v1/products/java-runtime/{rest}");
    }
    url.to_owned()
}

/// Rewrites a version JSON URL to the per-version BMCLAPI endpoint. Asset
/// indexes use the same piston-meta package URL shape but are not versions,
/// so this rewrite is only applied where the version id is known.
pub fn version_json_url(version: &str, original: &str) -> String {
    if enabled() && original.contains("piston-meta.mojang.com/v1/packages/") {
        format!("{BMCLAPI}/version/{version}/json")
    } else {
        original.to_owned()
    }
}

/// Rewrites the official client jar to the per-version BMCLAPI endpoint.
pub fn version_client_url(version: &str, original: &str) -> String {
    if enabled() && original.contains("piston-data.mojang.com") {
        format!("{BMCLAPI}/version/{version}/client")
    } else {
        original.to_owned()
    }
}
