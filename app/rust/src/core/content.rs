use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result, bail};
use ferinth::structures::search::{Facet, Sort};
use ferinth::Ferinth;
use serde_json::Value;
use sha1::{Digest, Sha1};

use crate::api::types::{
    ContentDependency, ContentHit, ContentVersion, DependencyGroup, DependencyInfo, ModUpdate,
    ServerStatusInfo,
};
use crate::core::mods;
use crate::core::{Core, now_millis};

const CURSEFORGE_BASE: &str = "https://api.curseforge.com/v1";
const GAME_ID: &str = "432";

fn ferinth() -> Ferinth<()> {
    Ferinth::<()>::new("Qelvo", Some(env!("CARGO_PKG_VERSION")), Some("qelvo"))
}

pub fn search_modrinth(
    core: &Core,
    query: &str,
    project_type: &str,
    game_version: Option<&str>,
    loader: Option<&str>,
    offset: i64,
    limit: i64,
) -> Result<Vec<ContentHit>> {
    // ferinth's ProjectType facet serializes the Rust enum name (for example
    // `project_type:Mod`), which Modrinth rejects. Build the facet ourselves
    // with the lowercase API value instead.
    let project_type = match project_type {
        "modpack" => "modpack",
        "resourcepack" => "resourcepack",
        "shader" => "shader",
        _ => "mod",
    };
    let mut facets = vec![vec![Facet::Custom {
        _type: "project_type".to_owned(),
        operation: ":".to_owned(),
        value: project_type.to_owned(),
    }]];
    if let Some(version) = game_version.filter(|value| !value.is_empty()) {
        facets.push(vec![Facet::Versions(version.to_owned())]);
    }
    if let Some(loader) = loader.filter(|value| !value.is_empty()) {
        facets.push(vec![Facet::Categories(loader.to_owned())]);
    }
    let response = core
        .runtime
        .block_on(ferinth().search_paged(
            query,
            Sort::Relevance,
            limit.clamp(1, 100) as usize,
            offset.max(0) as usize,
            facets,
        ))
        .context("Modrinth search failed")?;
    Ok(response
        .hits
        .into_iter()
        .map(|hit| ContentHit {
            id: hit.project_id,
            slug: hit.slug.unwrap_or_default(),
            title: hit.title,
            description: hit.description,
            author: hit.author,
            downloads: hit.downloads as i64,
            icon_url: hit.icon_url.map(|url| url.to_string()),
            categories: hit.display_categories,
            game_versions: hit.game_versions,
            project_type: format!("{:?}", hit.project_type).to_lowercase(),
        })
        .collect())
}

pub fn list_modrinth_versions(
    core: &Core,
    project_id: &str,
    game_version: Option<&str>,
    loader: Option<&str>,
) -> Result<Vec<ContentVersion>> {
    let versions = core
        .runtime
        .block_on(ferinth().version_list(project_id))
        .context("Modrinth version lookup failed")?;
    let mut result: Vec<ContentVersion> = versions
        .into_iter()
        .filter(|version| {
            game_version
                .filter(|value| !value.is_empty())
                .map(|value| version.game_versions.iter().any(|item| item == value))
                .unwrap_or(true)
                && loader
                    .filter(|value| !value.is_empty())
                    .map(|value| version.loaders.iter().any(|item| item == value))
                    .unwrap_or(true)
        })
        .filter_map(version_to_content)
        .collect();
    result.sort_by(|a, b| b.version_number.cmp(&a.version_number));
    Ok(result)
}

fn version_to_content(version: ferinth::structures::version::Version) -> Option<ContentVersion> {
    let file = version
        .files
        .iter()
        .find(|file| file.primary)
        .or_else(|| version.files.first())?;
    Some(ContentVersion {
        id: version.id.clone(),
        project_id: version.project_id.clone(),
        name: version.name,
        version_number: version.version_number,
        game_versions: version.game_versions,
        loaders: version.loaders,
        download_url: file.url.to_string(),
        file_name: file.filename.clone(),
        sha1: file.hashes.sha1.clone(),
        file_size: file.size as i64,
        dependencies: version
            .dependencies
            .into_iter()
            .map(dependency_to_content)
            .collect(),
    })
}

fn dependency_to_content(
    dependency: ferinth::structures::version::Dependency,
) -> ContentDependency {
    ContentDependency {
        project_id: dependency.project_id,
        version_id: dependency.version_id,
        dependency_type: match dependency.dependency_type {
            ferinth::structures::version::DependencyType::Required => "required",
            ferinth::structures::version::DependencyType::Optional => "optional",
            ferinth::structures::version::DependencyType::Incompatible => "incompatible",
            ferinth::structures::version::DependencyType::Embedded => "embedded",
            ferinth::structures::version::DependencyType::Other => "other",
        }
        .to_owned(),
    }
}

struct InstanceContext {
    game_version: Option<String>,
    loader: Option<String>,
}

fn instance_context(core: &Core, instance_id: &str) -> InstanceContext {
    let root = core.game_root();
    let Ok(record) = core.store.load_instance(&root, instance_id) else {
        return InstanceContext {
            game_version: None,
            loader: None,
        };
    };
    InstanceContext {
        game_version: Some(record.version),
        loader: record.loader.map(|loader| match loader.kind.as_str() {
            "legacyfabric" => "legacy-fabric".to_owned(),
            other => other.to_owned(),
        }),
    }
}

#[derive(Clone, Default)]
struct InstalledVersion {
    version_id: String,
    version_number: String,
    file_name: String,
}

#[derive(Default)]
struct InstalledMods {
    modrinth: HashMap<String, InstalledVersion>,
    curseforge: HashMap<i64, InstalledVersion>,
}

struct JarHash {
    file_name: String,
    sha1: String,
    murmur: u32,
}

/// Hashes of an installed jar, reused until the file changes.
#[derive(Clone)]
pub(crate) struct CachedJarHash {
    sha1: String,
    murmur: u32,
}

fn jar_cache_key(path: &Path, size: u64, modified: i64) -> String {
    format!("{}\u{1f}{size}\u{1f}{modified}", path.display())
}

fn modified_millis(metadata: &fs::Metadata) -> i64 {
    metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

#[derive(Default)]
struct ModIndex {
    hashes: Vec<JarHash>,
    modrinth_versions: HashMap<String, ferinth::structures::version::Version>,
    curseforge_files: HashMap<u32, Value>,
    installed: InstalledMods,
}

fn hash_installed_jars(core: &Core, instance_id: &str) -> Result<Vec<JarHash>> {
    let dir = mods::mods_dir(core, instance_id)?;
    let mut result = Vec::new();
    let Ok(entries) = fs::read_dir(&dir) else {
        return Ok(result);
    };
    for entry in entries {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            continue;
        }
        let file_name = entry.file_name().to_string_lossy().to_string();
        let lower = file_name.to_ascii_lowercase();
        if !(lower.ends_with(".jar") || lower.ends_with(".jar.disabled")) {
            continue;
        }
        let path = entry.path();
        let metadata = entry.metadata().ok();
        let size = metadata.as_ref().map(|value| value.len()).unwrap_or(0);
        let modified = metadata.as_ref().map(modified_millis).unwrap_or(0);
        let key = jar_cache_key(&path, size, modified);
        let cached = core.jar_hash_cache.lock().get(&key).cloned();
        let (sha1, murmur) = match cached {
            Some(value) => (value.sha1, value.murmur),
            None => {
                let Ok(bytes) = fs::read(&path) else {
                    continue;
                };
                let value = CachedJarHash {
                    sha1: hex::encode(Sha1::digest(&bytes)),
                    murmur: curseforge_murmur2(&bytes),
                };
                core.jar_hash_cache
                    .lock()
                    .insert(key, value.clone());
                (value.sha1, value.murmur)
            }
        };
        result.push(JarHash {
            file_name,
            sha1,
            murmur,
        });
    }
    Ok(result)
}

/// MurmurHash2, 32 bit, as used by CurseForge fingerprints.
fn murmur2(data: &[u8]) -> u32 {
    const M: u32 = 0x5bd1_e995;
    const R: u32 = 24;
    let mut hash = 1u32 ^ (data.len() as u32);
    let mut index = 0;
    while index + 4 <= data.len() {
        let mut value = u32::from_le_bytes([
            data[index],
            data[index + 1],
            data[index + 2],
            data[index + 3],
        ]);
        value = value.wrapping_mul(M);
        value ^= value >> R;
        value = value.wrapping_mul(M);
        hash = hash.wrapping_mul(M);
        hash ^= value;
        index += 4;
    }
    let remainder = data.len() - index;
    if remainder >= 3 {
        hash ^= (data[index + 2] as u32) << 16;
    }
    if remainder >= 2 {
        hash ^= (data[index + 1] as u32) << 8;
    }
    if remainder >= 1 {
        hash ^= data[index] as u32;
        hash = hash.wrapping_mul(M);
    }
    hash ^= hash >> 13;
    hash = hash.wrapping_mul(M);
    hash ^= hash >> 15;
    hash
}

fn curseforge_murmur2(data: &[u8]) -> u32 {
    // CurseForge fingerprints ignore ASCII whitespace.
    let filtered: Vec<u8> = data
        .iter()
        .copied()
        .filter(|byte| !matches!(*byte, b'\t' | b'\n' | b'\r' | b' '))
        .collect();
    murmur2(&filtered)
}

fn curseforge_key(core: &Core) -> Option<String> {
    core.settings_snapshot()
        .curseforge_api_key
        .filter(|key| !key.trim().is_empty())
}

fn modrinth_versions_for_hashes(
    core: &Core,
    hashes: &[String],
) -> HashMap<String, ferinth::structures::version::Version> {
    let mut result = HashMap::new();
    if hashes.is_empty() {
        return result;
    }
    let client = ferinth();
    for chunk in hashes.chunks(100) {
        if let Ok(versions) =
            core.runtime
                .block_on(client.version_get_from_multiple_hashes(chunk.to_vec()))
        {
            result.extend(versions);
        }
    }
    result
}

fn curseforge_matches_for_hashes(core: &Core, hashes: &[u32]) -> HashMap<u32, Value> {
    let mut result = HashMap::new();
    let Some(key) = curseforge_key(core) else {
        return result;
    };
    if hashes.is_empty() {
        return result;
    }
    for chunk in hashes.chunks(100) {
        let body = serde_json::json!({ "fingerprints": chunk });
        let response = core.runtime.block_on(async {
            core.http
                .post(format!("{CURSEFORGE_BASE}/fingerprints"))
                .header("x-api-key", &key)
                .json(&body)
                .send()
                .await?
                .json::<Value>()
                .await
        });
        let Ok(value) = response else {
            continue;
        };
        let Some(matches) = value
            .get("data")
            .and_then(|data| data.get("exactMatches"))
            .and_then(Value::as_array)
        else {
            continue;
        };
        for item in matches {
            let Some(file) = item.get("file") else {
                continue;
            };
            let Some(fingerprint) = file
                .get("fileFingerprint")
                .and_then(|value| value.as_u64().or_else(|| value.as_i64().map(|v| v as u64)))
            else {
                continue;
            };
            result.insert(fingerprint as u32, file.clone());
        }
    }
    result
}

fn collect_installed_mods(
    hashes: &[JarHash],
    modrinth_versions: &HashMap<String, ferinth::structures::version::Version>,
    curseforge_files: &HashMap<u32, Value>,
) -> InstalledMods {
    let mut installed = InstalledMods::default();
    let by_sha1: HashMap<&str, &JarHash> = hashes
        .iter()
        .map(|hash| (hash.sha1.as_str(), hash))
        .collect();
    for (sha1, version) in modrinth_versions {
        let Some(hash) = by_sha1.get(sha1.as_str()) else {
            continue;
        };
        installed
            .modrinth
            .entry(version.project_id.clone())
            .or_insert(InstalledVersion {
                version_id: version.id.clone(),
                version_number: version.version_number.clone(),
                file_name: hash.file_name.clone(),
            });
    }
    for (fingerprint, file) in curseforge_files {
        let Some(hash) = hashes.iter().find(|hash| hash.murmur == *fingerprint) else {
            continue;
        };
        let Some(mod_id) = file.get("modId").and_then(Value::as_i64) else {
            continue;
        };
        installed
            .curseforge
            .entry(mod_id)
            .or_insert(InstalledVersion {
                version_id: file
                    .get("id")
                    .and_then(Value::as_i64)
                    .map(|id| id.to_string())
                    .unwrap_or_default(),
                version_number: file
                    .get("displayName")
                    .and_then(Value::as_str)
                    .or_else(|| file.get("fileName").and_then(Value::as_str))
                    .unwrap_or_default()
                    .to_owned(),
                file_name: hash.file_name.clone(),
            });
    }
    installed
}

fn build_mod_index(core: &Core, instance_id: &str) -> Result<ModIndex> {
    let hashes = hash_installed_jars(core, instance_id)?;
    let sha1s: Vec<String> = hashes.iter().map(|hash| hash.sha1.clone()).collect();
    let fingerprints: Vec<u32> = hashes.iter().map(|hash| hash.murmur).collect();
    let modrinth_versions = modrinth_versions_for_hashes(core, &sha1s);
    let curseforge_files = curseforge_matches_for_hashes(core, &fingerprints);
    let installed = collect_installed_mods(&hashes, &modrinth_versions, &curseforge_files);
    Ok(ModIndex {
        hashes,
        modrinth_versions,
        curseforge_files,
        installed,
    })
}

fn resolve_modrinth_version(
    core: &Core,
    dependency: &ContentDependency,
    context: &InstanceContext,
) -> Option<ferinth::structures::version::Version> {
    let client = ferinth();
    if let Some(version_id) = dependency
        .version_id
        .as_deref()
        .filter(|id| !id.is_empty())
    {
        if let Ok(version) = core.runtime.block_on(client.version_get(version_id)) {
            return Some(version);
        }
    }
    let project_id = dependency
        .project_id
        .as_deref()
        .filter(|id| !id.is_empty())?;
    let loaders: Option<Vec<&str>> = context.loader.as_deref().map(|loader| vec![loader]);
    let games: Option<Vec<&str>> = context
        .game_version
        .as_deref()
        .map(|version| vec![version]);
    if let Ok(mut versions) = core.runtime.block_on(client.version_list_filtered(
        project_id,
        loaders.as_deref(),
        games.as_deref(),
        None,
    )) {
        versions.sort_by(|a, b| b.date_published.cmp(&a.date_published));
        if let Some(version) = versions.into_iter().next() {
            return Some(version);
        }
    }
    if loaders.is_some() || games.is_some() {
        return None;
    }
    let mut versions = core.runtime.block_on(client.version_list(project_id)).ok()?;
    versions.sort_by(|a, b| b.date_published.cmp(&a.date_published));
    versions.into_iter().next()
}

fn resolve_modrinth_dependency(
    core: &Core,
    dependency: &ContentDependency,
    context: &InstanceContext,
    installed: &InstalledMods,
) -> (DependencyInfo, Vec<ContentDependency>) {
    let project_id = dependency.project_id.clone().unwrap_or_default();
    let base = DependencyInfo {
        source: "modrinth".to_owned(),
        project_id: project_id.clone(),
        version_id: dependency.version_id.clone().unwrap_or_default(),
        dependency_type: dependency.dependency_type.clone(),
        name: if project_id.is_empty() {
            "Unknown prerequisite".to_owned()
        } else {
            project_id.clone()
        },
        ..DependencyInfo::default()
    };
    let Some(version) = resolve_modrinth_version(core, dependency, context) else {
        return (base, Vec::new());
    };
    let children: Vec<ContentDependency> = version
        .dependencies
        .iter()
        .filter(|child| {
            child.dependency_type == ferinth::structures::version::DependencyType::Required
        })
        .map(|child| dependency_to_content(child.clone()))
        .collect();
    let Some(file) = version
        .files
        .iter()
        .find(|file| file.primary)
        .or_else(|| version.files.first())
    else {
        return (base, children);
    };
    let name = core
        .runtime
        .block_on(ferinth().project_get(&version.project_id))
        .map(|project| project.title)
        .unwrap_or_else(|_| version.name.clone());
    let installed_version = installed.modrinth.get(&version.project_id);
    (
        DependencyInfo {
            source: "modrinth".to_owned(),
            project_id: version.project_id.clone(),
            version_id: version.id.clone(),
            name,
            version_number: version.version_number.clone(),
            file_name: file.filename.clone(),
            download_url: file.url.to_string(),
            sha1: file.hashes.sha1.clone(),
            file_size: file.size as i64,
            dependency_type: dependency.dependency_type.clone(),
            installed: installed_version.is_some(),
            installed_version: installed_version
                .map(|value| value.version_number.clone())
                .unwrap_or_default(),
            installed_version_id: installed_version
                .map(|value| value.version_id.clone())
                .unwrap_or_default(),
            installed_file_name: installed_version
                .map(|value| value.file_name.clone())
                .unwrap_or_default(),
            installable: true,
        },
        children,
    )
}

fn curseforge_file_candidates(
    core: &Core,
    mod_id: i64,
    context: &InstanceContext,
    key: &str,
    include_all: bool,
) -> Vec<Value> {
    let mut url = format!("{CURSEFORGE_BASE}/mods/{mod_id}/files?pageSize=50");
    if !include_all {
        if let Some(version) = context.game_version.as_deref().filter(|value| !value.is_empty()) {
            url.push_str(&format!("&gameVersion={}", urlencoding(version)));
        }
        if let Some(loader) = context
            .loader
            .as_deref()
            .and_then(curseforge_loader_id)
        {
            url.push_str(&format!("&modLoaderType={loader}"));
        }
    }
    let Some(value) = core.runtime.block_on(async {
        core.http
            .get(url)
            .header("x-api-key", key)
            .send()
            .await
            .ok()?
            .json::<Value>()
            .await
            .ok()
    }) else {
        return Vec::new();
    };
    let Some(items) = value.get("data").and_then(Value::as_array) else {
        return Vec::new();
    };
    let game_version = if include_all {
        None
    } else {
        context.game_version.as_deref()
    };
    let mut candidates: Vec<&Value> = items
        .iter()
        .filter(|file| {
            game_version
                .map(|version| {
                    file.get("gameVersions")
                        .and_then(Value::as_array)
                        .map(|versions| {
                            versions
                                .iter()
                                .any(|item| item.as_str() == Some(version))
                        })
                        .unwrap_or(false)
                })
                .unwrap_or(true)
        })
        .collect();
    if candidates.is_empty() {
        candidates = items.iter().collect();
    }
    candidates.sort_by(|a, b| {
        let left = a.get("fileDate").and_then(Value::as_str).unwrap_or("");
        let right = b.get("fileDate").and_then(Value::as_str).unwrap_or("");
        right.cmp(left)
    });
    candidates.into_iter().cloned().collect()
}

fn resolve_curseforge_file(
    core: &Core,
    mod_id: i64,
    context: &InstanceContext,
    key: &str,
) -> Option<Value> {
    curseforge_file_candidates(core, mod_id, context, key, false)
        .into_iter()
        .next()
}

fn resolve_curseforge_dependency(
    core: &Core,
    dependency: &ContentDependency,
    context: &InstanceContext,
    installed: &InstalledMods,
) -> (DependencyInfo, Vec<ContentDependency>) {
    let project_id = dependency.project_id.clone().unwrap_or_default();
    let base = DependencyInfo {
        source: "curseforge".to_owned(),
        project_id: project_id.clone(),
        version_id: dependency.version_id.clone().unwrap_or_default(),
        dependency_type: dependency.dependency_type.clone(),
        name: if project_id.is_empty() {
            "Unknown prerequisite".to_owned()
        } else {
            project_id.clone()
        },
        ..DependencyInfo::default()
    };
    let Ok(mod_id) = project_id.parse::<i64>() else {
        return (base, Vec::new());
    };
    let Some(key) = curseforge_key(core) else {
        return (base, Vec::new());
    };
    let name = core
        .runtime
        .block_on(async {
            let response = core
                .http
                .get(format!("{CURSEFORGE_BASE}/mods/{mod_id}"))
                .header("x-api-key", &key)
                .send()
                .await
                .ok()?;
            let value: Value = response.json().await.ok()?;
            value
                .get("data")
                .and_then(|data| data.get("name"))
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        .unwrap_or_else(|| project_id.clone());
    let Some(file) = resolve_curseforge_file(core, mod_id, context, &key) else {
        return (DependencyInfo { name, ..base }, Vec::new());
    };
    let children: Vec<ContentDependency> = curseforge_dependencies(&file)
        .into_iter()
        .filter(|child| child.dependency_type == "required")
        .collect();
    let file_name = file
        .get("fileName")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let installed_version = installed.curseforge.get(&mod_id);
    (
        DependencyInfo {
            source: "curseforge".to_owned(),
            project_id: project_id.clone(),
            version_id: file
                .get("id")
                .and_then(Value::as_i64)
                .map(|id| id.to_string())
                .unwrap_or_default(),
            name,
            version_number: file
                .get("displayName")
                .and_then(Value::as_str)
                .unwrap_or(&file_name)
                .to_owned(),
            file_name,
            download_url: file
                .get("downloadUrl")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            sha1: file
                .get("hashes")
                .and_then(Value::as_array)
                .and_then(|hashes| {
                    hashes
                        .iter()
                        .find(|hash| hash.get("algo").and_then(Value::as_i64) == Some(1))
                })
                .and_then(|hash| hash.get("value"))
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            file_size: file.get("fileLength").and_then(Value::as_i64).unwrap_or(0),
            dependency_type: dependency.dependency_type.clone(),
            installed: installed_version.is_some(),
            installed_version: installed_version
                .map(|value| value.version_number.clone())
                .unwrap_or_default(),
            installed_version_id: installed_version
                .map(|value| value.version_id.clone())
                .unwrap_or_default(),
            installed_file_name: installed_version
                .map(|value| value.file_name.clone())
                .unwrap_or_default(),
            installable: true,
        },
        children,
    )
}

fn curseforge_dependencies(file: &Value) -> Vec<ContentDependency> {
    file.get("dependencies")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    let mod_id = item.get("modId").and_then(Value::as_i64)?;
                    let relation = item
                        .get("relationType")
                        .and_then(Value::as_i64)
                        .unwrap_or(0);
                    let dependency_type = match relation {
                        1 => "embedded",
                        2 => "optional",
                        3 => "required",
                        4 => "tool",
                        5 => "incompatible",
                        6 => "include",
                        _ => "unknown",
                    };
                    Some(ContentDependency {
                        project_id: Some(mod_id.to_string()),
                        version_id: None,
                        dependency_type: dependency_type.to_owned(),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn modrinth_candidate(
    version: &ferinth::structures::version::Version,
    name: &str,
    dependency_type: &str,
    installed: Option<&InstalledVersion>,
) -> Option<DependencyInfo> {
    let file = version
        .files
        .iter()
        .find(|file| file.primary)
        .or_else(|| version.files.first())?;
    Some(DependencyInfo {
        source: "modrinth".to_owned(),
        project_id: version.project_id.clone(),
        version_id: version.id.clone(),
        name: name.to_owned(),
        version_number: version.version_number.clone(),
        file_name: file.filename.clone(),
        download_url: file.url.to_string(),
        sha1: file.hashes.sha1.clone(),
        file_size: file.size as i64,
        dependency_type: dependency_type.to_owned(),
        installed: installed.is_some(),
        installed_version: installed
            .map(|value| value.version_number.clone())
            .unwrap_or_default(),
        installed_version_id: installed
            .map(|value| value.version_id.clone())
            .unwrap_or_default(),
        installed_file_name: installed
            .map(|value| value.file_name.clone())
            .unwrap_or_default(),
        installable: true,
    })
}

fn modrinth_version_candidates(
    core: &Core,
    context: &InstanceContext,
    info: &DependencyInfo,
    installed: &InstalledMods,
    include_all: bool,
) -> Vec<DependencyInfo> {
    if !info.installable || info.project_id.is_empty() {
        return vec![info.clone()];
    }
    let loaders: Option<Vec<&str>> = context.loader.as_deref().map(|loader| vec![loader]);
    let games: Option<Vec<&str>> = context
        .game_version
        .as_deref()
        .map(|version| vec![version]);
    let mut versions = if include_all {
        core.runtime
            .block_on(ferinth().version_list(&info.project_id))
            .unwrap_or_default()
    } else {
        core.runtime
            .block_on(ferinth().version_list_filtered(
                &info.project_id,
                loaders.as_deref(),
                games.as_deref(),
                None,
            ))
            .unwrap_or_default()
    };
    versions.sort_by(|a, b| b.date_published.cmp(&a.date_published));
    let installed_version = installed.modrinth.get(&info.project_id);
    let mut candidates: Vec<DependencyInfo> = versions
        .iter()
        .filter_map(|version| {
            modrinth_candidate(
                version,
                &info.name,
                &info.dependency_type,
                installed_version,
            )
        })
        .collect();
    let mut result = Vec::new();
    if let Some(default) = candidates
        .iter()
        .find(|candidate| candidate.version_id == info.version_id)
    {
        result.push(default.clone());
    } else {
        result.push(info.clone());
    }
    if let Some(installed_version) = installed_version {
        if !installed_version.version_id.is_empty()
            && !result
                .iter()
                .any(|candidate| candidate.version_id == installed_version.version_id)
        {
            result.push(DependencyInfo {
                source: "modrinth".to_owned(),
                project_id: info.project_id.clone(),
                version_id: installed_version.version_id.clone(),
                name: info.name.clone(),
                version_number: installed_version.version_number.clone(),
                file_name: installed_version.file_name.clone(),
                dependency_type: info.dependency_type.clone(),
                installed: true,
                installed_version: installed_version.version_number.clone(),
                installed_version_id: installed_version.version_id.clone(),
                installed_file_name: installed_version.file_name.clone(),
                installable: true,
                ..DependencyInfo::default()
            });
        }
    }
    for candidate in candidates.drain(..) {
        if candidate.version_id != info.version_id
            && !result
                .iter()
                .any(|existing| existing.version_id == candidate.version_id)
        {
            result.push(candidate);
        }
    }
    result.truncate(50);
    result
}

fn curseforge_candidate(
    file: &Value,
    project_id: &str,
    name: &str,
    dependency_type: &str,
    installed: Option<&InstalledVersion>,
) -> Option<DependencyInfo> {
    let file_name = file
        .get("fileName")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    Some(DependencyInfo {
        source: "curseforge".to_owned(),
        project_id: project_id.to_owned(),
        version_id: file
            .get("id")
            .and_then(Value::as_i64)
            .map(|id| id.to_string())
            .unwrap_or_default(),
        name: name.to_owned(),
        version_number: file
            .get("displayName")
            .and_then(Value::as_str)
            .unwrap_or(&file_name)
            .to_owned(),
        file_name,
        download_url: file
            .get("downloadUrl")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        sha1: file
            .get("hashes")
            .and_then(Value::as_array)
            .and_then(|hashes| {
                hashes
                    .iter()
                    .find(|hash| hash.get("algo").and_then(Value::as_i64) == Some(1))
            })
            .and_then(|hash| hash.get("value"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        file_size: file.get("fileLength").and_then(Value::as_i64).unwrap_or(0),
        dependency_type: dependency_type.to_owned(),
        installed: installed.is_some(),
        installed_version: installed
            .map(|value| value.version_number.clone())
            .unwrap_or_default(),
        installed_version_id: installed
            .map(|value| value.version_id.clone())
            .unwrap_or_default(),
        installed_file_name: installed
            .map(|value| value.file_name.clone())
            .unwrap_or_default(),
        installable: true,
    })
}

fn curseforge_version_candidates(
    core: &Core,
    context: &InstanceContext,
    info: &DependencyInfo,
    installed: &InstalledMods,
    include_all: bool,
) -> Vec<DependencyInfo> {
    if !info.installable {
        return vec![info.clone()];
    }
    let Ok(mod_id) = info.project_id.parse::<i64>() else {
        return vec![info.clone()];
    };
    let Some(key) = curseforge_key(core) else {
        return vec![info.clone()];
    };
    let installed_version = installed.curseforge.get(&mod_id);
    let mut candidates: Vec<DependencyInfo> =
        curseforge_file_candidates(core, mod_id, context, &key, include_all)
            .iter()
            .filter_map(|file| {
                curseforge_candidate(
                    file,
                    &info.project_id,
                    &info.name,
                    &info.dependency_type,
                    installed_version,
                )
            })
            .collect();
    let mut result = Vec::new();
    if let Some(default) = candidates
        .iter()
        .find(|candidate| candidate.version_id == info.version_id)
    {
        result.push(default.clone());
    } else {
        result.push(info.clone());
    }
    if let Some(installed_version) = installed_version {
        if !installed_version.version_id.is_empty()
            && !result
                .iter()
                .any(|candidate| candidate.version_id == installed_version.version_id)
        {
            result.push(DependencyInfo {
                source: "curseforge".to_owned(),
                project_id: info.project_id.clone(),
                version_id: installed_version.version_id.clone(),
                name: info.name.clone(),
                version_number: installed_version.version_number.clone(),
                file_name: installed_version.file_name.clone(),
                dependency_type: info.dependency_type.clone(),
                installed: true,
                installed_version: installed_version.version_number.clone(),
                installed_version_id: installed_version.version_id.clone(),
                installed_file_name: installed_version.file_name.clone(),
                installable: true,
                ..DependencyInfo::default()
            });
        }
    }
    for candidate in candidates.drain(..) {
        if candidate.version_id != info.version_id
            && !result
                .iter()
                .any(|existing| existing.version_id == candidate.version_id)
        {
            result.push(candidate);
        }
    }
    result.truncate(50);
    result
}

fn dependency_groups(
    core: &Core,
    context: &InstanceContext,
    installed: &InstalledMods,
    infos: Vec<DependencyInfo>,
) -> Vec<DependencyGroup> {
    infos
        .into_iter()
        .map(|info| {
            let versions = if info.source == "curseforge" {
                curseforge_version_candidates(core, context, &info, installed, false)
            } else {
                modrinth_version_candidates(core, context, &info, installed, false)
            };
            DependencyGroup {
                dependency: info,
                versions,
            }
        })
        .collect()
}

/// Lists the selectable versions for each prerequisite. `include_all` bypasses
/// the instance's game-version/loader filter for the "Show all versions"
/// toggle; the recommended and installed versions are always included.
pub fn list_dependency_versions(
    core: &Core,
    instance_id: &str,
    dependencies: Vec<DependencyInfo>,
    include_all: bool,
) -> Result<Vec<Vec<DependencyInfo>>> {
    let context = instance_context(core, instance_id);
    let index = build_mod_index(core, instance_id)?;
    Ok(dependencies
        .into_iter()
        .map(|dependency| {
            if dependency.source == "curseforge" {
                curseforge_version_candidates(
                    core,
                    &context,
                    &dependency,
                    &index.installed,
                    include_all,
                )
            } else {
                modrinth_version_candidates(
                    core,
                    &context,
                    &dependency,
                    &index.installed,
                    include_all,
                )
            }
        })
        .collect())
}

fn unresolved_dependency(name: &str, source: &str) -> DependencyInfo {
    DependencyInfo {
        source: source.to_owned(),
        name: name.to_owned(),
        dependency_type: "required".to_owned(),
        installable: false,
        ..DependencyInfo::default()
    }
}

/// Resolves the required dependencies of a content version against the mods
/// that are already installed in `instance_id`.
fn expand_dependencies(
    core: &Core,
    context: &InstanceContext,
    installed: &InstalledMods,
    initial: Vec<(ContentDependency, String)>,
) -> Vec<DependencyInfo> {
    let mut result = Vec::new();
    let mut seen = HashSet::new();
    let mut queue: VecDeque<(ContentDependency, String)> = initial
        .into_iter()
        .filter(|(dependency, _)| dependency.dependency_type == "required")
        .collect();
    while let Some((dependency, source)) = queue.pop_front() {
        let key = format!(
            "{}:{}",
            source,
            dependency
                .project_id
                .clone()
                .or_else(|| dependency.version_id.clone())
                .unwrap_or_default()
        );
        if !seen.insert(key) {
            continue;
        }
        let (info, children) = if source == "curseforge" {
            resolve_curseforge_dependency(core, &dependency, context, installed)
        } else {
            resolve_modrinth_dependency(core, &dependency, context, installed)
        };
        result.push(info);
        for child in children {
            queue.push_back((child, source.clone()));
        }
    }
    result.sort_by_key(|dependency| dependency.installed);
    result
}

pub fn check_dependencies(
    core: &Core,
    instance_id: &str,
    dependencies: Vec<ContentDependency>,
    source: &str,
) -> Result<Vec<DependencyGroup>> {
    if dependencies
        .iter()
        .all(|dependency| dependency.dependency_type != "required")
    {
        return Ok(Vec::new());
    }
    let context = instance_context(core, instance_id);
    let index = build_mod_index(core, instance_id)?;
    let initial = dependencies
        .into_iter()
        .filter(|dependency| dependency.dependency_type == "required")
        .map(|dependency| (dependency, source.to_owned()))
        .collect();
    let infos = expand_dependencies(core, &context, &index.installed, initial);
    Ok(dependency_groups(
        core,
        &context,
        &index.installed,
        infos,
    ))
}

/// Resolves the required dependencies introduced by locally imported jars.
/// Modrinth jars are matched by SHA1, CurseForge jars by fingerprint, and
/// anything else falls back to loader metadata (shown as not installable).
pub fn check_local_mod_dependencies(
    core: &Core,
    instance_id: &str,
    file_names: Vec<String>,
) -> Result<Vec<DependencyGroup>> {
    let context = instance_context(core, instance_id);
    let index = build_mod_index(core, instance_id)?;
    let targets: HashSet<String> = file_names.into_iter().collect();
    let mut initial = Vec::new();
    let mut unresolved = Vec::new();
    let mut unresolved_seen = HashSet::new();
    for hash in index
        .hashes
        .iter()
        .filter(|hash| targets.contains(&hash.file_name))
    {
        if let Some(version) = index.modrinth_versions.get(&hash.sha1) {
            for dependency in version.dependencies.iter().filter(|dependency| {
                dependency.dependency_type
                    == ferinth::structures::version::DependencyType::Required
            }) {
                initial.push((
                    dependency_to_content(dependency.clone()),
                    "modrinth".to_owned(),
                ));
            }
        } else if let Some(file) = index.curseforge_files.get(&hash.murmur) {
            for dependency in curseforge_dependencies(file)
                .into_iter()
                .filter(|dependency| dependency.dependency_type == "required")
            {
                initial.push((dependency, "curseforge".to_owned()));
            }
        } else {
            let path = mods::mods_dir(core, instance_id)?.join(&hash.file_name);
            for mod_id in mods::metadata_dependencies(&path) {
                if unresolved_seen.insert(mod_id.clone()) {
                    unresolved.push(unresolved_dependency(&mod_id, "local"));
                }
            }
        }
    }
    let mut infos = expand_dependencies(core, &context, &index.installed, initial);
    infos.extend(unresolved);
    infos.sort_by_key(|dependency| dependency.installed);
    Ok(dependency_groups(
        core,
        &context,
        &index.installed,
        infos,
    ))
}

pub fn install_dependency(
    core: &Arc<Core>,
    instance_id: &str,
    dependency: DependencyInfo,
) -> Result<String> {
    let replace_file = (!dependency.installed_file_name.is_empty())
        .then(|| dependency.installed_file_name.clone());
    if dependency.source == "curseforge" {
        let project_id: i64 = dependency
            .project_id
            .parse()
            .context("Invalid CurseForge project id")?;
        let file_id: i64 = dependency
            .version_id
            .parse()
            .context("Invalid CurseForge file id")?;
        return install_curseforge_file_replacing(
            core,
            instance_id,
            project_id,
            file_id,
            dependency.file_name,
            "mod",
            replace_file,
        );
    }
    if !dependency.installable || dependency.download_url.is_empty() {
        bail!("This prerequisite cannot be installed automatically");
    }
    let version = ContentVersion {
        id: dependency.version_id,
        project_id: dependency.project_id,
        name: dependency.name,
        version_number: dependency.version_number,
        game_versions: Vec::new(),
        loaders: Vec::new(),
        download_url: dependency.download_url,
        file_name: dependency.file_name,
        sha1: dependency.sha1,
        file_size: dependency.file_size,
        dependencies: Vec::new(),
    };
    install_modrinth_version_replacing(core, instance_id, version, "mod", replace_file)
}

pub fn install_modrinth_version(
    core: &Arc<Core>,
    instance_id: &str,
    version: ContentVersion,
    kind: &str,
) -> Result<String> {
    install_modrinth_version_replacing(core, instance_id, version, kind, None)
}

fn install_modrinth_version_replacing(
    core: &Arc<Core>,
    instance_id: &str,
    version: ContentVersion,
    kind: &str,
    replace_file: Option<String>,
) -> Result<String> {
    let task = core.task_start_for(
        "download",
        format!("Downloading {}", version.name),
        (!instance_id.trim().is_empty()).then_some(instance_id),
    );
    let task_for_task = task.clone();
    let core_for_task = Arc::clone(core);
    let instance_id = instance_id.to_owned();
    let kind = kind.to_owned();
    core.runtime.spawn(async move {
        let result = async {
            if kind == "modpack" {
                return install_pack_archive(
                    &core_for_task,
                    &task_for_task,
                    &version.download_url,
                    &version.file_name,
                    &version.sha1,
                    version.file_size.max(0) as u64,
                )
                .await;
            }
            download_content(
                &core_for_task,
                &task_for_task,
                &instance_id,
                &version,
                &kind,
            )
            .await?;
            if let Some(old_file) = replace_file {
                remove_replaced_file(
                    &core_for_task,
                    &instance_id,
                    &kind,
                    &old_file,
                    &version.file_name,
                );
            }
            Ok::<_, anyhow::Error>(())
        }
        .await;
        match result {
            Ok(()) => core_for_task.task_finish(&task_for_task, None),
            Err(error) => core_for_task.task_finish(&task_for_task, Some(error.to_string())),
        }
    });
    Ok(task)
}

fn remove_replaced_file(
    core: &Core,
    instance_id: &str,
    kind: &str,
    old_file: &str,
    new_file: &str,
) {
    if old_file.is_empty() {
        return;
    }
    let Ok(dir) = target_directory(core, instance_id, kind) else {
        return;
    };
    let old_name = safe_file_name(old_file);
    if old_name == safe_file_name(new_file) {
        return;
    }
    let old_path = dir.join(old_name);
    if old_path.is_file() {
        let _ = std::fs::remove_file(old_path);
        core.log(
            instance_id,
            "info",
            format!("Replaced old prerequisite {}", old_file),
        );
    }
}

async fn install_pack_archive(
    core: &Arc<Core>,
    task_id: &str,
    url: &str,
    file_name: &str,
    sha1: &str,
    size: u64,
) -> Result<()> {
    let directory = core.store.cache_dir().join("modpacks");
    std::fs::create_dir_all(&directory)?;
    let extension = Path::new(file_name)
        .extension()
        .and_then(|value| value.to_str())
        .filter(|value| !value.is_empty())
        .unwrap_or("zip")
        .to_owned();
    let target = directory.join(format!(
        "incoming-{}.{}",
        uuid::Uuid::new_v4().simple(),
        extension
    ));
    download_to_file(core, task_id, url, &target, size, sha1).await?;
    let result = crate::core::modpack::import(
        Arc::clone(core),
        &target.to_string_lossy(),
        None,
    );
    let _ = std::fs::remove_file(&target);
    result?;
    Ok(())
}

async fn download_content(
    core: &Core,
    task_id: &str,
    instance_id: &str,
    version: &ContentVersion,
    kind: &str,
) -> Result<()> {
    let target_dir = target_directory(core, instance_id, kind)?;
    std::fs::create_dir_all(&target_dir)?;
    let file_name = safe_file_name(&version.file_name);
    let target = unique_download_path(&target_dir, &file_name);
    let total = version.file_size.max(0) as u64;
    download_to_file(core, task_id, &version.download_url, &target, total, &version.sha1).await?;
    core.log(instance_id, "info", format!("Installed {}", file_name));
    core.toast("success", format!("Installed {}", file_name));
    core.notify_instances();
    Ok(())
}

pub fn apply_mod_update(core: &Arc<Core>, instance_id: &str, update: ModUpdate) -> Result<String> {
    let name = update.name.clone();
    let task = core.task_start_for(
        "download",
        format!("Updating {name}"),
        (!instance_id.trim().is_empty()).then_some(instance_id),
    );
    let task_for_task = task.clone();
    let core_for_task = Arc::clone(core);
    let instance_id = instance_id.to_owned();
    core.runtime.spawn(async move {
        let result = async {
            let dir = target_directory(&core_for_task, &instance_id, "mod")?;
            std::fs::create_dir_all(&dir)?;
            let remote = update
                .download_url
                .split(['?', '#'])
                .next()
                .unwrap_or_default();
            let remote_name = remote.rsplit('/').next().unwrap_or(&update.file_name);
            let file_name = safe_file_name(remote_name);
            let target = dir.join(&file_name);
            download_to_file(
                &core_for_task,
                &task_for_task,
                &update.download_url,
                &target,
                0,
                &update.sha1,
            )
            .await?;
            if update.file_name != file_name {
                let _ = std::fs::remove_file(dir.join(safe_file_name(&update.file_name)));
            }
            Ok::<_, anyhow::Error>(())
        }
        .await;
        match result {
            Ok(()) => {
                core_for_task.task_finish(&task_for_task, None);
                core_for_task.toast("success", format!("Updated {name}"));
                core_for_task.notify_instances();
            }
            Err(error) => {
                core_for_task.task_finish(&task_for_task, Some(error.to_string()));
                core_for_task.toast("error", format!("Failed to update {name}: {error}"));
            }
        }
    });
    Ok(task)
}

pub fn target_directory(core: &Core, instance_id: &str, kind: &str) -> Result<PathBuf> {
    let root = core.game_root();
    let instance = core.store.instance_dir(&root, instance_id)?;
    let dir = match kind {
        "resourcepack" => instance.join("resourcepacks"),
        "shader" => instance.join("shaderpacks"),
        "modpack" => instance,
        _ => instance.join("mods"),
    };
    Ok(dir)
}

fn safe_file_name(name: &str) -> String {
    let name = Path::new(name)
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| "download.bin".to_owned());
    name.replace(['/', '\\'], "_")
}

fn unique_download_path(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    if !path.exists() {
        return path;
    }
    let stem = Path::new(name)
        .file_stem()
        .map(|stem| stem.to_string_lossy().to_string())
        .unwrap_or_else(|| "file".to_owned());
    let ext = Path::new(name)
        .extension()
        .map(|ext| format!(".{}", ext.to_string_lossy()))
        .unwrap_or_default();
    for index in 1..1000 {
        let candidate = dir.join(format!("{stem}-{index}{ext}"));
        if !candidate.exists() {
            return candidate;
        }
    }
    dir.join(name)
}

pub async fn download_to_file(
    core: &Core,
    task_id: &str,
    url: &str,
    target: &Path,
    total: u64,
    sha1: &str,
) -> Result<()> {
    use futures_util::StreamExt;
    use tokio::io::AsyncWriteExt;
    if core.is_task_cancelled(task_id) {
        bail!("Task cancelled");
    }
    let response = core
        .http
        .get(url)
        .send()
        .await
        .with_context(|| format!("download failed: {url}"))?;
    if !response.status().is_success() {
        bail!("download returned HTTP {}", response.status());
    }
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let temp = target.with_extension(format!(
        "{}.part",
        target.extension().and_then(|ext| ext.to_str()).unwrap_or("bin")
    ));
    let display_name = target
        .file_name()
        .map(|value| value.to_string_lossy().to_string())
        .unwrap_or_else(|| "download".to_owned());
    let file_path = target.display().to_string();
    let started = std::time::Instant::now();
    let mut file = tokio::fs::File::create(&temp).await?;
    let mut hasher = Sha1::new();
    let mut downloaded = 0u64;
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        if core.is_task_cancelled(task_id) {
            drop(file);
            let _ = tokio::fs::remove_file(&temp).await;
            bail!("Task cancelled");
        }
        let chunk = chunk.context("download stream failed")?;
        downloaded = downloaded.saturating_add(chunk.len() as u64);
        hasher.update(&chunk);
        file.write_all(&chunk).await?;
        let speed =
            downloaded as f64 / started.elapsed().as_secs_f64().max(0.001);
        core.task_download(
            task_id,
            downloaded as i64,
            total.max(downloaded) as i64,
            format!("Downloading {display_name}"),
            speed,
            Some((
                &display_name,
                &file_path,
                downloaded as i64,
                total.max(downloaded) as i64,
                false,
            )),
        );
    }
    file.flush().await?;
    drop(file);
    core.task_download(
        task_id,
        downloaded as i64,
        total.max(downloaded) as i64,
        format!("Downloading {display_name}"),
        0.0,
        Some((
            &display_name,
            &file_path,
            downloaded as i64,
            total.max(downloaded) as i64,
            true,
        )),
    );
    let actual = hex::encode(hasher.finalize());
    if !sha1.is_empty() && !actual.eq_ignore_ascii_case(sha1) {
        let _ = tokio::fs::remove_file(&temp).await;
        bail!("hash mismatch (expected {sha1}, got {actual})");
    }
    tokio::fs::rename(&temp, target).await?;
    Ok(())
}

pub fn install_curseforge_file(
    core: &Arc<Core>,
    instance_id: &str,
    project_id: i64,
    file_id: i64,
    file_name: String,
    kind: &str,
) -> Result<String> {
    install_curseforge_file_replacing(
        core,
        instance_id,
        project_id,
        file_id,
        file_name,
        kind,
        None,
    )
}

fn install_curseforge_file_replacing(
    core: &Arc<Core>,
    instance_id: &str,
    project_id: i64,
    file_id: i64,
    file_name: String,
    kind: &str,
    replace_file: Option<String>,
) -> Result<String> {
    let task = core.task_start_for(
        "download",
        format!("Downloading {file_name}"),
        (!instance_id.trim().is_empty()).then_some(instance_id),
    );
    let task_for_task = task.clone();
    let core_for_task = Arc::clone(core);
    let instance_id = instance_id.to_owned();
    let kind = kind.to_owned();
    core.runtime.spawn(async move {
        let result = async {
            let url = curseforge_download_url(&core_for_task, project_id, file_id).await?;
            if kind == "modpack" {
                install_pack_archive(
                    &core_for_task,
                    &task_for_task,
                    &url,
                    &file_name,
                    "",
                    0,
                )
                .await?;
                core_for_task.toast("success", "Creating modpack instance");
                return Ok::<_, anyhow::Error>(());
            }
            let dir = target_directory(&core_for_task, &instance_id, &kind)?;
            std::fs::create_dir_all(&dir)?;
            let target = unique_download_path(&dir, &safe_file_name(&file_name));
            download_to_file(&core_for_task, &task_for_task, &url, &target, 0, "").await?;
            if let Some(old_file) = replace_file {
                remove_replaced_file(
                    &core_for_task,
                    &instance_id,
                    &kind,
                    &old_file,
                    &file_name,
                );
            }
            core_for_task.toast("success", format!("Installed {file_name}"));
            core_for_task.notify_instances();
            Ok::<_, anyhow::Error>(())
        }
        .await;
        match result {
            Ok(()) => core_for_task.task_finish(&task_for_task, None),
            Err(error) => core_for_task.task_finish(&task_for_task, Some(error.to_string())),
        }
    });
    Ok(task)
}

pub async fn curseforge_download_url(core: &Core, project_id: i64, file_id: i64) -> Result<String> {
    let key = core
        .settings_snapshot()
        .curseforge_api_key
        .filter(|key| !key.trim().is_empty())
        .context("CurseForge API key is not configured")?;
    let url = format!("{CURSEFORGE_BASE}/mods/{project_id}/files/{file_id}/download-url");
    let response = core
        .http
        .get(url)
        .header("x-api-key", key)
        .send()
        .await?;
    let value: Value = response.json().await?;
    value
        .get("data")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .context("CurseForge did not return a download URL")
}

pub fn search_curseforge(
    core: &Core,
    query: &str,
    project_type: &str,
    game_version: Option<&str>,
    loader: Option<&str>,
    offset: i64,
) -> Result<Vec<ContentHit>> {
    let key = core
        .settings_snapshot()
        .curseforge_api_key
        .filter(|key| !key.trim().is_empty())
        .context("CurseForge API key is not configured")?;
    let class_id = match project_type {
        "modpack" => "4471",
        "resourcepack" => "12",
        "shader" => "6552",
        _ => "6",
    };
    let mut url = format!(
        "{CURSEFORGE_BASE}/mods/search?gameId={GAME_ID}&classId={class_id}&searchFilter={}&index={}&pageSize=20",
        urlencoding(query),
        offset.max(0)
    );
    if let Some(version) = game_version.filter(|value| !value.is_empty()) {
        url.push_str(&format!("&gameVersion={}", urlencoding(version)));
    }
    if let Some(loader) = loader.filter(|value| !value.is_empty()) {
        if let Some(id) = curseforge_loader_id(loader) {
            url.push_str(&format!("&modLoaderType={id}"));
        }
    }
    let value: Value = core
        .runtime
        .block_on(async {
            core.http
                .get(url)
                .header("x-api-key", key)
                .send()
                .await?
                .json()
                .await
        })
        .context("CurseForge search failed")?;
    Ok(value
        .get("data")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .map(|item| ContentHit {
                    id: item
                        .get("id")
                        .and_then(Value::as_i64)
                        .map(|id| id.to_string())
                        .unwrap_or_default(),
                    slug: item
                        .get("slug")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned(),
                    title: item
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned(),
                    description: item
                        .get("summary")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned(),
                    author: String::new(),
                    downloads: item
                        .get("downloadCount")
                        .and_then(Value::as_f64)
                        .unwrap_or(0.0) as i64,
                    icon_url: item
                        .get("logo")
                        .and_then(|logo| logo.get("url"))
                        .and_then(Value::as_str)
                        .map(str::to_owned),
                    categories: item
                        .get("categories")
                        .and_then(Value::as_array)
                        .map(|items| {
                            items
                                .iter()
                                .filter_map(|item| item.get("name").and_then(Value::as_str))
                                .map(str::to_owned)
                                .collect()
                        })
                        .unwrap_or_default(),
                    game_versions: Vec::new(),
                    project_type: project_type.to_owned(),
                })
                .collect()
        })
        .unwrap_or_default())
}

pub fn list_curseforge_files(
    core: &Core,
    project_id: &str,
    game_version: Option<&str>,
    loader: Option<&str>,
) -> Result<Vec<ContentVersion>> {
    let key = core
        .settings_snapshot()
        .curseforge_api_key
        .filter(|key| !key.trim().is_empty())
        .context("CurseForge API key is not configured")?;
    let mut url = format!(
        "{CURSEFORGE_BASE}/mods/{project_id}/files?pageSize=50"
    );
    if let Some(version) = game_version.filter(|value| !value.is_empty()) {
        url.push_str(&format!("&gameVersion={}", urlencoding(version)));
    }
    if let Some(loader) = loader.filter(|value| !value.is_empty()) {
        if let Some(id) = curseforge_loader_id(loader) {
            url.push_str(&format!("&modLoaderType={id}"));
        }
    }
    let value: Value = core
        .runtime
        .block_on(async {
            core.http
                .get(url)
                .header("x-api-key", key)
                .send()
                .await?
                .json()
                .await
        })
        .context("CurseForge files failed")?;
    Ok(value
        .get("data")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|file| {
                    let file_id = file.get("id")?.as_i64()?;
                    let file_name = file.get("fileName")?.as_str()?.to_owned();
                    let display = file
                        .get("displayName")
                        .and_then(Value::as_str)
                        .unwrap_or(&file_name)
                        .to_owned();
                    Some(ContentVersion {
                        id: file_id.to_string(),
                        project_id: project_id.to_owned(),
                        name: display,
                        version_number: file_name.clone(),
                        game_versions: file
                            .get("gameVersions")
                            .and_then(Value::as_array)
                            .map(|items| {
                                items
                                    .iter()
                                    .filter_map(Value::as_str)
                                    .map(str::to_owned)
                                    .collect()
                            })
                            .unwrap_or_default(),
                        loaders: Vec::new(),
                        download_url: file
                            .get("downloadUrl")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_owned(),
                        file_name,
                        sha1: file
                            .get("hashes")
                            .and_then(Value::as_array)
                            .and_then(|hashes| {
                                hashes.iter().find(|hash| {
                                    hash.get("algo").and_then(Value::as_i64) == Some(1)
                                })
                            })
                            .and_then(|hash| hash.get("value"))
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_owned(),
                        file_size: file
                            .get("fileLength")
                            .and_then(Value::as_i64)
                            .unwrap_or(0),
                        dependencies: curseforge_dependencies(file),
                    })
                })
                .collect()
        })
        .unwrap_or_default())
}

pub fn check_mod_updates(core: &Core, instance_id: &str) -> Result<Vec<ModUpdate>> {
    let items = mods::list_mods(core, instance_id)?;
    // Reuse the hashes computed for dependency matching instead of reading
    // every jar a second time.
    let hashes = hash_installed_jars(core, instance_id)?;
    let hashes_by_name: HashMap<&str, &JarHash> = hashes
        .iter()
        .map(|hash| (hash.file_name.as_str(), hash))
        .collect();
    let context = instance_context(core, instance_id);
    let loaders: Vec<String> = context.loader.into_iter().collect();
    let game_versions: Vec<String> = context.game_version.into_iter().collect();
    let ferinth = ferinth();
    let mut updates = Vec::new();
    for item in items {
        let Some(hash) = hashes_by_name.get(item.file_name.as_str()) else {
            continue;
        };
        let hash = &hash.sha1;
        let Ok(current) = core.runtime.block_on(ferinth.version_get_from_hash(hash)) else {
            continue;
        };
        let filters = ferinth::structures::version::LatestVersionBody {
            loaders: loaders.clone(),
            game_versions: game_versions.clone(),
        };
        let Ok(version) = core
            .runtime
            .block_on(ferinth.version_get_latest_from_hash(hash, &filters))
        else {
            continue;
        };
        if version.id == current.id || version.date_published <= current.date_published {
            continue;
        }
        let Some(file) = version
            .files
            .iter()
            .find(|file| file.primary)
            .or_else(|| version.files.first())
        else {
            continue;
        };
        updates.push(ModUpdate {
            file_name: item.file_name,
            name: item.name,
            current_version: item.version,
            latest_version: version.version_number,
            download_url: file.url.to_string(),
            sha1: file.hashes.sha1.clone(),
            project_id: version.project_id,
            dependencies: version
                .dependencies
                .into_iter()
                .map(dependency_to_content)
                .collect(),
        });
    }
    Ok(updates)
}

pub fn upload_log(core: &Core, instance_id: &str) -> Result<String> {
    let mut text = core.get_logs(instance_id, 20_000).join("\n");
    if text.trim().is_empty() {
        let root = core.game_root();
        let path = core
            .store
            .instance_dir(&root, instance_id)?
            .join("logs")
            .join("latest.log");
        if path.is_file() {
            text = std::fs::read_to_string(&path).unwrap_or_default();
        }
    }
    if text.trim().is_empty() {
        bail!("No logs to upload");
    }
    const LIMIT: usize = 9 * 1024 * 1024;
    if text.len() > LIMIT {
        let mut start = text.len() - LIMIT;
        while !text.is_char_boundary(start) {
            start += 1;
        }
        text = text[start..].to_owned();
    }
    let value: Value = core.runtime.block_on(async {
        let response = core
            .http
            .post("https://api.mclo.gs/1/log")
            .form(&[("content", text.as_str())])
            .send()
            .await?;
        response.json::<Value>().await
    })?;
    if value
        .get("success")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        value
            .get("url")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .context("mclo.gs did not return a URL")
    } else {
        let error = value
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("Log upload failed");
        bail!("{error}")
    }
}

pub fn export_modpack(
    core: &Arc<Core>,
    instance_id: &str,
    destination: String,
) -> Result<String> {
    let task = core.task_start_for("export", "Exporting modpack", Some(instance_id));
    let core_for_task = Arc::clone(core);
    let id = instance_id.to_owned();
    let task_for_task = task.clone();
    let destination_for_task = destination.clone();
    core.runtime.spawn_blocking(move || {
        let result = export_modpack_impl(
            &core_for_task,
            &id,
            &destination_for_task,
            &task_for_task,
        );
        match result {
            Ok(()) => {
                core_for_task.task_finish(&task_for_task, None);
                core_for_task.toast(
                    "success",
                    format!("Modpack exported to {destination}"),
                );
            }
            Err(error) => {
                core_for_task.task_finish(&task_for_task, Some(error.to_string()));
                core_for_task.toast("error", format!("Export failed: {error}"));
            }
        }
    });
    Ok(task)
}

fn export_modpack_impl(
    core: &Arc<Core>,
    instance_id: &str,
    destination: &str,
    task_id: &str,
) -> Result<()> {
    use std::io::{Read, Write};
    use zip::write::SimpleFileOptions;

    let destination = PathBuf::from(destination);
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let root = core.game_root();
    let record = core.store.load_instance(&root, instance_id)?;
    let instance_dir = core.store.instance_dir(&root, instance_id)?;
    let mods_dir = instance_dir.join("mods");

    let mut files = Vec::new();
    let mut overrides: Vec<(String, PathBuf)> = Vec::new();
    let mut mods: Vec<PathBuf> = Vec::new();
    if mods_dir.is_dir() {
        for entry in std::fs::read_dir(&mods_dir)? {
            let entry = entry?;
            if !entry.file_type()?.is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if name.ends_with(".jar") {
                mods.push(entry.path());
            }
        }
    }
    mods.sort();
    let total = mods.len() as i64;
    core.task_update(task_id, 0, total, format!("Collecting {} mods", mods.len()));

    let client = ferinth();
    for (index, path) in mods.iter().enumerate() {
        if core.is_task_cancelled(task_id) {
            bail!("Task cancelled");
        }
        let file_name = path
            .file_name()
            .map(|value| value.to_string_lossy().to_string())
            .unwrap_or_else(|| "mod.jar".to_owned());
        core.task_update(task_id, index as i64, total, format!("Analyzing {file_name}"));
        let hashes = match file_hashes(path) {
            Ok(value) => value,
            Err(_) => {
                overrides.push((format!("mods/{file_name}"), path.clone()));
                continue;
            }
        };
        let remote = core.runtime.block_on(async {
            let version = client.version_get_from_hash(&hashes.0).await.ok()?;
            version
                .files
                .iter()
                .find(|file| file.hashes.sha1.eq_ignore_ascii_case(&hashes.0))
                .or_else(|| version.files.iter().find(|file| file.primary))
                .cloned()
        });
        let Some(remote_file) = remote else {
            overrides.push((format!("mods/{file_name}"), path.clone()));
            continue;
        };
        files.push(serde_json::json!({
            "path": format!("mods/{}", remote_file.filename),
            "hashes": { "sha1": hashes.0, "sha512": hashes.1 },
            "env": { "client": "required", "server": "required" },
            "downloads": [remote_file.url.to_string()],
            "fileSize": hashes.2,
        }));
    }

    for directory in ["config", "defaultconfigs"] {
        collect_override_files(
            &instance_dir,
            &instance_dir.join(directory),
            &mut overrides,
        )?;
    }
    let options = instance_dir.join("options.txt");
    if options.is_file() {
        overrides.push(("options.txt".to_owned(), options));
    }

    let mut dependencies = serde_json::Map::new();
    dependencies.insert(
        "minecraft".to_owned(),
        serde_json::Value::String(record.version.clone()),
    );
    if let Some(loader) = &record.loader {
        let key = match loader.kind.as_str() {
            "fabric" => Some("fabric-loader"),
            "quilt" => Some("quilt-loader"),
            "forge" => Some("forge"),
            "neoforge" => Some("neoforge"),
            _ => None,
        };
        if let Some(key) = key {
            let mut build = loader.build.clone();
            if build == "latest" || build.trim().is_empty() {
                build = crate::core::install::list_loader_builds(
                    core,
                    &loader.kind,
                    &record.version,
                )
                .ok()
                .and_then(|builds| builds.first().map(|item| item.version.clone()))
                .unwrap_or_default();
            }
            if !build.is_empty() {
                dependencies.insert(key.to_owned(), serde_json::Value::String(build));
            }
        }
    }

    let index = serde_json::json!({
        "formatVersion": 1,
        "game": "minecraft",
        "versionId": "1.0.0",
        "name": record.name,
        "summary": record.notes,
        "files": files,
        "dependencies": dependencies,
    });

    let file = std::fs::File::create(&destination)?;
    let mut zip = zip::ZipWriter::new(file);
    let options = SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    zip.start_file("modrinth.index.json", options)?;
    zip.write_all(serde_json::to_string_pretty(&index)?.as_bytes())?;

    let total = overrides.len() as i64;
    for (index, (relative, source)) in overrides.into_iter().enumerate() {
        if core.is_task_cancelled(task_id) {
            bail!("Task cancelled");
        }
        core.task_update(
            task_id,
            index as i64,
            total,
            format!("Packing {relative}"),
        );
        let mut source_file = std::fs::File::open(&source)?;
        zip.start_file(format!("overrides/{relative}"), options)?;
        let mut buffer = vec![0u8; 64 * 1024];
        loop {
            let read = source_file.read(&mut buffer)?;
            if read == 0 {
                break;
            }
            zip.write_all(&buffer[..read])?;
        }
    }
    zip.finish()?;
    Ok(())
}

fn collect_override_files(
    instance_dir: &Path,
    directory: &Path,
    out: &mut Vec<(String, PathBuf)>,
) -> Result<()> {
    if !directory.is_dir() {
        return Ok(());
    }
    for entry in std::fs::read_dir(directory)? {
        let entry = entry?;
        let path = entry.path();
        if entry.file_type()?.is_dir() {
            collect_override_files(instance_dir, &path, out)?;
        } else {
            let relative = path
                .strip_prefix(instance_dir)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            out.push((relative, path));
        }
    }
    Ok(())
}

fn file_hashes(path: &Path) -> Result<(String, String, i64)> {
    use std::io::Read;
    use sha2::Sha512;
    let mut file = std::fs::File::open(path)?;
    let mut sha1 = Sha1::new();
    let mut sha512 = Sha512::new();
    let mut buffer = vec![0u8; 64 * 1024];
    let mut size = 0i64;
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        sha1.update(&buffer[..read]);
        sha512.update(&buffer[..read]);
        size += read as i64;
    }
    Ok((
        hex::encode(sha1.finalize()),
        hex::encode(sha512.finalize()),
        size,
    ))
}

pub fn ping_server(core: &Core, host: &str, port: u16) -> Result<ServerStatusInfo> {
    use crust_core::network::status::Status;
    let status = core
        .runtime
        .block_on(Status::new(host, port).get_status())
        .context("server ping failed")?;
    Ok(ServerStatusInfo {
        host: host.to_owned(),
        port,
        online: !status.error,
        players: status.players_connect as i64,
        max_players: status.players_max as i64,
        version: status.version,
        motd: status.description.unwrap_or_default(),
        latency_ms: status.ms as i64,
        icon_data_url: status.favicon,
    })
}

fn curseforge_loader_id(loader: &str) -> Option<i64> {
    match loader.to_ascii_lowercase().as_str() {
        "forge" => Some(1),
        "fabric" => Some(4),
        "quilt" => Some(5),
        "neoforge" => Some(6),
        _ => None,
    }
}

fn urlencoding(value: &str) -> String {
    value
        .bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (byte as char).to_string()
            }
            b' ' => "%20".to_owned(),
            other => format!("%{other:02X}"),
        })
        .collect()
}

pub fn now_stamp() -> i64 {
    now_millis()
}
