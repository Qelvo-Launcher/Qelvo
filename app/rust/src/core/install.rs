use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use crust_core::foundation::events::{Event, PlannedFile};
use crust_core::foundation::options::{LaunchOptions, LoaderKind, LoaderOptions};
use crust_core::launcher::{Launch, Prepared};
use crust_core::network::HttpClient;
use crust_core::providers::fabric::{Endpoints, FabricMeta};
use crust_core::providers::forge::ForgeMeta;
use crust_core::providers::launchermeta::LauncherMeta;
use crust_core::providers::neoforge::NeoForgeMeta;

use crate::api::types::{InstanceSummary, LoaderBuildInfo, VersionInfo};
use crate::core::model::InstanceRecord;
use crate::core::{Core, REMOTE_META_TTL, SpeedMeter, now_millis};

fn cached_version_manifest(core: &Core) -> Result<Vec<VersionInfo>> {
    if let Some((at, versions)) = core.version_cache.lock().as_ref() {
        if at.elapsed() < REMOTE_META_TTL {
            return Ok(versions.clone());
        }
    }
    let meta = LauncherMeta::new(HttpClient::new()?);
    let manifest = core
        .runtime
        .block_on(meta.version_manifest())
        .context("Could not fetch the Minecraft version list")?;
    let versions: Vec<VersionInfo> = manifest
        .versions
        .into_iter()
        .map(|entry| VersionInfo {
            id: entry.id,
            kind: entry.kind,
            release_time: String::new(),
            url: entry.url,
        })
        .collect();
    *core.version_cache.lock() = Some((Instant::now(), versions.clone()));
    Ok(versions)
}

pub fn list_versions(core: &Core, include_snapshots: bool, include_old: bool) -> Result<Vec<VersionInfo>> {
    let versions = cached_version_manifest(core)?;
    Ok(versions
        .into_iter()
        .filter(|entry| match entry.kind.as_str() {
            "release" => true,
            "snapshot" => include_snapshots,
            _ => include_old && include_snapshots,
        })
        .collect())
}

pub fn list_loader_builds(
    core: &Core,
    kind: &str,
    game_version: &str,
) -> Result<Vec<LoaderBuildInfo>> {
    let kind = kind.trim().to_ascii_lowercase();
    let game_version = game_version.trim();
    let cache_key = format!("{kind}:{game_version}");
    if let Some((at, builds)) = core.loader_cache.lock().get(&cache_key) {
        if at.elapsed() < REMOTE_META_TTL {
            return Ok(builds.clone());
        }
    }
    let builds = match kind.as_str() {
        "fabric" | "legacyfabric" | "quilt" => {
            let loader_kind = LoaderKind::parse(&kind).context("Unknown mod loader")?;
            let endpoints = Endpoints::for_kind(loader_kind).context("This loader does not support automatic installation")?;
            let meta = FabricMeta::new(HttpClient::new()?, endpoints);
            let versions = core
                .runtime
                .block_on(meta.versions())
                .context("Could not fetch loader versions")?;
            let mut builds: Vec<LoaderBuildInfo> = versions
                .loader
                .into_iter()
                .map(|loader| LoaderBuildInfo {
                    kind: kind.clone(),
                    version: loader.version,
                    game_version: game_version.to_owned(),
                    stable: loader.stable,
                })
                .collect();
            builds.sort_by(|a, b| version_cmp(&b.version, &a.version));
            builds
        }
        "forge" => {
            let meta = ForgeMeta::new(HttpClient::new()?);
            let metadata = core
                .runtime
                .block_on(meta.maven_metadata());
            let mut versions = metadata
                .get(game_version)
                .cloned()
                .or_else(|| {
                    metadata
                        .iter()
                        .find(|(key, _)| key.starts_with(game_version))
                        .map(|(_, value)| value.clone())
                })
                .unwrap_or_default();
            versions.sort_by(|a, b| version_cmp(b, a));
            versions
                .into_iter()
                .map(|version| LoaderBuildInfo {
                    kind: "forge".to_owned(),
                    version,
                    game_version: game_version.to_owned(),
                    stable: true,
                })
                .collect()
        }
        "neoforge" => {
            let meta = NeoForgeMeta::new(HttpClient::new()?);
            let mut versions = core
                .runtime
                .block_on(meta.versions())
                .map(|list| list.versions)
                .unwrap_or_default();
            versions.extend(
                core.runtime
                    .block_on(meta.legacy_versions())
                    .map(|list| list.versions)
                    .unwrap_or_default(),
            );
            let mut builds: Vec<LoaderBuildInfo> = versions
                .into_iter()
                .filter(|version| neoforge_matches(version, game_version))
                .map(|version| LoaderBuildInfo {
                    kind: "neoforge".to_owned(),
                    version,
                    game_version: game_version.to_owned(),
                    stable: true,
                })
                .collect();
            builds.sort_by(|a, b| version_cmp(&b.version, &a.version));
            builds
        }
        other => bail!("Unknown mod loader: {other}"),
    };
    if !builds.is_empty() {
        core.loader_cache
            .lock()
            .insert(cache_key, (Instant::now(), builds.clone()));
    }
    Ok(builds)
}

fn neoforge_matches(build: &str, game_version: &str) -> bool {
    if let Some(rest) = build.strip_prefix("1.") {
        // Legacy naming: 1.20.1-47.1.106
        return rest.starts_with(game_version.trim_start_matches("1."));
    }
    let Some(expected) = game_version.strip_prefix("1.") else {
        return false;
    };
    // 21.1.80 -> 1.21.1, 20.4.237 -> 1.20.4, 20.2.88 -> 1.20.2
    let mut parts = build.split('.');
    let Some(major) = parts.next() else {
        return false;
    };
    let Some(minor) = parts.next() else {
        return false;
    };
    let mut expected_parts = expected.split('.');
    let Some(want_major) = expected_parts.next() else {
        return false;
    };
    let want_minor = expected_parts.next().unwrap_or("0");
    major == want_major && minor == want_minor
}

fn version_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let split = |value: &str| -> Vec<u64> {
        value
            .split(|c: char| !c.is_ascii_digit())
            .filter(|part| !part.is_empty())
            .filter_map(|part| part.parse().ok())
            .collect()
    };
    split(a).cmp(&split(b))
}

fn ensure_authlib_injector(core: &Core) -> Result<PathBuf> {
    let directory = core.store.cache_dir().join("authlib-injector");
    std::fs::create_dir_all(&directory)?;
    let jar = directory.join("authlib-injector.jar");
    if jar.is_file() {
        return Ok(jar);
    }
    let value: serde_json::Value = core.runtime.block_on(async {
        let response = core
            .http
            .get("https://authlib-injector.yushi.moe/artifact/latest.json")
            .send()
            .await?;
        response.json().await
    })?;
    let url = value
        .get("download_url")
        .and_then(|value| value.as_str())
        .context("Could not get the authlib-injector download URL")?;
    let bytes = core.runtime.block_on(async {
        let response = core
            .http
            .get(url)
            .send()
            .await?
            .error_for_status()?;
        response.bytes().await
    })?;
    let temp = jar.with_extension("jar.part");
    std::fs::write(&temp, &bytes)?;
    std::fs::rename(&temp, &jar)?;
    Ok(jar)
}

fn apply_yggdrasil_injection(core: &Core, args: &mut Vec<String>) -> Result<()> {
    let Some(account) = core.active_account() else {
        return Ok(());
    };
    if account.kind != "yggdrasil" {
        return Ok(());
    }
    let Some(api_root) = account
        .api_root
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    else {
        return Ok(());
    };
    if args
        .iter()
        .any(|arg| arg.contains("authlib-injector"))
    {
        return Ok(());
    }
    let jar = ensure_authlib_injector(core)?;
    args.push(format!(
        "-javaagent:{}={}",
        jar.to_string_lossy(),
        api_root
    ));
    Ok(())
}

pub fn launch_options(core: &Core, record: &InstanceRecord) -> Result<LaunchOptions> {    let root = core.game_root();
    let settings = core.settings_snapshot();
    let mut options = LaunchOptions::new(root.clone(), record.version.clone());
    options.instance = Some(record.id.clone());
    options.download_concurrency = settings.download_concurrency.clamp(1, 30) as usize;
    options.bypass_offline = true;
    options.ignore_log4j = false;
    options.verify = false;
    options.jvm_args = settings.default_jvm_args.clone();
    options.jvm_args.extend(record.jvm_args.clone());
    apply_yggdrasil_injection(core, &mut options.jvm_args)?;
    options.game_args = record.game_args.clone();
    options.memory.min = format!("{}M", record.memory_min_mb.max(256));
    options.memory.max = format!("{}M", record.memory_max_mb.max(512));
    options.screen.width = record.width;
    options.screen.height = record.height;
    options.screen.fullscreen = record.fullscreen;
    if let Some(server) = &record.server {
        if !server.trim().is_empty() {
            options.url = Some(server.trim().to_owned());
        }
    }
    if let Some(java) = record
        .java_path
        .clone()
        .or_else(|| settings.default_java.clone())
        .filter(|value| !value.trim().is_empty())
    {
        options.java.path = Some(std::path::PathBuf::from(java));
    }
    let loader = record.loader_kind();
    if let Some(kind) = LoaderKind::parse(&loader) {
        options.loader = LoaderOptions {
            path: format!("loader/{}", record.id),
            kind: Some(kind),
            build: record.loader_build(),
            enable: true,
        };
    }
    Ok(options)
}

pub fn account_for_launch(core: &Core) -> Result<crust_core::authenticator::Account> {
    let account = core
        .active_account()
        .context("Add an account first")?;
    Ok(account.account)
}

pub fn prepare(
    core: &Core,
    task_id: &str,
    record: &InstanceRecord,
    events: crust_core::foundation::events::EventHandler,
    verify: bool,
) -> Result<Prepared> {
    let mut options = launch_options(core, record)?;
    options.verify = verify;
    // Installing or repairing files must not require an account. Use a
    // placeholder offline identity; an account is still required to launch.
    let account = account_for_launch(core)
        .unwrap_or_else(|_| crust_core::authenticator::Yggdrasil::offline("Player"));
    let launch = Launch::new(options, account)
        .map_err(|error| anyhow::anyhow!("Could not initialize launcher: {error}"))?
        .with_events(events);
    core.runtime.block_on(async {
        tokio::select! {
            result = launch.prepare() => result.map_err(|error| {
                anyhow::anyhow!("Failed to install or verify game files: {error}")
            }),
            _ = core.wait_task_cancelled(task_id) => bail!("Task cancelled"),
        }
    })
}

pub fn install_instance(
    core: Arc<Core>,
    record: &InstanceRecord,
    task_id: &str,
    verify: bool,
) -> Result<()> {
    let id = record.id.clone();
    let task = task_id.to_owned();
    let core_ref = Arc::clone(&core);
    let meter = Arc::new(parking_lot::Mutex::new(SpeedMeter::new()));
    let meter_for_event = Arc::clone(&meter);
    let last_logged = Arc::new(parking_lot::Mutex::new(String::new()));
    let last_logged_for_event = Arc::clone(&last_logged);
    let events = Arc::new(move |event: Event| match event {
        Event::Plan(files) => {
            core_ref.task_plan(
                &task,
                files
                    .into_iter()
                    .map(|PlannedFile { path, name, size }| (path, name, size))
                    .collect(),
            );
        }
        Event::Progress {
            downloaded,
            total,
            element,
            file_path,
            file,
            file_downloaded,
            file_total,
            file_done,
        } => {
            let speed = meter_for_event.lock().sample(downloaded);
            {
                let mut logged = last_logged_for_event.lock();
                if *logged != file {
                    *logged = file.clone();
                    core_ref.log(&id, "info", format!("Downloading {file}"));
                }
            }
            core_ref.task_download(
                &task,
                downloaded as i64,
                total.max(downloaded) as i64,
                format!("Downloading {element}"),
                speed,
                Some((
                    &file,
                    &file_path,
                    file_downloaded as i64,
                    file_total as i64,
                    file_done,
                )),
            );
        }
        Event::Check {
            checked, total, ..
        } => {
            core_ref.task_update(&task, checked as i64, total as i64, "Verifying files");
        }
        Event::Extract(element) => {
            core_ref.log(&id, "info", format!("Extracting {element}"));
            core_ref.task_message(&task, format!("Extracting {element}"));
        }
        Event::Patch(element) => {
            core_ref.log(&id, "info", format!("Applying patch {element}"));
            core_ref.task_message(&task, format!("Applying patch {element}"));
        }
        Event::Speed(_) | Event::Estimated(_) => {}
        Event::Error(error) => {
            core_ref.log(&id, "error", error);
        }
    });
    prepare(&core, task_id, record, events, verify)?;
    Ok(())
}

pub fn install_new_instance(
    core: Arc<Core>,
    request: crate::api::types::CreateInstanceRequest,
) -> Result<InstanceSummary> {
    let summary = crate::core::instances::create_with_notify(&core, request, false)?;
    let root = core.game_root();
    let record = core.store.load_instance(&root, &summary.id)?;
    let task_id = core.task_start_for(
        "install",
        format!("Installing {}", record.name),
        Some(&record.id),
    );
    // The instance is usable immediately (settings, mods, logs) while the
    // download continues as a background task.
    core.notify_instances();
    let core_ref = Arc::clone(&core);
    let record_for_task = record.clone();
    core.runtime.spawn_blocking(move || {
        let result = install_instance(
            Arc::clone(&core_ref),
            &record_for_task,
            &task_id,
            false,
        );
        match result {
            Ok(()) => {
                core_ref.task_finish(&task_id, None);
                core_ref.toast("success", format!("{} is ready", record_for_task.name));
                core_ref.notify_instances();
            }
            Err(error) => {
                core_ref.task_finish(&task_id, Some(error.to_string()));
                let dir = core_ref.store.instance_dir(&core_ref.game_root(), &record_for_task.id);
                if let Ok(dir) = dir {
                    let _ = std::fs::remove_dir_all(dir);
                }
                core_ref.notify_instances();
                core_ref.toast(
                    "error",
                    format!("Failed to install {}: {error}", record_for_task.name),
                );
            }
        }
    });
    Ok(summary)
}

pub fn install_java(core: &Arc<Core>, major: u32, package_type: &str) -> Result<String> {
    use crust_core::foundation::os::{Arch, Platform};
    use crust_core::resolver::AzulRequest;

    let http = HttpClient::new()?;
    let platform = Platform::current();
    let arch = Arch::current();
    let task_id = core.task_start("java", format!("Installing Java {major}"));
    core.task_update(&task_id, 0, 0, "Querying Azul runtimes");
    let request = AzulRequest::new(
        major.to_string(),
        Some(if package_type.trim().is_empty() {
            "jre".to_owned()
        } else {
            package_type.trim().to_owned()
        }),
    );
    let root = core.game_root();
    let install = crust_core::launcher::java::AzulInstall {
        http: &http,
        root: &root,
        platform,
        arch,
        concurrency: 8,
    };
    let task_for_task = task_id.clone();
    let core_ref = Arc::clone(core);
    let meter = Arc::new(parking_lot::Mutex::new(SpeedMeter::new()));
    let meter_for_event = Arc::clone(&meter);
    let events: crust_core::foundation::events::EventHandler = Arc::new(move |event| match event {
        Event::Plan(files) => {
            core_ref.task_plan(
                &task_for_task,
                files
                    .into_iter()
                    .map(|PlannedFile { path, name, size }| (path, name, size))
                    .collect(),
            );
        }
        Event::Progress {
            downloaded,
            total,
            element,
            file_path,
            file,
            file_downloaded,
            file_total,
            file_done,
        } => {
            let speed = meter_for_event.lock().sample(downloaded);
            core_ref.task_download(
                &task_for_task,
                downloaded as i64,
                total.max(downloaded) as i64,
                format!("Downloading {element}"),
                speed,
                Some((
                    &file,
                    &file_path,
                    file_downloaded as i64,
                    file_total as i64,
                    file_done,
                )),
            );
        }
        _ => {}
    });
    let result: Result<std::path::PathBuf> = core.runtime.block_on(async {
        tokio::select! {
            result = crust_core::launcher::java::install_azul(
                &install, &request, &events,
            ) => result.map_err(|error| anyhow::anyhow!("{error}")),
            _ = core.wait_task_cancelled(&task_id) => bail!("Task cancelled"),
        }
    });
    match result {
        Ok(path) => {
            core.task_finish(&task_id, None);
            Ok(path.to_string_lossy().to_string())
        }
        Err(error) => {
            core.task_finish(&task_id, Some(error.to_string()));
            Err(anyhow::anyhow!("Failed to install Java: {error}"))
        }
    }
}

pub fn elapsed(start: i64) -> i64 {
    (now_millis() - start).max(0)
}

pub const INSTALL_TIMEOUT: Duration = Duration::from_secs(60 * 30);
