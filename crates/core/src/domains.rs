//! Central allowlist of official service domains.
//!
//! Only these hosts are contacted by default. User-added authentication
//! servers, modpack links and mirrors are explicit exceptions and are always
//! surfaced in the UI before use.

pub const MOJANG_PISTON_META: &str = "https://piston-meta.mojang.com";
pub const MOJANG_PISTON_DATA: &str = "https://piston-data.mojang.com";
pub const MOJANG_LAUNCHERMETA: &str = "https://launchermeta.mojang.com";
pub const MOJANG_LAUNCHER: &str = "https://launcher.mojang.com";
pub const MOJANG_RESOURCES: &str = "https://resources.download.minecraft.net";
pub const MOJANG_LIBRARIES: &str = "https://libraries.minecraft.net";
pub const MOJANG_SESSIONS: &str = "https://sessionserver.mojang.com";
pub const MOJANG_TEXTURES: &str = "https://textures.minecraft.net";
pub const MINECRAFT_SERVICES: &str = "https://api.minecraftservices.com";
pub const XBOX_LIVE_AUTH: &str = "https://user.auth.xboxlive.com";
pub const XBOX_XSTS: &str = "https://xsts.auth.xboxlive.com";
pub const MICROSOFT_LOGIN: &str = "https://login.microsoftonline.com";
pub const FABRIC_META: &str = "https://meta.fabricmc.net";
pub const FABRIC_MAVEN: &str = "https://maven.fabricmc.net";
pub const QUILT_META: &str = "https://meta.quiltmc.org";
pub const QUILT_MAVEN: &str = "https://maven.quiltmc.org/repository/release";
pub const NEOFORGE_MAVEN: &str = "https://maven.neoforged.net/releases";
pub const FORGE_MAVEN: &str = "https://maven.minecraftforge.net";
pub const FORGE_FILES: &str = "https://files.minecraftforge.net";
pub const OPTIFINE: &str = "https://optifine.net";
pub const MODRINTH_API: &str = "https://api.modrinth.com/v2";
pub const CURSEFORGE_API: &str = "https://api.curseforge.com";
pub const CLEANROOM_MAVEN: &str = "https://repo.cleanroommc.com";
pub const LEGACY_FABRIC_META: &str = "https://meta.legacyfabric.net";
pub const LEGACY_FABRIC_MAVEN: &str = "https://maven.legacyfabric.net";

/// Official host suffixes accepted by the default policy.
pub const OFFICIAL_HOST_SUFFIXES: &[&str] = &[
    "mojang.com",
    "minecraft.net",
    "minecraftservices.com",
    "xboxlive.com",
    "microsoftonline.com",
    "microsoft.com",
    "fabricmc.net",
    "quiltmc.org",
    "neoforged.net",
    "minecraftforge.net",
    "optifine.net",
    "modrinth.com",
    "curseforge.com",
    "forgecdn.net",
    "cleanroommc.com",
    "legacyfabric.net",
];

/// Returns true when `url` uses HTTPS and its host is an official service.
pub fn is_official_https_url(url: &str) -> bool {
    let Ok(parsed) = url::Url::parse(url) else {
        return false;
    };
    if parsed.scheme() != "https" {
        return false;
    }
    let Some(host) = parsed.host_str() else {
        return false;
    };
    let host = host.to_ascii_lowercase();
    OFFICIAL_HOST_SUFFIXES
        .iter()
        .any(|suffix| host == *suffix || host.ends_with(&format!(".{suffix}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn official_urls_are_https_and_known() {
        assert!(is_official_https_url(
            "https://piston-meta.mojang.com/foo.json"
        ));
        assert!(is_official_https_url("https://api.modrinth.com/v2/project"));
        assert!(is_official_https_url(
            "https://textures.minecraft.net/texture/abc"
        ));
        assert!(!is_official_https_url(
            "http://piston-meta.mojang.com/foo.json"
        ));
        assert!(!is_official_https_url("https://example.com/foo.json"));
        assert!(!is_official_https_url(
            "https://mojang.com.evil.example/foo"
        ));
        assert!(!is_official_https_url("file:///etc/passwd"));
    }
}
