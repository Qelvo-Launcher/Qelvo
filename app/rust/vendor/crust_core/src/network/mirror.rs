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
    if let Some(rest) = url.strip_prefix("https://piston-meta.mojang.com/v1/packages/") {
        if let Some(id) = rest.rsplit('/').next().and_then(|name| name.strip_suffix(".json")) {
            return format!("{BMCLAPI}/version/{id}/json");
        }
    }
    url.to_owned()
}

/// Rewrites the official client jar to the per-version BMCLAPI endpoint.
pub fn version_client_url(version: &str, original: &str) -> String {
    if enabled() && original.contains("piston-data.mojang.com") {
        format!("{BMCLAPI}/version/{version}/client")
    } else {
        original.to_owned()
    }
}
