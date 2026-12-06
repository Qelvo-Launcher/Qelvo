use std::fs::File;
use std::io::{Read, Write};
use std::sync::Arc;
use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde_json::Value;
use zip::ZipArchive;

use crate::api::types::{CreateInstanceRequest, ImportResult};
use crate::core::content::download_to_file;
use crate::core::instances;
use crate::core::Core;

struct PackPlan {
    name: String,
    game_version: String,
    loader_kind: String,
    loader_build: String,
    files: Vec<RemoteFile>,
    overrides_prefix: String,
}

struct RemoteFile {
    path: String,
    url: String,
    sha1: String,
    size: i64,
    required: bool,
}

pub fn import(core: Arc<Core>, archive_path: &str, name_override: Option<String>) -> Result<ImportResult> {
    let path = PathBuf::from(archive_path);
    if !path.is_file() {
        bail!("Modpack file not found");
    }
    let file = File::open(&path).context("Could not open the modpack")?;
    let mut archive = ZipArchive::new(file).context("Not a valid archive")?;

    let plan = if has_entry(&mut archive, "modrinth.index.json") {
        read_mrpack(&mut archive, &path, name_override)?
    } else if has_entry(&mut archive, "manifest.json") {
        read_curseforge(&mut archive, &path, name_override)?
    } else {
        bail!("Unrecognized modpack: missing modrinth.index.json or manifest.json")
    };

    if plan.game_version.trim().is_empty() {
        bail!("Modpack does not declare a Minecraft version");
    }

    let cached = core
        .store
        .cache_dir()
        .join("modpacks")
        .join(format!("{}.zip", uuid::Uuid::new_v4().simple()));
    if let Some(parent) = cached.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::copy(&path, &cached).context("Could not cache the modpack")?;

    let request = CreateInstanceRequest {
        name: plan.name.clone(),
        version: plan.game_version.clone(),
        loader_kind: plan.loader_kind.clone(),
        loader_build: plan.loader_build.clone(),
        icon: None,
        memory_max_mb: 0,
    };
    let summary = instances::create(&core, request)?;
    let instance_id = summary.id.clone();
    let root = core.game_root();
    let instance_dir = core.store.instance_dir(&root, &instance_id)?;
    let record = core.store.load_instance(&root, &instance_id)?;
    let task_id = core.task_start_for(
        "modpack",
        format!("Importing modpack {}", plan.name),
        Some(&instance_id),
    );
    let core_ref = Arc::clone(&core);
    let id_for_task = instance_id.clone();
    let pack_name = plan.name.clone();
    let task_for_task = task_id.clone();
    let task_for_install = task_id.clone();
    let target = instance_dir.clone();
    let cache_path = cached.clone();
    core.runtime.spawn_blocking(move || {
        let result = (|| -> Result<()> {
            core_ref.task_update(&task_for_task, 0, 0, "Installing game and loader");
            crate::core::install::install_instance(
                Arc::clone(&core_ref),
                &record,
                &task_for_install,
                false,
            )?;

            let required: Vec<&RemoteFile> = plan.files.iter().filter(|file| file.required).collect();
            let total = required.len() as i64;
            for (index, remote) in required.into_iter().enumerate() {
                if core_ref.is_task_cancelled(&task_for_task) {
                    bail!("Task cancelled");
                }
                let relative = safe_relative(&remote.path)?;
                let destination = target.join(relative);
                core_ref.task_update(
                    &task_for_task,
                    index as i64,
                    total,
                    format!("Downloading {}", remote.path),
                );
                let result = core_ref.runtime.block_on(download_remote(
                    &core_ref,
                    &task_for_task,
                    remote,
                    &destination,
                ));
                if let Err(error) = result {
                    core_ref.log(
                        &id_for_task,
                        "warning",
                        format!("Skipped {}: {error}", remote.path),
                    );
                }
            }
            core_ref.task_update(&task_for_task, total, total, "Extracting modpack overrides");
            extract_overrides(&cache_path, &target, &plan.overrides_prefix)?;
            let _ = std::fs::remove_file(&cache_path);
            Ok(())
        })();
        match result {
            Ok(()) => {
                core_ref.task_finish(&task_for_task, None);
                core_ref.toast("success", format!("Modpack {pack_name} imported"));
                core_ref.notify_instances();
            }
            Err(error) => {
                core_ref.task_finish(&task_for_task, Some(error.to_string()));
                core_ref.toast("error", format!("Import failed: {error}"));
                let root = core_ref.game_root();
                if let Ok(dir) = core_ref.store.instance_dir(&root, &id_for_task) {
                    let _ = std::fs::remove_dir_all(dir);
                }
                core_ref.notify_instances();
            }
        }
    });

    Ok(ImportResult {
        instance_id,
        task_id,
        name: plan.name,
    })
}

async fn download_remote(
    core: &Core,
    task_id: &str,
    remote: &RemoteFile,
    destination: &Path,
) -> Result<()> {
    if let Some(rest) = remote.url.strip_prefix("curseforge://") {
        let mut parts = rest.split('/');
        let project_id: i64 = parts.next().unwrap_or_default().parse()?;
        let file_id: i64 = parts.next().unwrap_or_default().parse()?;
        let url = crate::core::content::curseforge_download_url(core, project_id, file_id).await?;
        download_to_file(core, task_id, &url, destination, 0, "").await
    } else {
        download_to_file(
            core,
            task_id,
            &remote.url,
            destination,
            remote.size.max(0) as u64,
            &remote.sha1,
        )
        .await
    }
}

fn has_entry(archive: &mut ZipArchive<File>, name: &str) -> bool {
    archive.by_name(name).is_ok()
}

fn read_mrpack(
    archive: &mut ZipArchive<File>,
    path: &Path,
    name_override: Option<String>,
) -> Result<PackPlan> {
    let mut text = String::new();
    archive
        .by_name("modrinth.index.json")
        .context("Missing modrinth.index.json")?
        .read_to_string(&mut text)?;
    let value: Value = serde_json::from_str(&text).context("Invalid modrinth.index.json")?;
    let dependencies = value
        .get("dependencies")
        .and_then(Value::as_object)
        .context("Modpack is missing dependency information")?;
    let game_version = dependencies
        .get("minecraft")
        .and_then(Value::as_str)
        .context("Modpack is missing the Minecraft version")?
        .to_owned();
    let mut loader_kind = String::new();
    let mut loader_build = String::new();
    for (kind, key) in [
        ("fabric", "fabric-loader"),
        ("quilt", "quilt-loader"),
        ("forge", "forge"),
        ("neoforge", "neoforge"),
    ] {
        if let Some(build) = dependencies.get(key).and_then(Value::as_str) {
            loader_kind = kind.to_owned();
            loader_build = build.to_owned();
            break;
        }
    }
    let mut files = Vec::new();
    if let Some(items) = value.get("files").and_then(Value::as_array) {
        for item in items {
            let Some(relative) = item.get("path").and_then(Value::as_str) else {
                continue;
            };
            let Some(url) = item
                .get("downloads")
                .and_then(Value::as_array)
                .and_then(|urls| urls.first())
                .and_then(Value::as_str)
            else {
                continue;
            };
            let client_unsupported = item
                .get("env")
                .and_then(|env| env.get("client"))
                .and_then(Value::as_str)
                .map(|value| value == "unsupported")
                .unwrap_or(false);
            if client_unsupported {
                continue;
            }
            files.push(RemoteFile {
                path: relative.to_owned(),
                url: url.to_owned(),
                sha1: item
                    .get("hashes")
                    .and_then(|hashes| hashes.get("sha1"))
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                size: item
                    .get("fileSize")
                    .and_then(Value::as_i64)
                    .unwrap_or(0),
                required: true,
            });
        }
    }
    let name = name_override
        .filter(|name| !name.trim().is_empty())
        .or_else(|| value.get("name").and_then(Value::as_str).map(str::to_owned))
        .unwrap_or_else(|| file_stem(path));
    Ok(PackPlan {
        name,
        game_version,
        loader_kind,
        loader_build,
        files,
        overrides_prefix: "overrides".to_owned(),
    })
}

fn read_curseforge(
    archive: &mut ZipArchive<File>,
    path: &Path,
    name_override: Option<String>,
) -> Result<PackPlan> {
    let mut text = String::new();
    archive
        .by_name("manifest.json")
        .context("Missing manifest.json")?
        .read_to_string(&mut text)?;
    let value: Value = serde_json::from_str(&text).context("Invalid manifest.json")?;
    let minecraft = value.get("minecraft").cloned().unwrap_or_default();
    let game_version = minecraft
        .get("version")
        .and_then(Value::as_str)
        .context("Missing Minecraft version")?
        .to_owned();
    let loader = minecraft
        .get("modLoaders")
        .and_then(Value::as_array)
        .and_then(|items| {
            items
                .iter()
                .find(|item| {
                    item.get("primary")
                        .and_then(Value::as_bool)
                        .unwrap_or(false)
                })
                .or_else(|| items.first())
        })
        .and_then(|item| item.get("id"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let (loader_kind, loader_build) = parse_loader_id(&loader);
    let name = name_override
        .filter(|name| !name.trim().is_empty())
        .or_else(|| value.get("name").and_then(Value::as_str).map(str::to_owned))
        .unwrap_or_else(|| file_stem(path));
    let mut plan = PackPlan {
        name,
        game_version,
        loader_kind,
        loader_build,
        files: Vec::new(),
        overrides_prefix: "overrides".to_owned(),
    };
    if let Some(files) = value.get("files").and_then(Value::as_array) {
        for item in files {
            let Some(project_id) = item.get("projectID").and_then(Value::as_i64) else {
                continue;
            };
            let Some(file_id) = item.get("fileID").and_then(Value::as_i64) else {
                continue;
            };
            plan.files.push(RemoteFile {
                path: format!("mods/{project_id}-{file_id}.jar"),
                url: format!("curseforge://{project_id}/{file_id}"),
                sha1: String::new(),
                size: 0,
                required: item
                    .get("required")
                    .and_then(Value::as_bool)
                    .unwrap_or(true),
            });
        }
    }
    Ok(plan)
}

fn parse_loader_id(id: &str) -> (String, String) {
    if let Some((kind, build)) = id.split_once('-') {
        let kind = match kind {
            "forge" => "forge",
            "fabric" => "fabric",
            "quilt" => "quilt",
            "neoforge" => "neoforge",
            _ => "",
        };
        if !kind.is_empty() {
            return (kind.to_owned(), build.to_owned());
        }
    }
    (String::new(), String::new())
}

fn extract_overrides(archive_path: &Path, target: &Path, prefix: &str) -> Result<()> {
    let file = File::open(archive_path)?;
    let mut archive = ZipArchive::new(file)?;
    let mut prefixes = vec!["client-overrides/".to_owned()];
    if !prefix.is_empty() {
        prefixes.push(format!("{}/", prefix.trim_end_matches('/')));
    }
    prefixes.push("overrides/".to_owned());
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index)?;
        let name = entry.name().to_owned();
        let Some(stripped) = prefixes
            .iter()
            .find_map(|prefix| name.strip_prefix(prefix))
        else {
            continue;
        };
        if stripped.is_empty() {
            continue;
        }
        let relative = safe_relative(stripped)?;
        let destination = target.join(relative);
        if entry.is_dir() {
            std::fs::create_dir_all(&destination)?;
            continue;
        }
        if let Some(parent) = destination.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut output = File::create(&destination)?;
        std::io::copy(&mut entry, &mut output)?;
        let _ = output.flush();
    }
    Ok(())
}

fn safe_relative(path: &str) -> Result<PathBuf> {
    let mut output = PathBuf::new();
    for component in Path::new(path).components() {
        match component {
            Component::Normal(part) => output.push(part),
            Component::CurDir => {}
            _ => bail!("Modpack contains an invalid path: {path}"),
        }
    }
    if output.as_os_str().is_empty() {
        bail!("Modpack contains an empty path");
    }
    Ok(output)
}

fn file_stem(path: &Path) -> String {
    path.file_stem()
        .map(|stem| stem.to_string_lossy().to_string())
        .unwrap_or_else(|| "Imported pack".to_owned())
}
