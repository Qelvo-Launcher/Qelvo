pub mod types;

use std::sync::{Arc, OnceLock};

use crate::core::content;
use crate::core::install;
use crate::core::java;
use crate::core::launch;
use crate::core::modpack;
use crate::core::mods;
use crate::core::{Core, accounts, instances};
use crate::frb_generated::StreamSink;

use types::*;

static CORE: OnceLock<Arc<Core>> = OnceLock::new();

#[flutter_rust_bridge::frb(init)]
pub fn init_app() {
    flutter_rust_bridge::setup_default_user_utils();
}

fn core() -> Result<&'static Arc<Core>, String> {
    if let Some(core) = CORE.get() {
        return Ok(core);
    }
    let core = Core::new().map_err(|error| format!("Could not initialize the Qelvo core: {error}"))?;
    let _ = CORE.set(core);
    CORE.get()
        .ok_or_else(|| "Could not initialize the Qelvo core".to_owned())
}

fn failure(error: impl std::fmt::Display) -> String {
    format!("{error:#}")
}

pub fn bootstrap() -> Result<AppSnapshot, String> {
    let core = core()?;
    core.notify_instances();
    core.notify_accounts();
    Ok(core.snapshot())
}

pub fn get_snapshot() -> Result<AppSnapshot, String> {
    Ok(core()?.snapshot())
}

pub fn event_stream(sink: StreamSink<CoreEvent>) -> Result<(), String> {
    let core = core()?;
    let mut receiver = core.events.subscribe();
    core.runtime.spawn(async move {
        loop {
            match receiver.recv().await {
                Ok(event) => {
                    if sink.add(event).is_err() {
                        break;
                    }
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => break,
            }
        }
    });
    Ok(())
}

pub fn get_settings() -> Result<Settings, String> {
    Ok(core()?.settings_snapshot())
}

pub fn update_settings(settings: Settings) -> Result<AppSnapshot, String> {
    let core = core()?;
    core.save_settings(settings).map_err(failure)?;
    core.toast("success", "Settings saved");
    Ok(core.snapshot())
}

pub fn list_instances() -> Result<Vec<InstanceSummary>, String> {
    Ok(core()?.instance_summaries())
}

pub fn get_instance(id: String) -> Result<InstanceDetail, String> {
    core()?.instance_detail(&id).map_err(failure)
}

pub fn create_instance(request: CreateInstanceRequest) -> Result<InstanceSummary, String> {
    instances::create(core()?, request).map_err(failure)
}

pub fn install_new_instance(request: CreateInstanceRequest) -> Result<InstanceSummary, String> {
    install::install_new_instance(core()?.clone(), request).map_err(failure)
}

pub fn update_instance(request: UpdateInstanceRequest) -> Result<InstanceDetail, String> {
    instances::update(core()?, request).map_err(failure)
}

pub fn delete_instance(id: String) -> Result<(), String> {
    let core = core()?;
    if core.is_running(&id) {
        return Err("Stop the game before deleting this instance".to_owned());
    }
    if core
        .running_task_for(&id, &["install", "modpack", "launch", "export", "download"])
        .is_some()
    {
        return Err("Wait for the running task to finish first".to_owned());
    }
    instances::delete(core, &id).map_err(failure)
}

pub fn duplicate_instance(id: String) -> Result<InstanceSummary, String> {
    instances::duplicate(core()?, &id).map_err(failure)
}

pub fn repair_instance(id: String) -> Result<String, String> {
    let core = core()?.clone();
    if core.is_running(&id) {
        return Err("Stop the game before verifying its files".to_owned());
    }
    if core
        .running_task_for(&id, &["install", "modpack", "launch"])
        .is_some()
    {
        return Err("Another operation is already running for this instance".to_owned());
    }
    let root = core.game_root();
    let record = core.store.load_instance(&root, &id).map_err(failure)?;
    let task_id = core.task_start_for(
        "install",
        format!("Repairing {}", record.name),
        Some(&record.id),
    );
    let core_ref = Arc::clone(&core);
    let task_for_task = task_id.clone();
    let id_for_task = id.clone();
    let name = record.name.clone();
    core.runtime.spawn_blocking(move || {
        match install::install_instance(Arc::clone(&core_ref), &record, &task_for_task, true) {
            Ok(()) => {
                core_ref.task_finish(&task_for_task, None);
                core_ref.toast("success", format!("Verification finished for {name}"));
                core_ref.notify_instances();
            }
            Err(error) => {
                let message = error.to_string();
                core_ref.task_finish(&task_for_task, Some(message.clone()));
                if message.contains("cancelled") {
                    core_ref.log(&id_for_task, "warning", "Verification cancelled");
                } else {
                    core_ref.log(&id_for_task, "error", message);
                }
            }
        }
    });
    Ok(task_id)
}

pub fn launch_instance(id: String) -> Result<String, String> {
    launch::launch(core()?.clone(), &id).map_err(failure)
}

pub fn stop_instance(id: String) -> Result<(), String> {
    launch::stop(core()?, &id).map_err(failure)
}

pub fn is_instance_running(id: String) -> Result<bool, String> {
    Ok(launch::is_running(core()?, &id))
}

pub fn instance_files(id: String) -> Result<InstanceFiles, String> {
    mods::list_instance_files(core()?, &id).map_err(failure)
}

pub fn list_mods(id: String) -> Result<Vec<ModItem>, String> {
    mods::list_mods(core()?, &id).map_err(failure)
}

pub fn set_mod_enabled(id: String, file_name: String, enabled: bool) -> Result<(), String> {
    let core = core()?;
    mods::set_enabled(&core, &id, &file_name, enabled).map_err(failure)?;
    core.notify_instances();
    Ok(())
}

pub fn delete_mod(id: String, file_name: String) -> Result<(), String> {
    let core = core()?;
    mods::delete(&core, &id, &file_name).map_err(failure)?;
    core.notify_instances();
    Ok(())
}

pub fn set_instance_icon(id: String, source: String) -> Result<String, String> {
    instances::set_icon(core()?, &id, &source).map_err(failure)
}

pub fn import_worlds(id: String, paths: Vec<String>) -> Result<u32, String> {
    let core = core()?;
    let count = mods::import_worlds(&core, &id, paths).map_err(failure)?;
    core.toast("success", format!("Imported {count} worlds"));
    Ok(count)
}

pub fn import_mods(id: String, paths: Vec<String>) -> Result<ImportedMods, String> {
    let core = core()?;
    let file_names = mods::import(&core, &id, paths).map_err(failure)?;
    core.notify_instances();
    core.toast("success", format!("Imported {} files", file_names.len()));
    Ok(ImportedMods {
        count: file_names.len() as u32,
        file_names,
    })
}

pub fn import_packs(id: String, kind: String, paths: Vec<String>) -> Result<u32, String> {
    let core = core()?;
    let root = core.game_root();
    let dir = core
        .store
        .instance_dir(&root, &id)
        .map_err(failure)?
        .join(match kind.as_str() {
            "shader" => "shaderpacks",
            _ => "resourcepacks",
        });
    std::fs::create_dir_all(&dir).map_err(failure)?;
    let mut count = 0u32;
    for source in paths {
        let source = std::path::PathBuf::from(source);
        if !source.is_file() {
            continue;
        }
        if let Some(name) = source.file_name() {
            std::fs::copy(&source, dir.join(name)).map_err(failure)?;
            count += 1;
        }
    }
    core.toast("success", format!("Imported {count} content packs"));
    Ok(count)
}

pub fn delete_pack(id: String, kind: String, file_name: String) -> Result<(), String> {
    let core = core()?;
    let root = core.game_root();
    let dir = core
        .store
        .instance_dir(&root, &id)
        .map_err(failure)?
        .join(match kind.as_str() {
            "shader" => "shaderpacks",
            _ => "resourcepacks",
        });
    let path = dir.join(&file_name);
    if path.is_file() {
        std::fs::remove_file(path).map_err(failure)?;
    } else if path.is_dir() {
        std::fs::remove_dir_all(path).map_err(failure)?;
    }
    Ok(())
}

pub fn delete_world(id: String, folder: String) -> Result<(), String> {
    mods::delete_world(core()?, &id, &folder).map_err(failure)
}

pub fn backup_world(id: String, folder: String) -> Result<String, String> {
    mods::backup_world(core()?, &id, &folder).map_err(failure)
}

pub fn delete_screenshot(id: String, file_name: String) -> Result<(), String> {
    mods::delete_screenshot(core()?, &id, &file_name).map_err(failure)
}

pub fn list_versions(include_snapshots: bool, include_old: bool) -> Result<Vec<VersionInfo>, String> {
    install::list_versions(core()?, include_snapshots, include_old).map_err(failure)
}

pub fn list_loader_builds(kind: String, game_version: String) -> Result<Vec<LoaderBuildInfo>, String> {
    install::list_loader_builds(core()?, &kind, &game_version).map_err(failure)
}

pub fn list_accounts() -> Result<Vec<AccountSummary>, String> {
    Ok(core()?.account_summaries())
}

pub fn add_offline_account(name: String) -> Result<AccountSummary, String> {
    accounts::add_offline(core()?, &name).map_err(failure)
}

pub fn start_microsoft_login() -> Result<DeviceCodeInfo, String> {
    accounts::start_microsoft_login(core()?.clone()).map_err(failure)
}

pub fn add_yggdrasil_account(
    api_root: String,
    username: String,
    password: String,
) -> Result<AccountSummary, String> {
    accounts::add_yggdrasil(core()?, &api_root, &username, &password).map_err(failure)
}

pub fn set_active_account(id: String) -> Result<(), String> {
    core()?.set_active_account(&id).map_err(failure)
}

pub fn remove_account(id: String) -> Result<(), String> {
    accounts::remove(core()?, &id).map_err(failure)
}

pub fn refresh_account(id: String) -> Result<AccountSummary, String> {
    accounts::refresh(core()?, &id).map_err(failure)
}

pub fn detect_java() -> Result<Vec<JavaInfo>, String> {
    Ok(java::detect(core()?))
}

pub fn inspect_java(path: String) -> Result<JavaInfo, String> {
    java::inspect(core()?, &path).map_err(failure)
}

pub fn install_java(major: u32, package_type: String) -> Result<String, String> {
    install::install_java(core()?, major, &package_type).map_err(failure)
}

pub fn search_modrinth(
    query: String,
    project_type: String,
    game_version: Option<String>,
    loader: Option<String>,
    offset: i64,
    limit: i64,
) -> Result<Vec<ContentHit>, String> {
    content::search_modrinth(
        core()?,
        &query,
        &project_type,
        game_version.as_deref(),
        loader.as_deref(),
        offset,
        limit,
    )
    .map_err(failure)
}

pub fn list_modrinth_versions(
    project_id: String,
    game_version: Option<String>,
    loader: Option<String>,
) -> Result<Vec<ContentVersion>, String> {
    content::list_modrinth_versions(
        core()?,
        &project_id,
        game_version.as_deref(),
        loader.as_deref(),
    )
    .map_err(failure)
}

pub fn install_modrinth_version(
    instance_id: String,
    version: ContentVersion,
    kind: String,
) -> Result<String, String> {
    content::install_modrinth_version(core()?, &instance_id, version, &kind).map_err(failure)
}

pub fn check_dependencies(
    instance_id: String,
    dependencies: Vec<ContentDependency>,
    source: String,
) -> Result<Vec<DependencyGroup>, String> {
    content::check_dependencies(core()?, &instance_id, dependencies, &source).map_err(failure)
}

pub fn check_local_mod_dependencies(
    instance_id: String,
    file_names: Vec<String>,
) -> Result<Vec<DependencyGroup>, String> {
    content::check_local_mod_dependencies(core()?, &instance_id, file_names).map_err(failure)
}

pub fn list_dependency_versions(
    instance_id: String,
    dependencies: Vec<DependencyInfo>,
    include_all: bool,
) -> Result<Vec<Vec<DependencyInfo>>, String> {
    content::list_dependency_versions(core()?, &instance_id, dependencies, include_all)
        .map_err(failure)
}

pub fn install_dependency(
    instance_id: String,
    dependency: DependencyInfo,
) -> Result<String, String> {
    content::install_dependency(core()?, &instance_id, dependency).map_err(failure)
}

pub fn search_curseforge(
    query: String,
    project_type: String,
    game_version: Option<String>,
    loader: Option<String>,
    offset: i64,
) -> Result<Vec<ContentHit>, String> {
    content::search_curseforge(
        core()?,
        &query,
        &project_type,
        game_version.as_deref(),
        loader.as_deref(),
        offset,
    )
    .map_err(failure)
}

pub fn list_curseforge_files(
    project_id: String,
    game_version: Option<String>,
    loader: Option<String>,
) -> Result<Vec<ContentVersion>, String> {
    content::list_curseforge_files(
        core()?,
        &project_id,
        game_version.as_deref(),
        loader.as_deref(),
    )
    .map_err(failure)
}

pub fn install_curseforge_version(
    instance_id: String,
    project_id: i64,
    file_id: i64,
    file_name: String,
    kind: String,
) -> Result<String, String> {
    content::install_curseforge_file(core()?, &instance_id, project_id, file_id, file_name, &kind)
        .map_err(failure)
}

pub fn check_mod_updates(id: String) -> Result<Vec<ModUpdate>, String> {
    content::check_mod_updates(core()?, &id).map_err(failure)
}

pub fn apply_mod_update(instance_id: String, update: ModUpdate) -> Result<String, String> {
    content::apply_mod_update(core()?, &instance_id, update).map_err(failure)
}

pub fn import_modpack(path: String, name: Option<String>) -> Result<ImportResult, String> {
    modpack::import(Arc::clone(core()?), &path, name).map_err(failure)
}

pub fn export_modpack(instance_id: String, destination: String) -> Result<String, String> {
    content::export_modpack(core()?, &instance_id, destination).map_err(failure)
}

pub fn ping_server(host: String, port: u16) -> Result<ServerStatusInfo, String> {
    content::ping_server(core()?, &host, port).map_err(failure)
}

pub fn terracotta_config() -> Result<TerracottaConfigInfo, String> {
    Ok(core()?.terracotta.config_info())
}

pub fn save_terracotta_config(
    public_nodes: Vec<String>,
    binary_path: Option<String>,
) -> Result<TerracottaConfigInfo, String> {
    core()?
        .terracotta
        .save_config(public_nodes, binary_path)
        .map_err(failure)
}

pub fn terracotta_status() -> Result<TerracottaStatus, String> {
    Ok(core()?.terracotta.snapshot())
}

pub async fn terracotta_refresh() -> Result<TerracottaStatus, String> {
    Ok(core()?.terracotta.refresh())
}

pub async fn terracotta_ensure_ready() -> Result<TerracottaStatus, String> {
    Ok(core()?.terracotta.ensure_ready())
}

pub async fn terracotta_start_host(
    player_name: String,
    public_nodes: Vec<String>,
) -> Result<TerracottaStatus, String> {
    Ok(core()?.terracotta.start_host(player_name, public_nodes))
}

pub async fn terracotta_join(
    room: String,
    player_name: String,
    public_nodes: Vec<String>,
) -> Result<TerracottaStatus, String> {
    Ok(core()?.terracotta.join(room, player_name, public_nodes))
}

pub async fn terracotta_reset() -> Result<TerracottaStatus, String> {
    Ok(core()?.terracotta.reset())
}

pub async fn terracotta_stop() -> Result<TerracottaStatus, String> {
    Ok(core()?.terracotta.stop())
}

pub async fn terracotta_install() -> Result<TerracottaStatus, String> {
    let core = Arc::clone(core()?);
    tokio::task::spawn_blocking(move || core.terracotta.install())
        .await
        .map_err(|error| format!("Terracotta install task failed: {error}"))
}

pub fn list_tasks() -> Result<Vec<TaskInfo>, String> {
    Ok(core()?.list_tasks())
}

pub fn cancel_task(id: String) -> Result<bool, String> {
    Ok(core()?.cancel_task(&id))
}

pub fn get_logs(id: String, limit: usize) -> Result<Vec<String>, String> {
    Ok(core()?.get_logs(&id, limit))
}

pub fn clear_logs(id: String) -> Result<(), String> {
    core()?.clear_logs(&id);
    Ok(())
}

pub fn upload_log(id: String) -> Result<String, String> {
    content::upload_log(core()?, &id).map_err(failure)
}

pub fn open_instance_dir(id: String) -> Result<String, String> {
    launch::open_game_dir(core()?, &id).map_err(failure)
}

pub fn open_path(path: String) -> Result<(), String> {
    open::that(&path).map_err(failure)?;
    Ok(())
}

pub fn game_root() -> Result<String, String> {
    Ok(core()?.game_root().to_string_lossy().to_string())
}

pub fn data_dir() -> Result<String, String> {
    Ok(core()?.store.data_dir.to_string_lossy().to_string())
}

pub fn instance_log_path(id: String) -> Result<String, String> {
    let core = core()?;
    let root = core.game_root();
    let dir = core.store.instance_dir(&root, &id).map_err(failure)?;
    Ok(dir
        .join("logs")
        .join("latest.log")
        .to_string_lossy()
        .to_string())
}
