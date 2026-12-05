use std::path::Path;

use anyhow::{Context, Result, bail};

use crate::api::types::{CreateInstanceRequest, InstanceDetail, InstanceSummary, UpdateInstanceRequest};
use crate::core::model::{InstanceRecord, LoaderRecord, SCHEMA_VERSION};
use crate::core::{Core, now_millis};

pub fn normalize_loader_kind(kind: &str) -> Option<String> {
    let kind = kind.trim().to_ascii_lowercase();
    if kind.is_empty() || kind == "vanilla" || kind == "none" {
        return None;
    }
    match kind.as_str() {
        "forge" | "neoforge" | "fabric" | "legacyfabric" | "quilt" => Some(kind),
        _ => None,
    }
}

pub fn create(core: &Core, request: CreateInstanceRequest) -> Result<InstanceSummary> {
    create_with_notify(core, request, true)
}

pub fn create_with_notify(
    core: &Core,
    request: CreateInstanceRequest,
    notify: bool,
) -> Result<InstanceSummary> {
    let name = request.name.trim();
    if name.is_empty() {
        bail!("instance name cannot be empty");
    }
    if request.version.trim().is_empty() {
        bail!("select a Minecraft version");
    }
    let root = core.game_root();
    let id = core.store.unique_instance_id(&root, name);
    let settings = core.settings_snapshot();
    let loader = normalize_loader_kind(&request.loader_kind).map(|kind| LoaderRecord {
        kind,
        build: if request.loader_build.trim().is_empty() {
            "latest".to_owned()
        } else {
            request.loader_build.trim().to_owned()
        },
    });
    let record = InstanceRecord {
        schema: SCHEMA_VERSION,
        id: id.clone(),
        name: name.to_owned(),
        version: request.version.trim().to_owned(),
        loader,
        icon: request.icon.filter(|value| !value.trim().is_empty()),
        java_path: None,
        memory_min_mb: 1024,
        memory_max_mb: if request.memory_max_mb >= 512 {
            request.memory_max_mb
        } else {
            settings.default_memory_mb
        },
        jvm_args: Vec::new(),
        game_args: Vec::new(),
        notes: String::new(),
        server: None,
        width: None,
        height: None,
        fullscreen: false,
        created_at: now_millis(),
        last_played_at: None,
    };
    core.store.create_instance_dirs(&root, &id)?;
    core.store.save_instance(&root, &record)?;
    if notify {
        core.notify_instances();
        core.toast("success", format!("Created instance {}", record.name));
    }
    Ok(record.summary(false, 0))
}

pub fn update(core: &Core, request: UpdateInstanceRequest) -> Result<InstanceDetail> {
    let root = core.game_root();
    let mut record = core.store.load_instance(&root, &request.id)?;
    if let Some(name) = request.name {
        let name = name.trim();
        if !name.is_empty() {
            record.name = name.to_owned();
        }
    }
    if let Some(version) = request.version {
        if !version.trim().is_empty() {
            record.version = version.trim().to_owned();
        }
    }
    if let Some(kind) = request.loader_kind {
        record.loader = normalize_loader_kind(&kind).map(|kind| LoaderRecord {
            kind,
            build: request
                .loader_build
                .as_deref()
                .filter(|value| !value.trim().is_empty())
                .unwrap_or("latest")
                .to_owned(),
        });
    } else if let Some(build) = request.loader_build {
        if let Some(loader) = &mut record.loader {
            loader.build = if build.trim().is_empty() {
                "latest".to_owned()
            } else {
                build.trim().to_owned()
            };
        }
    }
    if let Some(icon) = request.icon {
        record.icon = if icon.trim().is_empty() {
            None
        } else {
            Some(icon)
        };
    }
    if request.clear_java_path {
        record.java_path = None;
    } else if let Some(java) = request.java_path {
        record.java_path = if java.trim().is_empty() {
            None
        } else {
            Some(java)
        };
    }
    if let Some(min) = request.memory_min_mb {
        record.memory_min_mb = min.clamp(256, 131072);
    }
    if let Some(max) = request.memory_max_mb {
        record.memory_max_mb = max.clamp(256, 131072);
    }
    if record.memory_min_mb > record.memory_max_mb {
        record.memory_min_mb = record.memory_max_mb / 2;
    }
    if let Some(args) = request.jvm_args {
        record.jvm_args = args;
    }
    if let Some(args) = request.game_args {
        record.game_args = args;
    }
    if let Some(notes) = request.notes {
        record.notes = notes;
    }
    if request.clear_server {
        record.server = None;
    } else if let Some(server) = request.server {
        record.server = if server.trim().is_empty() {
            None
        } else {
            Some(server.trim().to_owned())
        };
    }
    if let Some(width) = request.width {
        record.width = (width > 0).then_some(width);
    }
    if let Some(height) = request.height {
        record.height = (height > 0).then_some(height);
    }
    if let Some(fullscreen) = request.fullscreen {
        record.fullscreen = fullscreen;
    }
    core.store.save_instance(&root, &record)?;
    core.instance_detail(&record.id)
}

pub fn delete(core: &Core, id: &str) -> Result<()> {
    if core.is_running(id) {
        bail!("Stop the instance before deleting it");
    }
    let root = core.game_root();
    let dir = core.store.instance_dir(&root, id)?;
    if dir.exists() {
        std::fs::remove_dir_all(&dir)
            .with_context(|| format!("failed to remove {}", dir.display()))?;
    }
    core.notify_instances();
    core.toast("success", "Instance deleted");
    Ok(())
}

pub fn duplicate(core: &Core, id: &str) -> Result<InstanceSummary> {
    let root = core.game_root();
    let source = core.store.load_instance(&root, id)?;
    let new_id = core.store.unique_instance_id(&root, &format!("{} copy", source.name));
    let target = core.store.create_instance_dirs(&root, &new_id)?;
    let source_dir = core.store.instance_dir(&root, id)?;
    copy_dir_contents(&source_dir, &target, &["instance.json", "logs"])?;
    let mut record = source.clone();
    record.id = new_id;
    record.name = format!("{} Copy", source.name);
    record.created_at = now_millis();
    record.last_played_at = None;
    core.store.save_instance(&root, &record)?;
    core.notify_instances();
    core.toast("success", "Instance duplicated");
    Ok(record.summary(false, 0))
}

fn copy_dir_contents(source: &Path, target: &Path, skip: &[&str]) -> Result<()> {
    if !source.exists() {
        return Ok(());
    }
    for entry in std::fs::read_dir(source)? {
        let entry = entry?;
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if skip.iter().any(|skip| *skip == name_str) {
            continue;
        }
        let from = entry.path();
        let to = target.join(&name);
        if entry.file_type()?.is_dir() {
            std::fs::create_dir_all(&to)?;
            copy_dir_contents(&from, &to, &[])?;
        } else {
            std::fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

pub fn set_icon(core: &Core, id: &str, source: &str) -> Result<String> {
    let root = core.game_root();
    let dir = core.store.instance_dir(&root, id)?;
    let source_path = Path::new(source);
    if !source_path.is_file() {
        bail!("Icon file not found");
    }
    let ext = source_path
        .extension()
        .and_then(|value| value.to_str())
        .map(|value| value.to_ascii_lowercase())
        .filter(|value| matches!(value.as_str(), "png" | "jpg" | "jpeg" | "webp"))
        .unwrap_or_else(|| "png".to_owned());
    let target = dir.join(format!("icon.{ext}"));
    std::fs::copy(source_path, &target).context("Could not copy the icon file")?;
    let mut record = core.store.load_instance(&root, id)?;
    record.icon = Some(target.to_string_lossy().to_string());
    core.store.save_instance(&root, &record)?;
    core.notify_instances();
    Ok(record.icon.unwrap_or_default())
}
