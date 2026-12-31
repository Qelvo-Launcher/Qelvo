//! Content management: mods, resource packs, shaders, worlds, screenshots,
//! servers, schematics, datapacks and backups.
//!
//! Every destructive operation creates a recovery copy (moved to a trash
//! folder or a backup) and archive extraction rejects traversal and symlinks.

use crate::hash::atomic_write;
use crate::instances::{Instance, InstanceStore, now_millis};
use crate::nbt::{self, CompressionKind, Tag};
use crate::paths::{safe_join, safe_relative_path};
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ContentKind {
    Mod,
    ResourcePack,
    ShaderPack,
    Datapack,
    Schematic,
}

impl ContentKind {
    pub fn label(self) -> String {
        match self {
            Self::Mod => t!("manage.mods"),
            Self::ResourcePack => t!("manage.resourcepacks"),
            Self::ShaderPack => t!("manage_content.shader_packs"),
            Self::Datapack => t!("worlds.datapacks"),
            Self::Schematic => t!("manage.schematics"),
        }
    }
    pub fn dir_name(self) -> &'static str {
        match self {
            Self::Mod => "mods",
            Self::ResourcePack => "resourcepacks",
            Self::ShaderPack => "shaderpacks",
            Self::Datapack => "datapacks",
            Self::Schematic => "schematics",
        }
    }
    pub fn extensions(self) -> &'static [&'static str] {
        match self {
            Self::Mod => &["jar", "zip", "disabled"],
            Self::ResourcePack => &["zip", "disabled"],
            Self::ShaderPack => &["zip", "disabled"],
            Self::Datapack => &["zip", "disabled"],
            Self::Schematic => &["schem", "schematic", "litematic", "nbt"],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ContentItem {
    pub name: String,
    pub path: PathBuf,
    pub enabled: bool,
    pub size: u64,
    pub modified_ms: Option<u128>,
    pub kind: ContentKind,
    /// Description extracted from `fabric.mod.json`/`pack.mcmeta` when present.
    pub title: Option<String>,
    pub version: Option<String>,
    pub description: Option<String>,
}

impl ContentItem {
    pub fn display_name(&self) -> &str {
        self.title.as_deref().unwrap_or(&self.name)
    }
}

fn is_disabled_name(name: &str) -> bool {
    name.ends_with(".disabled")
}
fn base_enabled_name(name: &str) -> &str {
    name.strip_suffix(".disabled").unwrap_or(name)
}

fn matches_kind(name: &str, kind: ContentKind) -> bool {
    let base = base_enabled_name(name).to_ascii_lowercase();
    kind.extensions()
        .iter()
        .any(|ext| base.ends_with(&format!(".{ext}")))
}

/// List content files of a kind in a directory, sorted by name.
pub fn list_content(dir: &Path, kind: ContentKind) -> Result<Vec<ContentItem>> {
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let mut items = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let Some(name) = path.file_name().map(|n| n.to_string_lossy().into_owned()) else {
            continue;
        };
        let meta = match std::fs::symlink_metadata(&path) {
            Ok(m) => m,
            Err(_) => continue,
        };
        if !meta.is_file() || meta.file_type().is_symlink() {
            continue;
        }
        if name.starts_with('.') || !matches_kind(&name, kind) {
            continue;
        }
        let enabled = !is_disabled_name(&name);
        let (title, version, description) = read_content_metadata(&path, kind);
        items.push(ContentItem {
            name,
            path: path.clone(),
            enabled,
            size: meta.len(),
            modified_ms: meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_millis()),
            kind,
            title,
            version,
            description,
        });
    }
    items.sort_by_key(|a| a.name.to_lowercase());
    Ok(items)
}

fn read_content_metadata(
    path: &Path,
    kind: ContentKind,
) -> (Option<String>, Option<String>, Option<String>) {
    if kind != ContentKind::Mod && kind != ContentKind::ResourcePack {
        return (None, None, None);
    }
    let Ok(file) = std::fs::File::open(path) else {
        return (None, None, None);
    };
    let Ok(mut archive) = zip::ZipArchive::new(file) else {
        return (None, None, None);
    };
    if kind == ContentKind::Mod {
        for candidate in [
            "fabric.mod.json",
            "quilt.mod.json",
            "META-INF/mods.toml",
            "META-INF/neoforge.mods.toml",
        ] {
            if let Ok(mut entry) = archive.by_name(candidate) {
                let mut text = String::new();
                if entry.read_to_string(&mut text).is_ok() {
                    if candidate.ends_with(".json") {
                        if let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) {
                            let title = value
                                .get("name")
                                .and_then(|v| v.as_str())
                                .map(|s| s.to_string());
                            let version = value
                                .get("version")
                                .and_then(|v| v.as_str())
                                .map(|s| s.to_string());
                            let description = value
                                .get("description")
                                .and_then(|v| v.as_str())
                                .map(|s| s.to_string());
                            if title.is_some() || version.is_some() {
                                return (title, version, description);
                            }
                        }
                    } else {
                        let title = toml_string(&text, "displayName");
                        let version = toml_string(&text, "version");
                        let description = toml_string(&text, "description");
                        if title.is_some() || version.is_some() {
                            return (title, version, description);
                        }
                    }
                }
            }
        }
    } else if let Ok(mut entry) = archive.by_name("pack.mcmeta") {
        let mut text = String::new();
        if entry.read_to_string(&mut text).is_ok()
            && let Ok(value) = serde_json::from_str::<serde_json::Value>(&text)
        {
            let pack = value.get("pack");
            let description = pack
                .and_then(|p| p.get("description"))
                .and_then(|d| {
                    d.as_str()
                        .or_else(|| d.get("text").and_then(|t| t.as_str()))
                })
                .map(|s| s.to_string());
            return (None, None, description);
        }
    }
    (None, None, None)
}

fn toml_string(text: &str, key: &str) -> Option<String> {
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix(key)
            && let Some(v) = rest.trim_start().strip_prefix('=')
        {
            let v = v.trim().trim_matches('"').trim_matches('\'');
            if !v.is_empty() {
                return Some(v.to_string());
            }
        }
    }
    None
}

/// Enable or disable a mod/pack by renaming to/from `.disabled`.
pub fn set_content_enabled(item: &ContentItem) -> Result<PathBuf> {
    let dir = item
        .path
        .parent()
        .context(t!("core.content.content_file_has_no_parent_directory"))?;
    let name = item
        .path
        .file_name()
        .context(t!("core.content.content_file_has_no_name"))?
        .to_string_lossy()
        .into_owned();
    let new_name = if item.enabled {
        format!("{name}.disabled")
    } else {
        base_enabled_name(&name).to_string()
    };
    let dest = safe_join(dir, &new_name)?;
    std::fs::rename(&item.path, &dest)?;
    Ok(dest)
}

/// Add a content file into the target directory. Archives are validated for
/// zip-slip entries and symlinks before being accepted; existing files are
/// moved into a backup inside `.qelvo-backups` for rollback.
pub fn add_content_file(dir: &Path, source: &Path, kind: ContentKind) -> Result<PathBuf> {
    let name = source
        .file_name()
        .context(t!("core.content.source_file_has_no_name"))?
        .to_string_lossy()
        .into_owned();
    if !matches_kind(&name, kind) {
        bail!(
            "{}",
            t!("core.content.file_type_does_not_match_the", name = (name))
        );
    }
    validate_archive(source, kind)?;
    std::fs::create_dir_all(dir)?;
    let dest = safe_join(dir, &name)?;
    if dest.exists() {
        backup_existing(&dest, dir)?;
    }
    let bytes = std::fs::read(source)
        .with_context(|| t!("core.accounts.could_not_read", arg0 = (source.display())))?;
    atomic_write(&dest, &bytes)?;
    Ok(dest)
}

fn validate_archive(path: &Path, kind: ContentKind) -> Result<()> {
    if kind == ContentKind::Schematic {
        let info = nbt::read_schematic_info(path)?;
        let _ = info;
        return Ok(());
    }
    let file = std::fs::File::open(path)?;
    let mut archive =
        zip::ZipArchive::new(file).context(t!("core.content.not_a_valid_zip_jar_archive"))?;
    for index in 0..archive.len() {
        let entry = archive.by_index(index)?;
        let name = entry.name().map(|n| n.into_owned()).map_err(|e| {
            anyhow::anyhow!("{}", t!("core.content.invalid_archive_entry_name", e = (e)))
        })?;
        if entry.unix_mode().is_some_and(|m| m & 0o170000 == 0o120000) {
            bail!(
                "{}",
                t!(
                    "core.content.archive_contains_a_symbolic_link_rejected",
                    name = (name)
                )
            );
        }
        if !name.is_empty() && safe_relative_path(&name).is_err() {
            bail!(
                "{}",
                t!(
                    "core.content.archive_contains_an_unsafe_path_import",
                    name = (name)
                )
            );
        }
    }
    Ok(())
}

/// Move an existing file to `<dir>/.qelvo-backups/` for rollback; returns the
/// backup path.
pub fn backup_existing(path: &Path, dir: &Path) -> Result<PathBuf> {
    let backup_dir = dir.join(".qelvo-backups");
    std::fs::create_dir_all(&backup_dir)?;
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let dest = backup_dir.join(format!("{}.{}", name, now_millis()));
    std::fs::rename(path, &dest)?;
    Ok(dest)
}

/// Move a content file to the trash folder (recoverable delete).
pub fn delete_content_recoverable(item: &ContentItem) -> Result<PathBuf> {
    let dir = item
        .path
        .parent()
        .context(t!("core.content.content_file_has_no_parent_directory"))?;
    let trash = dir.join(".qelvo-trash");
    std::fs::create_dir_all(&trash)?;
    let name = item
        .path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let dest = trash.join(format!("{}.{}", name, now_millis()));
    std::fs::rename(&item.path, &dest)?;
    Ok(dest)
}

/// Restore a backed-up file by copying it back to `original` and moving the
/// current file aside.
pub fn restore_backup(backup: &Path, original: &Path, dir: &Path) -> Result<()> {
    if !backup.is_file() {
        bail!("{}", t!("core.content.backup_file_not_found"));
    }
    if !backup.starts_with(dir) {
        bail!("{}", t!("core.content.backup_file_is_outside_the_content"));
    }
    if original.exists() {
        backup_existing(original, dir)?;
    }
    std::fs::copy(backup, original)?;
    std::fs::remove_file(backup)?;
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BackupEntry {
    pub name: String,
    pub path: PathBuf,
    pub created_ms: u128,
    pub size: u64,
}

/// List backups for a content directory.
pub fn list_backups(dir: &Path) -> Result<Vec<BackupEntry>> {
    let backup_dir = dir.join(".qelvo-backups");
    if !backup_dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut entries = Vec::new();
    for entry in std::fs::read_dir(&backup_dir)? {
        let entry = entry?;
        let meta = entry.metadata()?;
        if !meta.is_file() {
            continue;
        }
        entries.push(BackupEntry {
            name: entry.file_name().to_string_lossy().into_owned(),
            path: entry.path(),
            created_ms: meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_millis())
                .unwrap_or(0),
            size: meta.len(),
        });
    }
    entries.sort_by_key(|a| std::cmp::Reverse(a.created_ms));
    Ok(entries)
}

/// Batch enable/disable/delete with recoverable moves.
pub fn batch_set_enabled(items: &[ContentItem], enabled: bool) -> Result<usize> {
    let mut changed = 0;
    for item in items {
        if item.enabled != enabled {
            set_content_enabled(item)?;
            changed += 1;
        }
    }
    Ok(changed)
}

// ---------------------------------------------------------------------------
// Worlds
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WorldEntry {
    pub folder_name: String,
    pub path: PathBuf,
    pub info: Option<nbt::WorldInfo>,
    pub size: u64,
    pub icon_path: Option<PathBuf>,
}

pub fn list_worlds(saves_dir: &Path) -> Result<Vec<WorldEntry>> {
    if !saves_dir.exists() {
        return Ok(Vec::new());
    }
    let mut worlds = Vec::new();
    for entry in std::fs::read_dir(saves_dir)? {
        let entry = entry?;
        let path = entry.path();
        let meta = std::fs::symlink_metadata(&path)?;
        if !meta.is_dir() || meta.file_type().is_symlink() {
            continue;
        }
        let folder_name = entry.file_name().to_string_lossy().into_owned();
        let level_dat = path.join("level.dat");
        let info = if level_dat.is_file() {
            nbt::read_world_info(&level_dat).ok()
        } else {
            None
        };
        let icon_path = path
            .join("icon.png")
            .is_file()
            .then(|| path.join("icon.png"));
        worlds.push(WorldEntry {
            folder_name,
            size: dir_size(&path),
            path,
            info,
            icon_path,
        });
    }
    worlds.sort_by(|a, b| a.folder_name.cmp(&b.folder_name));
    Ok(worlds)
}

pub fn dir_size(path: &Path) -> u64 {
    let mut total = 0;
    let Ok(entries) = std::fs::read_dir(path) else {
        return 0;
    };
    for entry in entries.flatten() {
        let meta = match entry.metadata() {
            Ok(m) => m,
            Err(_) => continue,
        };
        if meta.is_dir() {
            total += dir_size(&entry.path());
        } else if meta.is_file() {
            total += meta.len();
        }
    }
    total
}

/// Create a zip backup/export of a world directory. Rejects symlinks and
/// always writes via a temporary file then atomic rename.
pub fn export_world_zip(world_dir: &Path, dest_zip: &Path) -> Result<()> {
    if !world_dir.is_dir() {
        bail!("{}", t!("core.content.world_directory_does_not_exist"));
    }
    let tmp = dest_zip.with_extension("zip.part");
    {
        let file = std::fs::File::create(&tmp)?;
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        add_dir_to_zip(&mut zip, world_dir, Path::new(""), options)?;
        zip.finish()?;
    }
    crate::hash::commit_temp_file(&tmp, dest_zip).inspect_err(|_e| {
        let _ = std::fs::remove_file(&tmp);
    })
}

fn add_dir_to_zip(
    zip: &mut zip::ZipWriter<std::fs::File>,
    dir: &Path,
    prefix: &Path,
    options: zip::write::SimpleFileOptions,
) -> Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let meta = std::fs::symlink_metadata(&path)?;
        if meta.file_type().is_symlink() {
            continue;
        }
        let rel = prefix.join(entry.file_name());
        if meta.is_dir() {
            add_dir_to_zip(zip, &path, &rel, options)?;
        } else if meta.is_file() {
            let rel_str = rel.to_string_lossy().replace('\\', "/");
            safe_relative_path(&rel_str)?;
            zip.start_file(rel_str, options)?;
            let mut file = std::fs::File::open(&path)?;
            std::io::copy(&mut file, zip)?;
        }
    }
    Ok(())
}

/// Safely extract an archive into `target_dir`. Rejects `..`, absolute paths
/// and symlink entries. Returns the number of files extracted.
pub fn extract_zip_safe(archive_path: &Path, target_dir: &Path) -> Result<usize> {
    let file = std::fs::File::open(archive_path)?;
    let mut archive =
        zip::ZipArchive::new(file).context(t!("core.content.not_a_valid_zip_archive"))?;
    std::fs::create_dir_all(target_dir)?;
    let mut count = 0usize;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index)?;
        let name = entry.name().map(|n| n.into_owned()).map_err(|e| {
            anyhow::anyhow!("{}", t!("core.content.invalid_archive_entry_name", e = (e)))
        })?;
        if entry.unix_mode().is_some_and(|m| m & 0o170000 == 0o120000) {
            bail!(
                "{}",
                t!(
                    "core.content.archive_contains_a_symbolic_link_extraction",
                    name = (name)
                )
            );
        }
        if entry.is_dir() {
            continue;
        }
        let rel = safe_relative_path(&name)?;
        let dest = safe_join(target_dir, &rel.to_string_lossy())?;
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes)?;
        // Check the resolved target remains inside target_dir.
        let mut probe = dest.as_path();
        while !probe.exists() && probe.parent().is_some() {
            probe = probe.parent().unwrap();
        }
        if let Ok(canonical_base) = target_dir.canonicalize()
            && let Ok(canonical_parent) = probe.canonicalize()
            && !canonical_parent.starts_with(&canonical_base)
        {
            bail!(
                "{}",
                t!(
                    "core.content.archive_entry_escapes_the_destination_directory",
                    name = (name)
                )
            );
        }
        std::fs::write(&dest, bytes)?;
        count += 1;
    }
    Ok(count)
}

/// Import a world zip into `saves_dir`. The zip must contain a single world
/// folder or a top-level `level.dat`. Existing folders are backed up first.
pub fn import_world_zip(saves_dir: &Path, zip_path: &Path, name: Option<&str>) -> Result<PathBuf> {
    let staging = saves_dir.join(format!(".qelvo-import-{}", now_millis()));
    std::fs::create_dir_all(&staging)?;
    if let Err(error) = extract_zip_safe(zip_path, &staging) {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(error);
    }
    let final_dir = if staging.join("level.dat").is_file() {
        let base_name = name
            .map(|s| s.to_string())
            .or_else(|| {
                zip_path
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
            })
            .unwrap_or_else(|| t!("core.content.imported_world", arg0 = (now_millis())));
        let safe_name = sanitize_file_name(&base_name);
        let target = safe_join(saves_dir, &safe_name)?;
        std::fs::rename(&staging, &target).or_else(|_| {
            crate::instances::copy_dir_safe(&staging, &target)?;
            std::fs::remove_dir_all(&staging)?;
            Ok::<(), anyhow::Error>(())
        })?;
        target
    } else {
        let mut dirs: Vec<PathBuf> = std::fs::read_dir(&staging)?
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir() && p.join("level.dat").is_file())
            .collect();
        if dirs.is_empty() {
            let _ = std::fs::remove_dir_all(&staging);
            bail!("{}", t!("core.content.level_dat_not_found_in_archive"));
        }
        let source_world = dirs.remove(0);
        let folder_name = sanitize_file_name(
            name.unwrap_or(
                &source_world
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy(),
            ),
        );
        let target = safe_join(saves_dir, &folder_name)?;
        if target.exists() {
            backup_existing(&target, saves_dir)?;
        }
        std::fs::rename(&source_world, &target)?;
        let _ = std::fs::remove_dir_all(&staging);
        target
    };
    Ok(final_dir)
}

pub fn sanitize_file_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '\0' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.').to_string();
    if trimmed.is_empty() {
        t!("core.content.unnamed", arg0 = (now_millis()))
    } else {
        trimmed
    }
}

/// Copy a world to a new folder name (safe recursive copy).
pub fn copy_world(saves_dir: &Path, folder_name: &str, new_name: &str) -> Result<PathBuf> {
    let source = safe_join(saves_dir, &sanitize_file_name(folder_name))?;
    if !source.is_dir() {
        bail!("{}", t!("core.content.world_save_not_found"));
    }
    let target_name = sanitize_file_name(new_name);
    let target = safe_join(saves_dir, &target_name)?;
    if target.exists() {
        bail!("{}", t!("core.content.a_world_with_that_name_already"));
    }
    crate::instances::copy_dir_safe(&source, &target)?;
    Ok(target)
}

/// Recoverable delete of a world: moves it to `<saves>/.qelvo-trash`.
pub fn delete_world_recoverable(saves_dir: &Path, folder_name: &str) -> Result<PathBuf> {
    let source = safe_join(saves_dir, &sanitize_file_name(folder_name))?;
    if !source.is_dir() {
        bail!("{}", t!("core.content.world_save_not_found"));
    }
    let trash = saves_dir.join(".qelvo-trash");
    std::fs::create_dir_all(&trash)?;
    let target = trash.join(format!(
        "{}-{}",
        sanitize_file_name(folder_name),
        now_millis()
    ));
    std::fs::rename(&source, &target).or_else(|_| {
        crate::instances::copy_dir_safe(&source, &target)?;
        std::fs::remove_dir_all(&source)?;
        Ok::<(), anyhow::Error>(())
    })?;
    Ok(target)
}

/// Backup a world into `<game_dir>/backups/worlds/<name>-<timestamp>.zip`.
pub fn backup_world(saves_dir: &Path, game_dir: &Path, folder_name: &str) -> Result<PathBuf> {
    let source = safe_join(saves_dir, &sanitize_file_name(folder_name))?;
    if !source.is_dir() {
        bail!("{}", t!("core.content.world_save_not_found"));
    }
    let backup_dir = game_dir.join("backups").join("worlds");
    std::fs::create_dir_all(&backup_dir)?;
    let dest = backup_dir.join(format!(
        "{}-{}.zip",
        sanitize_file_name(folder_name),
        now_millis()
    ));
    export_world_zip(&source, &dest)?;
    Ok(dest)
}

pub fn restore_world_backup(saves_dir: &Path, backup_zip: &Path) -> Result<PathBuf> {
    import_world_zip(saves_dir, backup_zip, None)
}

/// Export a world under the given name into a destination folder.
pub fn export_world(saves_dir: &Path, folder_name: &str, dest_zip: &Path) -> Result<()> {
    let source = safe_join(saves_dir, &sanitize_file_name(folder_name))?;
    if !source.is_dir() {
        bail!("{}", t!("core.content.world_save_not_found"));
    }
    export_world_zip(&source, dest_zip)
}

/// Data packs live in `<world>/datapacks`; list them plus vanilla.
pub fn list_datapacks(world_dir: &Path) -> Result<Vec<ContentItem>> {
    let mut items = list_content(&world_dir.join("datapacks"), ContentKind::Datapack)?;
    if let Ok(info) = nbt::read_world_info(&world_dir.join("level.dat")) {
        for pack in info.data_packs {
            if pack == "vanilla" || pack.starts_with("file/") {
                continue;
            }
            if !items.iter().any(|i| i.name == pack) {
                items.push(ContentItem {
                    name: pack.clone(),
                    path: world_dir.join("datapacks").join(&pack),
                    enabled: true,
                    size: 0,
                    modified_ms: None,
                    kind: ContentKind::Datapack,
                    title: Some(t!("core.content.built_in", pack = (pack))),
                    version: None,
                    description: None,
                });
            }
        }
    }
    Ok(items)
}

// ---------------------------------------------------------------------------
// Screenshots and servers
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScreenshotItem {
    pub name: String,
    pub path: PathBuf,
    pub size: u64,
    pub date: String,
}

pub fn list_screenshots(dir: &Path) -> Result<Vec<ScreenshotItem>> {
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let mut items = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        let lower = name.to_ascii_lowercase();
        if !(lower.ends_with(".png") || lower.ends_with(".jpg") || lower.ends_with(".jpeg")) {
            continue;
        }
        let meta = entry.metadata()?;
        let modified = meta.modified().ok();
        let date = modified
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(format_ymd)
            .unwrap_or_else(|| t!("core.content.unknown_date"));
        items.push(ScreenshotItem {
            name,
            path,
            size: meta.len(),
            date,
        });
    }
    items.sort_by(|a, b| b.date.cmp(&a.date).then_with(|| b.name.cmp(&a.name)));
    Ok(items)
}

fn format_ymd(duration: std::time::Duration) -> String {
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let days = (duration.as_secs() / 86_400) as i64;
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = y + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}")
}

/// Parse a Minecraft `servers.dat` (uncompressed NBT) into a server list.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerEntry {
    pub name: String,
    pub ip: String,
    pub icon: Option<String>,
    pub accept_textures: bool,
}

pub fn read_servers(path: &Path) -> Result<Vec<ServerEntry>> {
    if !path.exists() {
        return Ok(Vec::new());
    }
    let raw = std::fs::read(path)?;
    let root = nbt::parse_nbt(&raw).context(t!("core.content.servers_dat_is_corrupted"))?;
    let mut servers = Vec::new();
    for item in root.get("servers").map(|t| t.list_items()).unwrap_or(&[]) {
        let Some(map) = item.as_compound() else {
            continue;
        };
        let name = map
            .get("name")
            .and_then(Tag::as_str)
            .map(str::to_owned)
            .unwrap_or(t!("core.content.unnamed_server"));
        let ip = map
            .get("ip")
            .and_then(Tag::as_str)
            .unwrap_or("")
            .to_string();
        let icon = map.get("icon").and_then(Tag::as_str).map(|s| s.to_string());
        let accept_textures = map.get("acceptTextures").and_then(Tag::as_i64).unwrap_or(0) != 0;
        servers.push(ServerEntry {
            name,
            ip,
            icon,
            accept_textures,
        });
    }
    Ok(servers)
}

/// Pick a backup path that does not collide with an existing backup, even
/// when several writes happen within the same millisecond.
fn next_backup_path(path: &Path, extension_prefix: &str) -> Result<PathBuf> {
    let stamp = now_millis();
    for attempt in 0..10_000u32 {
        let candidate = if attempt == 0 {
            path.with_extension(format!("{extension_prefix}-{stamp}"))
        } else {
            path.with_extension(format!("{extension_prefix}-{stamp}-{attempt}"))
        };
        if !candidate.exists() {
            return Ok(candidate);
        }
    }
    bail!("{}", t!("core.content.could_not_generate_a_unique_file"))
}

pub fn write_servers(path: &Path, servers: &[ServerEntry]) -> Result<()> {
    let mut entries = Vec::new();
    for server in servers {
        let mut map = BTreeMap::new();
        map.insert("name".into(), Tag::String(server.name.clone()));
        map.insert("ip".into(), Tag::String(server.ip.clone()));
        if let Some(icon) = &server.icon {
            map.insert("icon".into(), Tag::String(icon.clone()));
        }
        map.insert(
            "acceptTextures".into(),
            Tag::Byte(server.accept_textures as i8),
        );
        entries.push(Tag::Compound(map));
    }
    let mut root = BTreeMap::new();
    root.insert(
        "servers".into(),
        Tag::List {
            element_type: 10,
            items: entries,
        },
    );
    let bytes = nbt::to_nbt_bytes(&Tag::Compound(root))?;
    // servers.dat is uncompressed NBT.
    if path.exists() {
        let backup = next_backup_path(path, "dat.bak")?;
        std::fs::copy(path, backup)?;
    }
    atomic_write(path, &bytes)
}

pub fn add_server(path: &Path, name: &str, ip: &str) -> Result<()> {
    let name = name.trim();
    let ip = ip.trim();
    if name.is_empty() || ip.is_empty() {
        bail!("{}", t!("core.content.server_name_and_address_cannot_be"));
    }
    if ip.contains(char::is_whitespace) {
        bail!(
            "{}",
            t!("core.content.server_address_must_not_contain_whitespace")
        );
    }
    let mut servers = read_servers(path)?;
    servers.push(ServerEntry {
        name: name.to_string(),
        ip: ip.to_string(),
        icon: None,
        accept_textures: false,
    });
    write_servers(path, &servers)
}

pub fn update_server(path: &Path, index: usize, name: &str, ip: &str) -> Result<()> {
    let mut servers = read_servers(path)?;
    let server = servers
        .get_mut(index)
        .context(t!("core.content.server_not_found"))?;
    if name.trim().is_empty() || ip.trim().is_empty() {
        bail!("{}", t!("core.content.server_name_and_address_cannot_be"));
    }
    server.name = name.trim().to_string();
    server.ip = ip.trim().to_string();
    write_servers(path, &servers)
}

pub fn delete_server(path: &Path, index: usize) -> Result<()> {
    let mut servers = read_servers(path)?;
    if index >= servers.len() {
        bail!("{}", t!("core.content.server_not_found"));
    }
    servers.remove(index);
    write_servers(path, &servers)
}

// ---------------------------------------------------------------------------
// Schematic organizer
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SchematicEntry {
    pub name: String,
    pub path: PathBuf,
    pub relative_dir: String,
    pub info: ResultSchematicInfo,
    pub size: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ResultSchematicInfo {
    pub ok: bool,
    pub format: String,
    pub dimensions: Option<(u32, u32, u32)>,
    pub palette_size: Option<usize>,
    pub error: Option<String>,
}

/// Recursively scan the schematics folder, returning metadata for each file.
pub fn list_schematics(root: &Path) -> Result<Vec<SchematicEntry>> {
    let mut out = Vec::new();
    if !root.exists() {
        return Ok(out);
    }
    collect_schematics(root, root, &mut out)?;
    out.sort_by(|a, b| {
        a.relative_dir
            .cmp(&b.relative_dir)
            .then_with(|| a.name.cmp(&b.name))
    });
    Ok(out)
}

fn collect_schematics(root: &Path, dir: &Path, out: &mut Vec<SchematicEntry>) -> Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let meta = std::fs::symlink_metadata(&path)?;
        if meta.file_type().is_symlink() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if meta.is_dir() {
            if !name.starts_with('.') {
                collect_schematics(root, &path, out)?;
            }
            continue;
        }
        if !matches_kind(&name, ContentKind::Schematic) {
            continue;
        }
        let info = match nbt::read_schematic_info(&path) {
            Ok(info) => ResultSchematicInfo {
                ok: true,
                format: info.format,
                dimensions: match (info.width, info.height, info.length) {
                    (Some(w), Some(h), Some(l)) => Some((w, h, l)),
                    _ => None,
                },
                palette_size: info.palette_size,
                error: None,
            },
            Err(error) => ResultSchematicInfo {
                ok: false,
                format: t!("core.content.unable_to_read"),
                dimensions: None,
                palette_size: None,
                error: Some(error.to_string()),
            },
        };
        let relative_dir = path
            .parent()
            .and_then(|p| p.strip_prefix(root).ok())
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        out.push(SchematicEntry {
            name,
            path,
            relative_dir,
            info,
            size: meta.len(),
        });
    }
    Ok(())
}

/// Create a folder inside the schematics directory (for organizing).
pub fn create_schematic_folder(root: &Path, name: &str) -> Result<PathBuf> {
    let safe = sanitize_file_name(name);
    let path = safe_join(root, &safe)?;
    std::fs::create_dir_all(&path)?;
    Ok(path)
}

/// Move a schematic into a subfolder.
pub fn move_schematic(
    schematic: &SchematicEntry,
    root: &Path,
    target_subdir: &str,
) -> Result<PathBuf> {
    let sub = if target_subdir.trim().is_empty() {
        root.to_path_buf()
    } else {
        safe_join(root, &sanitize_file_name(target_subdir))?
    };
    std::fs::create_dir_all(&sub)?;
    let dest = safe_join(&sub, &schematic.name)?;
    if dest.exists() {
        bail!("{}", t!("core.content.a_file_with_the_same_name"));
    }
    std::fs::rename(&schematic.path, &dest)?;
    Ok(dest)
}

// ---------------------------------------------------------------------------
// Instance-facing helpers and automatic content paths
// ---------------------------------------------------------------------------

/// Load the instance's content directory, creating it if requested.
pub fn instance_content_dir(
    store: &InstanceStore,
    instance: &Instance,
    kind: ContentKind,
) -> Result<PathBuf> {
    let folder = store
        .folder(&instance.folder_id)
        .context(t!("tasks.game_folder_not_found"))?;
    let dir = match kind {
        ContentKind::Mod => instance.mods_dir(folder),
        ContentKind::ResourcePack => instance.resourcepacks_dir(folder),
        ContentKind::ShaderPack => instance.shaderpacks_dir(folder),
        ContentKind::Datapack => instance.saves_dir(folder),
        ContentKind::Schematic => instance.schematics_dir(folder),
    };
    Ok(dir)
}

/// Save an imported image as the instance icon. Validates size and format.
pub fn set_instance_icon(instance: &mut Instance, source_image: &Path) -> Result<()> {
    let bytes = std::fs::read(source_image)?;
    if bytes.len() > 8 * 1024 * 1024 {
        bail!("{}", t!("core.content.icon_file_is_too_large_limit"));
    }
    let is_png = bytes.starts_with(&[0x89, b'P', b'N', b'G']);
    let is_jpeg = bytes.starts_with(&[0xFF, 0xD8]);
    if !is_png && !is_jpeg {
        bail!("{}", t!("core.content.icon_must_be_a_png_or"));
    }
    let ext = if is_png { "png" } else { "jpg" };
    let dest = std::path::PathBuf::from(format!(
        "{}.icon.{}",
        std::env::temp_dir()
            .join(format!("qelvo-icon-{}", instance.id))
            .display(),
        ext
    ));
    atomic_write(&dest, &bytes)?;
    instance.icon = Some(dest);
    Ok(())
}

/// Write a minimal zip for tests and modpack imports.
pub fn create_zip_from_files(path: &Path, files: &[(&str, &[u8])]) -> Result<()> {
    let tmp = path.with_extension("zip.part");
    let file = std::fs::File::create(&tmp)?;
    let mut zip = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default();
    for (name, data) in files {
        zip.start_file(*name, options)?;
        zip.write_all(data)?;
    }
    zip.finish()?;
    crate::hash::commit_temp_file(&tmp, path)
}

/// Rewrite a world's `DataPacks.Disabled` list to enable/disable a pack.
pub fn set_datapack_enabled(world_dir: &Path, pack_id: &str, enabled: bool) -> Result<()> {
    let level = world_dir.join("level.dat");
    if !level.is_file() {
        bail!("{}", t!("core.content.level_dat_not_found"));
    }
    let mut root = nbt::read_nbt_file(&level)?;
    let data = match root.as_compound_mut().and_then(|m| m.get_mut("Data")) {
        Some(Tag::Compound(map)) => map,
        _ => bail!("{}", t!("core.content.level_dat_is_missing_the_data")),
    };
    let packs = data
        .entry("DataPacks".to_string())
        .or_insert_with(|| Tag::Compound(BTreeMap::new()));
    let packs_map = packs
        .as_compound_mut()
        .context(t!("core.content.datapacks_is_not_a_compound_tag"))?;
    let extract = |tag: &Tag| -> Vec<String> {
        tag.list_items()
            .iter()
            .filter_map(|t| t.as_str().map(|s| s.to_string()))
            .collect()
    };
    let mut enabled_set = {
        let enabled_list = packs_map
            .entry("Enabled".to_string())
            .or_insert_with(|| Tag::List {
                element_type: 8,
                items: Vec::new(),
            });
        extract(enabled_list)
    };
    let mut disabled_set = {
        let disabled_list = packs_map
            .entry("Disabled".to_string())
            .or_insert_with(|| Tag::List {
                element_type: 8,
                items: Vec::new(),
            });
        extract(disabled_list)
    };
    enabled_set.retain(|p| p != pack_id);
    disabled_set.retain(|p| p != pack_id);
    if enabled {
        enabled_set.push(pack_id.to_string());
    } else {
        disabled_set.push(pack_id.to_string());
    }
    let enabled_list = packs_map
        .entry("Enabled".to_string())
        .or_insert_with(|| Tag::List {
            element_type: 8,
            items: Vec::new(),
        });
    *enabled_list = Tag::List {
        element_type: 8,
        items: enabled_set.into_iter().map(Tag::String).collect(),
    };
    let disabled_list = packs_map
        .entry("Disabled".to_string())
        .or_insert_with(|| Tag::List {
            element_type: 8,
            items: Vec::new(),
        });
    *disabled_list = Tag::List {
        element_type: 8,
        items: disabled_set.into_iter().map(Tag::String).collect(),
    };
    let backup = next_backup_path(&level, "dat.bak")?;
    std::fs::copy(&level, &backup)?;
    nbt::write_nbt_file(&level, &root, CompressionKind::Gzip)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "qelvo-content-{name}-{}-{}",
            std::process::id(),
            now_millis()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // Match `safe_join`, which resolves the base directory to its real path
        // (e.g. /private/var on macOS and \\?\C:\... on Windows).
        dir.canonicalize().unwrap()
    }

    fn write_simple_zip(path: &Path, files: &[(&str, &[u8])]) {
        create_zip_from_files(path, files).unwrap();
    }

    #[test]
    fn mods_list_toggle_and_recoverable_delete() {
        let dir = temp_dir("mods");
        let mods = dir.join("mods");
        std::fs::create_dir_all(&mods).unwrap();
        let source = dir.join("example-mod.jar");
        write_simple_zip(
            &source,
            &[
                ("fabric.mod.json", r#"{"id":"example","name":"示例模组","version":"1.2.3","description":"一个测试模组"}"#.as_bytes()),
                ("classes/Main.class", b"bytecode"),
            ],
        );
        let added = add_content_file(&mods, &source, ContentKind::Mod).unwrap();
        assert_eq!(added, mods.join("example-mod.jar"));
        let items = list_content(&mods, ContentKind::Mod).unwrap();
        assert_eq!(items.len(), 1);
        assert!(items[0].enabled);
        assert_eq!(items[0].title.as_deref(), Some("示例模组"));
        assert_eq!(items[0].version.as_deref(), Some("1.2.3"));
        let disabled = set_content_enabled(&items[0]).unwrap();
        assert!(disabled.ends_with("example-mod.jar.disabled"));
        let items = list_content(&mods, ContentKind::Mod).unwrap();
        assert!(!items[0].enabled);
        let trashed = delete_content_recoverable(&items[0]).unwrap();
        assert!(trashed.exists());
        assert!(list_content(&mods, ContentKind::Mod).unwrap().is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn add_content_rejects_zip_slip_and_symlink_and_backs_up_existing() {
        let dir = temp_dir("zip-slip");
        let mods = dir.join("mods");
        let evil = dir.join("evil.jar");
        write_simple_zip(&evil, &[("../escape.txt", b"bad")]);
        assert!(add_content_file(&mods, &evil, ContentKind::Mod).is_err());
        assert!(!dir.join("escape.txt").exists());

        // Symlink entry inside zip.
        let symlink_zip = dir.join("link.jar");
        {
            let file = std::fs::File::create(&symlink_zip).unwrap();
            let mut zip = zip::ZipWriter::new(file);
            let options = zip::write::SimpleFileOptions::default();
            zip.add_symlink("link", "target", options).unwrap();
            zip.finish().unwrap();
        }
        #[cfg(unix)]
        assert!(add_content_file(&mods, &symlink_zip, ContentKind::Mod).is_err());

        // Existing file is backed up for rollback.
        let good = dir.join("good.jar");
        write_simple_zip(
            &good,
            &[(
                "fabric.mod.json",
                br#"{"id":"g","name":"G","version":"1"}"#.as_slice(),
            )],
        );
        add_content_file(&mods, &good, ContentKind::Mod).unwrap();
        add_content_file(&mods, &good, ContentKind::Mod).unwrap();
        let backups = list_backups(&mods).unwrap();
        assert_eq!(backups.len(), 1);
        assert!(backups[0].name.starts_with("good.jar."));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn world_info_import_export_backup_restore_and_trash() {
        let dir = temp_dir("worlds");
        let saves = dir.join("saves");
        std::fs::create_dir_all(&saves).unwrap();
        // Build a fake world folder with level.dat and region file.
        let world_src = dir.join("source/MyWorld");
        std::fs::create_dir_all(world_src.join("region")).unwrap();
        let mut data = BTreeMap::new();
        data.insert("LevelName".into(), Tag::String("测试世界".into()));
        data.insert("GameType".into(), Tag::Int(0));
        data.insert("Difficulty".into(), Tag::Byte(2));
        data.insert(
            "DataPacks".into(),
            Tag::Compound(BTreeMap::from([(
                "Enabled".into(),
                Tag::List {
                    element_type: 8,
                    items: vec![Tag::String("file/test.zip".into())],
                },
            )])),
        );
        let root = Tag::Compound(BTreeMap::from([("Data".into(), Tag::Compound(data))]));
        nbt::write_nbt_file(&world_src.join("level.dat"), &root, CompressionKind::Gzip).unwrap();
        std::fs::write(world_src.join("region/r.0.0.mca"), vec![7u8; 1024]).unwrap();
        let zip = dir.join("world.zip");
        export_world_zip(&world_src, &zip).unwrap();

        let imported = import_world_zip(&saves, &zip, Some("导入世界")).unwrap();
        assert_eq!(imported, saves.join("导入世界"));
        assert!(imported.join("region/r.0.0.mca").is_file());
        let worlds = list_worlds(&saves).unwrap();
        assert_eq!(worlds.len(), 1);
        assert_eq!(worlds[0].info.as_ref().unwrap().level_name, "测试世界");

        let copy = copy_world(&saves, "导入世界", "副本世界").unwrap();
        assert!(copy.join("level.dat").is_file());
        assert!(copy_world(&saves, "导入世界", "副本世界").is_err());

        // Datapack toggle updates level.dat and makes a backup.
        set_datapack_enabled(&imported, "file/test.zip", false).unwrap();
        let info = nbt::read_world_info(&imported.join("level.dat")).unwrap();
        assert!(info.data_packs.is_empty());
        assert!(
            std::fs::read_dir(&imported)
                .unwrap()
                .flatten()
                .any(|e| e.file_name().to_string_lossy().contains("level.dat.bak-"))
        );

        let backup = backup_world(&saves, &dir, "导入世界").unwrap();
        assert!(backup.is_file());
        delete_world_recoverable(&saves, "副本世界").unwrap();
        assert!(!copy.exists());
        assert!(saves.join(".qelvo-trash").is_dir());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn zip_slip_extraction_is_rejected() {
        let dir = temp_dir("extract");
        let zip = dir.join("evil.zip");
        write_simple_zip(&zip, &[("../../evil.txt", b"bad")]);
        let target = dir.join("out");
        assert!(extract_zip_safe(&zip, &target).is_err());
        assert!(!dir.parent().unwrap().join("evil.txt").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn servers_dat_roundtrip_edit_delete_with_backup() {
        let dir = temp_dir("servers");
        let path = dir.join("servers.dat");
        assert!(read_servers(&path).unwrap().is_empty());
        add_server(&path, "生存服", "mc.example.com:25565").unwrap();
        add_server(&path, "创造服", "creative.example.com").unwrap();
        let servers = read_servers(&path).unwrap();
        assert_eq!(servers.len(), 2);
        assert_eq!(servers[0].name, "生存服");
        assert_eq!(servers[1].ip, "creative.example.com");
        update_server(&path, 0, "生存服2", "mc2.example.com").unwrap();
        assert_eq!(read_servers(&path).unwrap()[0].name, "生存服2");
        delete_server(&path, 1).unwrap();
        assert_eq!(read_servers(&path).unwrap().len(), 1);
        assert!(add_server(&path, "", "x").is_err());
        // Backup created on each write.
        let backups = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains("servers.dat.bak-"))
            .count();
        assert!(backups >= 2);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn screenshots_grouped_by_date_and_schematic_scan() {
        let dir = temp_dir("shots");
        let shots = dir.join("screenshots");
        std::fs::create_dir_all(&shots).unwrap();
        std::fs::write(shots.join("2024-01-02_10.00.00.png"), b"png").unwrap();
        std::fs::write(shots.join("notes.txt"), b"txt").unwrap();
        let list = list_screenshots(&shots).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "2024-01-02_10.00.00.png");
        assert_eq!(list[0].date.len(), 10);

        let schems = dir.join("schematics");
        std::fs::create_dir_all(schems.join("基地")).unwrap();
        let mut root_map = BTreeMap::new();
        root_map.insert("Width".into(), Tag::Short(3));
        root_map.insert("Height".into(), Tag::Short(4));
        root_map.insert("Length".into(), Tag::Short(5));
        root_map.insert(
            "Palette".into(),
            Tag::Compound(BTreeMap::from([("minecraft:stone".into(), Tag::Int(0))])),
        );
        nbt::write_nbt_file(
            &schems.join("基地/house.schem"),
            &Tag::Compound(root_map),
            CompressionKind::Gzip,
        )
        .unwrap();
        std::fs::write(schems.join("broken.litematic"), b"not nbt").unwrap();
        let entries = list_schematics(&schems).unwrap();
        assert_eq!(entries.len(), 2);
        let house = entries.iter().find(|e| e.name == "house.schem").unwrap();
        assert!(house.info.ok);
        assert_eq!(house.info.dimensions, Some((3, 4, 5)));
        assert_eq!(house.relative_dir, "基地");
        let broken = entries
            .iter()
            .find(|e| e.name == "broken.litematic")
            .unwrap();
        assert!(!broken.info.ok);
        let new_dir = create_schematic_folder(&schems, "新分类").unwrap();
        assert!(new_dir.is_dir());
        let moved = move_schematic(house, &schems, "新分类").unwrap();
        assert!(moved.is_file());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn icon_validation() {
        let dir = temp_dir("icon");
        let png = dir.join("icon.png");
        std::fs::write(&png, [0x89, b'P', b'N', b'G', 0, 0]).unwrap();
        let mut instance = Instance::new("测试", "1.21", "f");
        set_instance_icon(&mut instance, &png).unwrap();
        assert!(instance.icon.is_some());
        let bad = dir.join("bad.png");
        std::fs::write(&bad, b"not an image").unwrap();
        assert!(set_instance_icon(&mut instance, &bad).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
