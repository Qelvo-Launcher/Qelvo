//! Background worker: all network and heavy disk work runs on a dedicated
//! Tokio runtime owned by a worker thread, never on the GPUI UI thread.

use crate::t;
use qelvo_core::accounts::{
    AuthError, DeviceCodeResponse, DevicePoll, MicrosoftAuth, MinecraftAccount,
};
use qelvo_core::config::AppPaths;
use qelvo_core::curseforge::{ClassId, CurseForgeClient, CurseForgeMod, CurseForgeModFile};
use qelvo_core::download::{
    CancellationToken, DownloadItem, DownloadOptions, DownloadProgress, collect_version_downloads,
    download_all, load_asset_index, materialize_legacy_assets,
};
use qelvo_core::hash::atomic_write;
use qelvo_core::instances::{InstanceStore, LoaderKind};
use qelvo_core::java::detect_java_installations;
use qelvo_core::java::{
    JavaInstallation, apply_runtime_actions, build_runtime_plan, fetch_java_runtime_all,
    fetch_runtime_files_manifest, probe_java, select_runtime_from_all,
};
use qelvo_core::loaders::{AvailableLoader, fetch_loader_versions, install_loader};
use qelvo_core::manifest::{VersionJson, VersionManifest, VersionSummary};
use qelvo_core::modpack::{
    ModpackExportRequest, ModpackInfo, ModpackInstallReport, export_modpack, inspect_modpack,
    install_modpack_files,
};
use qelvo_core::modrinth::{
    ModrinthClient, ModrinthProject, ModrinthVersion, ProjectType, SearchQuery, SearchResponse,
};
use qelvo_core::rules::RuleContext;
use qelvo_core::settings::DownloadSettings;
use qelvo_core::settings::{AppearanceSettings, LauncherSettings};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

/// Build the HTTP client with optional proxy credentials loaded from the
/// system keyring. Passwords never live in settings.json.
pub fn build_http_with_secret(
    settings: &DownloadSettings,
    proxy_password: Option<&str>,
) -> reqwest::Client {
    let mut builder = reqwest::Client::builder()
        .user_agent(format!("Qelvo/{}", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(20));
    match settings.proxy.mode {
        qelvo_core::settings::ProxyMode::None => {
            builder = builder.no_proxy();
        }
        qelvo_core::settings::ProxyMode::Http | qelvo_core::settings::ProxyMode::Socks => {
            let url = settings.proxy.resolved_url();
            if let Ok(mut proxy) = reqwest::Proxy::all(&url) {
                if settings.proxy.authentication
                    && !settings.proxy.username.is_empty()
                    && let Some(password) = proxy_password
                {
                    proxy = proxy.basic_auth(&settings.proxy.username, password);
                }
                builder = builder.proxy(proxy);
            }
        }
        qelvo_core::settings::ProxyMode::System => {}
    }
    builder.build().unwrap_or_else(|_| reqwest::Client::new())
}

#[derive(Clone, Debug)]
pub struct LoginFailure {
    pub title: String,
    pub explanation: String,
    pub solution: String,
    pub detail: String,
}

impl LoginFailure {
    fn from_auth(error: &AuthError, secrets: &[String]) -> Self {
        Self {
            title: error.title(),
            explanation: error.explanation(),
            solution: error.solution(),
            detail: qelvo_core::accounts::sanitized_error_text(error, secrets),
        }
    }
}

pub enum Event {
    Manifest {
        result: Result<VersionManifest, String>,
    },
    JobProgress {
        id: u64,
        progress: DownloadProgress,
    },
    InstallFinished {
        id: u64,
        result: Result<String, String>,
    },
    JobFinished {
        id: u64,
        ok: bool,
        cancelled: bool,
        message: String,
    },
    JavaDetected {
        installs: Vec<JavaInstallation>,
    },
    JavaDownloaded {
        id: u64,
        result: Result<JavaInstallation, String>,
    },
    DeviceCode {
        result: Result<DeviceCodeResponse, LoginFailure>,
    },
    LoginFinished {
        result: Result<(MinecraftAccount, String), LoginFailure>,
    },
    Refreshed {
        account_id: String,
        result: Result<MinecraftAccount, LoginFailure>,
    },
    ModrinthSearch {
        request_id: u64,
        result: Result<SearchResponse, String>,
    },
    ModrinthProject {
        request_id: u64,
        result: Result<(ModrinthProject, Vec<ModrinthVersion>), String>,
    },
    CurseForgeSearch {
        request_id: u64,
        result: Result<Vec<CurseForgeMod>, String>,
    },
    CurseForgeFiles {
        request_id: u64,
        result: Result<Vec<CurseForgeModFile>, String>,
    },
    ModpackFetched {
        url: String,
        result: Result<(ModpackInfo, PathBuf), String>,
    },
    ThemeImported {
        result: Result<AppearanceSettings, String>,
    },
    LoaderVersions {
        loader: LoaderKind,
        result: Result<Vec<AvailableLoader>, String>,
    },
    AuthlibLogged {
        result: Result<MinecraftAccount, String>,
    },
    ModpackInspected {
        path: PathBuf,
        result: Result<ModpackInfo, String>,
    },
    NbtLoaded {
        path: PathBuf,
        result: Result<qelvo_core::nbt::Tag, String>,
    },
    ModpackInstalled {
        id: u64,
        result: Result<ModpackInstallReport, String>,
    },
    Generic {
        tag: String,
        result: Result<String, String>,
    },
    GameStarted {
        pid: Option<u32>,
    },
    LaunchFailed {
        message: String,
    },
    GameOutput {
        line: String,
    },
    GameExited {
        code: Option<i32>,
        success: bool,
        log_path: Option<String>,
    },
}

#[allow(clippy::large_enum_variant)]
pub enum Command {
    LoadManifest {
        cache: PathBuf,
        installed: Vec<String>,
        http: reqwest::Client,
        manifest_url: String,
    },
    InstallVersion {
        id: u64,
        version: VersionSummary,
        paths: AppPaths,
        http: reqwest::Client,
        options: DownloadOptions,
        cancel: CancellationToken,
    },
    DetectJava,
    DownloadJava {
        id: u64,
        major: u32,
        paths: AppPaths,
        http: reqwest::Client,
        options: DownloadOptions,
        cancel: CancellationToken,
    },
    MicrosoftLogin {
        client_id: String,
        http: reqwest::Client,
        cancel: CancellationToken,
    },
    AuthlibLogin {
        server_url: String,
        username: String,
        password: String,
        http: reqwest::Client,
    },
    RefreshAccount {
        account_id: String,
        client_id: String,
        refresh_token: String,
        http: reqwest::Client,
    },
    ModrinthSearch {
        request_id: u64,
        query: SearchQuery,
        http: reqwest::Client,
    },
    ModrinthProject {
        request_id: u64,
        id: String,
        http: reqwest::Client,
    },
    InstallModrinth {
        id: u64,
        versions: Vec<ModrinthVersion>,
        project_type: ProjectType,
        target_dir: PathBuf,
        http: reqwest::Client,
        options: DownloadOptions,
        cancel: CancellationToken,
    },
    CurseForgeSearch {
        request_id: u64,
        query: String,
        class_id: ClassId,
        game_version: Option<String>,
        category_id: Option<u32>,
        sort_field: u32,
        index: u32,
        api_key: Option<String>,
        http: reqwest::Client,
    },
    CurseForgeFiles {
        request_id: u64,
        mod_id: u32,
        game_version: Option<String>,
        api_key: Option<String>,
        http: reqwest::Client,
    },
    FetchModpackUrl {
        url: String,
        cache_dir: PathBuf,
        http: reqwest::Client,
    },
    ImportThemePack {
        path: PathBuf,
    },
    ExportThemePack {
        path: PathBuf,
        appearance: AppearanceSettings,
    },
    InstallCurseForge {
        id: u64,
        mod_id: u32,
        file_id: u32,
        target_dir: PathBuf,
        api_key: Option<String>,
        http: reqwest::Client,
        options: DownloadOptions,
        cancel: CancellationToken,
    },
    FetchLoaderVersions {
        loader: LoaderKind,
        mc_version: String,
        http: reqwest::Client,
    },
    InstallLoader {
        id: u64,
        paths: AppPaths,
        store: InstanceStore,
        instance_id: String,
        kind: LoaderKind,
        version: String,
        run_installer: bool,
        java: Option<PathBuf>,
        http: reqwest::Client,
        cancel: CancellationToken,
    },
    InspectModpack {
        path: PathBuf,
    },
    InstallModpack {
        id: u64,
        archive: PathBuf,
        info: ModpackInfo,
        target_dir: PathBuf,
        curse_api_key: Option<String>,
        http: reqwest::Client,
        options: DownloadOptions,
        cancel: CancellationToken,
    },
    ExportModpack {
        id: u64,
        request: ModpackExportRequest,
        game_dir: PathBuf,
        dest: PathBuf,
    },
    InstallCompanion {
        id: u64,
        project_id: String,
        mc_version: String,
        loader: Option<String>,
        target_dir: PathBuf,
        http: reqwest::Client,
        options: DownloadOptions,
        cancel: CancellationToken,
    },
    LoadNbt {
        path: PathBuf,
    },
    UpdateAssets {
        id: u64,
        folder_root: PathBuf,
        version_id: String,
        http: reqwest::Client,
        options: DownloadOptions,
        cancel: CancellationToken,
    },
    RunTask {
        tag: String,
        task: Box<dyn FnOnce() -> anyhow::Result<String> + Send>,
    },
    LaunchGame {
        instance_id: String,
        paths: AppPaths,
        store: InstanceStore,
        settings: LauncherSettings,
        account: MinecraftAccount,
        quick_play: Option<qelvo_core::settings::QuickPlayConfig>,
    },
    KillGame,
}

pub struct Runtime {
    pub commands: tokio::sync::mpsc::UnboundedSender<Command>,
    pub events: Receiver<Event>,
}

impl Runtime {
    pub fn start() -> Self {
        let (command_tx, mut command_rx) = tokio::sync::mpsc::unbounded_channel::<Command>();
        let (event_tx, event_rx) = channel::<Event>();
        let kill = Arc::new(tokio::sync::Notify::new());
        let kill_worker = kill.clone();
        std::thread::Builder::new()
            .name("qelvo-worker".into())
            .spawn(move || {
                let rt = match tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(2)
                    .enable_all()
                    .build()
                {
                    Ok(rt) => rt,
                    Err(_) => return,
                };
                rt.block_on(async move {
                    while let Some(command) = command_rx.recv().await {
                        let tx = event_tx.clone();
                        let kill = kill_worker.clone();
                        tokio::spawn(async move { handle_command(command, tx, kill).await });
                    }
                });
            })
            .ok();
        Self {
            commands: command_tx,
            events: event_rx,
        }
    }

    pub fn send(&self, command: Command) {
        let _ = self.commands.send(command);
    }

    pub fn try_recv(&self) -> Option<Event> {
        self.events.try_recv().ok()
    }
}

fn progress_cb(tx: Sender<Event>, id: u64) -> qelvo_core::download::ProgressCallback {
    Arc::new(move |progress| {
        let _ = tx.send(Event::JobProgress { id, progress });
    })
}

fn java_component_for_major(all: &serde_json::Value, major: u32) -> Option<String> {
    let platform = qelvo_core::java::java_runtime_platform_key();
    let section = all.get(platform)?.as_object()?;
    for (component, entries) in section {
        let Some(first) = entries.as_array()?.first() else {
            continue;
        };
        let name = first
            .get("version")
            .and_then(|v| v.get("name"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if qelvo_core::java::parse_java_major(name) == Some(major) {
            return Some(component.clone());
        }
    }
    // Fall back to well-known Mojang component names if version parsing failed.
    let fallback = match major {
        8 => "jre-legacy",
        16 => "java-runtime-alpha",
        17 => "java-runtime-gamma",
        21 => "java-runtime-delta",
        _ => return None,
    };
    section.contains_key(fallback).then(|| fallback.to_string())
}

async fn handle_command(
    command: Command,
    tx: Sender<Event>,
    kill_notify: Arc<tokio::sync::Notify>,
) {
    match command {
        Command::LoadManifest {
            cache,
            installed,
            http,
            manifest_url,
        } => {
            let result =
                VersionManifest::fetch_or_cache_from(&http, &cache, &installed, &manifest_url)
                    .await
                    .map_err(|e| e.to_string());
            let _ = tx.send(Event::Manifest { result });
        }
        Command::InstallVersion {
            id,
            version,
            paths,
            http,
            options,
            cancel,
        } => {
            let result =
                install_version(&id, &version, &paths, &http, &options, &cancel, tx.clone()).await;
            let _ = tx.send(Event::InstallFinished { id, result });
        }
        Command::DetectJava => {
            let installs = tokio::task::spawn_blocking(detect_java_installations)
                .await
                .unwrap_or_default();
            let _ = tx.send(Event::JavaDetected { installs });
        }
        Command::DownloadJava {
            id,
            major,
            paths,
            http,
            options,
            cancel,
        } => {
            let result =
                download_java(major, &paths, &http, &options, &cancel, tx.clone(), id).await;
            let _ = tx.send(Event::JavaDownloaded { id, result });
        }
        Command::MicrosoftLogin {
            client_id,
            http,
            cancel,
        } => {
            let auth = MicrosoftAuth::official(http, client_id);
            match auth.start_device_code().await {
                Ok(code) => {
                    let _ = tx.send(Event::DeviceCode {
                        result: Ok(code.clone()),
                    });
                    let mut interval = code.interval.max(1);
                    let deadline =
                        tokio::time::Instant::now() + Duration::from_secs(code.expires_in.max(60));
                    loop {
                        if cancel.is_cancelled() {
                            return;
                        }
                        if tokio::time::Instant::now() > deadline {
                            let _ = tx.send(Event::LoginFinished {
                                result: Err(LoginFailure {
                                    title: t!("runtime.device_code_expired"),
                                    explanation: t!("runtime.the_device_code_has_expired_and"),
                                    solution: t!("runtime.close_the_dialog_and_start_microsoft"),
                                    detail: String::new(),
                                }),
                            });
                            return;
                        }
                        tokio::time::sleep(Duration::from_secs(interval)).await;
                        if cancel.is_cancelled() {
                            return;
                        }
                        match auth.poll_device_code(&code.device_code).await {
                            Ok(DevicePoll::Pending) => {}
                            Ok(DevicePoll::SlowDown) => interval += 5,
                            Ok(DevicePoll::Success(tokens)) => {
                                let secrets =
                                    vec![tokens.access_token.clone(), tokens.refresh_token.clone()];
                                match auth.login_with_oauth(&tokens).await {
                                    Ok(account) => {
                                        let refresh = if tokens.refresh_token.is_empty() {
                                            account.refresh_token.clone()
                                        } else {
                                            tokens.refresh_token.clone()
                                        };
                                        let _ = tx.send(Event::LoginFinished {
                                            result: Ok((account, refresh)),
                                        });
                                    }
                                    Err(error) => {
                                        let _ = tx.send(Event::LoginFinished {
                                            result: Err(LoginFailure::from_auth(&error, &secrets)),
                                        });
                                    }
                                }
                                return;
                            }
                            Err(error) => {
                                let secrets = vec![code.device_code.clone()];
                                let _ = tx.send(Event::LoginFinished {
                                    result: Err(LoginFailure::from_auth(&error, &secrets)),
                                });
                                return;
                            }
                        }
                    }
                }
                Err(error) => {
                    let _ = tx.send(Event::DeviceCode {
                        result: Err(LoginFailure::from_auth(&error, &[])),
                    });
                    let _ = tx.send(Event::LoginFinished {
                        result: Err(LoginFailure::from_auth(&error, &[])),
                    });
                }
            }
        }
        Command::AuthlibLogin {
            server_url,
            username,
            password,
            http,
        } => {
            let result = qelvo_core::accounts::authlib_authenticate(
                &http,
                &server_url,
                &username,
                &password,
                false,
            )
            .await
            .map_err(|e| e.to_string());
            let _ = tx.send(Event::AuthlibLogged { result });
        }
        Command::RefreshAccount {
            account_id,
            client_id,
            refresh_token,
            http,
        } => {
            let auth = MicrosoftAuth::official(http, client_id);
            let secret = refresh_token.clone();
            let result = auth
                .refresh(&refresh_token)
                .await
                .map_err(|e| LoginFailure::from_auth(&e, &[secret]));
            let _ = tx.send(Event::Refreshed { account_id, result });
        }
        Command::ModrinthSearch {
            request_id,
            query,
            http,
        } => {
            let client = ModrinthClient::new(http);
            let result = client.search(&query).await.map_err(|e| e.to_string());
            let _ = tx.send(Event::ModrinthSearch { request_id, result });
        }
        Command::ModrinthProject {
            request_id,
            id,
            http,
        } => {
            let client = ModrinthClient::new(http);
            let result = async {
                let project = client.project(&id).await?;
                let versions = client.versions(&id).await?;
                Ok::<_, anyhow::Error>((project, versions))
            }
            .await
            .map_err(|e| e.to_string());
            let _ = tx.send(Event::ModrinthProject { request_id, result });
        }
        Command::InstallModrinth {
            id,
            versions,
            project_type,
            target_dir,
            http,
            options,
            cancel,
        } => {
            let client = ModrinthClient::new(http.clone());
            let cb = progress_cb(tx.clone(), id);
            let result = async {
                let resolved = client
                    .resolve_dependencies(&versions, None, None, project_type)
                    .await?;
                let mut items = Vec::new();
                for version in &resolved {
                    if let Ok(mut found) =
                        ModrinthClient::version_download_items(version, &target_dir)
                    {
                        items.append(&mut found)
                    }
                }
                if items.is_empty() {
                    anyhow::bail!("{}", t!("runtime.the_selected_version_has_no_downloadable"));
                }
                let summary = download_all(&http, items, &options, &cancel, Some(cb)).await;
                if !summary.failed.is_empty() {
                    anyhow::bail!(
                        "{}",
                        t!(
                            "runtime.files_failed",
                            arg0 = (summary.failed.len()),
                            arg1 = (summary.failed[0].1)
                        )
                    );
                }
                if summary.cancelled {
                    anyhow::bail!("{}", t!("status.install_cancelled"));
                }
                Ok(t!(
                    "runtime.installed_files_skipped",
                    arg0 = (summary.completed),
                    arg1 = (summary.skipped)
                ))
            }
            .await;
            let _ = tx.send(Event::JobFinished {
                id,
                ok: result.is_ok(),
                cancelled: result
                    .as_ref()
                    .err()
                    .is_some_and(|e| e.to_string().contains(&t!("common.cancel"))),
                message: result.unwrap_or_else(|e| e.to_string()),
            });
        }
        Command::CurseForgeSearch {
            request_id,
            query,
            class_id,
            game_version,
            category_id,
            sort_field,
            index,
            api_key,
            http,
        } => {
            let result = async {
                let client = CurseForgeClient::new(http, api_key.as_deref())?;
                let response = client
                    .search_with_filters(
                        &query,
                        class_id,
                        game_version.as_deref(),
                        category_id,
                        sort_field,
                        20,
                        index,
                    )
                    .await?;
                Ok::<_, anyhow::Error>(response.data)
            }
            .await
            .map_err(|e| e.to_string());
            let _ = tx.send(Event::CurseForgeSearch { request_id, result });
        }
        Command::InstallCurseForge {
            id,
            mod_id,
            file_id,
            target_dir,
            api_key,
            http,
            options,
            cancel,
        } => {
            let result = async {
                let client = CurseForgeClient::new(http.clone(), api_key.as_deref())?;
                let file = client.file(mod_id, file_id).await?;
                let url = qelvo_core::curseforge::file_download_url(&file)?.to_string();
                let sha1 = qelvo_core::curseforge::sha1_hash(&file)
                    .ok_or_else(|| {
                        anyhow::anyhow!("{}", t!("runtime.this_file_does_not_provide_a"))
                    })?
                    .to_string();
                let name = qelvo_core::paths::sanitize_file_name(&file.file_name);
                let dest = target_dir.join(name);
                let item = DownloadItem::new(url, dest, sha1)
                    .with_size(file.file_length)
                    .with_label(file.file_name.clone());
                let cb = progress_cb(tx.clone(), id);
                let summary = download_all(&http, vec![item], &options, &cancel, Some(cb)).await;
                if !summary.failed.is_empty() {
                    anyhow::bail!(
                        "{}",
                        t!("runtime.download_failed", arg0 = (summary.failed[0].1))
                    );
                }
                if summary.cancelled {
                    anyhow::bail!("{}", t!("status.install_cancelled"));
                }
                Ok(t!("runtime.curseforge_file_installed").to_string())
            }
            .await;
            let _ = tx.send(Event::JobFinished {
                id,
                ok: result.is_ok(),
                cancelled: result
                    .as_ref()
                    .err()
                    .is_some_and(|e| e.to_string().contains(&t!("common.cancel"))),
                message: result.unwrap_or_else(|e| e.to_string()),
            });
        }
        Command::CurseForgeFiles {
            request_id,
            mod_id,
            game_version,
            api_key,
            http,
        } => {
            let result = async {
                let client = CurseForgeClient::new(http, api_key.as_deref())?;
                let files = client.mod_files(mod_id, game_version.as_deref()).await?;
                Ok::<_, anyhow::Error>(files)
            }
            .await
            .map_err(|e| e.to_string());
            let _ = tx.send(Event::CurseForgeFiles { request_id, result });
        }
        Command::FetchModpackUrl {
            url,
            cache_dir,
            http,
        } => {
            let result = async {
                let parsed = url::Url::parse(&url).map_err(|e| {
                    anyhow::anyhow!("{}", t!("runtime.invalid_modpack_url", e = (e)))
                })?;
                if parsed.scheme() != "https" {
                    anyhow::bail!("{}", t!("tasks.security_restriction_modpack_urls_must_use"));
                }
                if parsed.host_str().is_none() {
                    anyhow::bail!("{}", t!("runtime.modpack_url_is_missing_a_host"));
                }
                let response = http.get(parsed.clone()).send().await.map_err(|e| {
                    anyhow::anyhow!("{}", t!("runtime.failed_to_download_modpack", e = (e)))
                })?;
                if !response.status().is_success() {
                    anyhow::bail!(
                        "{}",
                        t!(
                            "runtime.modpack_url_returned_http",
                            arg0 = (response.status())
                        )
                    );
                }
                const MAX_BYTES: u64 = 256 * 1024 * 1024;
                if response.content_length().is_some_and(|len| len > MAX_BYTES) {
                    anyhow::bail!("{}", t!("runtime.modpack_file_exceeds_the_256_mb"));
                }
                let bytes = response.bytes().await.map_err(|e| {
                    anyhow::anyhow!("{}", t!("runtime.failed_to_download_modpack_2", e = (e)))
                })?;
                if bytes.len() as u64 > MAX_BYTES {
                    anyhow::bail!("{}", t!("runtime.modpack_file_exceeds_the_256_mb"));
                }
                let dir = cache_dir.join("modpacks");
                std::fs::create_dir_all(&dir).map_err(|e| {
                    anyhow::anyhow!(
                        "{}",
                        t!("runtime.failed_to_create_modpack_cache_directory", e = (e))
                    )
                })?;
                let name = parsed
                    .path_segments()
                    .and_then(|mut s| s.next_back())
                    .map(qelvo_core::paths::sanitize_file_name)
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| "modpack.zip".to_string());
                let digest = qelvo_core::hash::sha256_bytes(&bytes);
                let dest = dir.join(format!("{}-{}", &digest[..12.min(digest.len())], name));
                atomic_write(&dest, &bytes).map_err(|e| {
                    anyhow::anyhow!("{}", t!("runtime.failed_to_save_modpack", e = (e)))
                })?;
                let dest_for_inspect = dest.clone();
                let info = tokio::task::spawn_blocking(move || inspect_modpack(&dest_for_inspect))
                    .await
                    .map_err(|e| anyhow::anyhow!(e.to_string()))?
                    .map_err(|e| anyhow::anyhow!(e.to_string()))?;
                Ok::<_, anyhow::Error>((info, dest))
            }
            .await
            .map_err(|e| e.to_string());
            let _ = tx.send(Event::ModpackFetched { url, result });
        }
        Command::ImportThemePack { path } => {
            let result = tokio::task::spawn_blocking(move || {
                qelvo_core::theme_pack::import_theme_pack(&path)
            })
            .await
            .unwrap_or_else(|e| Err(anyhow::anyhow!(e.to_string())))
            .map(|pack| pack.appearance)
            .map_err(|e| e.to_string());
            let _ = tx.send(Event::ThemeImported { result });
        }
        Command::ExportThemePack { path, appearance } => {
            let result = tokio::task::spawn_blocking(move || {
                let pack = qelvo_core::theme_pack::ThemePack::from_appearance(
                    t!("runtime.qelvo_theme_pack"),
                    &appearance,
                );
                qelvo_core::theme_pack::export_theme_pack(&path, &pack)?;
                Ok::<_, anyhow::Error>(t!(
                    "runtime.theme_pack_exported_to",
                    arg0 = (path.display())
                ))
            })
            .await
            .unwrap_or_else(|e| Err(anyhow::anyhow!(e.to_string())))
            .map_err(|e| e.to_string());
            let _ = tx.send(Event::Generic {
                tag: "theme_export".into(),
                result,
            });
        }
        Command::FetchLoaderVersions {
            loader,
            mc_version,
            http,
        } => {
            let result = fetch_loader_versions(&http, loader, &mc_version)
                .await
                .map_err(|e| e.to_string());
            let _ = tx.send(Event::LoaderVersions { loader, result });
        }
        Command::InstallLoader {
            id,
            paths,
            store,
            instance_id,
            kind,
            version,
            run_installer,
            java,
            http,
            cancel,
        } => {
            let result = async {
                let mut instance = store
                    .instance(&instance_id)
                    .cloned()
                    .ok_or_else(|| anyhow::anyhow!("{}", t!("tasks.instance_not_found")))?;
                let folder = store
                    .folder(&instance.folder_id)
                    .cloned()
                    .unwrap_or_else(|| {
                        qelvo_core::instances::GameFolder::new(
                            &t!("instances.default_folder"),
                            paths.default_game_dir.clone(),
                        )
                    });
                let existing: Vec<LoaderKind> = instance.loader.iter().map(|l| l.kind).collect();
                let info = install_loader(
                    &http,
                    &paths,
                    &folder.root,
                    &mut instance,
                    kind,
                    &version,
                    &existing,
                    run_installer,
                    java.as_deref(),
                    &cancel,
                )
                .await?;
                // Persist updated instance metadata through a task-safe write.
                let mut updated = store;
                if let Ok(target) = updated.instance_mut(&instance_id) {
                    *target = instance;
                }
                updated.save(&paths.data_dir.join("instances.json"))?;
                Ok::<_, anyhow::Error>(t!(
                    "runtime.installation_complete",
                    arg0 = (info.kind.label()),
                    arg1 = (info.version)
                ))
            }
            .await;
            let _ = tx.send(Event::JobFinished {
                id,
                ok: result.is_ok(),
                cancelled: result
                    .as_ref()
                    .err()
                    .is_some_and(|e| e.to_string().contains(&t!("common.cancel"))),
                message: result.unwrap_or_else(|e| e.to_string()),
            });
        }
        Command::InspectModpack { path } => {
            let path_for_event = path.clone();
            let result = tokio::task::spawn_blocking(move || inspect_modpack(&path))
                .await
                .unwrap_or_else(|e| Err(anyhow::anyhow!(e.to_string())))
                .map_err(|e| e.to_string());
            let _ = tx.send(Event::ModpackInspected {
                path: path_for_event,
                result,
            });
        }
        Command::InstallModpack {
            id,
            archive,
            info,
            target_dir,
            curse_api_key,
            http,
            options,
            cancel,
        } => {
            let curse =
                curse_api_key.and_then(|key| CurseForgeClient::new(http.clone(), Some(&key)).ok());
            let cb = progress_cb(tx.clone(), id);
            let result = install_modpack_files(
                &http,
                &info,
                &archive,
                &target_dir,
                curse.as_ref(),
                &options,
                &cancel,
                Some(cb),
            )
            .await
            .map_err(|e| e.to_string());
            let _ = tx.send(Event::ModpackInstalled { id, result });
        }
        Command::ExportModpack {
            id,
            request,
            game_dir,
            dest,
        } => {
            let dest_label = dest.to_string_lossy().into_owned();
            let result =
                tokio::task::spawn_blocking(move || export_modpack(&request, &game_dir, &dest))
                    .await
                    .unwrap_or_else(|e| Err(anyhow::anyhow!(e.to_string())))
                    .map_err(|e| e.to_string())
                    .map(|_| t!("runtime.modpack_exported_to", dest_label = (dest_label)));
            let _ = tx.send(Event::JobFinished {
                id,
                ok: result.is_ok(),
                cancelled: false,
                message: result.unwrap_or_else(|e| e),
            });
        }
        Command::InstallCompanion {
            id,
            project_id,
            mc_version,
            loader,
            target_dir,
            http,
            options,
            cancel,
        } => {
            let client = ModrinthClient::new(http.clone());
            let cb = progress_cb(tx.clone(), id);
            let result = async {
                let versions = client.versions(&project_id).await?;
                let filtered = ModrinthClient::filter_versions(
                    versions,
                    Some(&mc_version),
                    loader.as_deref(),
                    ProjectType::Mod,
                );
                let Some(version) = filtered.into_iter().next() else {
                    anyhow::bail!(
                        "{}",
                        t!(
                            "runtime.companion_has_no_version_for_minecraft",
                            project_id = (project_id),
                            mc_version = (mc_version)
                        )
                    );
                };
                let resolved = client
                    .resolve_dependencies(
                        &[version],
                        Some(&mc_version),
                        loader.as_deref(),
                        ProjectType::Mod,
                    )
                    .await?;
                let mut items = Vec::new();
                for version in &resolved {
                    items.extend(ModrinthClient::version_download_items(
                        version,
                        &target_dir,
                    )?);
                }
                std::fs::create_dir_all(&target_dir)?;
                let summary = download_all(&http, items, &options, &cancel, Some(cb)).await;
                if !summary.failed.is_empty() {
                    anyhow::bail!(
                        "{}",
                        t!(
                            "runtime.files_failed",
                            arg0 = (summary.failed.len()),
                            arg1 = (summary.failed[0].1)
                        )
                    );
                }
                if summary.cancelled {
                    anyhow::bail!("{}", t!("status.install_cancelled"));
                }
                Ok::<_, anyhow::Error>(t!(
                    "runtime.companion_installation_complete_files",
                    arg0 = (summary.completed)
                ))
            }
            .await;
            let _ = tx.send(Event::JobFinished {
                id,
                ok: result.is_ok(),
                cancelled: result
                    .as_ref()
                    .err()
                    .is_some_and(|e| e.to_string().contains(&t!("common.cancel"))),
                message: result.unwrap_or_else(|e| e.to_string()),
            });
        }
        Command::LoadNbt { path } => {
            let path_for_event = path.clone();
            let result = tokio::task::spawn_blocking(move || qelvo_core::nbt::read_nbt_file(&path))
                .await
                .unwrap_or_else(|e| Err(anyhow::anyhow!(e.to_string())))
                .map_err(|e| e.to_string());
            let _ = tx.send(Event::NbtLoaded {
                path: path_for_event,
                result,
            });
        }
        Command::UpdateAssets {
            id,
            folder_root,
            version_id,
            http,
            options,
            cancel,
        } => {
            let result = async {
                let json_path = folder_root
                    .join("versions")
                    .join(&version_id)
                    .join(format!("{version_id}.json"));
                let bytes = std::fs::read(&json_path).map_err(|e| {
                    anyhow::anyhow!("{}", t!("runtime.failed_to_read_version_json", e = (e)))
                })?;
                let version_json = VersionJson::parse(&bytes)?;
                let versions_dir = folder_root.join("versions");
                let libraries_dir = folder_root.join("libraries");
                let assets_dir = folder_root.join("assets");
                let cb = progress_cb(tx.clone(), id);
                let mut asset_index = None;
                if let Some(index_ref) = &version_json.asset_index {
                    let dest = assets_dir
                        .join("indexes")
                        .join(format!("{}.json", index_ref.id));
                    let item = DownloadItem::new(
                        index_ref.url.clone(),
                        dest.clone(),
                        index_ref.sha1.clone(),
                    )
                    .with_size(index_ref.size)
                    .with_label(t!("runtime.asset_index"));
                    let summary =
                        download_all(&http, vec![item], &options, &cancel, Some(cb.clone())).await;
                    if !summary.failed.is_empty() {
                        anyhow::bail!(
                            "{}",
                            t!(
                                "runtime.asset_index_download_failed",
                                arg0 = (summary.failed[0].1)
                            )
                        );
                    }
                    if summary.cancelled {
                        anyhow::bail!("{}", t!("runtime.update_cancelled"));
                    }
                    if let Ok(index) = load_asset_index(&dest) {
                        asset_index = Some(index);
                    }
                }
                let ctx = RuleContext::current();
                let items = collect_version_downloads(
                    &version_json,
                    &versions_dir,
                    &libraries_dir,
                    &assets_dir,
                    &ctx,
                    asset_index.as_ref(),
                )?;
                let total = items.len();
                let summary = download_all(&http, items, &options, &cancel, Some(cb)).await;
                if summary.cancelled {
                    anyhow::bail!("{}", t!("runtime.update_cancelled"));
                }
                if !summary.failed.is_empty() {
                    anyhow::bail!(
                        "{}",
                        t!(
                            "runtime.resource_files_failed",
                            arg0 = (summary.failed.len()),
                            arg1 = (summary.failed[0].1)
                        )
                    );
                }
                if let Some(index) = &asset_index {
                    let index_id = version_json
                        .asset_index
                        .as_ref()
                        .map(|a| a.id.clone())
                        .unwrap_or_else(|| "legacy".into());
                    let _ = materialize_legacy_assets(index, &assets_dir, &folder_root, &index_id);
                }
                let _ = total;
                Ok::<_, anyhow::Error>(t!(
                    "runtime.asset_index_updated_files_skipped",
                    arg0 = (summary.completed),
                    arg1 = (summary.skipped)
                ))
            }
            .await;
            let _ = tx.send(Event::JobFinished {
                id,
                ok: result.is_ok(),
                cancelled: result
                    .as_ref()
                    .err()
                    .is_some_and(|e| e.to_string().contains(&t!("common.cancel"))),
                message: result.unwrap_or_else(|e| e.to_string()),
            });
        }
        Command::RunTask { tag, task } => {
            let result = tokio::task::spawn_blocking(task)
                .await
                .unwrap_or_else(|e| Err(anyhow::anyhow!(e.to_string())))
                .map_err(|e| e.to_string());
            let _ = tx.send(Event::Generic { tag, result });
        }
        Command::LaunchGame {
            instance_id,
            paths,
            store,
            settings,
            account,
            quick_play,
        } => {
            let result = launch_game(
                &instance_id,
                &paths,
                &store,
                &settings,
                &account,
                quick_play,
                tx.clone(),
                kill_notify.clone(),
            )
            .await;
            if let Err(message) = result {
                let _ = tx.send(Event::LaunchFailed { message });
            }
        }
        Command::KillGame => {
            kill_notify.notify_waiters();
        }
    }
}

pub fn prepare_launch_plan(
    instance_id: &str,
    paths: &AppPaths,
    store: &InstanceStore,
    settings: &LauncherSettings,
    account: &MinecraftAccount,
    quick_play_override: Option<qelvo_core::settings::QuickPlayConfig>,
) -> Result<
    (
        qelvo_core::launch::LaunchPlan,
        qelvo_core::settings::GameSettings,
        PathBuf,
    ),
    String,
> {
    use qelvo_core::launch::{
        LaunchAccount, LaunchConfig, QuickPlay, build_launch_plan, extract_natives,
        load_merged_version, native_jars,
    };
    let _ = paths;
    let instance = store
        .instance(instance_id)
        .ok_or_else(|| t!("tasks.instance_not_found").to_string())?
        .clone();
    let folder = store
        .folder(&instance.folder_id)
        .cloned()
        .ok_or_else(|| t!("tasks.game_folder_not_found").to_string())?;
    let version_dir = instance.version_dir(&folder);
    let json_path = version_dir.join(format!("{}.json", instance.version_id));
    if !json_path.is_file() {
        return Err(t!(
            "runtime.version_json_not_found_install_that",
            arg0 = (json_path.display())
        ));
    }
    let version = load_merged_version(&folder.versions_dir(), &instance.version_id)
        .map_err(|e| t!("runtime.failed_to_read_version_json_2", e = (e)))?;
    let game_settings =
        settings.resolve_game_settings(&settings.active_preset_id, &instance.overrides);
    let java_path = match &game_settings.java_selection {
        qelvo_core::settings::JavaSelection::Manual(p) => p.clone(),
        qelvo_core::settings::JavaSelection::Auto => {
            let required = version.java_major();
            qelvo_core::java::select_java(&settings.java_installations, required)
                .map(|j| j.path.clone())
                .ok_or_else(|| {
                    t!(
                        "runtime.no_java_installation_found_for_java",
                        required = (required)
                    )
                })?
        }
    };
    let game_dir = instance.game_dir(&folder);
    let natives_dir = if game_settings.use_custom_natives_dir
        && let Some(custom) = &game_settings.natives_directory
    {
        custom.clone()
    } else {
        version_dir.join("natives")
    };
    let client_jar = version_dir.join(format!("{}.jar", instance.version_id));
    if !client_jar.is_file() {
        let base_jar = version_dir.join(format!("{}.jar", instance.base_version));
        if base_jar.is_file() {
            // Loader profiles inherit the base client jar.
        } else {
            return Err(t!(
                "runtime.client_jar_not_found_complete_the",
                arg0 = (client_jar.display())
            ));
        }
    }
    let artifact_jar = if client_jar.is_file() {
        client_jar
    } else {
        version_dir.join(format!("{}.jar", instance.base_version))
    };
    let ctx = RuleContext::current();
    let native_list = native_jars(&version, &ctx, &folder.root.join("libraries"));
    if !native_list.is_empty() {
        let _ = extract_natives(&native_list, &natives_dir);
    }
    let memory = qelvo_core::settings::resolve_memory_mb(&game_settings.memory);
    let window = if game_settings.window.mode == qelvo_core::settings::WindowMode::Windowed {
        Some((game_settings.window.width, game_settings.window.height))
    } else {
        None
    };
    let quick_play = quick_play_override
        .as_ref()
        .or(game_settings.quick_play.as_ref())
        .map(|q| match q {
            qelvo_core::settings::QuickPlayConfig::Singleplayer(s) => {
                QuickPlay::Singleplayer(s.clone())
            }
            qelvo_core::settings::QuickPlayConfig::Multiplayer(s) => {
                QuickPlay::Multiplayer(s.clone())
            }
            qelvo_core::settings::QuickPlayConfig::Realms(s) => QuickPlay::Realms(s.clone()),
        });
    let mut extra_jvm_args = game_settings.jvm_args.clone();
    if let Some(server) = &account.authlib_server {
        let jar = settings
            .authlib_injector
            .as_ref()
            .ok_or_else(|| t!("runtime.this_account_uses_external_login_but").to_string())?;
        let arg =
            qelvo_core::accounts::authlib_injector_arg(jar, server).map_err(|e| e.to_string())?;
        extra_jvm_args.insert(0, arg);
    }
    let cfg = LaunchConfig {
        version_id: version.id.clone(),
        version_type: version.version_type.clone(),
        game_dir: game_dir.clone(),
        assets_dir: folder.root.join("assets"),
        libraries_dir: folder.root.join("libraries"),
        natives_dir,
        client_jar: artifact_jar,
        logging_file: None,
        java_executable: java_path,
        memory_mb: Some(memory),
        min_memory_mb: game_settings.min_memory_mb,
        extra_jvm_args,
        extra_game_args: game_settings.game_args.clone(),
        env: game_settings.env.clone(),
        window,
        fullscreen: game_settings.window.mode == qelvo_core::settings::WindowMode::Fullscreen,
        demo: false,
        quick_play,
        account: LaunchAccount {
            username: account.username.clone(),
            uuid: account.uuid.clone(),
            access_token: account.access_token.clone(),
            user_type: if account.offline {
                "legacy".into()
            } else {
                "msa".into()
            },
            xuid: Some(account.xuid.clone()).filter(|s| !s.is_empty()),
        },
        launcher_name: "Qelvo".into(),
        launcher_version: env!("CARGO_PKG_VERSION").into(),
    };
    let plan = build_launch_plan(&version, &cfg, &ctx)
        .map_err(|e| t!("runtime.failed_to_generate_launch_arguments", e = (e)))?;
    Ok((plan, game_settings, game_dir))
}

#[allow(clippy::too_many_arguments)]
async fn launch_game(
    instance_id: &str,
    paths: &AppPaths,
    store: &InstanceStore,
    settings: &LauncherSettings,
    account: &MinecraftAccount,
    quick_play_override: Option<qelvo_core::settings::QuickPlayConfig>,
    tx: Sender<Event>,
    kill_notify: Arc<tokio::sync::Notify>,
) -> Result<(), String> {
    let (plan, game_settings, game_dir) = prepare_launch_plan(
        instance_id,
        paths,
        store,
        settings,
        account,
        quick_play_override,
    )?;
    std::fs::create_dir_all(&game_dir)
        .map_err(|e| t!("runtime.failed_to_create_game_directory", e = (e)))?;
    if !plan.program.is_file() {
        return Err(t!(
            "runtime.java_executable_does_not_exist",
            arg0 = (plan.program.display())
        ));
    }
    let mut secrets = plan.secrets.clone();
    if !account.access_token.is_empty() {
        secrets.push(account.access_token.clone());
    }
    if !account.refresh_token.is_empty() {
        secrets.push(account.refresh_token.clone());
    }
    // User-configured pre-launch command is explicitly documented as a shell command.
    if let Some(pre) = game_settings
        .pre_launch_command
        .as_ref()
        .filter(|s| !s.trim().is_empty())
    {
        let _ = run_user_command(pre, &game_dir);
    }
    let mut command = tokio::process::Command::from(plan.command());
    command.current_dir(&game_dir);
    command.stdin(std::process::Stdio::null());
    command.stdout(std::process::Stdio::piped());
    command.stderr(std::process::Stdio::piped());
    let mut child = command
        .spawn()
        .map_err(|e| t!("runtime.failed_to_start_game_process", e = (e)))?;
    let pid = child.id();
    let _ = tx.send(Event::GameStarted { pid });
    let log_path = paths
        .logs_dir()
        .join(format!("game-{}.log", qelvo_core::instances::now_millis()));
    let log_file = std::fs::File::create(&log_path).ok();
    let log_file_out = log_file.as_ref().and_then(|f| f.try_clone().ok());
    let log_file_err = log_file.as_ref().and_then(|f| f.try_clone().ok());
    let mut readers = Vec::new();
    if let Some(stdout) = child.stdout.take() {
        let tx = tx.clone();
        let secrets = secrets.clone();
        let mut log = log_file_out;
        readers.push(tokio::spawn(async move {
            use tokio::io::{AsyncBufReadExt, BufReader};
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let safe = qelvo_core::logs::redact_line(&line, &secrets);
                if let Some(file) = log.as_mut() {
                    use std::io::Write;
                    let _ = writeln!(file, "{safe}");
                }
                let _ = tx.send(Event::GameOutput { line: safe });
            }
        }));
    }
    if let Some(stderr) = child.stderr.take() {
        let tx = tx.clone();
        let secrets = secrets.clone();
        let mut log = log_file_err;
        readers.push(tokio::spawn(async move {
            use tokio::io::{AsyncBufReadExt, BufReader};
            let mut lines = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let safe = qelvo_core::logs::redact_line(&line, &secrets);
                if let Some(file) = log.as_mut() {
                    use std::io::Write;
                    let _ = writeln!(file, "{safe}");
                }
                let _ = tx.send(Event::GameOutput { line: safe });
            }
        }));
    }
    let mut killed = false;
    let kill_future = kill_notify.notified();
    tokio::pin!(kill_future);
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            break Some(status);
        }
        tokio::select! {
            _ = &mut kill_future => {
                killed = true;
                let _ = child.kill().await;
                break child.wait().await.ok();
            }
            _ = tokio::time::sleep(Duration::from_millis(120)) => {}
        }
    };
    for reader in readers {
        let _ = reader.await;
    }
    if let Some(post) = game_settings
        .post_exit_command
        .as_ref()
        .filter(|s| !s.trim().is_empty())
    {
        let _ = run_user_command(post, &game_dir);
    }
    let code = status.and_then(|s| s.code());
    let success = !killed && status.is_some_and(|s| s.success());
    let _ = tx.send(Event::GameExited {
        code,
        success,
        log_path: Some(log_path.to_string_lossy().into_owned()),
    });
    Ok(())
}

fn run_user_command(
    command: &str,
    dir: &std::path::Path,
) -> std::io::Result<std::process::ExitStatus> {
    #[cfg(target_os = "windows")]
    let mut cmd = {
        let mut c = std::process::Command::new("cmd");
        c.args(["/C", command]);
        c
    };
    #[cfg(not(target_os = "windows"))]
    let mut cmd = {
        let mut c = std::process::Command::new("sh");
        c.args(["-c", command]);
        c
    };
    cmd.current_dir(dir).status()
}

async fn install_version(
    id: &u64,
    version: &VersionSummary,
    paths: &AppPaths,
    http: &reqwest::Client,
    options: &DownloadOptions,
    cancel: &CancellationToken,
    tx: Sender<Event>,
) -> Result<String, String> {
    let work = async {
        if version.url.is_empty() {
            anyhow::bail!("{}", t!("runtime.this_version_comes_from_local_cache"));
        }
        let version_id = qelvo_core::paths::safe_relative_path(&version.id)?
            .to_string_lossy()
            .into_owned();
        let default_root = &paths.default_game_dir;
        let versions_dir = default_root.join("versions");
        let libraries_dir = default_root.join("libraries");
        let assets_dir = default_root.join("assets");
        let version_json = VersionJson::fetch(http, &version.url, version.sha1.as_deref())
            .await
            .map_err(|e| {
                anyhow::anyhow!("{}", t!("runtime.failed_to_fetch_version_json", e = (e)))
            })?;
        let version_dir = versions_dir.join(&version_id);
        std::fs::create_dir_all(&version_dir)?;
        let json_path = version_dir.join(format!("{version_id}.json"));
        atomic_write(&json_path, &serde_json::to_vec_pretty(&version_json)?)?;
        let cb = progress_cb(tx.clone(), *id);
        let mut asset_index = None;
        if let Some(index_ref) = &version_json.asset_index {
            let dest = assets_dir
                .join("indexes")
                .join(format!("{}.json", index_ref.id));
            let item =
                DownloadItem::new(index_ref.url.clone(), dest.clone(), index_ref.sha1.clone())
                    .with_size(index_ref.size)
                    .with_label(t!("runtime.asset_index"));
            let summary = download_all(http, vec![item], options, cancel, Some(cb.clone())).await;
            if !summary.failed.is_empty() {
                anyhow::bail!(
                    "{}",
                    t!(
                        "runtime.asset_index_download_failed",
                        arg0 = (summary.failed[0].1)
                    )
                );
            }
            if summary.cancelled {
                anyhow::bail!("{}", t!("status.install_cancelled"));
            }
            if let Ok(index) = load_asset_index(&dest) {
                asset_index = Some(index);
            }
        }
        let ctx = RuleContext::current();
        let items = collect_version_downloads(
            &version_json,
            &versions_dir,
            &libraries_dir,
            &assets_dir,
            &ctx,
            asset_index.as_ref(),
        )?;
        let total = items.len();
        let summary = download_all(http, items, options, cancel, Some(cb)).await;
        if summary.cancelled {
            anyhow::bail!("{}", t!("status.install_cancelled"));
        }
        if !summary.failed.is_empty() {
            anyhow::bail!(
                "{}",
                t!(
                    "runtime.files_failed_to_download_total",
                    arg0 = (summary.failed.len()),
                    total = (total),
                    arg1 = (summary.failed[0].1)
                )
            );
        }
        if let Some(index) = &asset_index {
            let index_id = version_json
                .asset_index
                .as_ref()
                .map(|a| a.id.clone())
                .unwrap_or_else(|| "legacy".into());
            let _ = materialize_legacy_assets(index, &assets_dir, default_root, &index_id);
        }
        Ok(t!(
            "runtime.version_installation_complete_files",
            arg0 = (version.id),
            arg1 = (summary.completed + summary.skipped)
        ))
    }
    .await;
    work.map_err(|e| e.to_string())
}

async fn download_java(
    major: u32,
    paths: &AppPaths,
    http: &reqwest::Client,
    options: &DownloadOptions,
    cancel: &CancellationToken,
    tx: Sender<Event>,
    id: u64,
) -> Result<JavaInstallation, String> {
    let all = fetch_java_runtime_all(http)
        .await
        .map_err(|e| t!("runtime.failed_to_fetch_java_runtime_manifest", e = (e)))?;
    let component = java_component_for_major(&all, major)
        .ok_or_else(|| t!("runtime.no_component_for_java_in_the", major = (major)))?;
    let platform = qelvo_core::java::java_runtime_platform_key();
    let runtime = select_runtime_from_all(&all, &component, platform).map_err(|e| e.to_string())?;
    let files = fetch_runtime_files_manifest(http, &runtime)
        .await
        .map_err(|e| t!("runtime.failed_to_fetch_java_runtime_file", e = (e)))?;
    let runtime_dir = paths.cache_dir.join("java").join(&component);
    std::fs::create_dir_all(&runtime_dir).map_err(|e| e.to_string())?;
    let plan = build_runtime_plan(&runtime, &files, &runtime_dir).map_err(|e| e.to_string())?;
    let cb = progress_cb(tx, id);
    let summary = download_all(http, plan.downloads, options, cancel, Some(cb)).await;
    if summary.cancelled {
        return Err(t!("runtime.java_download_cancelled"));
    }
    if !summary.failed.is_empty() {
        return Err(t!(
            "runtime.java_runtime_file_download_failed",
            arg0 = (summary.failed[0].1)
        ));
    }
    apply_runtime_actions(&runtime_dir, &plan.actions).map_err(|e| e.to_string())?;
    let java_name = if cfg!(windows) { "java.exe" } else { "java" };
    let bin = runtime_dir.join("bin").join(java_name);
    probe_java(&bin, &t!("runtime.mojang_official_runtime")).ok_or_else(|| {
        t!(
            "runtime.java_runtime_downloaded_but_cannot_be",
            arg0 = (bin.display())
        )
    })
}
