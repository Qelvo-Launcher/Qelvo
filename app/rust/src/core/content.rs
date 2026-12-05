use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result, bail};
use ferinth::structures::search::{Facet, Sort};
use ferinth::Ferinth;
use serde_json::Value;
use sha1::{Digest, Sha1};

use crate::api::types::{
    ContentDependency, ContentHit, ContentVersion, ModUpdate, ServerStatusInfo,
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
            .map(|dependency| ContentDependency {
                project_id: dependency.project_id,
                version_id: dependency.version_id,
                dependency_type: format!("{:?}", dependency.dependency_type).to_lowercase(),
            })
            .collect(),
    })
}

pub fn install_modrinth_version(
    core: &Arc<Core>,
    instance_id: &str,
    version: ContentVersion,
    kind: &str,
) -> Result<String> {
    let task = core.task_start("download", format!("Downloading {}", version.name));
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
            .await
        }
        .await;
        match result {
            Ok(()) => core_for_task.task_finish(&task_for_task, None),
            Err(error) => core_for_task.task_finish(&task_for_task, Some(error.to_string())),
        }
    });
    Ok(task)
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

    // Install required dependencies (one level deep) so Modrinth installs work
    // like they do in dedicated launchers.
    for dependency in version
        .dependencies
        .iter()
        .filter(|dependency| dependency.dependency_type == "required")
    {
        let Some(version_id) = dependency
            .version_id
            .as_deref()
            .filter(|value| !value.is_empty())
        else {
            continue;
        };
        let Ok(dep_version) = ferinth().version_get(version_id).await else {
            continue;
        };
        let Some(dep_file) = dep_version
            .files
            .iter()
            .find(|file| file.primary)
            .or_else(|| dep_version.files.first())
        else {
            continue;
        };
        let dep_target = target_dir.join(safe_file_name(&dep_file.filename));
        if dep_target.exists() {
            continue;
        }
        if let Err(error) = download_to_file(
            core,
            task_id,
            dep_file.url.as_str(),
            &dep_target,
            dep_file.size as u64,
            &dep_file.hashes.sha1,
        )
        .await
        {
            core.log(
                instance_id,
                "warning",
                format!("Failed to download dependency {}: {error}", dep_file.filename),
            );
        }
    }

    core.toast("success", format!("Installed {}", file_name));
    Ok(())
}

pub fn apply_mod_update(core: &Arc<Core>, instance_id: &str, update: ModUpdate) -> Result<String> {
    let name = update.name.clone();
    let task = core.task_start("download", format!("Updating {name}"));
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
    let task = core.task_start("download", format!("Downloading {file_name}"));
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
            core_for_task.toast("success", format!("Installed {file_name}"));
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
                        dependencies: Vec::new(),
                    })
                })
                .collect()
        })
        .unwrap_or_default())
}

pub fn check_mod_updates(core: &Core, instance_id: &str) -> Result<Vec<ModUpdate>> {
    let mods = mods::list_mods(core, instance_id)?;
    let ferinth = ferinth();
    let mut updates = Vec::new();
    for item in mods {
        let path = mods::mods_dir(core, instance_id)?.join(&item.file_name);
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        let hash = hex::encode(Sha1::digest(&bytes));
        let Ok(version) = core.runtime.block_on(ferinth.version_get_from_hash(&hash)) else {
            continue;
        };
        let Some(file) = version
            .files
            .iter()
            .find(|file| file.primary)
            .or_else(|| version.files.first())
        else {
            continue;
        };
        if file.hashes.sha1.eq_ignore_ascii_case(&hash) {
            continue;
        }
        updates.push(ModUpdate {
            file_name: item.file_name,
            name: item.name,
            current_version: item.version,
            latest_version: version.version_number,
            download_url: file.url.to_string(),
            sha1: file.hashes.sha1.clone(),
            project_id: version.project_id,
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
    let task = core.task_start("export", "Exporting modpack");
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
