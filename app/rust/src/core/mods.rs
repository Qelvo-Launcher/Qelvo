use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Instant, UNIX_EPOCH};

use anyhow::{Result, bail};
use serde_json::Value;
use sha1::{Digest, Sha1};
use zip::ZipArchive;

use crate::api::types::{InstanceFiles, ModItem, PackItem, ScreenshotItem, WorldItem};
use crate::core::{Core, now_millis};

/// A parsed jar and its extracted icon, keyed by path, size and modification
/// time. Reparsing every jar on each visit to the Mods tab is the single most
/// expensive part of opening an instance, so results are kept in memory.
#[derive(Clone)]
pub(crate) struct CachedModMeta {
    parsed: ParsedMod,
    icon_path: Option<String>,
}

const MOD_META_CACHE_LIMIT: usize = 20_000;
const ICON_NAMES: [&str; 3] = ["icon.png", "logo.png", "pack.png"];

fn modified_millis(metadata: &fs::Metadata) -> i64 {
    metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

fn mod_cache_key(path: &Path, size: u64, modified: i64) -> String {
    format!("{}\u{1f}{size}\u{1f}{modified}", path.display())
}

fn worker_count() -> usize {
    std::thread::available_parallelism()
        .map(|value| value.get())
        .unwrap_or(2)
        .min(8)
}

pub fn mods_dir(core: &Core, id: &str) -> Result<PathBuf> {
    let root = core.game_root();
    Ok(core.store.instance_dir(&root, id)?.join("mods"))
}

pub fn count_mods(root: &Path, id: &str) -> u32 {
    let dir = root.join("instances").join(id).join("mods");
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    entries
        .filter_map(Result::ok)
        .filter(|entry| {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            name.ends_with(".jar") || name.ends_with(".jar.disabled")
        })
        .count() as u32
}

struct ModEntry {
    file_name: String,
    path: PathBuf,
    enabled: bool,
    size: i64,
    size_u64: u64,
    modified: i64,
    key: String,
}

pub fn list_mods(core: &Core, id: &str) -> Result<Vec<ModItem>> {
    let dir = mods_dir(core, id)?;
    if !dir.exists() {
        return Ok(Vec::new());
    }

    let mut entries = Vec::new();
    for entry in fs::read_dir(&dir)? {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            continue;
        }
        let file_name = entry.file_name().to_string_lossy().to_string();
        let lower = file_name.to_lowercase();
        if !(lower.ends_with(".jar") || lower.ends_with(".jar.disabled")) {
            continue;
        }
        let metadata = entry.metadata().ok();
        let size_u64 = metadata.as_ref().map(|value| value.len()).unwrap_or(0);
        let modified = metadata.as_ref().map(modified_millis).unwrap_or(0);
        let path = entry.path();
        entries.push(ModEntry {
            file_name,
            enabled: !lower.ends_with(".disabled"),
            size: size_u64 as i64,
            size_u64,
            modified,
            key: mod_cache_key(&path, size_u64, modified),
            path,
        });
    }

    // Serve everything we have already parsed, then parse the remaining jars
    // in parallel. Hashing/opening a jar is IO-bound, so a handful of workers
    // shortens the first visit to a large modpack dramatically.
    let mut results: Vec<Option<CachedModMeta>> = vec![None; entries.len()];
    {
        let cache = core.mod_meta_cache.lock();
        for (index, entry) in entries.iter().enumerate() {
            if let Some(meta) = cache.get(&entry.key) {
                results[index] = Some(meta.clone());
            }
        }
    }
    let missing: Vec<usize> = (0..entries.len())
        .filter(|index| results[*index].is_none())
        .collect();

    if !missing.is_empty() {
        let parsed: Vec<Option<CachedModMeta>> = if missing.len() < 3 || worker_count() <= 1 {
            missing
                .iter()
                .map(|index| Some(load_mod_meta(core, id, &entries[*index])))
                .collect()
        } else {
            let next = AtomicUsize::new(0);
            let output: Mutex<Vec<Option<CachedModMeta>>> =
                Mutex::new((0..missing.len()).map(|_| None).collect());
            let workers = worker_count().min(missing.len());
            std::thread::scope(|scope| {
                for _ in 0..workers {
                    scope.spawn(|| loop {
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        if index >= missing.len() {
                            break;
                        }
                        let meta = load_mod_meta(core, id, &entries[missing[index]]);
                        if let Ok(mut values) = output.lock() {
                            values[index] = Some(meta);
                        }
                    });
                }
            });
            output.into_inner().unwrap_or_default()
        };
        for (index, value) in missing.iter().zip(parsed) {
            results[*index] = value;
        }
    }

    {
        let mut cache = core.mod_meta_cache.lock();
        if cache.len() > MOD_META_CACHE_LIMIT {
            cache.clear();
        }
        for (index, entry) in entries.iter().enumerate() {
            if let Some(meta) = &results[index] {
                cache.insert(entry.key.clone(), meta.clone());
            }
        }
    }

    let mut mods = Vec::with_capacity(entries.len());
    for (entry, meta) in entries.into_iter().zip(results) {
        let Some(meta) = meta else { continue };
        mods.push(ModItem {
            file_name: entry.file_name,
            name: meta.parsed.name,
            version: meta.parsed.version,
            loader: meta.parsed.loader,
            description: meta.parsed.description,
            enabled: entry.enabled,
            size: entry.size,
            icon_path: meta.icon_path,
            mod_id: meta.parsed.mod_id,
            authors: meta.parsed.authors,
            dependencies: meta.parsed.dependencies,
        });
    }
    mods.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    Ok(mods)
}

fn fallback_parsed(file_name: &str) -> ParsedMod {
    ParsedMod {
        name: file_name
            .trim_end_matches(".disabled")
            .trim_end_matches(".jar")
            .to_owned(),
        loader: "unknown".to_owned(),
        ..ParsedMod::default()
    }
}

fn load_mod_meta(core: &Core, instance_id: &str, entry: &ModEntry) -> CachedModMeta {
    let (parsed, icon_bytes) = parse_mod_with_icon(&entry.path, &entry.file_name);
    let icon_path = icon_bytes.and_then(|bytes| {
        write_cached_icon(
            core,
            instance_id,
            &entry.file_name,
            entry.size_u64,
            entry.modified,
            &bytes,
        )
        .ok()
    });
    CachedModMeta { parsed, icon_path }
}

fn write_cached_icon(
    core: &Core,
    instance_id: &str,
    file_name: &str,
    size: u64,
    modified: i64,
    bytes: &[u8],
) -> Result<String> {
    let cache_key = format!("{instance_id}-{file_name}-{size}-{modified}");
    let hash = Sha1::digest(cache_key.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    let cache_dir = core.store.cache_dir().join("icons");
    fs::create_dir_all(&cache_dir)?;
    let cached = cache_dir.join(format!("{hash}.png"));
    if !cached.exists() {
        fs::write(&cached, bytes)?;
    }
    Ok(cached.to_string_lossy().to_string())
}

pub fn list_instance_files(core: &Core, id: &str) -> Result<InstanceFiles> {
    Ok(InstanceFiles {
        mods: list_mods(core, id)?,
        resource_packs: list_packs(core, id, "resourcepacks")?,
        shader_packs: list_packs(core, id, "shaderpacks")?,
        worlds: list_worlds(core, id)?,
        screenshots: list_screenshots(core, id)?,
    })
}

#[derive(Default, Clone)]
struct ParsedMod {
    name: String,
    version: String,
    loader: String,
    description: String,
    authors: Vec<String>,
    dependencies: Vec<String>,
    mod_id: Option<String>,
}

fn parse_mod(path: &Path) -> Result<ParsedMod> {
    let file = File::open(path)?;
    let mut archive = ZipArchive::new(file)?;
    match parse_mod_archive(&mut archive) {
        Some(parsed) => Ok(parsed),
        None => bail!("no recognised mod metadata"),
    }
}

fn parse_mod_archive(archive: &mut ZipArchive<File>) -> Option<ParsedMod> {
    if let Ok(mut entry) = archive.by_name("fabric.mod.json") {
        let mut text = String::new();
        if entry.read_to_string(&mut text).is_ok() {
            if let Ok(value) = serde_json::from_str::<Value>(&text) {
                return Some(parse_fabric(&value));
            }
        }
    }
    if let Ok(mut entry) = archive.by_name("quilt.mod.json") {
        let mut text = String::new();
        if entry.read_to_string(&mut text).is_ok() {
            if let Ok(value) = serde_json::from_str::<Value>(&text) {
                return Some(parse_quilt(&value));
            }
        }
    }
    for candidate in [
        "META-INF/neoforge.mods.toml",
        "META-INF/mods.toml",
        "mods.toml",
    ] {
        if let Ok(mut entry) = archive.by_name(candidate) {
            let mut text = String::new();
            if entry.read_to_string(&mut text).is_ok() {
                if let Ok(value) = toml::from_str::<toml::Value>(&text) {
                    return Some(parse_forge(&value));
                }
            }
        }
    }
    if let Ok(mut entry) = archive.by_name("mcmod.info") {
        let mut text = String::new();
        if entry.read_to_string(&mut text).is_ok() {
            if let Ok(value) = serde_json::from_str::<Value>(&text) {
                return Some(parse_mcmod_info(&value));
            }
        }
    }
    None
}

/// Reads the mod metadata and icon with a single archive open. The previous
/// implementation opened every jar twice (once for metadata and once for the
/// icon), which doubled the cost of listing a large modpack.
fn parse_mod_with_icon(path: &Path, fallback_name: &str) -> (ParsedMod, Option<Vec<u8>>) {
    let Some(mut archive) = File::open(path)
        .ok()
        .and_then(|file| ZipArchive::new(file).ok())
    else {
        return (fallback_parsed(fallback_name), None);
    };
    let parsed = parse_mod_archive(&mut archive).unwrap_or_else(|| fallback_parsed(fallback_name));
    let mut icon = None;
    for name in ICON_NAMES {
        if let Ok(mut entry) = archive.by_name(name) {
            let mut bytes = Vec::new();
            if entry.read_to_end(&mut bytes).is_ok() && !bytes.is_empty() {
                icon = Some(bytes);
                break;
            }
        }
    }
    (parsed, icon)
}

fn parse_fabric(value: &Value) -> ParsedMod {
    let name = value
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("Unknown mod")
        .to_owned();
    let authors = match value.get("authors") {
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(|item| match item {
                Value::String(name) => Some(name.clone()),
                Value::Object(object) => object
                    .get("name")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    };
    let dependencies = value
        .get("depends")
        .and_then(Value::as_object)
        .map(|object| {
            object
                .keys()
                .filter(|id| !is_system_dependency(id))
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    ParsedMod {
        name,
        version: value
            .get("version")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        loader: "fabric".to_owned(),
        description: value
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        authors,
        dependencies,
        mod_id: value.get("id").and_then(Value::as_str).map(str::to_owned),
    }
}

fn parse_quilt(value: &Value) -> ParsedMod {
    let loader = value.get("quilt_loader").unwrap_or(value);
    let metadata = loader.get("metadata").unwrap_or(loader);
    ParsedMod {
        name: metadata
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("Unknown mod")
            .to_owned(),
        version: loader
            .get("version")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        loader: "quilt".to_owned(),
        description: metadata
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        authors: Vec::new(),
        dependencies: loader
            .get("depends")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| item.get("id").and_then(Value::as_str))
                    .filter(|id| !is_system_dependency(id))
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default(),
        mod_id: loader.get("id").and_then(Value::as_str).map(str::to_owned),
    }
}

fn is_system_dependency(id: &str) -> bool {
    matches!(
        id.to_ascii_lowercase().as_str(),
        "minecraft"
            | "java"
            | "fabric"
            | "fabricloader"
            | "fabric-loader"
            | "quilt_loader"
            | "quilt-loader"
            | "forge"
            | "neoforge"
            | "fml"
    )
}

/// Forge and NeoForge declare dependencies as `[[dependencies.<modid>]]`
/// tables (which becomes a map of arrays in TOML) or, in some templates, as a
/// plain array. Only mandatory/required entries are returned.
fn parse_forge_dependencies(value: &toml::Value) -> Vec<String> {
    let Some(dependencies) = value.get("dependencies") else {
        return Vec::new();
    };
    let mut entries: Vec<&toml::Value> = Vec::new();
    if let Some(items) = dependencies.as_array() {
        entries.extend(items);
    }
    if let Some(table) = dependencies.as_table() {
        for items in table.values().filter_map(toml::Value::as_array) {
            entries.extend(items);
        }
    }
    let mut result = Vec::new();
    for entry in entries {
        let Some(mod_id) = entry.get("modId").and_then(toml::Value::as_str) else {
            continue;
        };
        if is_system_dependency(mod_id) {
            continue;
        }
        let required = entry
            .get("mandatory")
            .and_then(toml::Value::as_bool)
            .or_else(|| {
                entry
                    .get("type")
                    .and_then(toml::Value::as_str)
                    .map(|kind| kind.eq_ignore_ascii_case("required"))
            })
            .unwrap_or(false);
        if required && !result.iter().any(|id| id == mod_id) {
            result.push(mod_id.to_owned());
        }
    }
    result
}

fn parse_forge(value: &toml::Value) -> ParsedMod {
    let first = value
        .get("mods")
        .and_then(toml::Value::as_array)
        .and_then(|items| items.first());
    let Some(first) = first else {
        return ParsedMod::default();
    };
    let get = |key: &str| {
        first
            .get(key)
            .and_then(toml::Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let authors = first
        .get("authors")
        .and_then(toml::Value::as_str)
        .map(|value| {
            value
                .split(',')
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    ParsedMod {
        name: {
            let name = get("displayName");
            if name.is_empty() { get("modId") } else { name }
        },
        version: get("version"),
        loader: "forge".to_owned(),
        description: get("description"),
        authors,
        dependencies: parse_forge_dependencies(value),
        mod_id: {
            let id = get("modId");
            (!id.is_empty()).then_some(id)
        },
    }
}

fn parse_mcmod_info(value: &Value) -> ParsedMod {
    let first = value
        .as_array()
        .and_then(|items| items.first())
        .unwrap_or(value);
    let authors = first
        .get("authorList")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    ParsedMod {
        name: first
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("Unknown mod")
            .to_owned(),
        version: first
            .get("version")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        loader: "forge".to_owned(),
        description: first
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        authors,
        dependencies: first
            .get("dependencies")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .filter(|id| !is_system_dependency(id))
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default(),
        mod_id: first
            .get("modid")
            .and_then(Value::as_str)
            .map(str::to_owned),
    }
}

pub fn set_enabled(core: &Core, instance_id: &str, file_name: &str, enabled: bool) -> Result<()> {
    let dir = mods_dir(core, instance_id)?;
    let source = safe_child(&dir, file_name)?;
    if !source.is_file() {
        bail!("mod file not found");
    }
    let current = source.file_name().unwrap().to_string_lossy().to_string();
    let target_name = if enabled {
        current
            .strip_suffix(".disabled")
            .map(str::to_owned)
            .unwrap_or_else(|| current.clone())
    } else if current.ends_with(".disabled") {
        current.clone()
    } else {
        format!("{current}.disabled")
    };
    if target_name == current {
        return Ok(());
    }
    let target = dir.join(target_name);
    if target.exists() {
        bail!("target file already exists");
    }
    fs::rename(&source, &target)?;
    Ok(())
}

pub fn delete(core: &Core, instance_id: &str, file_name: &str) -> Result<()> {
    let dir = mods_dir(core, instance_id)?;
    let path = safe_child(&dir, file_name)?;
    if path.is_file() {
        fs::remove_file(path)?;
    }
    Ok(())
}

pub fn import(core: &Core, instance_id: &str, paths: Vec<String>) -> Result<Vec<String>> {
    let dir = mods_dir(core, instance_id)?;
    fs::create_dir_all(&dir)?;
    let mut imported = Vec::new();
    for source in paths {
        let source = PathBuf::from(source);
        if !source.is_file() {
            continue;
        }
        let file_name = source
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_else(|| "mod.jar".to_owned());
        let target = unique_path(&dir, &file_name);
        fs::copy(&source, &target)?;
        imported.push(
            target
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or(file_name),
        );
    }
    Ok(imported)
}

/// Reads the loader metadata dependencies (mod ids) from a jar. Used as a
/// fallback when the jar cannot be matched to Modrinth or CurseForge.
pub fn metadata_dependencies(path: &Path) -> Vec<String> {
    parse_mod(path)
        .map(|parsed| parsed.dependencies)
        .unwrap_or_default()
}

fn unique_path(dir: &Path, file_name: &str) -> PathBuf {
    let path = dir.join(file_name);
    if !path.exists() {
        return path;
    }
    let stem = Path::new(file_name)
        .file_stem()
        .map(|stem| stem.to_string_lossy().to_string())
        .unwrap_or_else(|| "file".to_owned());
    let extension = Path::new(file_name)
        .extension()
        .map(|ext| format!(".{}", ext.to_string_lossy()))
        .unwrap_or_default();
    for index in 1..1000 {
        let candidate = dir.join(format!("{stem}-{index}{extension}"));
        if !candidate.exists() {
            return candidate;
        }
    }
    dir.join(format!("{stem}-copy{extension}"))
}

fn safe_child(dir: &Path, name: &str) -> Result<PathBuf> {
    if name.contains('/') || name.contains('\\') || name == "." || name == ".." {
        bail!("invalid file name");
    }
    Ok(dir.join(name))
}

pub fn list_packs(core: &Core, instance_id: &str, kind: &str) -> Result<Vec<PackItem>> {
    let root = core.game_root();
    let dir = core.store.instance_dir(&root, instance_id)?.join(kind);
    let mut packs = Vec::new();
    if !dir.exists() {
        return Ok(packs);
    }
    for entry in fs::read_dir(&dir)? {
        let entry = entry?;
        let file_name = entry.file_name().to_string_lossy().to_string();
        if file_name.starts_with('.') {
            continue;
        }
        let path = entry.path();
        let (name, description) = if path.is_dir() {
            read_pack_meta(&path.join("pack.mcmeta")).unwrap_or((file_name.clone(), String::new()))
        } else if file_name.to_lowercase().ends_with(".zip") {
            read_pack_meta_zip(&path).unwrap_or((
                file_name.trim_end_matches(".zip").to_owned(),
                String::new(),
            ))
        } else {
            continue;
        };
        let size = if path.is_file() {
            entry.metadata().map(|m| m.len() as i64).unwrap_or(0)
        } else {
            dir_size_cached(core, &path)
        };
        let icon = path.join("pack.png");
        let icon_path = if icon.is_file() {
            Some(icon.to_string_lossy().to_string())
        } else {
            None
        };
        packs.push(PackItem {
            file_name,
            name,
            description,
            icon_path,
            enabled: true,
            size,
        });
    }
    packs.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    Ok(packs)
}

fn read_pack_meta(path: &Path) -> Option<(String, String)> {
    let text = fs::read_to_string(path).ok()?;
    let value: Value = serde_json::from_str(&text).ok()?;
    let pack = value.get("pack")?;
    let description = pack
        .get("description")
        .map(|value| match value {
            Value::String(text) => text.clone(),
            other => other.to_string(),
        })
        .unwrap_or_default();
    Some((description.clone(), description))
}

fn read_pack_meta_zip(path: &Path) -> Option<(String, String)> {
    let file = File::open(path).ok()?;
    let mut archive = ZipArchive::new(file).ok()?;
    let mut entry = archive.by_name("pack.mcmeta").ok()?;
    let mut text = String::new();
    entry.read_to_string(&mut text).ok()?;
    let value: Value = serde_json::from_str(&text).ok()?;
    let description = value
        .get("pack")?
        .get("description")
        .map(|value| match value {
            Value::String(text) => text.clone(),
            other => other.to_string(),
        })
        .unwrap_or_default();
    Some((description.clone(), description))
}

pub fn list_worlds(core: &Core, instance_id: &str) -> Result<Vec<WorldItem>> {
    let root = core.game_root();
    let saves = core.store.instance_dir(&root, instance_id)?.join("saves");
    if !saves.exists() {
        return Ok(Vec::new());
    }
    let mut entries = Vec::new();
    for entry in fs::read_dir(&saves)? {
        let entry = entry?;
        if !entry.file_type()?.is_dir() {
            continue;
        }
        let folder = entry.file_name().to_string_lossy().to_string();
        let path = entry.path();
        let last_modified = entry
            .metadata()
            .and_then(|meta| meta.modified())
            .ok()
            .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|duration| duration.as_millis() as i64)
            .unwrap_or(0);
        let icon = path.join("icon.png");
        entries.push((
            folder,
            path,
            last_modified,
            icon.is_file().then(|| icon.to_string_lossy().to_string()),
        ));
    }

    // World sizes are recursive; compute them concurrently on a cold cache.
    let paths: Vec<PathBuf> = entries.iter().map(|entry| entry.1.clone()).collect();
    let sizes = parallel_dir_sizes(core, &paths);

    let mut worlds: Vec<WorldItem> = entries
        .into_iter()
        .zip(sizes)
        .map(|((folder, _path, last_modified, icon_path), size)| WorldItem {
            folder: folder.clone(),
            name: folder,
            size,
            last_modified,
            icon_path,
        })
        .collect();
    worlds.sort_by(|a, b| b.last_modified.cmp(&a.last_modified));
    Ok(worlds)
}

pub fn delete_world(core: &Core, instance_id: &str, folder: &str) -> Result<()> {
    if folder.contains('/') || folder.contains('\\') || folder == ".." {
        bail!("invalid world folder");
    }
    let root = core.game_root();
    let path = core
        .store
        .instance_dir(&root, instance_id)?
        .join("saves")
        .join(folder);
    if path.is_dir() {
        fs::remove_dir_all(path)?;
    }
    Ok(())
}

pub fn list_screenshots(core: &Core, instance_id: &str) -> Result<Vec<ScreenshotItem>> {
    let root = core.game_root();
    let directory = core
        .store
        .instance_dir(&root, instance_id)?
        .join("screenshots");
    let mut shots = Vec::new();
    if !directory.is_dir() {
        return Ok(shots);
    }
    for entry in fs::read_dir(&directory)? {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            continue;
        }
        let file_name = entry.file_name().to_string_lossy().to_string();
        let extension = Path::new(&file_name)
            .extension()
            .and_then(|value| value.to_str())
            .map(|value| value.to_ascii_lowercase())
            .unwrap_or_default();
        if !matches!(extension.as_str(), "png" | "jpg" | "jpeg" | "webp") {
            continue;
        }
        let metadata = entry.metadata().ok();
        let size = metadata.as_ref().map(|meta| meta.len() as i64).unwrap_or(0);
        let last_modified = metadata
            .as_ref()
            .and_then(|meta| meta.modified().ok())
            .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|duration| duration.as_millis() as i64)
            .unwrap_or(0);
        shots.push(ScreenshotItem {
            path: entry.path().to_string_lossy().to_string(),
            file_name,
            size,
            last_modified,
        });
    }
    shots.sort_by(|a, b| b.last_modified.cmp(&a.last_modified));
    Ok(shots)
}

pub fn delete_screenshot(core: &Core, instance_id: &str, file_name: &str) -> Result<()> {
    if file_name.contains('/') || file_name.contains('\\') || file_name == ".." {
        bail!("invalid screenshot name");
    }
    let root = core.game_root();
    let path = core
        .store
        .instance_dir(&root, instance_id)?
        .join("screenshots")
        .join(file_name);
    if path.is_file() {
        fs::remove_file(path)?;
    }
    Ok(())
}

pub fn backup_world(core: &Core, instance_id: &str, folder: &str) -> Result<String> {
    if folder.contains('/') || folder.contains('\\') || folder == ".." {
        bail!("invalid world folder");
    }
    let root = core.game_root();
    let instance = core.store.instance_dir(&root, instance_id)?;
    let source = instance.join("saves").join(folder);
    if !source.is_dir() {
        bail!("world not found");
    }
    let backup_dir = instance.join("backups").join("worlds");
    fs::create_dir_all(&backup_dir)?;
    let target = backup_dir.join(format!("{folder}-{}.zip", now_millis()));
    let file = File::create(&target)?;
    let mut zip = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    add_dir_to_zip(&mut zip, &source, &source, options)?;
    zip.finish()?;
    Ok(target.to_string_lossy().to_string())
}

fn add_dir_to_zip(
    zip: &mut zip::ZipWriter<File>,
    root: &Path,
    dir: &Path,
    options: zip::write::SimpleFileOptions,
) -> Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let relative = path.strip_prefix(root)?;
        if path.is_dir() {
            add_dir_to_zip(zip, root, &path, options)?;
        } else if path.is_file() {
            zip.start_file(relative.to_string_lossy().replace('\\', "/"), options)?;
            let mut input = File::open(&path)?;
            std::io::copy(&mut input, zip)?;
        }
    }
    Ok(())
}

fn dir_size(path: &Path) -> i64 {
    let mut total = 0i64;
    let Ok(entries) = fs::read_dir(path) else {
        return 0;
    };
    for entry in entries.flatten() {
        let Ok(meta) = entry.metadata() else { continue };
        if meta.is_dir() {
            total += dir_size(&entry.path());
        } else {
            total += meta.len() as i64;
        }
    }
    total
}

fn dir_size_cached(core: &Core, path: &Path) -> i64 {
    if let Some((at, size)) = core.dir_size_cache.lock().get(path) {
        if at.elapsed() < crate::core::DIR_SIZE_TTL {
            return *size;
        }
    }
    let size = dir_size(path);
    core.dir_size_cache
        .lock()
        .insert(path.to_path_buf(), (Instant::now(), size));
    size
}

fn parallel_dir_sizes(core: &Core, paths: &[PathBuf]) -> Vec<i64> {
    if paths.is_empty() {
        return Vec::new();
    }
    let workers = worker_count().min(paths.len());
    if workers <= 1 || paths.len() < 2 {
        return paths
            .iter()
            .map(|path| dir_size_cached(core, path))
            .collect();
    }
    let next = AtomicUsize::new(0);
    let output = Mutex::new(vec![0i64; paths.len()]);
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| loop {
                let index = next.fetch_add(1, Ordering::Relaxed);
                if index >= paths.len() {
                    break;
                }
                let size = dir_size_cached(core, &paths[index]);
                if let Ok(mut values) = output.lock() {
                    values[index] = size;
                }
            });
        }
    });
    output.into_inner().unwrap_or_else(|poison| poison.into_inner())
}

pub fn import_worlds(core: &Core, instance_id: &str, paths: Vec<String>) -> Result<u32> {
    let root = core.game_root();
    let instance = core.store.instance_dir(&root, instance_id)?;
    let saves = instance.join("saves");
    fs::create_dir_all(&saves)?;
    let mut imported = 0u32;

    for source in paths {
        let source = PathBuf::from(source);
        if !source.is_file() {
            continue;
        }
        let stem = source
            .file_stem()
            .and_then(|value| value.to_str())
            .unwrap_or("world");
        let destination = unique_world_dir(&saves, stem);
        fs::create_dir_all(&destination)?;

        let file = File::open(&source)?;
        let mut archive = ZipArchive::new(file)?;

        // Detect a common top-level folder that wraps the world files.
        let mut prefix = String::new();
        for index in 0..archive.len() {
            let Ok(entry) = archive.by_index(index) else {
                continue;
            };
            let Some(path) = entry.enclosed_name() else {
                continue;
            };
            let normalized = path.to_string_lossy().replace('\\', "/");
            if normalized.ends_with("level.dat") {
                prefix = normalized.trim_end_matches("level.dat").to_owned();
                break;
            }
        }

        for index in 0..archive.len() {
            let mut entry = archive.by_index(index)?;
            let Some(path) = entry.enclosed_name() else {
                continue;
            };
            let mut relative = path.to_string_lossy().replace('\\', "/");
            if !prefix.is_empty() {
                match relative.strip_prefix(&prefix) {
                    Some(stripped) => relative = stripped.to_owned(),
                    None => continue,
                }
            }
            let relative = relative.trim_start_matches('/');
            if relative.is_empty() {
                continue;
            }
            let output = destination.join(relative);
            if entry.is_dir() {
                fs::create_dir_all(&output)?;
            } else {
                if let Some(parent) = output.parent() {
                    fs::create_dir_all(parent)?;
                }
                let mut writer = File::create(&output)?;
                std::io::copy(&mut entry, &mut writer)?;
            }
        }
        imported += 1;
    }

    Ok(imported)
}

fn unique_world_dir(saves: &Path, stem: &str) -> PathBuf {
    let sanitized: String = stem
        .chars()
        .map(|character| match character {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            other => other,
        })
        .collect();
    let base = if sanitized.trim().is_empty() {
        "world".to_owned()
    } else {
        sanitized
    };
    let mut candidate = saves.join(&base);
    let mut index = 2;
    while candidate.exists() {
        candidate = saves.join(format!("{base} ({index})"));
        index += 1;
    }
    candidate
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forge_dependencies_only_keep_required_entries() {
        let value: toml::Value = toml::from_str(
            r#"
[[dependencies.example]]
modId = "forge"
mandatory = true
[[dependencies.example]]
modId = "fabric-api"
mandatory = true
[[dependencies.example]]
modId = "optional-lib"
mandatory = false
[[dependencies.example]]
modId = "neoforge"
type = "required"
"#,
        )
        .unwrap();
        assert_eq!(parse_forge_dependencies(&value), vec!["fabric-api"]);
    }

    #[test]
    fn fabric_dependencies_hide_loader_entries() {
        let value = serde_json::json!({
            "id": "example",
            "name": "Example",
            "depends": {
                "minecraft": "*",
                "fabricloader": ">=0.14",
                "fabric-api": "*"
            }
        });
        let parsed = parse_fabric(&value);
        assert_eq!(parsed.dependencies, vec!["fabric-api"]);
    }
}
