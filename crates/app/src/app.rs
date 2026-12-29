//! Root application view: state, background event handling, navigation and the
//! shared shell (title bar + per-page sidebar + content area).

use crate::forms::TextInputs;
use crate::i18n as t;
use crate::nav::*;
use crate::runtime::{Command, Event, Runtime};
use crate::state::*;
use crate::theme;
use gpui_kit::gpui::prelude::*;
use gpui_kit::gpui::*;
use gpui_kit_material::icons::Symbol;
use gpui_kit_material::prelude::*;
use qelvo_core::accounts::AuthlibStore;
use qelvo_core::config::{AppPaths, load_client_id};
use qelvo_core::content::{
    BackupEntry, ContentItem, ContentKind, SchematicEntry, ScreenshotItem, ServerEntry, WorldEntry,
};
use qelvo_core::download::{CancellationToken, DownloadOptions, DownloadProgress};
use qelvo_core::instances::{Instance, InstanceStore, LoaderKind, PackFormat};
use qelvo_core::key_store::SecretStorage;
use qelvo_core::loaders::{AvailableLoader, CompanionComponent};
use qelvo_core::manifest::{VersionKindFilter, VersionManifest};
use qelvo_core::nbt::Tag;
use qelvo_core::settings::LauncherSettings;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::Duration;

pub const TITLE_BAR_HEIGHT: Pixels = px(48.);
pub const WIDE_BREAKPOINT: f32 = 840.;
pub const RAIL_BREAKPOINT: f32 = 600.;

#[derive(Clone)]
pub enum ConfirmAction {
    DeleteInstance { id: String, remove_files: bool },
    DeleteFolder { id: String },
    DeleteContent { path: PathBuf },
    DeleteWorld { folder: String },
    DeleteScreenshot { path: PathBuf },
    DeleteServer { index: usize },
    DeleteAccount { id: String },
    DeleteBackup { path: PathBuf },
    RestoreWorldBackup { path: PathBuf },
    DeleteDatapack { world_dir: PathBuf, pack_id: String },
    DeleteSchematic { path: PathBuf },
}

#[derive(Clone)]
pub enum Modal {
    Confirm {
        title: String,
        body: String,
        confirm_label: String,
        danger: bool,
        action: ConfirmAction,
    },
    RenameInstance {
        id: String,
    },
    DeleteInstance {
        id: String,
        name: String,
    },
    AddFolder,
    ExportModpack {
        instance_id: String,
    },
    CopyInstance {
        id: String,
    },
    UpdateModpack {
        instance_id: String,
    },
    ServerEditor {
        index: Option<usize>,
        name: String,
        address: String,
    },
    NewWorldBackup {
        world_dir: PathBuf,
    },
    SchematicMove {
        path: PathBuf,
    },
}

pub struct StatusMessage {
    pub text: String,
    pub error: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum OverlayPanel {
    Browse,
    Manage,
    Screenshots,
    Servers,
    Nbt,
}

pub struct UiPrefs {
    pub panel: Option<OverlayPanel>,
    pub accounts_add_mode: AccountsAddMode,
    pub export_format: PackFormatChoice,
    pub world_info: Option<qelvo_core::nbt::WorldInfo>,
    pub selected_world_dir: Option<PathBuf>,
    pub selected_schematic: Option<String>,
    pub schematic_move_target: String,
    pub account_error: Option<String>,
    pub installed_versions: Vec<String>,
    pub nbt_loaded: Option<(PathBuf, Tag)>,
    pub nbt_status: Option<String>,
    pub loader_versions: Vec<AvailableLoader>,
    pub loader_status: Option<String>,
    pub loader_loading: bool,
    pub companions: Vec<CompanionComponent>,
    pub loader_kind: LoaderKind,
    pub selected_loader_version: Option<String>,
    pub mirror_ok: bool,
    pub modpack: ModpackState,
    pub curse_api_key: Option<String>,
    pub authlib: AuthlibStore,
    pub theme_pack_status: Option<String>,
    pub export_theme_status: Option<String>,
    pub java_add_status: Option<String>,
    pub refresh_result: Option<String>,
    pub detail_section: usize,
    pub selected_log_export: Option<String>,
    pub shader_items: Vec<ContentItem>,
    pub settings_preset_loaded: Option<String>,
    pub settings_appearance_loaded: bool,
    pub authlib_selected_server: Option<String>,
    pub authlib_logging: bool,
}

impl Default for UiPrefs {
    fn default() -> Self {
        Self {
            panel: None,
            accounts_add_mode: AccountsAddMode::None,
            export_format: PackFormatChoice::default(),
            world_info: None,
            selected_world_dir: None,
            selected_schematic: None,
            schematic_move_target: String::new(),
            account_error: None,
            installed_versions: Vec::new(),
            nbt_loaded: None,
            nbt_status: None,
            loader_versions: Vec::new(),
            loader_status: None,
            loader_loading: false,
            companions: Vec::new(),
            loader_kind: qelvo_core::instances::LoaderKind::Vanilla,
            selected_loader_version: None,
            mirror_ok: false,
            modpack: ModpackState::default(),
            curse_api_key: None,
            authlib: AuthlibStore::default(),
            theme_pack_status: None,
            export_theme_status: None,
            java_add_status: None,
            refresh_result: None,
            detail_section: 0,
            selected_log_export: None,
            shader_items: Vec::new(),
            settings_preset_loaded: None,
            settings_appearance_loaded: false,
            authlib_selected_server: None,
            authlib_logging: false,
        }
    }
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub enum AccountsAddMode {
    #[default]
    None,
    Microsoft,
    Offline,
    Authlib,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum PackFormatChoice {
    Mcbbs,
    #[default]
    Modrinth,
    MultiMc,
    ServerAutoUpdate,
}

impl PackFormatChoice {
    pub fn to_core(self) -> PackFormat {
        match self {
            Self::Mcbbs => PackFormat::Mcbbs,
            Self::Modrinth => PackFormat::Modrinth,
            Self::MultiMc => PackFormat::MultiMc,
            Self::ServerAutoUpdate => PackFormat::ServerAutoUpdate,
        }
    }
    pub fn label(self) -> &'static str {
        self.to_core().label()
    }
    pub const ALL: [Self; 4] = [
        Self::Mcbbs,
        Self::Modrinth,
        Self::MultiMc,
        Self::ServerAutoUpdate,
    ];
}

pub struct AppView {
    pub runtime: Runtime,
    pub paths: AppPaths,
    pub settings: LauncherSettings,
    pub store: InstanceStore,
    pub accounts: Vec<AccountRecord>,
    pub secrets: SecretStorage,
    pub proxy_password: Option<String>,
    pub current_account: Option<String>,
    pub current_instance: Option<String>,
    pub current_folder: Option<String>,
    pub nav_stack: Vec<Page>,
    pub inputs: TextInputs,
    pub _subscriptions: Vec<Subscription>,
    pub manifest: Option<VersionManifest>,
    pub manifest_loading: bool,
    pub manifest_status: Option<StatusMessage>,
    pub version_filter: VersionKindFilter,
    pub jobs: Vec<DownloadJob>,
    pub next_job_id: u64,
    pub job_panel_open: bool,
    pub job_panel_collapsed: bool,
    pub java_loading: bool,
    pub login: Option<LoginDialog>,
    pub client_id_configured: bool,
    pub client_id_source: String,
    pub search: SearchState,
    pub detail: Option<ProjectDetailState>,
    pub logs: LogState,
    pub show_log_dialog: bool,
    pub modal: Option<Modal>,
    pub status: Option<StatusMessage>,
    pub ui: UiPrefs,
    pub content_items: Vec<ContentItem>,
    pub content_kind: ContentKind,
    pub selected_content: HashSet<PathBuf>,
    pub backups: Vec<BackupEntry>,
    pub worlds: Vec<WorldEntry>,
    pub schematics: Vec<SchematicEntry>,
    pub servers: Vec<ServerEntry>,
    pub screenshots: Vec<ScreenshotItem>,
    pub world_backups: Vec<PathBuf>,
    pub world_datapacks: Vec<ContentItem>,
    pub system_dark: bool,
    pub applied_theme_key: Option<(String, f32)>,
    pub pending_theme_frame: bool,
    pub drawer_open: bool,
    pub scroll_handles: HashMap<&'static str, ScrollHandle>,
    pub poll_scheduled: bool,
    pub pending_refreshes: usize,
    pub page_transition_start: Option<std::time::Instant>,
    pub page_transition_dir: f32,
    pub page_transition_frame_pending: bool,
}

pub fn caption_labels() -> CaptionLabels {
    CaptionLabels {
        minimize: t::MINIMIZE.into(),
        maximize: t::MAXIMIZE.into(),
        restore: t::RESTORE.into(),
        close: t::CLOSE.into(),
    }
}

pub fn symbol(name: &'static str) -> Symbol {
    Symbol::named(name).unwrap_or_else(|| Symbol::named("info").expect("info symbol exists"))
}

impl AppView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let paths = AppPaths::detect();
        let _ = paths.ensure();
        let settings = LauncherSettings::load(&paths.settings_file()).unwrap_or_default();
        let store = InstanceStore::load(&paths.data_dir.join("instances.json")).unwrap_or_default();
        let mut accounts: Vec<AccountRecord> =
            load_json(&paths.accounts_file()).unwrap_or_default();
        let authlib = AuthlibStore::load(&paths.authlib_file()).unwrap_or_default();
        let secrets = SecretStorage::detect();
        // Load tokens from the OS keyring or in-memory fallback; never from plaintext.
        for account in &mut accounts {
            if let Ok(Some(token)) = secrets.load(&format!("account-access-{}", account.id)) {
                account.access_token = token;
            }
            if let Ok(Some(token)) = secrets.load(&format!("account-refresh-{}", account.id)) {
                account.refresh_token = token;
            }
        }
        let client_cfg = load_client_id(&paths).unwrap_or(qelvo_core::config::ClientIdConfig {
            client_id: None,
            placeholder: true,
            source: "未配置".into(),
        });
        let current_account = accounts.first().map(|a| a.id.clone());
        let current_instance = store
            .recent_instances()
            .into_iter()
            .next()
            .map(|i| i.id.clone());
        let current_folder = store.folders.first().map(|f| f.id.clone());
        let proxy_password = secrets.load("proxy-password").ok().flatten();
        let curse_api_key = std::env::var("QELVO_CURSEFORGE_API_KEY")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .or_else(|| secrets.load("curseforge-api-key").ok().flatten())
            .or_else(|| {
                std::fs::read_to_string(paths.config_dir.join("curseforge.key"))
                    .ok()
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
            });
        let inputs = TextInputs::new(window, cx);
        if let Some(key) = &curse_api_key {
            inputs.set("settings_curse_key", key.clone(), window, cx);
        }
        if let Some(code) = client_cfg.client_id.clone() {
            inputs.set("settings_client_id", code, window, cx);
        }
        // Populate appearance inputs from saved settings.
        if let Some(font) = &settings.appearance.font_family {
            inputs.set("settings_font", font.clone(), window, cx);
        }
        if let Some(font) = &settings.appearance.log_font_family {
            inputs.set("settings_log_font", font.clone(), window, cx);
        }
        inputs.set(
            "settings_mirror",
            settings.download.mirror_base_url.clone(),
            window,
            cx,
        );
        if let Some(cache) = &settings.download.cache_dir {
            inputs.set(
                "settings_cache",
                cache.to_string_lossy().into_owned(),
                window,
                cx,
            );
        }
        inputs.set(
            "settings_proxy_url",
            settings.download.proxy.url.clone(),
            window,
            cx,
        );
        inputs.set(
            "settings_proxy_user",
            settings.download.proxy.username.clone(),
            window,
            cx,
        );
        if let Some(jar) = &settings.authlib_injector {
            inputs.set(
                "acct_authlib_injector",
                jar.to_string_lossy().into_owned(),
                window,
                cx,
            );
        }
        let status = secrets.warning_message().map(|text| StatusMessage {
            text: text.to_string(),
            error: false,
        });
        let mut this = Self {
            runtime: Runtime::start(),
            paths,
            settings,
            store,
            accounts,
            secrets,
            proxy_password,
            current_account,
            current_instance,
            current_folder,
            nav_stack: vec![Page::Home],
            inputs,
            _subscriptions: Vec::new(),
            manifest: None,
            manifest_loading: false,
            manifest_status: None,
            version_filter: VersionKindFilter::All,
            jobs: Vec::new(),
            next_job_id: 1,
            job_panel_open: false,
            job_panel_collapsed: false,
            java_loading: false,
            login: None,
            client_id_configured: client_cfg.client_id.is_some(),
            client_id_source: client_cfg.source,
            search: SearchState::default(),
            detail: None,
            logs: LogState {
                lines: Vec::new(),
                max_lines: 2000,
                game_running: false,
                last_exit: None,
                crash: None,
                auto_scroll: true,
                wrap: false,
                always_on_top: false,
                log_path: None,
                game_pid: None,
            },
            show_log_dialog: false,
            modal: None,
            status,
            ui: UiPrefs {
                authlib,
                curse_api_key,
                ..Default::default()
            },
            content_items: Vec::new(),
            content_kind: ContentKind::Mod,
            selected_content: HashSet::new(),
            backups: Vec::new(),
            worlds: Vec::new(),
            schematics: Vec::new(),
            servers: Vec::new(),
            screenshots: Vec::new(),
            world_backups: Vec::new(),
            world_datapacks: Vec::new(),
            system_dark: false,
            applied_theme_key: None,
            pending_theme_frame: false,
            drawer_open: false,
            scroll_handles: HashMap::new(),
            poll_scheduled: false,
            pending_refreshes: 0,
            page_transition_start: None,
            page_transition_dir: 1.0,
            page_transition_frame_pending: false,
        };
        this.system_dark = theme::system_dark(cx);
        let scheme = theme::scheme_for(&this.settings.appearance, this.system_dark);
        theme::init_component_theme(scheme, this.settings.appearance.text_scale.max(0.5), cx);
        theme::apply_motion(&this.settings.appearance, cx);
        this.applied_theme_key = Some(this.theme_key());
        // Load cached manifest when present without blocking the UI thread.
        let cache = this.paths.manifest_cache();
        if cache.is_file()
            && let Ok(manifest) = VersionManifest::load_cache(&cache)
        {
            this.manifest = Some(manifest);
        }
        this.refresh_java(cx);
        this
    }

    pub fn theme_key(&self) -> (String, f32) {
        let a = &self.settings.appearance;
        (
            format!(
                "{:?}-{:?}-{:?}-{}",
                a.theme_mode, a.theme_color, a.background, self.system_dark
            ),
            a.text_scale,
        )
    }

    // ------------------------------------------------------------------
    // State helpers
    // ------------------------------------------------------------------

    pub fn page(&self) -> Page {
        self.nav_stack.last().cloned().unwrap_or(Page::Home)
    }

    pub fn scroll_handle(&mut self, slot: &'static str) -> ScrollHandle {
        self.scroll_handles.entry(slot).or_default().clone()
    }

    pub fn selected_instance(&self) -> Option<&Instance> {
        self.current_instance
            .as_ref()
            .and_then(|id| self.store.instance(id))
            .or_else(|| self.store.recent_instances().into_iter().next())
    }

    /// Java major required by the instance's merged version JSON. Returns None
    /// when the version JSON is missing or unreadable.
    pub fn required_java_major_for_instance(&self, instance: &Instance) -> Option<u32> {
        let folder = self.store.folder(&instance.folder_id)?;
        qelvo_core::launch::load_merged_version(&folder.versions_dir(), &instance.version_id)
            .ok()
            .map(|v| v.java_major())
    }

    pub fn selected_instance_mut(&mut self) -> Option<&mut Instance> {
        let id = self
            .current_instance
            .clone()
            .or_else(|| self.store.instances.first().map(|i| i.id.clone()))?;
        self.store.instance_mut(&id).ok()
    }

    pub fn selected_folder(&self) -> Option<&qelvo_core::instances::GameFolder> {
        let id = self
            .current_instance
            .as_ref()
            .and_then(|iid| self.store.instance(iid))
            .map(|i| i.folder_id.clone())
            .or_else(|| self.current_folder.clone());
        id.and_then(|id| self.store.folder(&id))
            .or_else(|| self.store.folders.first())
    }

    pub fn selected_account(&self) -> Option<&AccountRecord> {
        self.current_account
            .as_ref()
            .and_then(|id| self.accounts.iter().find(|a| &a.id == id))
            .or_else(|| self.accounts.first())
    }

    pub fn has_verified_microsoft(&self) -> bool {
        self.accounts
            .iter()
            .any(|a| a.kind == AccountKind::Microsoft)
    }

    pub fn selected_world_name(&self) -> Option<String> {
        self.ui
            .selected_world_dir
            .as_ref()
            .and_then(|d| d.file_name())
            .map(|n| n.to_string_lossy().into_owned())
    }

    pub fn instance_game_dir(&self, instance: &Instance) -> PathBuf {
        let folder = self
            .store
            .folder(&instance.folder_id)
            .or_else(|| self.store.folders.first());
        folder
            .map(|f| instance.game_dir(f))
            .unwrap_or_else(|| self.paths.default_game_dir.clone())
    }

    pub fn save_settings_silent(&mut self, cx: &mut Context<Self>) {
        if let Err(e) = self.settings.save(&self.paths.settings_file()) {
            self.set_status(format!("{} 设置：{e}", t::ERROR_PREFIX), true, cx);
        }
    }

    pub fn save_store(&mut self, cx: &mut Context<Self>) {
        if let Err(e) = self.store.save(&self.paths.data_dir.join("instances.json")) {
            self.set_status(format!("{} 实例列表：{e}", t::ERROR_PREFIX), true, cx);
        }
    }

    pub fn save_accounts(&mut self, cx: &mut Context<Self>) {
        let public: Vec<AccountRecord> = self
            .accounts
            .iter()
            .map(|a| {
                let mut copy = a.clone();
                copy.access_token.clear();
                copy.refresh_token.clear();
                copy
            })
            .collect();
        if let Err(e) = save_json(&self.paths.accounts_file(), &public) {
            self.set_status(format!("{} 账户：{e}", t::ERROR_PREFIX), true, cx);
        }
    }

    pub fn store_secret(&self, key: &str, value: &str) {
        let _ = self.secrets.save(key, value);
    }

    pub fn persist_account_tokens(&self, account: &AccountRecord) {
        if !account.access_token.is_empty() {
            self.store_secret(
                &format!("account-access-{}", account.id),
                &account.access_token,
            );
        }
        if !account.refresh_token.is_empty() {
            self.store_secret(
                &format!("account-refresh-{}", account.id),
                &account.refresh_token,
            );
        }
    }

    pub fn set_status(&mut self, text: impl Into<String>, error: bool, cx: &mut Context<Self>) {
        self.status = Some(StatusMessage {
            text: text.into(),
            error,
        });
        cx.notify();
    }

    // ------------------------------------------------------------------
    // Navigation
    // ------------------------------------------------------------------

    fn start_page_transition(&mut self, forward: bool) {
        self.page_transition_start = Some(std::time::Instant::now());
        self.page_transition_dir = if forward { 1.0 } else { -1.0 };
        self.page_transition_frame_pending = false;
    }

    pub fn navigate(&mut self, page: Page, cx: &mut Context<Self>) {
        let current = self.page();
        if current == page {
            cx.notify();
            return;
        }
        if current.same_section(&page) {
            // Switching tabs inside the page's own sidebar replaces content
            // without entering a new navigation level.
            if let Some(last) = self.nav_stack.last_mut() {
                *last = page;
            } else {
                self.nav_stack.push(page);
            }
        } else {
            self.nav_stack.push(page);
            self.start_page_transition(true);
        }
        if let Some(h) = self.scroll_handles.get(self.page().scroll_slot()) {
            let _ = h;
        }
        cx.notify();
    }

    pub fn back(&mut self, cx: &mut Context<Self>) {
        if self.nav_stack.len() > 1 {
            self.nav_stack.pop();
            self.start_page_transition(false);
        }
        cx.notify();
    }

    pub fn sidebar_activate(
        &mut self,
        action: SidebarAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match action {
            SidebarAction::Navigate(page) => {
                match page {
                    Page::Manage(tab) => {
                        self.content_kind = match tab {
                            ManageTab::GameSettings
                            | ManageTab::AutoInstall
                            | ManageTab::Worlds => self.content_kind,
                            ManageTab::Mods => qelvo_core::content::ContentKind::Mod,
                            ManageTab::ResourcePacks => {
                                qelvo_core::content::ContentKind::ResourcePack
                            }
                            ManageTab::Schematics => qelvo_core::content::ContentKind::Schematic,
                        };
                        self.refresh_instance_data(cx);
                    }
                    Page::Worlds(_) => self.refresh_world_detail(),
                    Page::Download(DownloadTab::Mod) => {
                        self.search.source = "modrinth".into();
                    }
                    _ => {}
                }
                self.ui.panel = None;
                self.navigate(page, cx);
            }
            SidebarAction::AddAuthlib => {
                self.ui.accounts_add_mode = AccountsAddMode::Authlib;
                if self.page() != Page::Accounts {
                    self.navigate(Page::Accounts, cx);
                }
            }
            SidebarAction::OpenAccountsAdd(kind) => match kind {
                "microsoft" => self.start_microsoft_login(window, cx),
                "offline" => {
                    self.ui.accounts_add_mode = AccountsAddMode::Offline;
                    if self.page() != Page::Accounts {
                        self.navigate(Page::Accounts, cx);
                    }
                }
                _ => {
                    self.ui.accounts_add_mode = AccountsAddMode::Authlib;
                    if self.page() != Page::Accounts {
                        self.navigate(Page::Accounts, cx);
                    }
                }
            },
            SidebarAction::AddFolder => {
                self.open_modal_add_folder(cx);
            }
            SidebarAction::GlobalGameSettings => {
                self.navigate(Page::Settings(SettingsTab::GlobalGame), cx);
            }
            SidebarAction::TestGame => self.test_game(cx),
            SidebarAction::UpdateModpack => {
                self.navigate(Page::Manage(ManageTab::GameSettings), cx);
                self.open_update_modpack(cx);
            }
            SidebarAction::ManageAction(action) => self.manage_action(action, window, cx),
            SidebarAction::WorldStart => self.launch_world(cx),
            SidebarAction::WorldManage => self.open_modal_world_manage(cx),
            SidebarAction::SelectFolder(id) => {
                self.current_folder = Some(id);
                cx.notify();
            }
        }
    }

    // ------------------------------------------------------------------
    // Background events and task lifecycle
    // ------------------------------------------------------------------

    pub fn any_pending(&self) -> bool {
        self.pending_refreshes > 0
            || self.manifest_loading
            || self.java_loading
            || self.ui.loader_loading
            || self.search.loading
            || self.detail.as_ref().is_some_and(|d| d.loading)
            || self.ui.modpack.installing
            || self.jobs.iter().any(|j| j.state == JobState::Running)
            || self.login.as_ref().is_some_and(|l| l.waiting)
            || self.logs.game_running
    }

    pub fn kick_poll(&mut self, cx: &mut Context<Self>) {
        if self.poll_scheduled {
            return;
        }
        self.poll_scheduled = true;
        cx.spawn(async move |weak, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(40))
                    .await;
                let Some(cont) = weak
                    .update(cx, |this, cx| {
                        this.process_events(cx);
                        this.any_pending()
                    })
                    .ok()
                else {
                    break;
                };
                if !cont {
                    break;
                }
            }
            let _ = weak.update(cx, |this, _| {
                this.poll_scheduled = false;
            });
        })
        .detach();
    }

    fn process_events(&mut self, cx: &mut Context<Self>) {
        let mut changed = false;
        while let Some(event) = self.runtime.try_recv() {
            changed = true;
            self.handle_event(event, cx);
        }
        if changed {
            cx.notify();
        }
    }

    fn handle_event(&mut self, event: Event, cx: &mut Context<Self>) {
        match event {
            Event::Manifest { result } => {
                self.manifest_loading = false;
                self.pending_refreshes = self.pending_refreshes.saturating_sub(1);
                match result {
                    Ok(manifest) => {
                        self.manifest = Some(manifest);
                        self.manifest_status = None;
                    }
                    Err(e) => {
                        self.manifest_status = Some(StatusMessage {
                            text: e,
                            error: true,
                        });
                    }
                }
            }
            Event::JobProgress { id, progress } => {
                if let Some(job) = self.jobs.iter_mut().find(|j| j.id == id) {
                    job.progress = progress;
                }
            }
            Event::InstallFinished { id, result } => {
                self.pending_refreshes = self.pending_refreshes.saturating_sub(1);
                match result {
                    Ok(message) => {
                        let marker = self
                            .jobs
                            .iter()
                            .find(|j| j.id == id)
                            .and_then(|j| j.target_instance.clone());
                        if let Some(job) = self.jobs.iter_mut().find(|j| j.id == id) {
                            job.state = JobState::Done(message.clone());
                        }
                        if let Some(version_id) = marker {
                            let folder_id = self.ensure_default_folder(cx);
                            match self.store.import_version_dir(&folder_id, &version_id) {
                                Ok(instance_id) => {
                                    self.current_instance = Some(instance_id.clone());
                                    self.current_folder = Some(folder_id);
                                    self.save_store(cx);
                                }
                                Err(e) => {
                                    self.set_status(format!("{}：{e}", t::ERROR_PREFIX), true, cx)
                                }
                            }
                        }
                        self.set_status(message, false, cx);
                        self.refresh_instances(cx);
                    }
                    Err(e) => {
                        if let Some(job) = self.jobs.iter_mut().find(|j| j.id == id) {
                            job.state = JobState::Failed(e.clone());
                        }
                        self.set_status(e, true, cx);
                        self.refresh_instances(cx);
                    }
                }
            }
            Event::JobFinished {
                id,
                ok,
                cancelled,
                message,
            } => {
                self.pending_refreshes = self.pending_refreshes.saturating_sub(1);
                if let Some(job) = self.jobs.iter_mut().find(|j| j.id == id) {
                    if ok {
                        job.state = JobState::Done(message.clone());
                    } else if cancelled {
                        job.state = JobState::Cancelled;
                    } else {
                        job.state = JobState::Failed(message.clone());
                    }
                }
                if ok {
                    self.refresh_instances(cx);
                    self.refresh_content_items();
                }
                self.set_status(message, !ok && !cancelled, cx);
            }
            Event::JavaDetected { installs } => {
                self.java_loading = false;
                self.pending_refreshes = self.pending_refreshes.saturating_sub(1);
                self.settings.java_installations = installs;
                self.save_settings_silent(cx);
            }
            Event::JavaDownloaded { id, result } => {
                self.ui.loader_loading = false;
                self.pending_refreshes = self.pending_refreshes.saturating_sub(1);
                match result {
                    Ok(java) => {
                        if let Some(job) = self.jobs.iter_mut().find(|j| j.id == id) {
                            job.state = JobState::Done("Java 下载完成".into());
                        }
                        self.settings.java_installations.push(java);
                        self.save_settings_silent(cx);
                        self.ui.java_add_status = Some("官方 Java 运行时已下载并校验".into());
                        self.set_status("官方 Java 运行时已下载并校验", false, cx);
                    }
                    Err(e) => {
                        if let Some(job) = self.jobs.iter_mut().find(|j| j.id == id) {
                            job.state = JobState::Failed(e.clone());
                        }
                        self.ui.java_add_status = Some(e.clone());
                        self.set_status(e, true, cx);
                    }
                }
            }
            Event::NbtLoaded { path, result } => {
                self.pending_refreshes = self.pending_refreshes.saturating_sub(1);
                match result {
                    Ok(tag) => {
                        self.ui.nbt_loaded = Some((path.clone(), tag));
                        self.ui.nbt_status = Some(format!("已读取 {}", path.display()));
                    }
                    Err(e) => {
                        self.ui.nbt_loaded = None;
                        self.ui.nbt_status = Some(e.clone());
                        self.set_status(e, true, cx);
                    }
                }
            }
            Event::DeviceCode { result } => {
                if let Some(login) = self.login.as_mut() {
                    match result {
                        Ok(code) => {
                            login.user_code = Some(code.user_code.clone());
                            login.verification_url = code.verification_url().to_string();
                            login.status = t::ACCOUNTS_DEVICE_WAIT.to_string();
                            login.waiting = true;
                            login.expires_at = Some(
                                std::time::Instant::now()
                                    + Duration::from_secs(code.expires_in.max(60)),
                            );
                        }
                        Err(failure) => {
                            login.failure = Some(failure);
                            login.waiting = false;
                        }
                    }
                }
            }
            Event::LoginFinished { result } => match result {
                Ok((account, refresh)) => {
                    let mut record = AccountRecord::from_core(&account);
                    record.refresh_token = refresh;
                    self.persist_account_tokens(&record);
                    self.current_account = Some(record.id.clone());
                    self.accounts.push(record);
                    self.save_accounts(cx);
                    self.login = None;
                    self.ui.accounts_add_mode = AccountsAddMode::None;
                    self.set_status(t::ACCOUNTS_SAVED, false, cx);
                }
                Err(failure) => {
                    if let Some(login) = self.login.as_mut() {
                        login.failure = Some(failure);
                        login.waiting = false;
                    }
                }
            },
            Event::Refreshed { account_id, result } => {
                self.pending_refreshes = self.pending_refreshes.saturating_sub(1);
                match result {
                    Ok(account) => {
                        if let Some(record) = self.accounts.iter_mut().find(|a| a.id == account_id)
                        {
                            record.access_token = account.access_token.clone();
                            if !account.refresh_token.is_empty() {
                                record.refresh_token = account.refresh_token.clone();
                            }
                            let snapshot = record.clone();
                            self.persist_account_tokens(&snapshot);
                            self.save_accounts(cx);
                        }
                        self.ui.refresh_result = Some(t::ACCOUNTS_REFRESH_OK.to_string());
                        self.set_status(t::ACCOUNTS_REFRESH_OK, false, cx);
                    }
                    Err(failure) => {
                        self.ui.refresh_result = Some(failure.detail.clone());
                        self.set_status(
                            format!("{}：{}", failure.title, failure.explanation),
                            true,
                            cx,
                        );
                    }
                }
            }
            Event::AuthlibLogged { result } => {
                self.pending_refreshes = self.pending_refreshes.saturating_sub(1);
                self.ui.authlib_logging = false;
                match result {
                    Ok(account) => {
                        let mut record = AccountRecord::from_core(&account);
                        record.access_token = account.access_token.clone();
                        self.persist_account_tokens(&record);
                        self.current_account = Some(record.id.clone());
                        self.accounts.push(record);
                        self.save_accounts(cx);
                        self.ui.account_error = None;
                        self.set_status(
                            "外置账户已登录并保存（令牌存入系统密钥环/内存）",
                            false,
                            cx,
                        );
                    }
                    Err(e) => {
                        self.ui.account_error = Some(e.clone());
                        self.set_status(e, true, cx);
                    }
                }
            }
            Event::ModrinthSearch { request_id, result } => {
                self.pending_refreshes = self.pending_refreshes.saturating_sub(1);
                if self.search.request_id == request_id {
                    self.search.loading = false;
                    match result {
                        Ok(response) => {
                            self.search.hits = response.hits;
                            self.search.total_hits = response.total_hits;
                        }
                        Err(e) => self.search.error = Some(e),
                    }
                }
            }
            Event::ModrinthProject { request_id, result } => {
                self.pending_refreshes = self.pending_refreshes.saturating_sub(1);
                if self
                    .detail
                    .as_ref()
                    .is_some_and(|d| d.request_id == request_id)
                    && let Some(detail) = self.detail.as_mut()
                {
                    detail.loading = false;
                    match result {
                        Ok((project, versions)) => {
                            detail.project = Some(project);
                            detail.versions = versions;
                            detail.selected_version = 0;
                        }
                        Err(e) => detail.error = Some(e),
                    }
                }
            }
            Event::CurseForgeSearch { request_id, result } => {
                self.pending_refreshes = self.pending_refreshes.saturating_sub(1);
                if self.search.request_id == request_id {
                    self.search.loading = false;
                    match result {
                        Ok(hits) => self.search.curse_hits = hits,
                        Err(e) => self.search.error = Some(e),
                    }
                }
            }
            Event::LoaderVersions { loader, result } => {
                self.ui.loader_loading = false;
                self.pending_refreshes = self.pending_refreshes.saturating_sub(1);
                if loader == self.ui.loader_kind {
                    match result {
                        Ok(versions) => {
                            self.ui.loader_versions = versions;
                            self.ui.loader_status = None;
                            self.ui.selected_loader_version =
                                self.ui.loader_versions.first().map(|v| v.version.clone());
                        }
                        Err(e) => {
                            self.ui.loader_versions.clear();
                            self.ui.loader_status = Some(e);
                        }
                    }
                }
            }
            Event::ModpackInspected { path, result } => {
                self.pending_refreshes = self.pending_refreshes.saturating_sub(1);
                if self.ui.modpack.path == path.to_string_lossy() {
                    match result {
                        Ok(info) => {
                            self.ui.modpack.status = format!(
                                "{}：{} {}（{}）",
                                info.format.label(),
                                info.name,
                                info.version,
                                info.mc_version
                            );
                            self.ui.modpack.info = Some(info);
                        }
                        Err(e) => {
                            self.ui.modpack.info = None;
                            self.ui.modpack.status = e;
                        }
                    }
                }
            }
            Event::ModpackInstalled { id, result } => {
                self.ui.modpack.installing = false;
                self.pending_refreshes = self.pending_refreshes.saturating_sub(1);
                match result {
                    Ok(report) => {
                        if let Some(job) = self.jobs.iter_mut().find(|j| j.id == id) {
                            job.state = JobState::Done(format!(
                                "{} 个文件",
                                report.downloaded + report.overrides_extracted
                            ));
                        }
                        self.set_status(
                            format!(
                                "{}：已写入 {} 个文件，跳过 {} 个",
                                t::MODPACK_IMPORTED,
                                report.downloaded + report.overrides_extracted,
                                report.skipped
                            ),
                            false,
                            cx,
                        );
                        self.refresh_instances(cx);
                    }
                    Err(e) => {
                        if let Some(job) = self.jobs.iter_mut().find(|j| j.id == id) {
                            job.state = JobState::Failed(e.clone());
                        }
                        self.set_status(e, true, cx);
                    }
                }
            }
            Event::CurseForgeFiles { request_id, result } => {
                self.pending_refreshes = self.pending_refreshes.saturating_sub(1);
                if let Some(detail) = self.detail.as_mut().filter(|d| d.request_id == request_id) {
                    detail.loading = false;
                    match result {
                        Ok(files) => {
                            detail.curse_files = files;
                            detail.selected_file = 0;
                        }
                        Err(e) => detail.error = Some(e),
                    }
                }
            }
            Event::ModpackFetched { url, result } => {
                self.pending_refreshes = self.pending_refreshes.saturating_sub(1);
                match result {
                    Ok((info, path)) => {
                        self.ui.modpack.path = path.to_string_lossy().into_owned();
                        self.ui.modpack.status = format!(
                            "{}：{} {}（{}）",
                            info.format.label(),
                            info.name,
                            info.version,
                            info.mc_version
                        );
                        self.ui.modpack.info = Some(info);
                        let _ = url;
                    }
                    Err(e) => {
                        self.ui.modpack.info = None;
                        self.ui.modpack.status = e.clone();
                        self.set_status(e, true, cx);
                    }
                }
            }
            Event::ThemeImported { result } => {
                self.pending_refreshes = self.pending_refreshes.saturating_sub(1);
                match result {
                    Ok(appearance) => {
                        self.settings.appearance = appearance;
                        self.ui.settings_appearance_loaded = false;
                        self.save_settings_silent(cx);
                        self.ui.theme_pack_status = Some(t::THEME_PACK_IMPORTED.to_string());
                        self.set_status(t::THEME_PACK_IMPORTED, false, cx);
                    }
                    Err(e) => {
                        self.ui.theme_pack_status = Some(e.clone());
                        self.set_status(e, true, cx);
                    }
                }
            }
            Event::Generic { tag, result } => {
                self.pending_refreshes = self.pending_refreshes.saturating_sub(1);
                match tag.as_str() {
                    "theme_export" => {
                        match &result {
                            Ok(msg) => self.ui.export_theme_status = Some(msg.clone()),
                            Err(e) => self.ui.export_theme_status = Some(e.clone()),
                        }
                        match result {
                            Ok(msg) => self.set_status(msg, false, cx),
                            Err(e) => self.set_status(e, true, cx),
                        }
                    }
                    "launch_script" => match result {
                        Ok(path) => {
                            self.set_status(format!("{}：{path}", t::SCRIPT_GENERATED), false, cx)
                        }
                        Err(e) => self.set_status(e, true, cx),
                    },
                    "java_add" => match result {
                        Ok(json) => {
                            match serde_json::from_str::<qelvo_core::java::JavaInstallation>(&json)
                            {
                                Ok(java) => {
                                    if self
                                        .settings
                                        .java_installations
                                        .iter()
                                        .any(|j| j.path == java.path)
                                    {
                                        self.ui.java_add_status = Some("该 Java 已在列表中".into());
                                        self.set_status("该 Java 已在列表中", false, cx);
                                    } else {
                                        self.settings.java_installations.push(java);
                                        self.save_settings_silent(cx);
                                        self.ui.java_add_status = Some("Java 已添加".into());
                                        self.set_status("Java 已添加", false, cx);
                                    }
                                }
                                Err(e) => {
                                    self.ui.java_add_status =
                                        Some(format!("解析 Java 信息失败：{e}"));
                                    self.set_status(format!("解析 Java 信息失败：{e}"), true, cx);
                                }
                            }
                        }
                        Err(e) => {
                            self.ui.java_add_status = Some(e.clone());
                            self.set_status(e, true, cx);
                        }
                    },
                    "export_logs" => match result {
                        Ok(path) => {
                            self.ui.selected_log_export = Some(path.clone());
                            self.set_status(format!("{}：{path}", t::LOG_EXPORTED), false, cx);
                        }
                        Err(e) => self.set_status(e, true, cx),
                    },
                    "export_crash" => match result {
                        Ok(path) => self.set_status(format!("崩溃信息已导出：{path}"), false, cx),
                        Err(e) => self.set_status(e, true, cx),
                    },
                    "update_assets" => match result {
                        Ok(msg) => self.set_status(msg, false, cx),
                        Err(e) => self.set_status(e, true, cx),
                    },
                    "clean_logs" => {
                        match result {
                            Ok(msg) => self.set_status(msg, false, cx),
                            Err(e) => self.set_status(e, true, cx),
                        }
                        self.refresh_instances(cx);
                    }
                    "local_installer" => {
                        match result {
                            Ok(msg) => self.set_status(msg, false, cx),
                            Err(e) => self.set_status(e, true, cx),
                        }
                        self.refresh_instances(cx);
                    }
                    "schem_folder" | "schem_move" => {
                        match result {
                            Ok(msg) => self.set_status(msg, false, cx),
                            Err(e) => self.set_status(e, true, cx),
                        }
                        self.refresh_instance_data(cx);
                    }
                    "open_path" => {
                        if let Err(e) = result {
                            self.set_status(e, true, cx);
                        }
                    }
                    _ => match result {
                        Ok(msg) => self.set_status(msg, false, cx),
                        Err(e) => self.set_status(e, true, cx),
                    },
                }
            }
            Event::GameStarted { pid } => {
                self.pending_refreshes = self.pending_refreshes.saturating_sub(1);
                self.logs.game_running = true;
                self.logs.game_pid = pid;
                self.logs.crash = None;
                self.logs.last_exit = None;
                if let Some(instance) = self.selected_instance_mut() {
                    instance.last_played = Some(qelvo_core::instances::now_millis() as i64);
                }
                self.save_store(cx);
                self.set_status(format!("游戏已启动（PID {}）", pid.unwrap_or(0)), false, cx);
            }
            Event::GameOutput { line } => {
                self.logs.lines.push(line);
                let max = self.logs.max_lines.max(100);
                if self.logs.lines.len() > max {
                    let excess = self.logs.lines.len() - max;
                    self.logs.lines.drain(0..excess);
                }
            }
            Event::LaunchFailed { message } => {
                self.pending_refreshes = self.pending_refreshes.saturating_sub(1);
                self.logs.game_running = false;
                self.set_status(message, true, cx);
            }
            Event::GameExited {
                code,
                success,
                log_path,
            } => {
                self.logs.game_running = false;
                self.logs.game_pid = None;
                self.logs.last_exit = code;
                self.logs.log_path = log_path;
                let full_log = self.logs.lines.join("\n");
                self.logs.crash = qelvo_core::crash::analyze_crash(&full_log, code);
                if success {
                    self.set_status("游戏已退出", false, cx);
                } else {
                    let msg = self
                        .logs
                        .crash
                        .as_ref()
                        .map(|c| c.cause.user_message())
                        .unwrap_or_else(|| {
                            format!("游戏非正常退出（退出码 {}）", code.unwrap_or(-1))
                        });
                    self.set_status(msg, true, cx);
                    self.show_log_dialog = true;
                }
            }
        }
    }

    // ------------------------------------------------------------------
    // Command helpers used by several pages
    // ------------------------------------------------------------------

    pub fn http(&self) -> reqwest::Client {
        crate::runtime::build_http_with_secret(
            &self.settings.download,
            self.proxy_password.as_deref(),
        )
    }

    pub fn download_options(&self) -> DownloadOptions {
        DownloadOptions::from_settings(&self.settings.download)
    }

    pub fn load_manifest(&mut self, cx: &mut Context<Self>) {
        if self.manifest_loading {
            return;
        }
        self.manifest_loading = true;
        self.manifest_status = None;
        self.pending_refreshes += 1;
        let cache = self.paths.manifest_cache();
        let installed = self.installed_version_ids();
        self.runtime.send(Command::LoadManifest {
            cache,
            installed,
            http: self.http(),
        });
        self.kick_poll(cx);
        cx.notify();
    }

    pub fn installed_version_ids(&self) -> Vec<String> {
        let mut set = HashSet::new();
        for folder in &self.store.folders {
            if let Ok(entries) = std::fs::read_dir(folder.versions_dir()) {
                for entry in entries.flatten() {
                    if entry
                        .path()
                        .join(format!("{}.json", entry.file_name().to_string_lossy()))
                        .is_file()
                    {
                        set.insert(entry.file_name().to_string_lossy().into_owned());
                    }
                }
            }
        }
        let mut v: Vec<String> = set.into_iter().collect();
        v.sort();
        v
    }

    pub fn refresh_java(&mut self, cx: &mut Context<Self>) {
        self.java_loading = true;
        self.pending_refreshes += 1;
        self.runtime.send(Command::DetectJava);
        self.kick_poll(cx);
    }

    pub fn refresh_instances(&mut self, cx: &mut Context<Self>) {
        self.store =
            InstanceStore::load(&self.paths.data_dir.join("instances.json")).unwrap_or_default();
        if self
            .current_instance
            .as_ref()
            .is_none_or(|id| self.store.instance(id).is_none())
        {
            self.current_instance = self
                .store
                .recent_instances()
                .into_iter()
                .next()
                .map(|i| i.id.clone());
        }
        self.ui.installed_versions = self.installed_version_ids();
        self.refresh_instance_data(cx);
    }

    pub fn refresh_instance_data(&mut self, cx: &mut Context<Self>) {
        let Some(instance) = self.selected_instance().cloned() else {
            self.content_items.clear();
            self.worlds.clear();
            self.schematics.clear();
            self.backups.clear();
            return;
        };
        let game_dir = self.instance_game_dir(&instance);
        let dir = match self.content_kind {
            ContentKind::Mod => game_dir.join("mods"),
            ContentKind::ResourcePack => game_dir.join("resourcepacks"),
            ContentKind::ShaderPack => game_dir.join("shaderpacks"),
            ContentKind::Datapack => game_dir.join("datapacks"),
            ContentKind::Schematic => game_dir.join("schematics"),
        };
        self.content_items =
            qelvo_core::content::list_content(&dir, self.content_kind).unwrap_or_default();
        self.worlds = qelvo_core::content::list_worlds(&game_dir.join("saves")).unwrap_or_default();
        self.schematics =
            qelvo_core::content::list_schematics(&game_dir.join("schematics")).unwrap_or_default();
        self.backups = qelvo_core::content::list_backups(&dir).unwrap_or_default();
        self.selected_content.clear();
        self.servers =
            qelvo_core::content::read_servers(&game_dir.join("servers.dat")).unwrap_or_default();
        self.screenshots = qelvo_core::content::list_screenshots(&game_dir.join("screenshots"))
            .unwrap_or_default();
        if self.ui.selected_world_dir.is_none()
            || self
                .ui
                .selected_world_dir
                .as_ref()
                .is_some_and(|p| !p.is_dir())
        {
            self.ui.selected_world_dir = self.worlds.first().map(|w| w.path.clone());
        }
        self.refresh_world_detail();
        let _ = cx;
    }

    pub fn refresh_content_items(&mut self) {
        let Some(instance) = self.selected_instance().cloned() else {
            self.content_items.clear();
            self.backups.clear();
            return;
        };
        let game_dir = self.instance_game_dir(&instance);
        let dir = match self.content_kind {
            ContentKind::Mod => game_dir.join("mods"),
            ContentKind::ResourcePack => game_dir.join("resourcepacks"),
            ContentKind::ShaderPack => game_dir.join("shaderpacks"),
            ContentKind::Datapack => game_dir.join("datapacks"),
            ContentKind::Schematic => game_dir.join("schematics"),
        };
        self.content_items =
            qelvo_core::content::list_content(&dir, self.content_kind).unwrap_or_default();
        self.backups = qelvo_core::content::list_backups(&dir).unwrap_or_default();
        self.selected_content.clear();
    }

    pub fn refresh_world_detail(&mut self) {
        let Some(dir) = self.ui.selected_world_dir.clone() else {
            self.ui.world_info = None;
            self.world_backups.clear();
            self.world_datapacks.clear();
            return;
        };
        self.ui.world_info = qelvo_core::nbt::read_world_info(&dir.join("level.dat")).ok();
        self.world_backups.clear();
        if let (Some(saves_dir), Some(game_dir)) =
            (dir.parent(), dir.parent().and_then(|p| p.parent()))
        {
            let backups_root = game_dir.join("backups").join("worlds");
            if let Some(name) = dir.file_name().and_then(|n| n.to_str())
                && let Ok(entries) = std::fs::read_dir(&backups_root)
            {
                for entry in entries.flatten() {
                    let p = entry.path();
                    let file_name = p
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    if p.is_file()
                        && file_name.starts_with(&format!("{name}-"))
                        && file_name.ends_with(".zip")
                    {
                        self.world_backups.push(p);
                    }
                }
            }
            let _ = saves_dir;
        }
        self.world_backups.sort();
        self.world_datapacks = qelvo_core::content::list_datapacks(&dir).unwrap_or_default();
    }

    pub fn next_job_id(&mut self) -> u64 {
        let id = self.next_job_id;
        self.next_job_id += 1;
        id
    }

    pub fn start_job(
        &mut self,
        title: impl Into<String>,
        cancel: CancellationToken,
        retry: Option<Box<dyn Fn(u64, CancellationToken) -> Command>>,
        target_instance: Option<String>,
        cx: &mut Context<Self>,
    ) -> u64 {
        let id = self.next_job_id();
        self.jobs.insert(
            0,
            DownloadJob {
                id,
                title: title.into(),
                progress: DownloadProgress::default(),
                state: JobState::Running,
                cancel,
                target_instance,
                retry,
            },
        );
        self.job_panel_open = true;
        self.job_panel_collapsed = false;
        self.kick_poll(cx);
        cx.notify();
        id
    }

    pub fn ensure_default_folder(&mut self, cx: &mut Context<Self>) -> String {
        let root = self.paths.default_game_dir.clone();
        if let Some(existing) = self.store.folders.iter().find(|f| f.root == root) {
            return existing.id.clone();
        }
        let name = t::INSTANCES_DEFAULT_FOLDER;
        match self
            .store
            .add_folder(name, root, qelvo_core::instances::IsolationMode::None)
        {
            Ok(folder) => {
                let id = folder.id.clone();
                self.save_store(cx);
                id
            }
            Err(_) => self
                .store
                .folders
                .first()
                .map(|f| f.id.clone())
                .unwrap_or_default(),
        }
    }

    pub fn open_modal_add_folder(&mut self, cx: &mut Context<Self>) {
        self.modal = Some(Modal::AddFolder);
        self.navigate(Page::Instances, cx);
        cx.notify();
    }

    pub fn open_update_modpack(&mut self, cx: &mut Context<Self>) {
        if let Some(instance) = self.selected_instance() {
            let id = instance.id.clone();
            self.modal = Some(Modal::UpdateModpack { instance_id: id });
        } else {
            self.set_status(t::HOME_NO_INSTANCE, true, cx);
        }
    }

    pub fn open_modal_world_manage(&mut self, cx: &mut Context<Self>) {
        if let Some(dir) = self.ui.selected_world_dir.clone() {
            self.modal = Some(Modal::NewWorldBackup { world_dir: dir });
        } else {
            self.set_status(t::WORLD_EMPTY, true, cx);
        }
    }
}

impl Render for AppView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_theme(window, cx);
        let mut page_offset = 0.0f32;
        let mut page_opacity = 1.0f32;
        if let Some(start) = self.page_transition_start {
            if cx.reduce_motion() {
                self.page_transition_start = None;
            } else {
                let curve = gpui_kit_material::motion::curve(
                    gpui_kit_material::motion::MotionToken::DefaultSpatial,
                );
                let duration = curve.duration().as_secs_f32().max(0.001);
                let elapsed = start.elapsed().as_secs_f32();
                let t = (elapsed / duration).clamp(0.0, 1.0);
                let eased = curve.ease()(t);
                if t >= 1.0 {
                    self.page_transition_start = None;
                } else {
                    page_offset = self.page_transition_dir * (1.0 - eased) * 24.0;
                    page_opacity = 0.55 + 0.45 * eased;
                    if !self.page_transition_frame_pending {
                        self.page_transition_frame_pending = true;
                        let view = cx.weak_entity();
                        window.on_next_frame(move |_window, cx| {
                            let _ = view.update(cx, |this, cx| {
                                this.page_transition_frame_pending = false;
                                cx.notify();
                            });
                        });
                    }
                }
            }
        }
        let page = self.page();
        let sidebar = self.sidebar_model(cx);
        let width = f32::from(window.viewport_size().width);
        let rem_px = f32::from(window.rem_size());
        let design_width = width * (16.0 / rem_px.max(1.0));
        let layout = if design_width >= WIDE_BREAKPOINT {
            LayoutMode::Full
        } else if design_width >= RAIL_BREAKPOINT {
            LayoutMode::Rail
        } else {
            LayoutMode::Drawer
        };
        if layout != LayoutMode::Drawer {
            self.drawer_open = false;
        }
        let content = match page {
            Page::Home => self.render_home(window, cx),
            Page::Accounts => self.render_accounts(window, cx),
            Page::Instances => self.render_instances(window, cx),
            Page::Manage(tab) => self.render_manage(tab, window, cx),
            Page::Worlds(tab) => self.render_worlds(tab, window, cx),
            Page::Download(tab) => self.render_download(tab, window, cx),
            Page::ProjectDetail => self.render_project_detail(window, cx),
            Page::Settings(tab) => self.render_settings(tab, window, cx),
            Page::Multiplayer => self.render_multiplayer(window, cx),
        };
        let title = page.title(self);
        let back_available = self.nav_stack.len() > 1;
        let font = self
            .settings
            .appearance
            .font_family
            .clone()
            .unwrap_or_else(|| "Noto Sans CJK SC".to_string());
        let insets = window.insets().effective();

        let mut root = div()
            .id("qelvo-root")
            .relative()
            .size_full()
            .overflow_hidden()
            .flex()
            .flex_col()
            .bg(color(ColorRole::SURFACE))
            .text_color(color(ColorRole::ON_SURFACE))
            .font_family(font)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _window, cx| {
                if event.keystroke.key == "escape" && this.modal.is_none() && this.login.is_none() {
                    if this.drawer_open {
                        this.drawer_open = false;
                        cx.notify();
                    } else if this.nav_stack.len() > 1 {
                        this.back(cx);
                    }
                }
            }))
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Back),
                cx.listener(|this, _, _, cx| {
                    if this.nav_stack.len() > 1 && this.modal.is_none() {
                        this.back(cx);
                    }
                }),
            );

        // Title bar: custom Material title bar with back action + page title.
        let mut title_bar = TitleBar::new("title-bar", TITLE_BAR_HEIGHT, caption_labels());
        let mut title_children: Vec<AnyElement> = Vec::new();
        if layout == LayoutMode::Drawer {
            title_children.push(
                IconButton::new("title-menu", symbol("menu"), "打开导航")
                    .variant(IconButtonVariant::Standard)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.drawer_open = !this.drawer_open;
                        cx.notify();
                    }))
                    .into_any_element(),
            );
        }
        if back_available {
            title_children.push(
                IconButton::new("title-back", symbol("arrow_back"), t::BACK)
                    .variant(IconButtonVariant::Standard)
                    .on_click(cx.listener(|this, _, _, cx| this.back(cx)))
                    .into_any_element(),
            );
        }
        title_children.push(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(rem(16.))
                .font_weight(FontWeight::MEDIUM)
                .child(title)
                .into_any_element(),
        );
        title_children.push(
            IconButton::new("title-jobs", symbol("download"), t::TITLE_DOWNLOADS)
                .variant(IconButtonVariant::Standard)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.job_panel_open = !this.job_panel_open;
                    cx.notify();
                }))
                .into_any_element(),
        );
        title_children.push(
            IconButton::new("title-log", symbol("terminal"), t::TITLE_LOG)
                .variant(IconButtonVariant::Standard)
                .on_click(cx.listener(|this, _, window, cx| {
                    this.show_log_dialog = true;
                    window.refresh();
                    cx.notify();
                }))
                .into_any_element(),
        );
        title_bar = title_bar.children(title_children);
        root = root.child(
            div()
                .w_full()
                .flex_shrink_0()
                .pt(insets.top)
                .pl(insets.left)
                .pr(insets.right)
                .bg(color(ColorRole::SURFACE_CONTAINER_LOW))
                .border_b_1()
                .border_color(color(ColorRole::OUTLINE_VARIANT))
                .child(
                    title_bar
                        .bg(color(ColorRole::SURFACE_CONTAINER_LOW))
                        .gap(px(4.))
                        .px(px(4.)),
                ),
        );

        let sidebar_element = match layout {
            LayoutMode::Full => self.render_full_sidebar(&sidebar, cx),
            LayoutMode::Rail => self.render_rail(&sidebar, cx),
            LayoutMode::Drawer => div().into_any_element(),
        };
        let body = div()
            .relative()
            .left(px(page_offset))
            .opacity(page_opacity)
            .flex()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .child(sidebar_element)
            .child(
                div()
                    .id("qelvo-content")
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .relative()
                    .child(content),
            );
        root = root.child(body);

        if layout == LayoutMode::Drawer {
            let open = self.drawer_open;
            let drawer = self.render_drawer(&sidebar, cx);
            root = root.child(
                div()
                    .absolute()
                    .inset_0()
                    .when(open, |d| {
                        d.child(
                            div()
                                .id("drawer-scrim")
                                .absolute()
                                .inset_0()
                                .bg(color(ColorRole::SCRIM).opacity(0.32))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.drawer_open = false;
                                    cx.notify();
                                })),
                        )
                    })
                    .child(drawer),
            );
        }

        root = self.render_overlays(root, window, cx);
        root
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LayoutMode {
    Full,
    Rail,
    Drawer,
}
