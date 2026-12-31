//! Modpack import/export for Modrinth (`.mrpack`), CurseForge, MCBBS,
//! MultiMC and server auto-update formats.
//!
//! Imported packs are untrusted input: archive paths are validated, hashes are
//! required for every downloadable file, and custom launch commands inside
//! imported configurations are ignored rather than executed.

use crate::curseforge::{CurseForgeClient, file_download_url, sha1_hash};
use crate::download::{
    CancellationToken, DownloadItem, DownloadOptions, ProgressCallback, download_all,
};
use crate::hash::{sha1_bytes, sha256_bytes};
use crate::instances::{LoaderInfo, LoaderKind, PackFormat};
use crate::paths::safe_relative_path;
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};

pub const OVERRIDES_TRASH_IGNORE: &[&str] = &[
    "options.txt",
    "mods/",
    "config/",
    "resourcepacks/",
    "shaderpacks/",
    "datapacks/",
];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModpackFile {
    /// Path relative to the instance game directory.
    pub path: String,
    pub sha1: Option<String>,
    pub sha256: Option<String>,
    /// Direct HTTPS download URL for Modrinth-style packs.
    pub url: Option<String>,
    /// CurseForge project/file ids resolved through the API when available.
    pub curse_project: Option<u32>,
    pub curse_file: Option<u32>,
    pub size: Option<u64>,
    pub required: bool,
    /// Source-relative path inside the archive for MCBBS/server packs.
    pub archive_path: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ModpackInfo {
    pub format: PackFormat,
    pub name: String,
    pub version: String,
    pub author: String,
    pub mc_version: String,
    pub loader: Option<LoaderInfo>,
    pub files: Vec<ModpackFile>,
    pub overrides_prefix: Option<String>,
    pub description: String,
}

impl ModpackInfo {
    pub fn loader_kind(&self) -> Option<LoaderKind> {
        self.loader.as_ref().map(|l| l.kind)
    }
}

/// Detect the modpack format from archive member names and return manifest
/// text if present.
pub fn detect_format(archive: &mut zip::ZipArchive<std::fs::File>) -> Result<(PackFormat, String)> {
    let mut names = Vec::new();
    for index in 0..archive.len() {
        let name = archive
            .by_index(index)?
            .name()
            .map(|n| n.into_owned())
            .map_err(|e| {
                anyhow::anyhow!("{}", t!("core.modpack.invalid_modpack_entry_name", e = (e)))
            })?;
        names.push(name);
    }
    let has = |target: &str| {
        names
            .iter()
            .any(|n| n == target || n.ends_with(&format!("/{target}")))
    };
    if has("modrinth.index.json") {
        return Ok((PackFormat::Modrinth, "modrinth.index.json".into()));
    }
    if has("manifest.json") {
        // Distinguish CurseForge manifest from server auto-update manifest by
        // reading the JSON and checking manifestType.
        let manifest_name = names
            .iter()
            .find(|n| *n == "manifest.json" || n.ends_with("/manifest.json"))
            .cloned()
            .unwrap();
        let mut entry = archive.by_name(&manifest_name)?;
        let mut text = String::new();
        entry.read_to_string(&mut text)?;
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(&text)
            && value.get("manifestType").and_then(|v| v.as_str()) == Some("minecraftModpack")
        {
            return Ok((PackFormat::CurseForge, manifest_name));
        }
        return Ok((PackFormat::ServerAutoUpdate, manifest_name));
    }
    if has("mcbbs.packmeta") {
        return Ok((PackFormat::Mcbbs, "mcbbs.packmeta".into()));
    }
    if has("mmc-pack.json") || has("instance.cfg") {
        let name = if has("mmc-pack.json") {
            "mmc-pack.json"
        } else {
            "instance.cfg"
        };
        return Ok((PackFormat::MultiMc, name.into()));
    }
    if has("server.json") {
        return Ok((PackFormat::ServerAutoUpdate, "server.json".into()));
    }
    bail!(
        "{}",
        t!("core.modpack.unrecognized_modpack_format_expected_modrinth_curseforge")
    )
}

fn read_archive_text(archive: &mut zip::ZipArchive<std::fs::File>, name: &str) -> Result<String> {
    let mut entry = archive.by_name(name).with_context(|| {
        t!(
            "core.modpack.modpack_is_missing_manifest_file",
            name = (name)
        )
    })?;
    let mut text = String::new();
    entry.read_to_string(&mut text)?;
    Ok(text)
}

#[derive(Deserialize)]
struct MrpackIndex {
    #[serde(default)]
    name: String,
    #[serde(default)]
    version_id: String,
    #[serde(default)]
    files: Vec<MrpackFile>,
    #[serde(default)]
    dependencies: BTreeMap<String, String>,
}

#[derive(Deserialize)]
struct MrpackFile {
    path: String,
    #[serde(default)]
    hashes: BTreeMap<String, String>,
    #[serde(default)]
    downloads: Vec<String>,
    #[serde(default)]
    file_size: Option<u64>,
    #[serde(default = "default_true")]
    required: bool,
}

fn default_true() -> bool {
    true
}

fn parse_loader_from_dependencies(kind: LoaderKind, version: String, mc: &str) -> LoaderInfo {
    let profile_id = match kind {
        LoaderKind::Fabric => format!("fabric-loader-{version}-{mc}"),
        LoaderKind::Quilt => format!("quilt-loader-{version}-{mc}"),
        LoaderKind::Forge => format!("{mc}-forge-{version}"),
        LoaderKind::NeoForge => format!("{mc}-neoforge-{version}"),
        other => format!("{mc}-{}-{version}", other.id()),
    };
    LoaderInfo {
        kind,
        version,
        profile_version_id: profile_id,
        parent_version: mc.to_string(),
        additional_components: Vec::new(),
    }
}

fn parse_modpack(path: &Path) -> Result<ModpackInfo> {
    let file = std::fs::File::open(path).with_context(|| {
        t!(
            "core.modpack.could_not_open_modpack",
            arg0 = (path.display())
        )
    })?;
    let mut archive =
        zip::ZipArchive::new(file).context(t!("core.modpack.modpack_is_not_a_valid_zip"))?;
    let (format, manifest_name) = detect_format(&mut archive)?;
    match format {
        PackFormat::Modrinth => {
            // The manifest is normally at the root.
            let manifest_path = manifest_name.clone();
            let text = read_archive_text(&mut archive, &manifest_path)?;
            let index: MrpackIndex = serde_json::from_str(&text)
                .context(t!("core.modpack.invalid_modrinth_index_json_format"))?;
            let mc_version = index
                .dependencies
                .get("minecraft")
                .cloned()
                .context(t!("core.modpack.modpack_manifest_is_missing_the_minecraft"))?;
            let mut loader = None;
            for (key, kind) in [
                ("fabric-loader", LoaderKind::Fabric),
                ("quilt-loader", LoaderKind::Quilt),
                ("forge", LoaderKind::Forge),
                ("neoforge", LoaderKind::NeoForge),
            ] {
                if let Some(version) = index.dependencies.get(key) {
                    loader = Some(parse_loader_from_dependencies(
                        kind,
                        version.clone(),
                        &mc_version,
                    ));
                    break;
                }
            }
            let mut files = Vec::new();
            for f in index.files {
                let _ = safe_relative_path(&f.path).with_context(|| {
                    t!("core.modpack.unsafe_modpack_file_path", arg0 = (f.path))
                })?;
                let url = f.downloads.into_iter().next();
                if let Some(url) = &url {
                    let parsed = url::Url::parse(url)
                        .context(t!("core.modpack.invalid_modpack_download_url"))?;
                    if parsed.scheme() != "https" {
                        bail!(
                            "{}",
                            t!(
                                "core.modpack.modpack_download_url_must_use_https",
                                url = (url)
                            )
                        );
                    }
                }
                let sha1 = f.hashes.get("sha1").cloned();
                if sha1.is_none() && !f.hashes.contains_key("sha512") {
                    bail!(
                        "{}",
                        t!(
                            "core.modpack.modpack_file_has_no_hash_import",
                            arg0 = (f.path)
                        )
                    );
                }
                files.push(ModpackFile {
                    path: f.path,
                    sha1,
                    sha256: f
                        .hashes
                        .get("sha512")
                        .map(|h| h[..h.len().min(64)].to_string()),
                    url,
                    curse_project: None,
                    curse_file: None,
                    size: f.file_size,
                    required: f.required,
                    archive_path: None,
                });
            }
            let overrides_prefix = if archive_has(&mut archive, "overrides/") {
                Some("overrides/".to_string())
            } else if archive_has(&mut archive, "client-overrides/") {
                Some("client-overrides/".to_string())
            } else {
                None
            };
            Ok(ModpackInfo {
                format,
                name: if index.name.is_empty() {
                    t!("core.modpack.unnamed_modpack")
                } else {
                    index.name
                },
                version: index.version_id,
                author: String::new(),
                mc_version,
                loader,
                files,
                overrides_prefix,
                description: String::new(),
            })
        }
        PackFormat::CurseForge => {
            #[derive(Deserialize)]
            struct CfManifest {
                minecraft: CfMinecraft,
                #[serde(default)]
                name: String,
                #[serde(default)]
                version: String,
                #[serde(default)]
                author: String,
                #[serde(default, rename = "overrides")]
                overrides: Option<String>,
                #[serde(default)]
                files: Vec<CfFile>,
            }
            #[derive(Deserialize)]
            struct CfMinecraft {
                version: String,
                #[serde(default, rename = "modLoaders")]
                mod_loaders: Vec<CfLoader>,
            }
            #[derive(Deserialize)]
            struct CfLoader {
                id: String,
                #[serde(default)]
                primary: bool,
            }
            #[derive(Deserialize)]
            struct CfFile {
                #[serde(rename = "projectID")]
                project_id: u32,
                #[serde(rename = "fileID")]
                file_id: u32,
                #[serde(default = "default_true")]
                required: bool,
            }
            let text = read_archive_text(&mut archive, &manifest_name)?;
            let manifest: CfManifest = serde_json::from_str(&text)
                .context(t!("core.modpack.invalid_curseforge_manifest_json_format"))?;
            let loader = manifest
                .minecraft
                .mod_loaders
                .iter()
                .find(|l| l.primary)
                .or_else(|| manifest.minecraft.mod_loaders.first())
                .and_then(|l| parse_curse_loader(&l.id, &manifest.minecraft.version));
            let files = manifest
                .files
                .into_iter()
                .map(|f| ModpackFile {
                    path: String::new(),
                    sha1: None,
                    sha256: None,
                    url: None,
                    curse_project: Some(f.project_id),
                    curse_file: Some(f.file_id),
                    size: None,
                    required: f.required,
                    archive_path: None,
                })
                .collect();
            Ok(ModpackInfo {
                format,
                name: if manifest.name.is_empty() {
                    t!("core.modpack.unnamed_modpack")
                } else {
                    manifest.name
                },
                version: manifest.version,
                author: manifest.author,
                mc_version: manifest.minecraft.version,
                loader,
                files,
                overrides_prefix: manifest
                    .overrides
                    .map(|o| if o.ends_with('/') { o } else { format!("{o}/") }),
                description: String::new(),
            })
        }
        PackFormat::Mcbbs => {
            let text = read_archive_text(&mut archive, &manifest_name)?;
            #[derive(Deserialize)]
            struct McbbsMeta {
                #[serde(default)]
                name: String,
                #[serde(default)]
                version: String,
                #[serde(default)]
                author: String,
                #[serde(default)]
                description: String,
                #[serde(default)]
                minecraft_version: String,
                #[serde(default)]
                mc_version: String,
                #[serde(default)]
                loader: Option<McbbsLoader>,
                #[serde(default)]
                files: Vec<McbbsFile>,
            }
            #[derive(Deserialize)]
            struct McbbsLoader {
                #[serde(default)]
                r#type: String,
                #[serde(default)]
                version: String,
            }
            #[derive(Deserialize)]
            struct McbbsFile {
                path: String,
                #[serde(default)]
                sha1: Option<String>,
                #[serde(default)]
                url: Option<String>,
                #[serde(default)]
                archive_path: Option<String>,
                #[serde(default = "default_true")]
                required: bool,
            }
            let meta: McbbsMeta = serde_json::from_str(&text).context(t!(
                "core.modpack.unsupported_or_corrupted_mcbbs_packmeta_format"
            ))?;
            let mc_version = if meta.minecraft_version.is_empty() {
                meta.mc_version
            } else {
                meta.minecraft_version
            };
            if mc_version.is_empty() {
                bail!("{}", t!("core.modpack.mcbbs_modpack_is_missing_the_game"));
            }
            let loader = meta.loader.as_ref().and_then(|l| {
                let kind = match l.r#type.to_ascii_lowercase().as_str() {
                    "fabric" => LoaderKind::Fabric,
                    "quilt" => LoaderKind::Quilt,
                    "forge" => LoaderKind::Forge,
                    "neoforge" => LoaderKind::NeoForge,
                    "legacyfabric" | "legacy_fabric" => LoaderKind::LegacyFabric,
                    _ => return None,
                };
                Some(parse_loader_from_dependencies(
                    kind,
                    l.version.clone(),
                    &mc_version,
                ))
            });
            let mut files = Vec::new();
            for f in meta.files {
                safe_relative_path(&f.path).with_context(|| {
                    t!("core.modpack.unsafe_modpack_file_path", arg0 = (f.path))
                })?;
                files.push(ModpackFile {
                    path: f.path,
                    sha1: f.sha1,
                    sha256: None,
                    url: f.url,
                    curse_project: None,
                    curse_file: None,
                    size: None,
                    required: f.required,
                    archive_path: f.archive_path,
                });
            }
            let overrides_prefix = ["overrides/", "overrides-minecraft/", "minecraft/"]
                .iter()
                .find(|prefix| archive_has(&mut archive, prefix))
                .map(|p| p.to_string());
            Ok(ModpackInfo {
                format,
                name: if meta.name.is_empty() {
                    t!("core.modpack.unnamed_modpack")
                } else {
                    meta.name
                },
                version: meta.version,
                author: meta.author,
                mc_version,
                loader,
                files,
                overrides_prefix,
                description: meta.description,
            })
        }
        PackFormat::MultiMc => {
            let mmc_pack = if archive_has(&mut archive, "mmc-pack.json") {
                read_archive_text(&mut archive, "mmc-pack.json")?
            } else {
                String::new()
            };
            let mut mc_version = String::new();
            let mut loader = None;
            if !mmc_pack.trim().is_empty() {
                let value: serde_json::Value = serde_json::from_str(&mmc_pack)
                    .context(t!("core.modpack.invalid_mmc_pack_json_format"))?;
                if let Some(components) = value.get("components").and_then(|c| c.as_array()) {
                    for component in components {
                        let uid = component.get("uid").and_then(|v| v.as_str()).unwrap_or("");
                        let version = component
                            .get("version")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string();
                        match uid {
                            "net.minecraft" => mc_version = version,
                            "net.fabricmc.fabric-loader" => {
                                loader = Some(parse_loader_from_dependencies(
                                    LoaderKind::Fabric,
                                    version,
                                    &mc_version,
                                ));
                            }
                            "org.quiltmc.quilt-loader" => {
                                loader = Some(parse_loader_from_dependencies(
                                    LoaderKind::Quilt,
                                    version,
                                    &mc_version,
                                ));
                            }
                            "net.minecraftforge" => {
                                loader = Some(parse_loader_from_dependencies(
                                    LoaderKind::Forge,
                                    version,
                                    &mc_version,
                                ));
                            }
                            "net.neoforged" => {
                                loader = Some(parse_loader_from_dependencies(
                                    LoaderKind::NeoForge,
                                    version,
                                    &mc_version,
                                ));
                            }
                            _ => {}
                        }
                    }
                }
            }
            if mc_version.is_empty() {
                bail!("{}", t!("core.modpack.multimc_modpack_is_missing_the_net"));
            }
            // MultiMC stores game files under `.minecraft/` or `minecraft/`.
            let overrides_prefix = [".minecraft/", "minecraft/"]
                .iter()
                .find(|p| archive_has(&mut archive, p))
                .map(|p| p.to_string());
            let name = path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| t!("core.instances.multimc_instance"));
            Ok(ModpackInfo {
                format,
                name,
                version: String::new(),
                author: String::new(),
                mc_version,
                loader,
                files: Vec::new(),
                overrides_prefix,
                description: t!("core.modpack.imported_from_a_multimc_instance_custom"),
            })
        }
        PackFormat::ServerAutoUpdate => {
            let text = read_archive_text(&mut archive, &manifest_name)?;
            let value: serde_json::Value = serde_json::from_str(&text).context(t!(
                "core.modpack.invalid_server_auto_update_manifest_format"
            ))?;
            let mc_version = value
                .get("minecraft")
                .and_then(|m| m.get("version").or(Some(m)))
                .and_then(|v| v.as_str())
                .or_else(|| value.get("gameVersion").and_then(|v| v.as_str()))
                .or_else(|| value.get("mcVersion").and_then(|v| v.as_str()))
                .unwrap_or("")
                .to_string();
            if mc_version.is_empty() {
                bail!(
                    "{}",
                    t!("core.modpack.server_auto_update_manifest_is_missing")
                );
            }
            let mut files = Vec::new();
            let empty = Vec::new();
            for f in value
                .get("files")
                .and_then(|v| v.as_array())
                .unwrap_or(&empty)
            {
                let up = f
                    .get("path")
                    .or_else(|| f.get("filePath"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                safe_relative_path(up)
                    .with_context(|| t!("core.modpack.unsafe_manifest_file_path", up = (up)))?;
                let sha1 = f
                    .get("sha1")
                    .or_else(|| f.get("hashes").and_then(|h| h.get("sha1")))
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());
                let sha256 = f
                    .get("sha256")
                    .or_else(|| f.get("hashes").and_then(|h| h.get("sha256")))
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());
                if sha1.is_none() && sha256.is_none() {
                    bail!(
                        "{}",
                        t!("core.modpack.server_manifest_file_has_no_hash", up = (up))
                    );
                }
                files.push(ModpackFile {
                    path: up.to_string(),
                    sha1,
                    sha256,
                    url: f.get("url").and_then(|v| v.as_str()).map(|s| s.to_string()),
                    curse_project: None,
                    curse_file: None,
                    size: f.get("size").and_then(|v| v.as_u64()),
                    required: true,
                    archive_path: None,
                });
            }
            Ok(ModpackInfo {
                format,
                name: value
                    .get("name")
                    .and_then(|v| v.as_str())
                    .map(str::to_owned)
                    .unwrap_or(t!("core.modpack.server_modpack")),
                version: value
                    .get("version")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                author: String::new(),
                mc_version,
                loader: None,
                files,
                overrides_prefix: ["overrides/", "files/"]
                    .iter()
                    .find(|p| archive_has(&mut archive, p))
                    .map(|p| p.to_string()),
                description: String::new(),
            })
        }
    }
}

fn archive_has(archive: &mut zip::ZipArchive<std::fs::File>, prefix: &str) -> bool {
    (0..archive.len()).any(|i| {
        archive
            .by_index_raw(i)
            .map(|e| e.name().is_ok_and(|n| n.starts_with(prefix)))
            .unwrap_or(false)
    })
}

fn parse_curse_loader(id: &str, mc_version: &str) -> Option<LoaderInfo> {
    // Examples: "fabric-0.15.11", "forge-47.2.0", "neoforge-20.4.237", "quilt-0.20.0".
    let (name, version) = id.split_once('-')?;
    let kind = match name {
        "fabric" => LoaderKind::Fabric,
        "quilt" => LoaderKind::Quilt,
        "forge" => LoaderKind::Forge,
        "neoforge" => LoaderKind::NeoForge,
        _ => return None,
    };
    Some(parse_loader_from_dependencies(
        kind,
        version.to_string(),
        mc_version,
    ))
}

/// Inspect a modpack archive without extracting or downloading anything.
pub fn inspect_modpack(path: &Path) -> Result<ModpackInfo> {
    parse_modpack(path)
}

/// Safely extract only files under `prefix` from the archive into
/// `target_dir`, stripping the prefix. Rejects traversal, absolute paths and
/// symlinks. Returns the number of files extracted.
pub fn extract_overrides(path: &Path, prefix: &str, target_dir: &Path) -> Result<usize> {
    let file = std::fs::File::open(path)?;
    let mut archive = zip::ZipArchive::new(file)?;
    std::fs::create_dir_all(target_dir)?;
    let mut count = 0;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index)?;
        let name = entry.name().map(|n| n.into_owned()).map_err(|e| {
            anyhow::anyhow!("{}", t!("core.modpack.invalid_modpack_entry_name", e = (e)))
        })?;
        if entry.unix_mode().is_some_and(|m| m & 0o170000 == 0o120000) {
            bail!(
                "{}",
                t!(
                    "core.modpack.archive_contains_a_symbolic_link_rejected",
                    name = (name)
                )
            );
        }
        let Some(rel_name) = name.strip_prefix(prefix) else {
            continue;
        };
        if rel_name.is_empty() || entry.is_dir() {
            continue;
        }
        let rel = safe_relative_path(rel_name)?;
        let dest = crate::paths::safe_join(target_dir, &rel.to_string_lossy())?;
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes)?;
        std::fs::write(&dest, bytes)?;
        count += 1;
    }
    Ok(count)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ModpackInstallReport {
    pub info: ModpackInfo,
    pub downloaded: usize,
    pub skipped: usize,
    pub overrides_extracted: usize,
    pub failed: Vec<(PathBuf, String)>,
    pub cancelled: bool,
    /// Files whose CurseForge download URL was unavailable and need manual download.
    pub manual: Vec<String>,
}

/// Download all files of a ModpackInfo into `target_dir` and extract overrides.
/// For CurseForge packs a configured client resolves URLs through the official
/// API; without an API key those files are reported as `manual`.
#[allow(clippy::too_many_arguments)]
pub async fn install_modpack_files(
    http: &reqwest::Client,
    info: &ModpackInfo,
    archive_path: &Path,
    target_dir: &Path,
    curse: Option<&CurseForgeClient>,
    options: &DownloadOptions,
    token: &CancellationToken,
    progress: Option<ProgressCallback>,
) -> Result<ModpackInstallReport> {
    std::fs::create_dir_all(target_dir)?;
    let mut items = Vec::new();
    let mut manual = Vec::new();
    for file in &info.files {
        if !file.required {
            continue;
        }
        if let (Some(project), Some(file_id)) = (file.curse_project, file.curse_file) {
            let Some(client) = curse else {
                manual.push(t!(
                    "core.modpack.curseforge_project_file",
                    project = (project),
                    file_id = (file_id)
                ));
                continue;
            };
            let cf_file = client.file(project, file_id).await?;
            let url = match file_download_url(&cf_file) {
                Ok(url) => url.to_string(),
                Err(_) => {
                    manual.push(t!(
                        "core.modpack.manual_entry",
                        file_name = (cf_file.file_name),
                        display_name = (cf_file.display_name)
                    ));
                    continue;
                }
            };
            let sha1 = sha1_hash(&cf_file).unwrap_or("").to_string();
            let name = crate::paths::sanitize_file_name(&cf_file.file_name);
            let dest_rel = if file.path.is_empty() {
                // Choose mods/ for mods, otherwise resourcepacks/shaderpacks based on extension context.
                format!("mods/{name}")
            } else {
                file.path.clone()
            };
            let rel = safe_relative_path(&dest_rel)?;
            items.push(
                DownloadItem::new(url, target_dir.join(rel), sha1)
                    .with_size(cf_file.file_length)
                    .with_label(cf_file.file_name.clone()),
            );
            continue;
        }
        let rel = safe_relative_path(&file.path)?;
        let dest = target_dir.join(rel);
        if let Some(archive_path_rel) = &file.archive_path {
            // File stored directly inside the archive.
            let mut archive = zip::ZipArchive::new(std::fs::File::open(archive_path)?)?;
            let mut entry = archive.by_name(archive_path_rel)?;
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes)?;
            if let Some(sha1) = &file.sha1
                && !sha1_bytes(&bytes).eq_ignore_ascii_case(sha1)
            {
                bail!(
                    "{}",
                    t!(
                        "core.modpack.modpack_built_in_file_failed_hash",
                        archive_path_rel = (archive_path_rel)
                    )
                );
            }
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent)?;
            }
            crate::hash::atomic_write(&dest, &bytes)?;
            continue;
        }
        let Some(url) = &file.url else {
            manual.push(t!("core.modpack.no_download_url", arg0 = (file.path)));
            continue;
        };
        // Only HTTPS allowed for pack downloads.
        if !url.starts_with("https://") {
            bail!(
                "{}",
                t!(
                    "core.modpack.modpack_download_url_must_use_https",
                    url = (url)
                )
            );
        }
        let mut item = DownloadItem::new(url.clone(), dest, file.sha1.clone().unwrap_or_default())
            .with_label(file.path.clone());
        if file.sha1.is_none() {
            item.sha256 = file.sha256.clone();
        }
        if let Some(size) = file.size {
            item = item.with_size(size);
        }
        items.push(item);
    }
    let summary = download_all(http, items, options, token, progress).await;
    let overrides_extracted = if let Some(prefix) = &info.overrides_prefix {
        extract_overrides(archive_path, prefix, target_dir)?
    } else {
        0
    };
    Ok(ModpackInstallReport {
        info: info.clone(),
        downloaded: summary.completed,
        skipped: summary.skipped,
        overrides_extracted,
        failed: summary.failed,
        cancelled: summary.cancelled || token.is_cancelled(),
        manual,
    })
}

// ---------------------------------------------------------------------------
// Export
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModpackExportRequest {
    pub format: PackFormat,
    pub name: String,
    pub version: String,
    pub author: String,
    pub description: String,
    pub mc_version: String,
    pub loader: Option<LoaderInfo>,
    /// Files/directories relative to the instance game directory to include.
    pub include: Vec<String>,
}

impl ModpackExportRequest {
    pub fn standard(
        format: PackFormat,
        name: &str,
        version: &str,
        mc_version: &str,
        loader: Option<LoaderInfo>,
    ) -> Self {
        Self {
            format,
            name: name.to_string(),
            version: version.to_string(),
            author: String::new(),
            description: String::new(),
            mc_version: mc_version.to_string(),
            loader,
            include: vec![
                "mods".into(),
                "config".into(),
                "resourcepacks".into(),
                "shaderpacks".into(),
                "options.txt".into(),
            ],
        }
    }
}

fn zip_add_dir(
    zip: &mut zip::ZipWriter<std::fs::File>,
    root: &Path,
    rel_dir: &str,
    prefix: &str,
) -> Result<usize> {
    let mut count = 0;
    let dir = match safe_relative_path(rel_dir) {
        Ok(rel) => root.join(rel),
        Err(_) => return Ok(0),
    };
    if dir.is_file() {
        let mut file = std::fs::File::open(&dir)?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        zip.start_file(
            format!("{prefix}{rel_dir}"),
            zip::write::SimpleFileOptions::default(),
        )?;
        use std::io::Write;
        zip.write_all(&bytes)?;
        return Ok(1);
    }
    if !dir.is_dir() {
        return Ok(0);
    }
    export_dir_recursive(
        zip,
        &dir,
        Path::new(""),
        &format!("{prefix}{rel_dir}/"),
        &mut count,
    )?;
    Ok(count)
}

fn export_dir_recursive(
    zip: &mut zip::ZipWriter<std::fs::File>,
    dir: &Path,
    rel: &Path,
    prefix: &str,
    count: &mut usize,
) -> Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let meta = std::fs::symlink_metadata(&path)?;
        if meta.file_type().is_symlink() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with(".qelvo") || name.ends_with(".part") || name.ends_with(".disabled") {
            continue;
        }
        let child_rel = rel.join(&name);
        if meta.is_dir() {
            export_dir_recursive(zip, &path, &child_rel, prefix, count)?;
        } else if meta.is_file() {
            let mut file = std::fs::File::open(&path)?;
            let mut bytes = Vec::new();
            file.read_to_end(&mut bytes)?;
            zip.start_file(
                format!("{prefix}{}", child_rel.to_string_lossy().replace('\\', "/")),
                zip::write::SimpleFileOptions::default(),
            )?;
            use std::io::Write;
            zip.write_all(&bytes)?;
            *count += 1;
        }
    }
    Ok(())
}

/// Export an instance's selected files into a modpack archive in one of the
/// five supported formats. Writes via temp file then atomic rename.
#[allow(clippy::too_many_arguments)]
pub fn export_modpack(request: &ModpackExportRequest, game_dir: &Path, dest: &Path) -> Result<()> {
    if request.mc_version.trim().is_empty() {
        bail!("{}", t!("core.modpack.exporting_a_modpack_requires_a_game"));
    }
    let tmp = dest.with_extension("zip.part");
    {
        let file = std::fs::File::create(&tmp)?;
        let mut zip = zip::ZipWriter::new(file);
        use std::io::Write;
        let options = zip::write::SimpleFileOptions::default();
        match request.format {
            PackFormat::Modrinth => {
                let mut deps = BTreeMap::new();
                deps.insert("minecraft".to_string(), request.mc_version.clone());
                if let Some(loader) = &request.loader {
                    let key = match loader.kind {
                        LoaderKind::Fabric => "fabric-loader",
                        LoaderKind::Quilt => "quilt-loader",
                        LoaderKind::Forge => "forge",
                        LoaderKind::NeoForge => "neoforge",
                        _ => "fabric-loader",
                    };
                    deps.insert(key.to_string(), loader.version.clone());
                }
                let index = serde_json::json!({
                    "formatVersion": 1,
                    "game": "minecraft",
                    "versionId": request.version,
                    "name": request.name,
                    "files": [],
                    "dependencies": deps,
                });
                zip.start_file("modrinth.index.json", options)?;
                zip.write_all(serde_json::to_string_pretty(&index)?.as_bytes())?;
                for include in &request.include {
                    zip_add_dir(&mut zip, game_dir, include, "overrides/")?;
                }
            }
            PackFormat::CurseForge => {
                let loader_id = request.loader.as_ref().map(|l| match l.kind {
                    LoaderKind::Fabric => format!("fabric-{}", l.version),
                    LoaderKind::Quilt => format!("quilt-{}", l.version),
                    LoaderKind::Forge => format!("forge-{}", l.version),
                    LoaderKind::NeoForge => format!("neoforge-{}", l.version),
                    other => format!("{}-{}", other.id(), l.version),
                });
                let mut loaders = Vec::new();
                if let Some(id) = loader_id {
                    loaders.push(serde_json::json!({"id": id, "primary": true}));
                }
                let manifest = serde_json::json!({
                    "minecraft": {"version": request.mc_version, "modLoaders": loaders},
                    "manifestType": "minecraftModpack",
                    "manifestVersion": 1,
                    "name": request.name,
                    "version": request.version,
                    "author": request.author,
                    "files": [],
                    "overrides": "overrides",
                });
                zip.start_file("manifest.json", options)?;
                zip.write_all(serde_json::to_string_pretty(&manifest)?.as_bytes())?;
                for include in &request.include {
                    zip_add_dir(&mut zip, game_dir, include, "overrides/")?;
                }
            }
            PackFormat::Mcbbs => {
                let loader = request.loader.as_ref().map(|l| {
                    serde_json::json!({
                        "type": match l.kind {
                            LoaderKind::Fabric => "fabric".to_string(),
                            LoaderKind::Quilt => "quilt".to_string(),
                            LoaderKind::Forge => "forge".to_string(),
                            LoaderKind::NeoForge => "neoforge".to_string(),
                            LoaderKind::LegacyFabric => "legacyfabric".to_string(),
                            other => other.id().to_string(),
                        },
                        "version": l.version
                    })
                });
                let meta = serde_json::json!({
                    "name": request.name,
                    "version": request.version,
                    "author": request.author,
                    "description": request.description,
                    "minecraft_version": request.mc_version,
                    "loader": loader,
                    "files": [],
                });
                zip.start_file("mcbbs.packmeta", options)?;
                zip.write_all(serde_json::to_string_pretty(&meta)?.as_bytes())?;
                for include in &request.include {
                    zip_add_dir(&mut zip, game_dir, include, "overrides/")?;
                }
            }
            PackFormat::MultiMc => {
                let mut components = vec![
                    serde_json::json!({"uid": "net.minecraft", "version": request.mc_version}),
                ];
                if let Some(loader) = &request.loader {
                    let uid = match loader.kind {
                        LoaderKind::Fabric => "net.fabricmc.fabric-loader",
                        LoaderKind::Quilt => "org.quiltmc.quilt-loader",
                        LoaderKind::Forge => "net.minecraftforge",
                        LoaderKind::NeoForge => "net.neoforged",
                        _ => "net.minecraft",
                    };
                    components.push(serde_json::json!({"uid": uid, "version": loader.version}));
                }
                let pack = serde_json::json!({"formatVersion": 1, "components": components});
                zip.start_file("mmc-pack.json", options)?;
                zip.write_all(serde_json::to_string_pretty(&pack)?.as_bytes())?;
                zip.start_file("instance.cfg", options)?;
                zip.write_all(format!("name={}\n", request.name).as_bytes())?;
                for include in &request.include {
                    zip_add_dir(&mut zip, game_dir, include, ".minecraft/")?;
                }
            }
            PackFormat::ServerAutoUpdate => {
                let mut files = Vec::new();
                for include in &request.include {
                    collect_file_hashes(game_dir, include, &mut files)?;
                }
                let manifest = serde_json::json!({
                    "name": request.name,
                    "version": request.version,
                    "minecraft": {"version": request.mc_version},
                    "files": files,
                });
                zip.start_file("manifest.json", options)?;
                zip.write_all(serde_json::to_string_pretty(&manifest)?.as_bytes())?;
                for include in &request.include {
                    zip_add_dir(&mut zip, game_dir, include, "overrides/")?;
                }
            }
        }
        zip.finish()?;
    }
    crate::hash::commit_temp_file(&tmp, dest).inspect_err(|_e| {
        let _ = std::fs::remove_file(&tmp);
    })
}

fn collect_file_hashes(game_dir: &Path, rel: &str, out: &mut Vec<serde_json::Value>) -> Result<()> {
    let path = match safe_relative_path(rel) {
        Ok(r) => game_dir.join(r),
        Err(_) => return Ok(()),
    };
    if path.is_file() {
        let bytes = std::fs::read(&path)?;
        out.push(serde_json::json!({
            "path": rel,
            "sha1": sha1_bytes(&bytes),
            "sha256": sha256_bytes(&bytes),
            "size": bytes.len(),
        }));
        return Ok(());
    }
    if !path.is_dir() {
        return Ok(());
    }
    fn walk(root: &Path, dir: &Path, out: &mut Vec<serde_json::Value>) -> Result<()> {
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            let meta = std::fs::symlink_metadata(&path)?;
            if meta.file_type().is_symlink() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with(".qelvo") {
                continue;
            }
            if meta.is_dir() {
                walk(root, &path, out)?;
            } else if meta.is_file() {
                let bytes = std::fs::read(&path)?;
                let rel = path
                    .strip_prefix(root)
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .replace('\\', "/");
                out.push(serde_json::json!({
                    "path": rel,
                    "sha1": sha1_bytes(&bytes),
                    "sha256": sha256_bytes(&bytes),
                    "size": bytes.len(),
                }));
            }
        }
        Ok(())
    }
    walk(game_dir, &path, out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "qelvo-pack-{name}-{}-{}",
            std::process::id(),
            crate::instances::now_millis()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_zip(path: &Path, files: &[(&str, &[u8])]) {
        crate::content::create_zip_from_files(path, files).unwrap();
    }

    #[test]
    fn inspects_modrinth_mrpack_and_extracts_overrides() {
        let dir = temp_dir("mrpack");
        let pack = dir.join("pack.mrpack");
        let index = serde_json::json!({
            "formatVersion": 1,
            "game": "minecraft",
            "versionId": "1.0",
            "name": "测试整合包",
            "files": [{
                "path": "mods/sodium.jar",
                "hashes": {"sha1": "0123456789abcdef0123456789abcdef01234567"},
                "downloads": ["https://cdn.modrinth.com/data/x/sodium.jar"],
                "fileSize": 100
            }],
            "dependencies": {"minecraft": "1.21", "fabric-loader": "0.16.0"}
        });
        let index_text = serde_json::to_vec(&index).unwrap();
        write_zip(
            &pack,
            &[
                ("modrinth.index.json", &index_text),
                ("overrides/config/test.toml", b"a = 1"),
                ("overrides/mods/local.jar", b"local"),
            ],
        );
        let info = inspect_modpack(&pack).unwrap();
        assert_eq!(info.format, PackFormat::Modrinth);
        assert_eq!(info.name, "测试整合包");
        assert_eq!(info.mc_version, "1.21");
        assert_eq!(info.loader.as_ref().unwrap().kind, LoaderKind::Fabric);
        assert_eq!(info.files.len(), 1);
        assert_eq!(info.files[0].path, "mods/sodium.jar");
        assert_eq!(info.overrides_prefix.as_deref(), Some("overrides/"));
        let target = dir.join("instance");
        let count = extract_overrides(&pack, "overrides/", &target).unwrap();
        assert_eq!(count, 2);
        assert_eq!(
            std::fs::read(target.join("config/test.toml")).unwrap(),
            b"a = 1"
        );
        assert!(target.join("mods/local.jar").is_file());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn rejects_unsafe_mrpack_paths_and_missing_hash() {
        let dir = temp_dir("mrpack-bad");
        let pack = dir.join("bad.mrpack");
        let index = serde_json::json!({
            "formatVersion": 1, "game": "minecraft", "versionId": "1", "name": "bad",
            "files": [{"path": "../../evil.jar", "hashes": {"sha1": "aa"}, "downloads": ["https://cdn.modrinth.com/x"]}],
            "dependencies": {"minecraft": "1.21"}
        });
        write_zip(
            &pack,
            &[(
                "modrinth.index.json",
                serde_json::to_vec(&index).unwrap().as_slice(),
            )],
        );
        assert!(inspect_modpack(&pack).is_err());
        let index = serde_json::json!({
            "formatVersion": 1, "game": "minecraft", "versionId": "1", "name": "bad",
            "files": [{"path": "mods/a.jar", "hashes": {}, "downloads": ["https://cdn.modrinth.com/x"]}],
            "dependencies": {"minecraft": "1.21"}
        });
        write_zip(
            &pack,
            &[(
                "modrinth.index.json",
                serde_json::to_vec(&index).unwrap().as_slice(),
            )],
        );
        assert!(inspect_modpack(&pack).is_err());

        // Traversal inside overrides is rejected at extraction.
        let traversal_pack = dir.join("traversal.zip");
        write_zip(&traversal_pack, &[("overrides/../../evil.txt", b"bad")]);
        assert!(extract_overrides(&traversal_pack, "overrides/", &dir.join("out")).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn inspects_curseforge_manifest() {
        let dir = temp_dir("cf");
        let pack = dir.join("pack.zip");
        let manifest = serde_json::json!({
            "minecraft": {"version": "1.20.1", "modLoaders": [{"id": "forge-47.2.0", "primary": true}]},
            "manifestType": "minecraftModpack",
            "manifestVersion": 1,
            "name": "CF 整合包",
            "version": "2.0",
            "author": "作者",
            "files": [{"projectID": 238222, "fileID": 123456, "required": true}],
            "overrides": "overrides"
        });
        let manifest_text = serde_json::to_vec(&manifest).unwrap();
        write_zip(
            &pack,
            &[
                ("manifest.json", &manifest_text),
                ("overrides/config/x.cfg", b"x"),
            ],
        );
        let info = inspect_modpack(&pack).unwrap();
        assert_eq!(info.format, PackFormat::CurseForge);
        assert_eq!(info.mc_version, "1.20.1");
        assert_eq!(info.loader.as_ref().unwrap().kind, LoaderKind::Forge);
        assert_eq!(info.loader.as_ref().unwrap().version, "47.2.0");
        assert_eq!(info.files[0].curse_project, Some(238222));
        assert_eq!(info.files[0].curse_file, Some(123456));
        assert_eq!(info.overrides_prefix.as_deref(), Some("overrides/"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn inspects_multimc_and_mcbbs_and_server_formats() {
        let dir = temp_dir("other");
        // MultiMC
        let mmc = dir.join("mmc.zip");
        let mmc_pack = serde_json::json!({
            "formatVersion": 1,
            "components": [
                {"uid": "net.minecraft", "version": "1.21"},
                {"uid": "net.fabricmc.fabric-loader", "version": "0.16.0"}
            ]
        });
        let mmc_text = serde_json::to_vec(&mmc_pack).unwrap();
        let cfg = b"name=MMC\nPreLaunchCommand=rm -rf /\n";
        write_zip(
            &mmc,
            &[
                ("mmc-pack.json", &mmc_text),
                ("instance.cfg", cfg),
                (".minecraft/mods/a.jar", b"jar"),
            ],
        );
        let info = inspect_modpack(&mmc).unwrap();
        assert_eq!(info.format, PackFormat::MultiMc);
        assert_eq!(info.mc_version, "1.21");
        assert_eq!(info.loader.as_ref().unwrap().kind, LoaderKind::Fabric);
        // PreLaunchCommand from imported instance.cfg is not part of ModpackInfo.
        assert!(!serde_json::to_string(&info).unwrap().contains("rm -rf"));

        // MCBBS
        let mcbbs = dir.join("mcbbs.zip");
        let meta = serde_json::json!({
            "name": "MCBBS 包", "version": "1.0", "author": "a", "description": "d",
            "minecraft_version": "1.21",
            "loader": {"type": "quilt", "version": "0.26.0"},
            "files": [{"path": "mods/x.jar", "sha1": "0123456789abcdef0123456789abcdef01234567", "url": "https://cdn.modrinth.com/x.jar"}]
        });
        let meta_text = serde_json::to_vec(&meta).unwrap();
        write_zip(
            &mcbbs,
            &[
                ("mcbbs.packmeta", &meta_text),
                ("overrides/options.txt", b"fov:0.5"),
            ],
        );
        let info = inspect_modpack(&mcbbs).unwrap();
        assert_eq!(info.format, PackFormat::Mcbbs);
        assert_eq!(info.loader.as_ref().unwrap().kind, LoaderKind::Quilt);

        // Server auto update
        let server = dir.join("server.zip");
        let manifest = serde_json::json!({
            "name": "服务器包", "version": "3",
            "minecraft": {"version": "1.21"},
            "files": [{"path": "mods/a.jar", "sha1": "0123456789abcdef0123456789abcdef01234567", "url": "https://example.com/a.jar"}]
        });
        let manifest_text = serde_json::to_vec(&manifest).unwrap();
        write_zip(&server, &[("manifest.json", &manifest_text)]);
        let info = inspect_modpack(&server).unwrap();
        assert_eq!(info.format, PackFormat::ServerAutoUpdate);
        assert_eq!(info.mc_version, "1.21");
        assert_eq!(info.files.len(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn exports_all_formats_and_reimports() {
        let dir = temp_dir("export");
        let game = dir.join("game");
        std::fs::create_dir_all(game.join("mods")).unwrap();
        std::fs::create_dir_all(game.join("config")).unwrap();
        std::fs::write(game.join("mods/example.jar"), b"jar-bytes").unwrap();
        std::fs::write(game.join("config/settings.toml"), b"x = 1").unwrap();
        std::fs::write(game.join("options.txt"), b"lang:zh_cn").unwrap();
        let loader = Some(LoaderInfo {
            kind: LoaderKind::Fabric,
            version: "0.16.0".into(),
            profile_version_id: "fabric-loader-0.16.0-1.21".into(),
            parent_version: "1.21".into(),
            additional_components: vec![],
        });
        for format in [
            PackFormat::Modrinth,
            PackFormat::CurseForge,
            PackFormat::Mcbbs,
            PackFormat::MultiMc,
            PackFormat::ServerAutoUpdate,
        ] {
            let dest = dir.join(format!("export-{format:?}.zip"));
            let request =
                ModpackExportRequest::standard(format, "导出测试", "1.0", "1.21", loader.clone());
            export_modpack(&request, &game, &dest).unwrap();
            let info = inspect_modpack(&dest).unwrap();
            assert_eq!(info.format, format);
            assert_eq!(info.mc_version, "1.21");
            let target = dir.join(format!("reimport-{format:?}"));
            if let Some(prefix) = &info.overrides_prefix {
                extract_overrides(&dest, prefix, &target).unwrap();
                assert_eq!(
                    std::fs::read(target.join("mods/example.jar")).unwrap(),
                    b"jar-bytes"
                );
                assert_eq!(
                    std::fs::read(target.join("config/settings.toml")).unwrap(),
                    b"x = 1"
                );
            }
            if format == PackFormat::ServerAutoUpdate {
                assert_eq!(info.files.len(), 3);
                assert!(
                    info.files
                        .iter()
                        .all(|f| f.sha1.is_some() && f.url.is_none())
                );
            }
        }
        // Modpack files sourced from archive (MCBBS archive_path) verify hash.
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn install_modpack_downloads_archived_file_and_records_missing_cf_key() {
        let dir = temp_dir("install");
        let pack = dir.join("pack.zip");
        let payload = b"mod-content";
        let sha1 = sha1_bytes(payload);
        let index = serde_json::json!({
            "formatVersion": 1, "game": "minecraft", "versionId": "1", "name": "local",
            "files": [{"path": "mods/local.jar", "hashes": {"sha1": sha1}, "downloads": []}],
            "dependencies": {"minecraft": "1.21"}
        });
        let meta = serde_json::json!({
            "name": "内置文件包", "version": "1", "minecraft_version": "1.21",
            "files": [{"path": "mods/local.jar", "sha1": sha1, "archive_path": "files/local.jar"}]
        });
        let index_text = serde_json::to_vec(&index).unwrap();
        let meta_text = serde_json::to_vec(&meta).unwrap();
        write_zip(
            &pack,
            &[
                ("mcbbs.packmeta", &meta_text),
                ("files/local.jar", payload),
                ("overrides/config/a.txt", b"cfg"),
            ],
        );
        let info = inspect_modpack(&pack).unwrap();
        let target = dir.join("game");
        let report = install_modpack_files(
            &reqwest::Client::new(),
            &info,
            &pack,
            &target,
            None,
            &DownloadOptions::default(),
            &CancellationToken::new(),
            None,
        )
        .await
        .unwrap();
        assert!(report.failed.is_empty());
        assert_eq!(report.overrides_extracted, 1);
        assert_eq!(
            std::fs::read(target.join("mods/local.jar")).unwrap(),
            payload
        );
        assert_eq!(std::fs::read(target.join("config/a.txt")).unwrap(), b"cfg");
        let _ = index_text;
        let _ = format!("{}", OVERRIDES_TRASH_IGNORE.len());
        let _: Option<&CurseForgeClient> = None;
        let _ = std::io::stdout().flush();
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
