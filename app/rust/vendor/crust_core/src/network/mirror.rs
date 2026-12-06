//! Optional mirror rewriting for users in mainland China.
//!
//! The launcher enables this at runtime; only well-known Mojang download
//! hosts are rewritten, so authentication and third-party APIs are untouched.
//!
//! Three modes are supported:
//!
//! - [`SourceMode::Auto`] measures both sources and picks the fastest one.
//!   File downloads may use both sources at the same time when that is
//!   beneficial.
//! - [`SourceMode::Official`] always uses Mojang's official servers.
//! - [`SourceMode::Bmclapi`] always uses the BMCLAPI mirror when that endpoint
//!   is available for the requested file.

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

const BMCLAPI: &str = "https://bmclapi2.bangbang93.com";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum SourceMode {
    Auto = 0,
    Official = 1,
    Bmclapi = 2,
}

impl SourceMode {
    pub fn parse(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "official" | "mojang" | "mojang_official" => Self::Official,
            "bmclapi" | "mirror" => Self::Bmclapi,
            _ => Self::Auto,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Official => "official",
            Self::Bmclapi => "bmclapi",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Source {
    Official = 0,
    Bmclapi = 1,
}

impl Source {
    pub fn index(self) -> usize {
        self as usize
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Official => "official",
            Self::Bmclapi => "bmclapi",
        }
    }
}

/// A request URL together with the source it belongs to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceUrl {
    pub source: Source,
    pub url: String,
}

static MODE: AtomicU8 = AtomicU8::new(SourceMode::Auto as u8);
static PREFERRED: AtomicU8 = AtomicU8::new(Source::Official as u8);
static PREFERRED_MEASURED: AtomicBool = AtomicBool::new(false);

pub fn set_mode(mode: SourceMode) {
    MODE.store(mode as u8, Ordering::Relaxed);
}

pub fn mode() -> SourceMode {
    match MODE.load(Ordering::Relaxed) {
        1 => SourceMode::Official,
        2 => SourceMode::Bmclapi,
        _ => SourceMode::Auto,
    }
}

/// Kept for callers written against the old boolean API. `true` forces
/// BMCLAPI, `false` forces the official source.
pub fn set_enabled(enabled: bool) {
    set_mode(if enabled {
        SourceMode::Bmclapi
    } else {
        SourceMode::Official
    });
}

pub fn enabled() -> bool {
    effective_source() == Source::Bmclapi
}

/// The source used for small metadata requests. Downloads call [`candidates`]
/// directly and can therefore combine both sources.
pub fn preferred() -> Source {
    match PREFERRED.load(Ordering::Relaxed) {
        1 => Source::Bmclapi,
        _ => Source::Official,
    }
}

/// Set the preferred source based on actual measurements. This always wins
/// over the locale/region guess used during startup.
pub fn set_preferred(source: Source) {
    PREFERRED.store(source as u8, Ordering::Relaxed);
    PREFERRED_MEASURED.store(true, Ordering::Relaxed);
}

/// Seed the preferred source from the detected region. A faster source found
/// by the download probe is never overwritten by this guess.
pub fn seed_preferred(source: Source) {
    if PREFERRED_MEASURED.load(Ordering::Relaxed) {
        return;
    }
    PREFERRED.store(source as u8, Ordering::Relaxed);
}

fn effective_source() -> Source {
    match mode() {
        SourceMode::Official => Source::Official,
        SourceMode::Bmclapi => Source::Bmclapi,
        SourceMode::Auto => preferred(),
    }
}

/// Map a Mojang URL to the equivalent BMCLAPI URL, if BMCLAPI supports it.
pub fn mirror_url(url: &str) -> Option<String> {
    if url.starts_with(BMCLAPI) {
        return Some(url.to_owned());
    }
    for prefix in [
        "https://libraries.minecraft.net/",
        "http://libraries.minecraft.net/",
        "https://maven.fabricmc.net/",
        "http://maven.fabricmc.net/",
        "https://maven.minecraftforge.net/",
        "http://maven.minecraftforge.net/",
        "https://maven.neoforged.net/releases/",
        "http://maven.neoforged.net/releases/",
        "https://maven.creeperhost.net/",
        "https://repo1.maven.org/maven2/",
        "https://files.minecraftforge.net/maven/",
    ] {
        if let Some(rest) = url.strip_prefix(prefix) {
            return Some(format!("{BMCLAPI}/maven/{rest}"));
        }
    }
    if let Some(rest) = url.strip_prefix("https://meta.fabricmc.net/") {
        return Some(format!("{BMCLAPI}/fabric-meta/{rest}"));
    }
    for prefix in [
        "https://resources.download.minecraft.net/",
        "http://resources.download.minecraft.net/",
    ] {
        if let Some(rest) = url.strip_prefix(prefix) {
            return Some(format!("{BMCLAPI}/assets/{rest}"));
        }
    }
    // BMCLAPI mirrors Mojang metadata by replacing the host but keeping the
    // path (documented for launchermeta/launcher; piston-meta uses the same
    // package layout and is served through the same endpoint).
    for prefix in [
        "https://launchermeta.mojang.com/",
        "http://launchermeta.mojang.com/",
        "https://launcher.mojang.com/",
        "http://launcher.mojang.com/",
        "https://piston-meta.mojang.com/",
    ] {
        if let Some(rest) = url.strip_prefix(prefix) {
            return Some(format!("{BMCLAPI}/{rest}"));
        }
    }
    None
}

/// Rewrite a URL according to the current mode. Used for small metadata
/// requests where racing both sources would add more overhead than it saves.
pub fn rewrite_url(url: &str) -> String {
    match effective_source() {
        Source::Official => url.to_owned(),
        Source::Bmclapi => mirror_url(url).unwrap_or_else(|| url.to_owned()),
    }
}

/// Candidate URLs for a download. The official URL is always first so callers
/// can use a stable order while choosing sources by [`Source`].
pub fn candidates(url: &str, mirror: Option<&str>) -> Vec<SourceUrl> {
    let mirror = mirror
        .map(str::to_owned)
        .or_else(|| mirror_url(url))
        .filter(|mirror| mirror != url);

    match mode() {
        SourceMode::Official => vec![SourceUrl {
            source: Source::Official,
            url: url.to_owned(),
        }],
        SourceMode::Bmclapi => vec![SourceUrl {
            source: Source::Bmclapi,
            url: mirror.unwrap_or_else(|| url.to_owned()),
        }],
        SourceMode::Auto => {
            let mut candidates = vec![SourceUrl {
                source: Source::Official,
                url: url.to_owned(),
            }];
            if let Some(mirror) = mirror {
                candidates.push(SourceUrl {
                    source: Source::Bmclapi,
                    url: mirror,
                });
            }
            candidates
        }
    }
}

/// Rewrites a version JSON URL to the per-version BMCLAPI endpoint. Asset
/// indexes use the same piston-meta package URL shape but are not versions,
/// so this rewrite is only applied where the version id is known.
pub fn version_json_url(version: &str, original: &str) -> String {
    match effective_source() {
        Source::Bmclapi if original.contains("piston-meta.mojang.com/v1/packages/") => {
            format!("{BMCLAPI}/version/{version}/json")
        }
        _ => original.to_owned(),
    }
}

/// The BMCLAPI endpoint for an official client jar. This is kept separate from
/// the download URL so the downloader can combine both sources in auto mode.
pub fn version_client_mirror_url(version: &str, original: &str) -> Option<String> {
    original
        .contains("piston-data.mojang.com")
        .then(|| format!("{BMCLAPI}/version/{version}/client"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reset() {
        set_mode(SourceMode::Auto);
        PREFERRED.store(Source::Official as u8, Ordering::Relaxed);
        PREFERRED_MEASURED.store(false, Ordering::Relaxed);
    }

    #[test]
    fn maps_known_mojang_hosts_only() {
        assert_eq!(
            mirror_url("https://libraries.minecraft.net/org/example/a.jar").as_deref(),
            Some("https://bmclapi2.bangbang93.com/maven/org/example/a.jar")
        );
        assert_eq!(
            mirror_url("https://resources.download.minecraft.net/ab/abcdef").as_deref(),
            Some("https://bmclapi2.bangbang93.com/assets/ab/abcdef")
        );
        assert_eq!(
            mirror_url(
                "https://maven.fabricmc.net/net/fabricmc/fabric-loader/0.16.5/fabric-loader-0.16.5.jar"
            )
            .as_deref(),
            Some(
                "https://bmclapi2.bangbang93.com/maven/net/fabricmc/fabric-loader/0.16.5/fabric-loader-0.16.5.jar"
            )
        );
        assert_eq!(
            mirror_url(
                "https://maven.minecraftforge.net/net/minecraftforge/forge/1.20.1-47.2.0/forge-1.20.1-47.2.0-installer.jar"
            )
            .as_deref(),
            Some(
                "https://bmclapi2.bangbang93.com/maven/net/minecraftforge/forge/1.20.1-47.2.0/forge-1.20.1-47.2.0-installer.jar"
            )
        );
        assert_eq!(
            mirror_url("https://launchermeta.mojang.com/mc/game/version_manifest_v2.json").as_deref(),
            Some("https://bmclapi2.bangbang93.com/mc/game/version_manifest_v2.json")
        );
        assert_eq!(
            mirror_url(
                "https://launchermeta.mojang.com/v1/products/java-runtime/2ec0cc96c44e5a76b9c8b7c39df7210883d12871/all.json"
            )
            .as_deref(),
            Some(
                "https://bmclapi2.bangbang93.com/v1/products/java-runtime/2ec0cc96c44e5a76b9c8b7c39df7210883d12871/all.json"
            )
        );
        assert_eq!(
            mirror_url(
                "https://piston-meta.mojang.com/v1/packages/4fd1f3eecfa1a60f70a8825f3c5bf65ec54b55b2/17.json"
            )
            .as_deref(),
            Some(
                "https://bmclapi2.bangbang93.com/v1/packages/4fd1f3eecfa1a60f70a8825f3c5bf65ec54b55b2/17.json"
            )
        );
        assert_eq!(
            mirror_url(
                "https://launcher.mojang.com/v1/objects/e80d9b3bf5085002218d4be59e668bac718abbc6/client.jar"
            )
            .as_deref(),
            Some(
                "https://bmclapi2.bangbang93.com/v1/objects/e80d9b3bf5085002218d4be59e668bac718abbc6/client.jar"
            )
        );
        assert_eq!(
            mirror_url("https://meta.fabricmc.net/v2/versions/loader/1.20.1/0.16.9/profile/json")
                .as_deref(),
            Some(
                "https://bmclapi2.bangbang93.com/fabric-meta/v2/versions/loader/1.20.1/0.16.9/profile/json"
            )
        );
        assert_eq!(
            mirror_url("https://api.modrinth.com/v2/project/x").as_deref(),
            None
        );
    }

    #[test]
    fn auto_mode_exposes_both_sources() {
        reset();
        let candidates = candidates(
            "https://libraries.minecraft.net/a.jar",
            Some("https://bmclapi2.bangbang93.com/maven/a.jar"),
        );
        assert_eq!(candidates.len(), 2);
        assert_eq!(candidates[0].source, Source::Official);
        assert_eq!(candidates[1].source, Source::Bmclapi);
    }

    #[test]
    fn forced_modes_expose_one_source() {
        reset();
        set_mode(SourceMode::Official);
        let official = candidates(
            "https://libraries.minecraft.net/a.jar",
            Some("https://bmclapi2.bangbang93.com/maven/a.jar"),
        );
        assert_eq!(official.len(), 1);
        assert_eq!(official[0].source, Source::Official);

        set_mode(SourceMode::Bmclapi);
        let mirrored = candidates(
            "https://libraries.minecraft.net/a.jar",
            Some("https://bmclapi2.bangbang93.com/maven/a.jar"),
        );
        assert_eq!(mirrored.len(), 1);
        assert_eq!(mirrored[0].source, Source::Bmclapi);
    }

    #[test]
    fn parses_user_setting_values() {
        assert_eq!(SourceMode::parse("auto"), SourceMode::Auto);
        assert_eq!(SourceMode::parse("official"), SourceMode::Official);
        assert_eq!(SourceMode::parse("mojang"), SourceMode::Official);
        assert_eq!(SourceMode::parse("bmclapi"), SourceMode::Bmclapi);
        assert_eq!(SourceMode::parse(""), SourceMode::Auto);
    }
}
