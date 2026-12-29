//! Automatic loader installation: Fabric, Quilt, Forge, NeoForge, OptiFine,
//! LiteLoader, Cleanroom and Legacy Fabric, plus companion components.
//!
//! Version metadata is fetched from official endpoints over HTTPS. Forge-like
//! installers are run with an argument list (never a shell). Actual installs
//! on every loader version are marked unverified in docs/FEATURE_PARITY.md
//! when not exercised in this environment; the parsing/compatibility logic is
//! covered by unit tests.

use crate::config::AppPaths;
use crate::download::{CancellationToken, DownloadItem, DownloadOptions, download_all};
use crate::hash::sha256_bytes;
use crate::instances::{Instance, InstanceKind, LoaderInfo, LoaderKind, PackFormat};
use crate::launch::{load_merged_version, merge_version_json};
use crate::manifest::VersionJson;
use anyhow::{Context, Result, bail};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AvailableLoader {
    pub kind: LoaderKind,
    pub version: String,
    pub stable: bool,
    pub mc_version: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompanionComponent {
    pub id: String,
    pub name: String,
    pub description: String,
    pub url: String,
    pub loader: LoaderKind,
    pub sha1: Option<String>,
    pub file_name: String,
    pub target_dir: &'static str,
}

impl CompanionComponent {
    pub fn target_dir(&self) -> &'static str {
        self.target_dir
    }
}

/// Loader/mc-version compatibility rules. Returns `Err` with a clear Chinese
/// reason for known incompatible combinations.
pub fn check_loader_compatibility(
    kind: LoaderKind,
    mc_version: &str,
    other_loaders: &[LoaderKind],
) -> Result<()> {
    if other_loaders.contains(&LoaderKind::OptiFine)
        && !matches!(kind, LoaderKind::Forge | LoaderKind::OptiFine)
    {
        bail!(
            "{} 不能与 OptiFine 直接同时安装（需要 OptiFabric 等兼容补丁，本启动器不自动组合）。",
            kind.label()
        );
    }
    if kind == LoaderKind::Cleanroom && mc_version != "1.12.2" {
        bail!("Cleanroom 仅支持 Minecraft 1.12.2，当前版本为 {mc_version}。");
    }
    if kind == LoaderKind::LiteLoader {
        // LiteLoader only targets legacy versions 1.5.2 through 1.12.2.
        if !is_legacy_version(mc_version) {
            bail!("LiteLoader 仅支持 1.5.2 到 1.12.2，当前版本为 {mc_version}。");
        }
    }
    if kind == LoaderKind::LegacyFabric && !is_legacy_fabric_version(mc_version) {
        bail!("Legacy Fabric 仅支持 1.7.10 至 1.13.2，当前版本为 {mc_version}；请改用 Fabric。");
    }
    if kind == LoaderKind::Fabric && is_pre_release_era(mc_version) {
        bail!("Fabric 不支持如此古老的版本 {mc_version}，请改用 Legacy Fabric。");
    }
    if kind == LoaderKind::Quilt {
        let Some((major, minor)) = parse_mc_major_minor(mc_version) else {
            bail!("Quilt 无法识别版本号 {mc_version}，不自动安装。");
        };
        if major == 1 && minor < 14 {
            bail!("Quilt 仅支持 1.14 及以上版本，{mc_version} 请改用 Fabric 或 Legacy Fabric。");
        }
    }
    if kind == LoaderKind::NeoForge {
        let Some((major, minor)) = parse_mc_major_minor(mc_version) else {
            bail!("NeoForge 无法识别版本号 {mc_version}，不自动安装。");
        };
        if major == 1 && minor < 20 {
            bail!("NeoForge 仅支持 1.20 及以上版本，{mc_version} 请改用 Forge。");
        }
    }
    Ok(())
}

fn parse_mc_major_minor(version: &str) -> Option<(u32, u32)> {
    if version.starts_with("1.") {
        let mut parts = version.split('.');
        let _ = parts.next()?;
        let minor = parts.next()?.split(['-', '_']).next()?.parse().ok()?;
        Some((1, minor))
    } else {
        // New year-based versions (26.x) are modern.
        let first = version.split('.').next()?.parse().ok()?;
        Some((first, 0))
    }
}

fn is_legacy_version(version: &str) -> bool {
    parse_mc_major_minor(version).is_some_and(|(major, minor)| major == 1 && minor <= 12)
}

fn is_legacy_fabric_version(version: &str) -> bool {
    if version.starts_with("1.13") {
        let snap = version.contains("pre") || version.contains("Pre");
        let _ = snap;
        return true;
    }
    parse_mc_major_minor(version)
        .is_some_and(|(major, minor)| major == 1 && (7..=12).contains(&minor))
}

fn is_pre_release_era(version: &str) -> bool {
    parse_mc_major_minor(version).is_some_and(|(major, minor)| major == 1 && minor < 14)
}

/// Parse a Maven `maven-metadata.xml` version list (used by Forge/NeoForge).
pub fn parse_maven_metadata_versions(xml: &str) -> Result<Vec<String>> {
    let mut versions = Vec::new();
    let mut rest = xml;
    while let Some(start) = rest.find("<version>") {
        let after = &rest[start + "<version>".len()..];
        let Some(end) = after.find("</version>") else {
            break;
        };
        versions.push(after[..end].trim().to_string());
        rest = &after[end + "</version>".len()..];
    }
    if versions.is_empty() {
        bail!("Maven 元数据中没有版本信息");
    }
    Ok(versions)
}

/// Filter Forge/NeoForge artifact versions for a Minecraft version. Forge uses
/// `<mc>-<forge>`, NeoForge uses `<mc>-<neoforge>` (or `1.20.1-47.x` etc.).
pub fn filter_forge_like_versions(
    kind: LoaderKind,
    mc_version: &str,
    all: &[String],
) -> Vec<String> {
    let prefix = format!("{mc_version}-");
    let mut versions: Vec<String> = all
        .iter()
        .filter(|v| v.starts_with(&prefix))
        .map(|v| v[prefix.len()..].to_string())
        .filter(|v| !v.contains("beta") && !v.contains("alpha"))
        .collect();
    // For NeoForge 1.20.2+ plain versions like 21.1.0 appear alongside legacy prefixes.
    if kind == LoaderKind::NeoForge {
        for v in all {
            if v.split('.')
                .next()
                .and_then(|n| n.parse::<u32>().ok())
                .is_some_and(|n| n >= 20)
                && !v.starts_with("1.")
                && !versions.contains(v)
            {
                // Compatibility for year-based/newer NeoForge lines is left to
                // the official installer; do not guess mapping.
                let _ = v;
            }
        }
    }
    versions.sort_by_key(|v| std::cmp::Reverse(version_sort_key(v)));
    versions.dedup();
    versions
}

fn version_sort_key(v: &str) -> Vec<u64> {
    v.split(['.', '-', '_'])
        .map(|part| part.parse::<u64>().unwrap_or(0))
        .collect()
}

#[derive(Clone, Debug, Deserialize)]
struct FabricLoaderEntry {
    version: String,
    #[serde(default)]
    stable: bool,
}

/// Fetch available loader versions from official metadata endpoints.
pub async fn fetch_loader_versions(
    client: &Client,
    kind: LoaderKind,
    mc_version: &str,
) -> Result<Vec<AvailableLoader>> {
    match kind {
        LoaderKind::Fabric | LoaderKind::LegacyFabric => {
            let base = if kind == LoaderKind::Fabric {
                "https://meta.fabricmc.net/v2/versions/loader"
            } else {
                "https://meta.legacyfabric.net/v2/versions/loader"
            };
            let url = format!("{base}/{mc_version}");
            let response = client
                .get(&url)
                .send()
                .await
                .context("无法获取 Fabric 加载器版本")?;
            if !response.status().is_success() {
                bail!("没有找到适用于 {mc_version} 的 {} 版本", kind.label());
            }
            let parsed: Vec<FabricLoaderEntry> =
                response.json().await.context("加载器元数据解析失败")?;
            Ok(parsed
                .into_iter()
                .map(|entry| AvailableLoader {
                    kind,
                    version: entry.version,
                    stable: entry.stable,
                    mc_version: mc_version.to_string(),
                })
                .collect())
        }
        LoaderKind::Quilt => {
            let url = "https://meta.quiltmc.org/v3/versions/loader";
            let response = client
                .get(url)
                .send()
                .await
                .context("无法获取 Quilt 加载器版本")?;
            if !response.status().is_success() {
                bail!("Quilt 元数据请求失败：HTTP {}", response.status());
            }
            let entries: Vec<FabricLoaderEntry> =
                response.json().await.context("Quilt 元数据解析失败")?;
            Ok(entries
                .into_iter()
                .filter(|_| true)
                .map(|entry| AvailableLoader {
                    kind,
                    version: entry.version,
                    stable: entry.stable,
                    mc_version: mc_version.to_string(),
                })
                .collect())
        }
        LoaderKind::Forge | LoaderKind::NeoForge => {
            let url = if kind == LoaderKind::NeoForge {
                "https://maven.neoforged.net/releases/net/neoforged/neoforge/maven-metadata.xml"
            } else {
                "https://maven.minecraftforge.net/net/minecraftforge/forge/maven-metadata.xml"
            };
            let response = client
                .get(url)
                .send()
                .await
                .context("无法获取 Forge/NeoForge 版本列表")?;
            if !response.status().is_success() {
                bail!("Maven 元数据请求失败：HTTP {}", response.status());
            }
            let xml = response.text().await?;
            let all = parse_maven_metadata_versions(&xml)?;
            let versions = filter_forge_like_versions(kind, mc_version, &all);
            if versions.is_empty() {
                bail!("没有找到适用于 {mc_version} 的 {} 正式版本", kind.label());
            }
            Ok(versions
                .into_iter()
                .map(|version| AvailableLoader {
                    kind,
                    version,
                    stable: true,
                    mc_version: mc_version.to_string(),
                })
                .collect())
        }
        LoaderKind::OptiFine => Ok(Vec::new()),
        LoaderKind::LiteLoader => Ok(Vec::new()),
        LoaderKind::Cleanroom => Ok(vec![AvailableLoader {
            kind,
            version: "latest".into(),
            stable: true,
            mc_version: "1.12.2".into(),
        }]),
        LoaderKind::Vanilla => Ok(Vec::new()),
    }
}

/// Parse Fabric/Quilt `profile/json` response into a version profile JSON.
pub fn parse_fabric_like_profile(
    profile: &serde_json::Value,
    mc_version: &str,
) -> Result<VersionJson> {
    let id = profile
        .get("id")
        .and_then(|v| v.as_str())
        .context("加载器档案缺少 id")?
        .to_string();
    let mut value = profile.clone();
    // Fabric meta returns a full profile already with inheritsFrom, libraries,
    // mainClass and arguments; ensure inheritsFrom points at the base version.
    if !value
        .get("inheritsFrom")
        .and_then(|v| v.as_str())
        .is_some_and(|s| !s.is_empty())
    {
        value["inheritsFrom"] = serde_json::Value::String(mc_version.to_string());
    }
    if !value.get("releaseTime").is_some() {
        value["releaseTime"] = serde_json::Value::String("1970-01-01T00:00:00+00:00".into());
    }
    if !value.get("time").is_some() {
        value["time"] = serde_json::Value::String("1970-01-01T00:00:00+00:00".into());
    }
    if !value.get("type").is_some() {
        value["type"] = serde_json::Value::String("release".into());
    }
    if value
        .get("mainClass")
        .and_then(|v| v.as_str())
        .is_none_or(|s| s.is_empty())
    {
        bail!("加载器档案缺少 mainClass");
    }
    let _ = id;
    let _ = merge_version_json;
    let _ = load_merged_version;
    Ok(serde_json::from_value(value)?)
}

/// Fetch a Fabric/Quilt loader profile JSON.
pub async fn fetch_fabric_like_profile(
    client: &Client,
    kind: LoaderKind,
    mc_version: &str,
    loader_version: &str,
) -> Result<VersionJson> {
    let url = match kind {
        LoaderKind::Fabric => format!(
            "https://meta.fabricmc.net/v2/versions/loader/{mc_version}/{loader_version}/profile/json"
        ),
        LoaderKind::LegacyFabric => format!(
            "https://meta.legacyfabric.net/v2/versions/loader/{mc_version}/{loader_version}/profile/json"
        ),
        LoaderKind::Quilt => format!(
            "https://meta.quiltmc.org/v3/versions/loader/{mc_version}/{loader_version}/profile/json"
        ),
        _ => bail!("{} 不使用元数据档案安装", kind.label()),
    };
    let response = client
        .get(&url)
        .send()
        .await
        .context("无法获取加载器档案")?;
    if !response.status().is_success() {
        bail!("加载器档案请求失败：HTTP {}", response.status());
    }
    let profile: serde_json::Value = response.json().await.context("加载器档案解析失败")?;
    parse_fabric_like_profile(&profile, mc_version)
}

/// Build the Forge/NeoForge installer URL for a version. All artifacts come
/// from the official Maven repositories.
pub fn forge_installer_url(kind: LoaderKind, mc_version: &str, version: &str) -> Result<String> {
    match kind {
        LoaderKind::Forge => Ok(format!(
            "https://maven.minecraftforge.net/net/minecraftforge/forge/{mc_version}-{version}/forge-{mc_version}-{version}-installer.jar"
        )),
        LoaderKind::NeoForge => {
            let artifact = if version.starts_with(&format!("{mc_version}-")) {
                version.to_string()
            } else {
                format!("{mc_version}-{version}")
            };
            Ok(format!(
                "https://maven.neoforged.net/releases/net/neoforged/neoforge/{artifact}/neoforge-{artifact}-installer.jar"
            ))
        }
        _ => bail!("{} 不是 Forge 类安装器", kind.label()),
    }
}

/// Install a loader profile into `versions_dir` given its JSON and libraries to
/// download. Returns the new profile version id.
#[allow(clippy::too_many_arguments)]
pub async fn install_profile_json(
    client: &Client,
    versions_dir: &Path,
    libraries_dir: &Path,
    profile: &VersionJson,
    mc_version: &str,
    loader: LoaderKind,
    loader_version: &str,
    token: &CancellationToken,
) -> Result<String> {
    let profile_id = profile.id.clone();
    let version_dir = versions_dir.join(&profile_id);
    std::fs::create_dir_all(&version_dir)?;
    let json_path = version_dir.join(format!("{profile_id}.json"));
    let json_bytes = serde_json::to_vec_pretty(profile)?;
    // Save profile first so a cancelled download can resume later.
    crate::hash::atomic_write(&json_path, &json_bytes)?;

    // Download loader libraries with SHA-1 verification when provided.
    let mut items = Vec::new();
    for lib in &profile.libraries {
        if let Some(artifact) = crate::launch::library_artifact(lib) {
            if artifact.sha1.is_empty() || artifact.url.is_empty() {
                continue;
            }
            let dest = crate::paths::safe_join(libraries_dir, &artifact.path)?;
            items.push(
                DownloadItem::new(artifact.url.clone(), dest, artifact.sha1.clone())
                    .with_size(artifact.size)
                    .with_label(format!("库 {}", lib.name)),
            );
        }
    }
    if !items.is_empty() {
        let summary = download_all(client, items, &DownloadOptions::default(), token, None).await;
        if !summary.failed.is_empty() || summary.cancelled {
            bail!(
                "加载器依赖库下载失败：{}",
                summary
                    .failed
                    .first()
                    .map(|(_, e)| e.clone())
                    .unwrap_or_else(|| "已取消".into())
            );
        }
    }
    let _ = mc_version;
    let _ = loader_version;
    let _ = loader;
    Ok(profile_id)
}

/// Install Forge/NeoForge by downloading and executing the official installer.
/// The installer is run with an explicit argument list (no shell). This is
/// only allowed after the user confirms (caller shows the prompt).
#[allow(clippy::too_many_arguments)]
pub async fn run_forge_like_installer(
    client: &Client,
    paths: &AppPaths,
    kind: LoaderKind,
    mc_version: &str,
    version: &str,
    java: &Path,
    game_dir: &Path,
    token: &CancellationToken,
) -> Result<String> {
    let url = forge_installer_url(kind, mc_version, version)?;
    let installer_dir = paths.cache_dir.join("installers");
    std::fs::create_dir_all(&installer_dir)?;
    let file_name = url
        .rsplit('/')
        .next()
        .unwrap_or("installer.jar")
        .to_string();
    let installer_path = installer_dir.join(&file_name);
    // Fetch the official SHA-1 sidecar published next to the installer.
    let sha_url = format!("{url}.sha1");
    let sha_text = client
        .get(&sha_url)
        .send()
        .await
        .context("无法获取安装器校验值")?
        .error_for_status()
        .context("安装器校验值文件不可用")?
        .text()
        .await?;
    let expected_sha1 = sha_text
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_lowercase();
    if expected_sha1.len() != 40 || !expected_sha1.chars().all(|c| c.is_ascii_hexdigit()) {
        bail!("安装器 SHA-1 校验值格式无效");
    }
    let item = DownloadItem::new(url.clone(), &installer_path, expected_sha1)
        .with_label(format!("{} 安装器", kind.label()));
    let summary = download_all(client, vec![item], &DownloadOptions::default(), token, None).await;
    if !summary.failed.is_empty() || summary.cancelled {
        bail!("安装器下载失败");
    }
    let output = tokio::process::Command::new(java)
        .arg("-jar")
        .arg(&installer_path)
        .arg("--installClient")
        .arg(game_dir)
        .output()
        .await
        .context("无法运行加载器安装器")?;
    if !output.status.success() {
        bail!(
            "加载器安装器退出码 {}：{}",
            output.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&output.stderr)
        );
    }
    // Determine the installed profile id.
    Ok(format!("{mc_version}-{kind:?}-{version}").to_lowercase())
}

/// Install a loader chosen by the user into an instance. Fabric-like loaders
/// download and save the profile; Forge-like loaders require `run_installer`
/// to be true (the UI asks for confirmation first).
#[allow(clippy::too_many_arguments)]
pub async fn install_loader(
    client: &Client,
    paths: &AppPaths,
    game_root: &Path,
    instance: &mut Instance,
    kind: LoaderKind,
    loader_version: &str,
    existing_loaders: &[LoaderKind],
    run_installer: bool,
    java: Option<&Path>,
    token: &CancellationToken,
) -> Result<LoaderInfo> {
    let mc_version = instance.base_version.clone();
    check_loader_compatibility(kind, &mc_version, existing_loaders)?;
    let versions_dir = game_root.join("versions");
    let libraries_dir = game_root.join("libraries");
    let info = match kind {
        LoaderKind::Fabric | LoaderKind::Quilt | LoaderKind::LegacyFabric => {
            let profile =
                fetch_fabric_like_profile(client, kind, &mc_version, loader_version).await?;
            let profile_id = install_profile_json(
                client,
                &versions_dir,
                &libraries_dir,
                &profile,
                &mc_version,
                kind,
                loader_version,
                token,
            )
            .await?;
            LoaderInfo {
                kind,
                version: loader_version.to_string(),
                profile_version_id: profile_id.clone(),
                parent_version: mc_version.clone(),
                additional_components: vec![],
            }
        }
        LoaderKind::Forge | LoaderKind::NeoForge => {
            if !run_installer {
                bail!("安装 {} 需要先确认运行官方安装器", kind.label());
            }
            let java = java.context("未选择 Java，无法运行安装器")?;
            let profile_id = run_forge_like_installer(
                client,
                paths,
                kind,
                &mc_version,
                loader_version,
                java,
                game_root,
                token,
            )
            .await?;
            LoaderInfo {
                kind,
                version: loader_version.to_string(),
                profile_version_id: profile_id,
                parent_version: mc_version.clone(),
                additional_components: vec![],
            }
        }
        LoaderKind::OptiFine | LoaderKind::LiteLoader | LoaderKind::Cleanroom => {
            bail!(
                "{} 需要对应的官方安装包；请使用“从本地安装包安装”选择下载好的安装器，本启动器不会自动抓取第三方镜像。",
                kind.label()
            );
        }
        LoaderKind::Vanilla => bail!("原版不需要安装加载器"),
    };
    instance.version_id = info.profile_version_id.clone();
    instance.loader = Some(info.clone());
    instance.kind = Some(InstanceKind::Modded);
    Ok(info)
}

/// Companion components offered after choosing a loader (Fabric API, QSL...).
#[allow(clippy::too_many_arguments)]
pub fn companion_components(kind: LoaderKind, mc_version: &str) -> Vec<CompanionComponent> {
    match kind {
        LoaderKind::Fabric => vec![CompanionComponent {
            id: "fabric-api".into(),
            name: "Fabric API".into(),
            description: "大多数 Fabric 模组依赖的基础 API。".into(),
            url: format!(
                "https://api.modrinth.com/v2/project/P7dR8mSH/version?loaders=[\"fabric\"]&game_versions=[\"{mc_version}\"]"
            ),
            loader: LoaderKind::Fabric,
            sha1: None,
            file_name: "fabric-api.jar".into(),
            target_dir: "mods",
        }],
        LoaderKind::Quilt => vec![CompanionComponent {
            id: "qsl".into(),
            name: "Quilt Standard Libraries".into(),
            description: "Quilt 模组的标准库。".into(),
            url: "https://api.modrinth.com/v2/project/qsl/version".into(),
            loader: LoaderKind::Quilt,
            sha1: None,
            file_name: "qsl.jar".into(),
            target_dir: "mods",
        }],
        _ => Vec::new(),
    }
}

/// Install a local loader installer file (jar/tar/zip) by verification of file
/// type; for jars we record the file path and require the caller to run it
/// through the same explicit installer path. Returns the local path.
pub fn accept_local_installer(path: &Path, java: &Path) -> Result<std::process::Command> {
    let bytes =
        std::fs::read(path).with_context(|| format!("无法读取安装包 {}", path.display()))?;
    if bytes.len() < 4 || &bytes[..2] != b"PK" {
        bail!("本地安装包不是有效的 jar/zip 文件");
    }
    let digest = sha256_bytes(&bytes);
    let _ = digest;
    let mut command = std::process::Command::new(java);
    command.arg("-jar").arg(path);
    Ok(command)
}

/// Export/record the installed loader component id used in the version JSON.
pub fn loader_profile_id(kind: LoaderKind, mc_version: &str, loader_version: &str) -> String {
    match kind {
        LoaderKind::Fabric => format!("fabric-loader-{loader_version}-{mc_version}"),
        LoaderKind::Quilt => format!("quilt-loader-{loader_version}-{mc_version}"),
        LoaderKind::LegacyFabric => format!("legacyfabric-loader-{loader_version}-{mc_version}"),
        LoaderKind::Forge => format!("{mc_version}-forge-{loader_version}"),
        LoaderKind::NeoForge => format!("neoforge-{mc_version}-{loader_version}"),
        LoaderKind::OptiFine => format!("{mc_version}-OptiFine_{loader_version}"),
        LoaderKind::LiteLoader => format!("{mc_version}-LiteLoader-{loader_version}"),
        LoaderKind::Cleanroom => format!("{mc_version}-cleanroom-{loader_version}"),
        LoaderKind::Vanilla => mc_version.to_string(),
    }
}

/// Pack format guess from the presence of manifest files (used by modpacks).
pub fn pack_format_for_instance(instance: &Instance) -> Option<PackFormat> {
    match &instance.kind {
        Some(InstanceKind::Modpack { format }) => Some(*format),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compatibility_blocks_known_bad_combinations() {
        assert!(check_loader_compatibility(LoaderKind::Cleanroom, "1.12.2", &[]).is_ok());
        assert!(check_loader_compatibility(LoaderKind::Cleanroom, "1.21", &[]).is_err());
        assert!(check_loader_compatibility(LoaderKind::LiteLoader, "1.12.2", &[]).is_ok());
        assert!(check_loader_compatibility(LoaderKind::LiteLoader, "1.21", &[]).is_err());
        assert!(check_loader_compatibility(LoaderKind::LegacyFabric, "1.7.10", &[]).is_ok());
        assert!(check_loader_compatibility(LoaderKind::LegacyFabric, "1.21", &[]).is_err());
        assert!(check_loader_compatibility(LoaderKind::Fabric, "1.12.2", &[]).is_err());
        assert!(check_loader_compatibility(LoaderKind::Fabric, "1.21", &[]).is_ok());
        assert!(check_loader_compatibility(LoaderKind::Quilt, "1.13.2", &[]).is_err());
        assert!(check_loader_compatibility(LoaderKind::Quilt, "1.21", &[]).is_ok());
        assert!(check_loader_compatibility(LoaderKind::NeoForge, "1.19.4", &[]).is_err());
        assert!(check_loader_compatibility(LoaderKind::NeoForge, "1.21", &[]).is_ok());
        assert!(
            check_loader_compatibility(LoaderKind::Fabric, "1.21", &[LoaderKind::OptiFine])
                .is_err()
        );
        assert!(
            check_loader_compatibility(LoaderKind::Forge, "1.21", &[LoaderKind::OptiFine]).is_ok()
        );
    }

    #[test]
    fn parses_maven_metadata_and_filters_versions() {
        let xml = r#"<metadata><versioning><versions>
            <version>1.20.1-47.2.0</version>
            <version>1.21-51.0.20</version>
            <version>1.21-51.0.9</version>
            <version>1.21-beta</version>
            <version>1.20.4-49.0.1</version>
        </versions></versioning></metadata>"#;
        let all = parse_maven_metadata_versions(xml).unwrap();
        assert_eq!(all.len(), 5);
        let filtered = filter_forge_like_versions(LoaderKind::Forge, "1.21", &all);
        assert_eq!(filtered, vec!["51.0.20".to_string(), "51.0.9".to_string()]);
        assert!(parse_maven_metadata_versions("<metadata></metadata>").is_err());
    }

    #[test]
    fn parses_fabric_profile_json_and_inherits_parent() {
        let profile = serde_json::json!({
            "id": "fabric-loader-0.16.0-1.21",
            "inheritsFrom": "1.21",
            "mainClass": "net.fabricmc.loader.impl.launch.knot.KnotClient",
            "libraries": [
                {"name":"net.fabricmc:fabric-loader:0.16.0","url":"https://maven.fabricmc.net/","sha1":"abc","size":10}
            ],
            "arguments": {"game": [], "jvm": ["-DFabricMcEmu=net.minecraft.client.main.Main"]}
        });
        let parsed = parse_fabric_like_profile(&profile, "1.21").unwrap();
        assert_eq!(parsed.inherits_from.as_deref(), Some("1.21"));
        assert_eq!(
            parsed.main_class,
            "net.fabricmc.loader.impl.launch.knot.KnotClient"
        );
        assert_eq!(parsed.libraries.len(), 1);
        let missing = serde_json::json!({"id": "x", "arguments": {}});
        assert!(parse_fabric_like_profile(&missing, "1.21").is_err());
    }

    #[test]
    fn builds_official_installer_urls_and_profile_ids() {
        assert_eq!(
            forge_installer_url(LoaderKind::Forge, "1.21", "51.0.20").unwrap(),
            "https://maven.minecraftforge.net/net/minecraftforge/forge/1.21-51.0.20/forge-1.21-51.0.20-installer.jar"
        );
        assert_eq!(
            forge_installer_url(LoaderKind::NeoForge, "1.21", "51.0.20").unwrap(),
            "https://maven.neoforged.net/releases/net/neoforged/neoforge/1.21-51.0.20/neoforge-1.21-51.0.20-installer.jar"
        );
        assert!(forge_installer_url(LoaderKind::Fabric, "1.21", "0.16").is_err());
        assert_eq!(
            loader_profile_id(LoaderKind::Fabric, "1.21", "0.16.0"),
            "fabric-loader-0.16.0-1.21"
        );
    }

    #[test]
    fn companion_components_match_loader() {
        let fabric = companion_components(LoaderKind::Fabric, "1.21");
        assert_eq!(fabric.len(), 1);
        assert_eq!(fabric[0].id, "fabric-api");
        assert!(companion_components(LoaderKind::Vanilla, "1.21").is_empty());
    }
}
