//! Mojang version manifest and version JSON parsing, caching and filtering.

use crate::hash::atomic_write;
use crate::rules::Rule;
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use sha1::Digest as _;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// Official Mojang version manifest (verified against piston-meta.mojang.com).
pub const VERSION_MANIFEST_URL: &str =
    "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct LatestVersions {
    pub release: String,
    pub snapshot: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VersionSummary {
    pub id: String,
    #[serde(rename = "type")]
    pub version_type: String,
    pub url: String,
    pub time: String,
    #[serde(rename = "releaseTime")]
    pub release_time: String,
    #[serde(default)]
    pub sha1: Option<String>,
    #[serde(default, rename = "complianceLevel")]
    pub compliance_level: Option<u32>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VersionManifest {
    pub latest: LatestVersions,
    pub versions: Vec<VersionSummary>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VersionKindFilter {
    All,
    Release,
    Snapshot,
    Installed,
}

impl VersionKindFilter {
    pub const ALL: [Self; 4] = [Self::All, Self::Release, Self::Snapshot, Self::Installed];
    pub fn label(self) -> String {
        match self {
            Self::All => t!("common.all"),
            Self::Release => t!("download.filter_release"),
            Self::Snapshot => t!("download.filter_snapshot"),
            Self::Installed => t!("download.filter_installed"),
        }
    }
}

impl VersionManifest {
    /// Load the cached manifest if present, otherwise download it and cache it.
    /// If the network fails, the cached copy is used, and when no cache exists
    /// an empty manifest containing only installed versions is returned when
    /// `installed` is provided.
    pub async fn fetch_or_cache(
        client: &reqwest::Client,
        cache_path: &Path,
        installed: &[String],
    ) -> Result<Self> {
        Self::fetch_or_cache_from(client, cache_path, installed, VERSION_MANIFEST_URL).await
    }

    /// Like [`Self::fetch_or_cache`] but fetches from an explicit manifest URL
    /// (for example an HTTPS mirror when the user selects a mirror version
    /// list source).
    pub async fn fetch_or_cache_from(
        client: &reqwest::Client,
        cache_path: &Path,
        installed: &[String],
        manifest_url: &str,
    ) -> Result<Self> {
        let cached = Self::load_cache(cache_path).ok();
        let response = client
            .get(manifest_url)
            .send()
            .await
            .and_then(|r| r.error_for_status());
        match response {
            Ok(resp) => {
                let manifest: Self = resp
                    .json()
                    .await
                    .context(t!("core.manifest.could_not_parse_mojang_version_manifest"))?;
                let bytes = serde_json::to_vec(&manifest)?;
                if let Some(parent) = cache_path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let _ = atomic_write(cache_path, &bytes);
                Ok(manifest)
            }
            Err(network_error) => {
                if let Some(cached) = cached {
                    Ok(cached)
                } else {
                    let _ = network_error;
                    Ok(Self::installed_only(installed))
                }
            }
        }
    }

    pub fn load_cache(path: &Path) -> Result<Self> {
        let bytes = std::fs::read(path).with_context(|| {
            t!(
                "core.manifest.could_not_read_version_manifest_cache",
                arg0 = (path.display())
            )
        })?;
        serde_json::from_slice(&bytes)
            .context(t!("core.manifest.version_manifest_cache_is_corrupted"))
    }

    pub fn save_cache(&self, path: &Path) -> Result<()> {
        let bytes = serde_json::to_vec(self)?;
        atomic_write(path, &bytes)
    }

    /// Offline fallback: no manifest, but locally installed versions remain visible.
    pub fn installed_only(installed: &[String]) -> Self {
        let mut versions: Vec<VersionSummary> = installed
            .iter()
            .map(|id| VersionSummary {
                id: id.clone(),
                version_type: "installed".into(),
                url: String::new(),
                time: String::new(),
                release_time: String::new(),
                sha1: None,
                compliance_level: None,
            })
            .collect();
        versions.sort_by(|a, b| a.id.cmp(&b.id));
        Self {
            latest: LatestVersions::default(),
            versions,
        }
    }

    /// Sort newest first by release time (never by parsing the version number),
    /// falling back to `time` and then id for stable ordering.
    pub fn sorted(&self) -> Vec<&VersionSummary> {
        let mut list: Vec<&VersionSummary> = self.versions.iter().collect();
        list.sort_by(|a, b| {
            let ta = parse_rfc3339(&a.release_time)
                .or_else(|| parse_rfc3339(&a.time))
                .unwrap_or(0);
            let tb = parse_rfc3339(&b.release_time)
                .or_else(|| parse_rfc3339(&b.time))
                .unwrap_or(0);
            tb.cmp(&ta).then_with(|| b.id.cmp(&a.id))
        });
        list
    }

    /// Filter the manifest by kind, search query and/or installed state.
    /// Installed versions keep their manifest metadata when known, and locally
    /// installed versions missing from the manifest are appended.
    pub fn filter(
        &self,
        query: &str,
        kind: VersionKindFilter,
        installed: &BTreeSet<String>,
    ) -> Vec<VersionSummary> {
        let needle = query.trim().to_ascii_lowercase();
        let mut out: Vec<VersionSummary> = Vec::new();
        for version in self.sorted() {
            let is_installed = installed.contains(&version.id);
            let kind_ok = match kind {
                VersionKindFilter::All => true,
                VersionKindFilter::Release => {
                    version.version_type == "release" || version.version_type == "installed"
                }
                VersionKindFilter::Snapshot => {
                    version.version_type == "snapshot"
                        || version.version_type == "old_beta"
                        || version.version_type == "old_alpha"
                }
                VersionKindFilter::Installed => is_installed,
            };
            if !kind_ok {
                continue;
            }
            if !needle.is_empty() && !version.id.to_ascii_lowercase().contains(&needle) {
                continue;
            }
            out.push(version.clone());
        }
        if kind == VersionKindFilter::All
            || kind == VersionKindFilter::Installed
            || kind == VersionKindFilter::Release
        {
            for id in installed {
                if !out.iter().any(|v| &v.id == id)
                    && (needle.is_empty() || id.to_ascii_lowercase().contains(&needle))
                {
                    if kind == VersionKindFilter::Release {
                        // Unknown installed versions are shown as installed, not silently dropped.
                    }
                    out.push(VersionSummary {
                        id: id.clone(),
                        version_type: "installed".into(),
                        url: String::new(),
                        time: String::new(),
                        release_time: String::new(),
                        sha1: None,
                        compliance_level: None,
                    });
                }
            }
        }
        out
    }
}

/// Parse `YYYY-MM-DDTHH:MM:SS(+HH:MM|Z)` to Unix seconds, used only for sorting.
/// Returns None on malformed input; ordering then falls back to raw text.
pub fn parse_rfc3339(text: &str) -> Option<i64> {
    let text = text.trim();
    if text.len() < 19 {
        return None;
    }
    let year: i64 = text.get(0..4)?.parse().ok()?;
    let month: i64 = text.get(5..7)?.parse().ok()?;
    let day: i64 = text.get(8..10)?.parse().ok()?;
    let hour: i64 = text.get(11..13)?.parse().ok()?;
    let minute: i64 = text.get(14..16)?.parse().ok()?;
    let second: i64 = text.get(17..19)?.parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    // Days since Unix epoch using Howard Hinnant's civil date algorithm.
    let y = year - if month <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    let mut secs = days * 86400 + hour * 3600 + minute * 60 + second;
    // Optional offset.
    if text.len() >= 25 {
        let sign = text.as_bytes()[19];
        if sign == b'+' || sign == b'-' {
            let oh: i64 = text.get(20..22)?.parse().ok()?;
            let om: i64 = text.get(23..25)?.parse().ok()?;
            let offset = oh * 3600 + om * 60;
            secs -= if sign == b'+' { offset } else { -offset };
        }
    }
    Some(secs)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AssetIndexRef {
    pub id: String,
    pub sha1: String,
    pub size: u64,
    #[serde(default, rename = "totalSize")]
    pub total_size: u64,
    pub url: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DownloadInfo {
    #[serde(default)]
    pub path: Option<String>,
    pub sha1: String,
    pub size: u64,
    pub url: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VersionDownloads {
    #[serde(default)]
    pub client: Option<DownloadInfo>,
    #[serde(default)]
    pub server: Option<DownloadInfo>,
    #[serde(default, rename = "client_mappings")]
    pub client_mappings: Option<DownloadInfo>,
    #[serde(default, rename = "server_mappings")]
    pub server_mappings: Option<DownloadInfo>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct JavaVersion {
    pub component: String,
    #[serde(rename = "majorVersion")]
    pub major_version: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Artifact {
    #[serde(default)]
    pub path: String,
    pub sha1: String,
    pub size: u64,
    pub url: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct LibraryDownloads {
    #[serde(default)]
    pub artifact: Option<Artifact>,
    #[serde(default)]
    pub classifiers: Option<BTreeMap<String, Artifact>>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Extract {
    #[serde(default)]
    pub exclude: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Library {
    pub name: String,
    #[serde(default)]
    pub downloads: Option<LibraryDownloads>,
    #[serde(default)]
    pub natives: Option<BTreeMap<String, String>>,
    #[serde(default)]
    pub rules: Vec<Rule>,
    #[serde(default)]
    pub extract: Option<Extract>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub sha1: Option<String>,
    #[serde(default)]
    pub size: Option<u64>,
    #[serde(default)]
    pub clientreq: Option<bool>,
    #[serde(default)]
    pub serverreq: Option<bool>,
}

impl Library {
    /// Maven coordinate -> relative repository path, e.g.
    /// `org.ow2.asm:asm:9.6` -> `org/ow2/asm/asm/9.6/asm-9.6.jar`.
    pub fn maven_path(&self) -> Option<String> {
        let parts: Vec<&str> = self.name.split(':').collect();
        if parts.len() < 3 {
            return None;
        }
        let (group, artifact, version) = (parts[0], parts[1], parts[2]);
        let classifier = parts.get(3);
        let file = match classifier {
            Some(c) => format!("{artifact}-{version}-{c}.jar"),
            None => format!("{artifact}-{version}.jar"),
        };
        Some(format!(
            "{}/{artifact}/{version}/{file}",
            group.replace('.', "/")
        ))
    }
}

/// One entry in `arguments.game` / `arguments.jvm`: either a plain string or
/// an object with rules and one/many values.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ArgumentEntry {
    Plain(String),
    Conditional {
        #[serde(default)]
        rules: Vec<Rule>,
        value: ArgumentValue,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ArgumentValue {
    One(String),
    Many(Vec<String>),
}

impl ArgumentValue {
    pub fn push_into(&self, out: &mut Vec<String>) {
        match self {
            Self::One(s) => out.push(s.clone()),
            Self::Many(list) => out.extend(list.iter().cloned()),
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Arguments {
    #[serde(default)]
    pub game: Vec<ArgumentEntry>,
    #[serde(default)]
    pub jvm: Vec<ArgumentEntry>,
    #[serde(default, rename = "default-user-jvm")]
    pub default_user_jvm: Vec<ArgumentEntry>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LoggingFile {
    pub id: String,
    pub sha1: String,
    pub size: u64,
    pub url: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LoggingClient {
    #[serde(default)]
    pub argument: String,
    pub file: LoggingFile,
    #[serde(rename = "type", default)]
    pub log_type: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Logging {
    pub client: LoggingClient,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VersionJson {
    pub id: String,
    #[serde(rename = "type", default)]
    pub version_type: String,
    #[serde(default)]
    pub time: Option<String>,
    #[serde(default, rename = "releaseTime")]
    pub release_time: Option<String>,
    #[serde(default, rename = "mainClass")]
    pub main_class: String,
    #[serde(default)]
    pub assets: Option<String>,
    #[serde(default, rename = "assetIndex")]
    pub asset_index: Option<AssetIndexRef>,
    #[serde(default)]
    pub downloads: Option<VersionDownloads>,
    #[serde(default, rename = "javaVersion")]
    pub java_version: Option<JavaVersion>,
    #[serde(default)]
    pub libraries: Vec<Library>,
    #[serde(default)]
    pub arguments: Option<Arguments>,
    #[serde(default, rename = "minecraftArguments")]
    pub minecraft_arguments: Option<String>,
    #[serde(default)]
    pub logging: Option<Logging>,
    #[serde(default, rename = "inheritsFrom")]
    pub inherits_from: Option<String>,
    #[serde(default, rename = "complianceLevel")]
    pub compliance_level: Option<u32>,
    #[serde(default, rename = "minimumLauncherVersion")]
    pub minimum_launcher_version: Option<u32>,
}

impl VersionJson {
    pub async fn fetch(
        client: &reqwest::Client,
        url: &str,
        expected_sha1: Option<&str>,
    ) -> Result<Self> {
        let bytes = client
            .get(url)
            .send()
            .await
            .and_then(|r| r.error_for_status())?
            .bytes()
            .await
            .context(t!("core.manifest.could_not_download_version_json"))?;
        if let Some(expected) = expected_sha1 {
            let actual = crate::hash::hex(&sha1::Sha1::digest(&bytes));
            if !actual.eq_ignore_ascii_case(expected) {
                bail!(
                    "{}",
                    t!(
                        "core.manifest.version_json_sha_1_verification_failed",
                        expected = (expected),
                        actual = (actual)
                    )
                );
            }
        }
        serde_json::from_slice(&bytes).context(t!("core.manifest.could_not_parse_version_json"))
    }

    pub fn parse(bytes: &[u8]) -> Result<Self> {
        serde_json::from_slice(bytes).context(t!("core.manifest.could_not_parse_version_json"))
    }

    pub fn java_major(&self) -> u32 {
        self.java_version
            .as_ref()
            .map(|j| j.major_version)
            .unwrap_or(8)
    }

    pub fn is_legacy_arguments(&self) -> bool {
        self.arguments.is_none() && self.minecraft_arguments.is_some()
    }

    /// Read the client jar path relative to the version directory.
    pub fn client_jar_name(&self) -> String {
        format!("{}.jar", self.id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn summary(id: &str, kind: &str, time: &str) -> VersionSummary {
        VersionSummary {
            id: id.into(),
            version_type: kind.into(),
            url: String::new(),
            time: time.into(),
            release_time: time.into(),
            sha1: None,
            compliance_level: None,
        }
    }

    #[test]
    fn sorts_by_release_time_not_version_string() {
        let manifest = VersionManifest {
            latest: LatestVersions::default(),
            versions: vec![
                summary("1.9", "release", "2016-02-29T15:00:00+00:00"),
                summary("26.1", "release", "2026-03-10T12:00:00+00:00"),
                summary("26.1-pre-1", "snapshot", "2026-02-01T12:00:00+00:00"),
                summary("1.21.11", "release", "2025-12-09T12:00:00+00:00"),
            ],
        };
        let ids: Vec<_> = manifest.sorted().iter().map(|v| v.id.as_str()).collect();
        assert_eq!(ids, vec!["26.1", "26.1-pre-1", "1.21.11", "1.9"]);
    }

    #[test]
    fn filter_by_kind_query_and_installed() {
        let manifest = VersionManifest {
            latest: LatestVersions::default(),
            versions: vec![
                summary("1.20.1", "release", "2023-06-12T13:25:51+00:00"),
                summary("24w40a", "snapshot", "2024-10-02T12:00:00+00:00"),
                summary("26.1", "release", "2026-03-10T12:00:00+00:00"),
            ],
        };
        let installed: BTreeSet<String> = ["1.20.1".to_string()].into_iter().collect();
        let releases = manifest.filter("", VersionKindFilter::Release, &installed);
        assert_eq!(
            releases.iter().map(|v| v.id.as_str()).collect::<Vec<_>>(),
            vec!["26.1", "1.20.1"]
        );
        let snaps = manifest.filter("", VersionKindFilter::Snapshot, &installed);
        assert_eq!(snaps.len(), 1);
        assert_eq!(snaps[0].id, "24w40a");
        let installed_only = manifest.filter("", VersionKindFilter::Installed, &installed);
        assert_eq!(installed_only[0].id, "1.20.1");
        let search = manifest.filter("26", VersionKindFilter::All, &installed);
        assert_eq!(search[0].id, "26.1");
        let offline = manifest.filter(
            "",
            VersionKindFilter::All,
            &BTreeSet::from(["1.7.10".into()]),
        );
        assert!(offline.iter().any(|v| v.id == "1.7.10"));
    }

    #[test]
    fn parses_modern_and_legacy_version_json() {
        let modern = serde_json::json!({
            "id": "26.4.1",
            "type": "release",
            "mainClass": "net.minecraft.client.main.Main",
            "assets": "36",
            "assetIndex": {"id":"36","sha1":"0ce67b61b37acccf33b9851b92095c2b8343f9a9","size":626816,"totalSize":485393412,"url":"https://example.invalid/36.json"},
            "downloads": {"client":{"sha1":"2e78","size":123,"url":"https://example.invalid/client.jar"}},
            "javaVersion": {"component":"java-runtime-epsilon","majorVersion":25},
            "libraries": [{"name":"org.ow2.asm:asm:9.6","downloads":{"artifact":{"path":"org/ow2/asm/asm/9.6/asm-9.6.jar","sha1":"abc","size":10,"url":"https://example.invalid/asm.jar"}},"rules":[{"action":"allow","os":{"name":"linux"}}]}],
            "arguments": {
                "game": ["--username", "${auth_player_name}", {"rules":[{"action":"allow","features":{"has_custom_resolution":true}}],"value":["--width","${resolution_width}"]}],
                "jvm": [{"rules":[{"action":"allow","os":{"name":"osx"}}],"value":["-XstartOnFirstThread"]}]
            },
            "logging": {"client":{"argument":"-Dlog4j.configurationFile=${path}","file":{"id":"client-1.12.xml","sha1":"abc","size":5,"url":"https://example.invalid/log.xml"},"type":"log4j2-xml"}}
        });
        let parsed: VersionJson = serde_json::from_value(modern).unwrap();
        assert_eq!(parsed.java_major(), 25);
        assert_eq!(parsed.asset_index.as_ref().unwrap().id, "36");
        assert!(!parsed.is_legacy_arguments());
        assert_eq!(
            parsed.libraries[0].maven_path().unwrap(),
            "org/ow2/asm/asm/9.6/asm-9.6.jar"
        );
        let legacy: VersionJson = serde_json::from_value(serde_json::json!({
            "id":"1.7.10","mainClass":"net.minecraft.client.main.Main",
            "downloads":{"client":{"sha1":"x","size":1,"url":"https://example.invalid/c.jar"}},
            "minecraftArguments":"--username ${auth_player_name} --version ${version_name} --gameDir ${game_directory}"
        })).unwrap();
        assert!(legacy.is_legacy_arguments());
        assert_eq!(legacy.java_major(), 8);
    }

    #[test]
    fn timestamp_parser_handles_offsets() {
        assert_eq!(parse_rfc3339("1970-01-01T00:00:00+00:00"), Some(0));
        assert_eq!(parse_rfc3339("1970-01-01T01:00:00+00:00"), Some(3600));
        assert!(parse_rfc3339("not a date").is_none());
        assert!(
            parse_rfc3339("2026-04-24T12:00:00+00:00") > parse_rfc3339("2026-03-01T12:00:00+00:00")
        );
    }
}
