//! Root application view: state, background event handling, navigation and the
//! shared shell (title bar + per-page sidebar + content area).

use crate::components::{ItemRow, leading_icon, segmented_group};
use crate::forms::TextInputs;
use crate::nav::*;
use crate::runtime::{Command, Event, Runtime};
use crate::state::*;
use crate::t;
use crate::theme;
use gpui_kit::gpui::prelude::*;
use gpui_kit::gpui::*;
use gpui_kit_material::icons::{Icon, Symbol};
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

pub const TITLE_BAR_HEIGHT: Pixels = px(crate::theme::TOP_BAR_HEIGHT);
pub const RAIL_BREAKPOINT: f32 = 600.;

/// Compare two Java executable paths after resolving symlinks when possible.
pub fn same_java_path(a: &std::path::Path, b: &std::path::Path) -> bool {
    let a = a.canonicalize().unwrap_or_else(|_| a.to_path_buf());
    let b = b.canonicalize().unwrap_or_else(|_| b.to_path_buf());
    a == b
}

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
    DisableJava { path: PathBuf },
    UninstallJava { path: PathBuf },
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
    JavaAdd,
    JavaDownload,
    JavaDisabled,
    ColorPicker {
        h: f32,
        s: f32,
        v: f32,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ColorPickerDrag {
    Sv,
    Hue,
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
    pub java_download_selected: Vec<u32>,
    pub java_download_jobs: Vec<u64>,
    pub refresh_result: Option<String>,
    pub detail_section: usize,
    pub selected_log_export: Option<String>,
    pub shader_items: Vec<ContentItem>,
    pub settings_preset_loaded: Option<String>,
    pub settings_instance_loaded: Option<String>,
    pub settings_appearance_loaded: bool,
    pub settings_open: Option<String>,
    pub authlib_selected_server: Option<String>,
    pub authlib_logging: bool,
    pub color_picker_drag: Option<ColorPickerDrag>,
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
            java_download_selected: Vec::new(),
            java_download_jobs: Vec::new(),
            refresh_result: None,
            detail_section: 0,
            selected_log_export: None,
            shader_items: Vec::new(),
            settings_preset_loaded: None,
            settings_instance_loaded: None,
            settings_appearance_loaded: false,
            settings_open: None,
            authlib_selected_server: None,
            authlib_logging: false,
            color_picker_drag: None,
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
    pub fn label(self) -> String {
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
    pub log_window: Option<AnyWindowHandle>,
    pub log_window_opening: bool,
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
    pub scroll_handles: HashMap<&'static str, ScrollHandle>,
    pub poll_scheduled: bool,
    pub pending_refreshes: usize,
    pub page_transition_start: Option<std::time::Instant>,
    pub page_transition_dir: f32,
    pub page_transition_frame_pending: bool,
}

pub fn symbol(name: &'static str) -> Symbol {
    Symbol::named(name).unwrap_or_else(|| Symbol::named("info").expect("info symbol exists"))
}

thread_local! {
    static SKIN_HEAD_CACHE: std::cell::RefCell<std::collections::HashMap<std::path::PathBuf, Option<std::sync::Arc<gpui_kit::gpui::RenderImage>>>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

/// Front face of a Minecraft skin texture (uv 8,8 8x8) as a renderable
/// image, cached per path. None for unreadable/non-skin files.
pub fn skin_head_image(
    path: &std::path::Path,
) -> Option<std::sync::Arc<gpui_kit::gpui::RenderImage>> {
    SKIN_HEAD_CACHE.with(|cache| {
        if let Some(hit) = cache.borrow().get(path) {
            return hit.clone();
        }
        let rendered = (|| {
            let img = image::open(path).ok()?;
            if img.width() < 16 || img.height() < 16 {
                return None;
            }
            let mut head = img.crop_imm(8, 8, 8, 8).to_rgba8();
            // gpui's RenderImage stores pixels in BGRA order.
            for pixel in head.as_chunks_mut::<4>().0 {
                pixel.swap(0, 2);
            }
            let frame = image::Frame::new(head);
            Some(std::sync::Arc::new(gpui_kit::gpui::RenderImage::new(vec![
                frame,
            ])))
        })();
        cache
            .borrow_mut()
            .insert(path.to_path_buf(), rendered.clone());
        rendered
    })
}

thread_local! {
    static BUNDLED_BACKGROUND: std::cell::OnceCell<Option<std::sync::Arc<gpui_kit::gpui::RenderImage>>> =
        const { std::cell::OnceCell::new() };
}

/// The launcher's default window backdrop: HMCL's built-in `2021-08-26`
/// wallpaper (`assets/img/wallpapers/2021-08-26.jpg`, the upstream fallback),
/// decoded once per UI thread. Missing/corrupt assets simply fall back to
/// the tonal surface colour.
pub fn bundled_background_image() -> Option<std::sync::Arc<gpui_kit::gpui::RenderImage>> {
    BUNDLED_BACKGROUND.with(|cell| {
        cell.get_or_init(|| {
            let bytes = include_bytes!("../assets/backgrounds/hmcl-2021-08-26.jpg");
            let mut rgba = image::load_from_memory(bytes).ok()?.to_rgba8();
            // gpui's RenderImage stores pixels in BGRA order.
            for pixel in rgba.as_chunks_mut::<4>().0 {
                pixel.swap(0, 2);
            }
            let frame = image::Frame::new(rgba);
            Some(std::sync::Arc::new(gpui_kit::gpui::RenderImage::new(vec![
                frame,
            ])))
        })
        .clone()
    })
}

/// Material icon for navigation: filled (FILL=1) when selected.
pub fn collapsed_icon(name: &'static str, selected: bool) -> Icon {
    if selected {
        symbol(name)
            .icon()
            .filled(true)
            .style(gpui_kit_material::icons::Style::Rounded)
            .into()
    } else {
        symbol(name).into()
    }
}

impl AppView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let paths = AppPaths::detect();
        let _ = paths.ensure();
        let mut settings = LauncherSettings::load(&paths.settings_file()).unwrap_or_default();
        settings.download.proxy.host_port_from_url();
        crate::i18n::set_language(&settings.language);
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
            source: t!("app.not_configured"),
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
            "settings_proxy_host",
            settings.download.proxy.host.clone(),
            window,
            cx,
        );
        inputs.set(
            "settings_proxy_port",
            settings.download.proxy.port.to_string(),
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
        let initial_search_source = match settings.default_addon_source {
            qelvo_core::settings::AddonSource::CurseForge => "curseforge",
            qelvo_core::settings::AddonSource::Modrinth => "modrinth",
        };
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
            nav_stack: vec![if std::env::var_os("QELVO_UI_GALLERY").is_some() {
                Page::Gallery
            } else {
                Page::Home
            }],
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
            search: SearchState {
                source: initial_search_source.into(),
                ..Default::default()
            },
            detail: None,
            logs: LogState {
                lines: Vec::new(),
                max_lines: 2000,
                game_running: false,
                last_exit: None,
                crash: None,
                auto_scroll: true,
                wrap: false,
                log_path: None,
                game_pid: None,
            },
            log_window: None,
            log_window_opening: false,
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
                "{:?}-{:?}-{:?}-{:?}-{}",
                a.theme_mode, a.theme_color, a.theme_color_style, a.background, self.system_dark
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
            self.set_status(
                t!("app.settings", arg0 = (t!("common.error_prefix")), e = (e)),
                true,
                cx,
            );
        }
    }

    pub fn save_store(&mut self, cx: &mut Context<Self>) {
        if let Err(e) = self.store.save(&self.paths.data_dir.join("instances.json")) {
            self.set_status(
                t!("app.instances", arg0 = (t!("common.error_prefix")), e = (e)),
                true,
                cx,
            );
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
            self.set_status(
                t!("app.accounts", arg0 = (t!("common.error_prefix")), e = (e)),
                true,
                cx,
            );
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
        // The global preset editor and the per-instance override editor share
        // the same game-setting text inputs; reload them from the destination
        // model whenever navigation changes which one is shown.
        self.ui.settings_preset_loaded = None;
        self.ui.settings_instance_loaded = None;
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
        self.ui.settings_preset_loaded = None;
        self.ui.settings_instance_loaded = None;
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
                if matches!(page, Page::Accounts)
                    && self.ui.accounts_add_mode == AccountsAddMode::None
                {
                    self.ui.accounts_add_mode = AccountsAddMode::Microsoft;
                }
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
                                Err(e) => self.set_status(
                                    t!("common.error_detail", error = (e)),
                                    true,
                                    cx,
                                ),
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
                let existing = std::mem::take(&mut self.settings.java_installations);
                self.settings.java_installations =
                    qelvo_core::java::merge_java_installations(existing, installs);
                self.save_settings_silent(cx);
            }
            Event::JavaDownloaded { id, result } => {
                self.ui.java_download_jobs.retain(|job_id| *job_id != id);
                if self.ui.java_download_jobs.is_empty() {
                    self.ui.loader_loading = false;
                }
                self.pending_refreshes = self.pending_refreshes.saturating_sub(1);
                match result {
                    Ok(java) => {
                        if let Some(job) = self.jobs.iter_mut().find(|j| j.id == id) {
                            job.state = JobState::Done(t!("app.java_download_complete"));
                        }
                        if let Some(pos) = self
                            .settings
                            .java_installations
                            .iter()
                            .position(|j| same_java_path(&j.path, &java.path))
                        {
                            self.settings.java_installations[pos] = java;
                        } else {
                            self.settings.java_installations.push(java);
                        }
                        self.save_settings_silent(cx);
                        self.ui.java_add_status =
                            Some(t!("app.the_official_java_runtime_has_been"));
                        self.set_status(t!("app.the_official_java_runtime_has_been"), false, cx);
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
                        self.ui.nbt_status = Some(t!("app.loaded", arg0 = (path.display())));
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
                            login.status = t!("accounts.device_wait").to_string();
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
                    self.set_status(t!("accounts.saved"), false, cx);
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
                        self.ui.refresh_result = Some(t!("accounts.refresh_ok").to_string());
                        self.set_status(t!("accounts.refresh_ok"), false, cx);
                    }
                    Err(failure) => {
                        self.ui.refresh_result = Some(failure.detail.clone());
                        self.set_status(
                            t!(
                                "common.label_value",
                                label = (failure.title),
                                value = (failure.explanation)
                            ),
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
                        self.set_status(t!("app.external_account_signed_in_and_saved"), false, cx);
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
                            self.ui.modpack.status = t!(
                                "common.modpack_summary",
                                format = (info.format.label()),
                                name = (info.name),
                                version = (info.version),
                                mc = (info.mc_version)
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
                            job.state = JobState::Done(t!(
                                "app.files",
                                arg0 = (report.downloaded + report.overrides_extracted)
                            ));
                        }
                        self.set_status(
                            t!(
                                "app.wrote_files_skipped",
                                arg0 = (t!("status.modpack_imported")),
                                arg1 = (report.downloaded + report.overrides_extracted),
                                arg2 = (report.skipped)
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
                        self.ui.modpack.status = t!(
                            "common.modpack_summary",
                            format = (info.format.label()),
                            name = (info.name),
                            version = (info.version),
                            mc = (info.mc_version)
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
                        self.ui.theme_pack_status =
                            Some(t!("status.theme_pack_imported").to_string());
                        self.set_status(t!("status.theme_pack_imported"), false, cx);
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
                        Ok(path) => self.set_status(
                            t!(
                                "common.label_value",
                                label = (t!("status.script_generated")),
                                value = (path)
                            ),
                            false,
                            cx,
                        ),
                        Err(e) => self.set_status(e, true, cx),
                    },
                    "java_add" => match result {
                        Ok(json) => {
                            match serde_json::from_str::<qelvo_core::java::JavaInstallation>(&json)
                            {
                                Ok(java) => {
                                    if let Some(pos) = self
                                        .settings
                                        .java_installations
                                        .iter()
                                        .position(|j| same_java_path(&j.path, &java.path))
                                    {
                                        if self.settings.java_installations[pos].disabled {
                                            self.settings.java_installations[pos] = java;
                                            self.save_settings_silent(cx);
                                            self.ui.java_add_status = Some(t!("app.java_added"));
                                            self.set_status(t!("app.java_added"), false, cx);
                                        } else {
                                            let existing =
                                                &mut self.settings.java_installations[pos];
                                            existing.version_string = java.version_string;
                                            existing.major_version = java.major_version;
                                            existing.vendor = java.vendor;
                                            existing.arch = java.arch;
                                            existing.is_jdk = java.is_jdk;
                                            self.save_settings_silent(cx);
                                            self.ui.java_add_status =
                                                Some(t!("app.that_java_is_already_in_the"));
                                            self.set_status(
                                                t!("app.that_java_is_already_in_the"),
                                                false,
                                                cx,
                                            );
                                        }
                                    } else {
                                        self.settings.java_installations.push(java);
                                        self.save_settings_silent(cx);
                                        self.ui.java_add_status = Some(t!("app.java_added"));
                                        self.set_status(t!("app.java_added"), false, cx);
                                    }
                                }
                                Err(e) => {
                                    self.ui.java_add_status =
                                        Some(t!("app.failed_to_parse_java_info", e = (e)));
                                    self.set_status(
                                        t!("app.failed_to_parse_java_info", e = (e)),
                                        true,
                                        cx,
                                    );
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
                            self.set_status(
                                t!(
                                    "common.label_value",
                                    label = (t!("status.log_exported")),
                                    value = (path)
                                ),
                                false,
                                cx,
                            );
                        }
                        Err(e) => self.set_status(e, true, cx),
                    },
                    "export_crash" => match result {
                        Ok(path) => {
                            self.set_status(t!("app.crash_info_exported", path = (path)), false, cx)
                        }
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
                    "clean_cache" => match result {
                        Ok(msg) => self.set_status(msg, false, cx),
                        Err(e) => self.set_status(e, true, cx),
                    },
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
                self.set_status(
                    t!("app.game_launched_pid", arg0 = (pid.unwrap_or(0))),
                    false,
                    cx,
                );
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
                    self.set_status(t!("app.game_exited"), false, cx);
                } else {
                    let msg = self
                        .logs
                        .crash
                        .as_ref()
                        .map(|c| c.cause.user_message())
                        .unwrap_or_else(|| {
                            t!(
                                "app.game_exited_unexpectedly_exit_code",
                                arg0 = (code.unwrap_or(-1))
                            )
                        });
                    self.set_status(msg, true, cx);
                    self.open_log_window(cx);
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
        let mut download = self.settings.download.clone();
        if self.settings.auto_download_threads {
            download.concurrency = qelvo_core::download::DEFAULT_CONCURRENCY;
        }
        DownloadOptions::from_settings(&download)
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
        let manifest_url = self.resolved_version_manifest_url();
        self.runtime.send(Command::LoadManifest {
            cache,
            installed,
            http: self.http(),
            manifest_url,
        });
        self.kick_poll(cx);
        cx.notify();
    }

    fn resolved_version_manifest_url(&self) -> String {
        use qelvo_core::settings::DownloadSource;
        if self.settings.version_list_source == DownloadSource::Mirror {
            let mirror = self.settings.download.mirror_base_url.trim();
            if !mirror.is_empty()
                && let Ok(url) = qelvo_core::download::rewrite_for_mirror(
                    qelvo_core::manifest::VERSION_MANIFEST_URL,
                    mirror,
                )
            {
                return url;
            }
        }
        qelvo_core::manifest::VERSION_MANIFEST_URL.to_string()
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
        let name = t!("instances.default_folder");
        match self
            .store
            .add_folder(&name, root, qelvo_core::instances::IsolationMode::None)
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
            self.set_status(t!("home.no_instance"), true, cx);
        }
    }

    pub fn open_modal_world_manage(&mut self, cx: &mut Context<Self>) {
        if let Some(dir) = self.ui.selected_world_dir.clone() {
            self.modal = Some(Modal::NewWorldBackup { world_dir: dir });
        } else {
            self.set_status(t!("worlds.empty"), true, cx);
        }
    }

    // ---- New layered layout helpers ----

    /// Custom title bar with three window controls (min/max/close) on the
    /// semi-transparent background layer. No border, no native title bar.
    fn render_title_bar(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
        insets: gpui_kit::gpui::Edges<gpui_kit::gpui::Pixels>,
        title: String,
        is_home: bool,
    ) -> AnyElement {
        let back_available = self.nav_stack.len() > 1;
        let _ = is_home;

        let mut children: Vec<AnyElement> = Vec::new();

        // Far left: back button is always visible, enabled only when there is
        // a previous page in the navigation stack.
        children.push(
            IconButton::new("title-back", symbol("arrow_back"), t!("common.back"))
                .variant(IconButtonVariant::Standard)
                .disabled(!back_available)
                .on_click(cx.listener(|this, _, _, cx| {
                    if this.nav_stack.len() > 1 {
                        this.back(cx);
                    }
                }))
                .into_any_element(),
        );

        // The title bar always shows the app name; the current page is
        // named inside the content panel instead.
        children.push(
            div()
                .id("titlebar-drag")
                .flex_1()
                .min_w_0()
                .truncate()
                .on_mouse_down(MouseButton::Left, |_, window, _| {
                    window.start_window_move();
                })
                .text_size(rem(crate::theme::TITLE_MEDIUM.size))
                .line_height(rem(crate::theme::TITLE_MEDIUM.line_height))
                .font_weight(FontWeight::MEDIUM)
                .child(t!("app.name"))
                .into_any_element(),
        );
        let _ = &title;

        // Trailing: settings entry, jobs, log, and window controls
        children.push(
            IconButton::new("title-settings", symbol("settings"), t!("home.settings"))
                .variant(IconButtonVariant::Standard)
                .button_size(ButtonSize::ExtraSmall)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.navigate(Page::Settings(SettingsTab::General), cx);
                    cx.notify();
                }))
                .into_any_element(),
        );
        children.push(
            IconButton::new("title-jobs", symbol("download"), t!("titlebar.downloads"))
                .variant(IconButtonVariant::Standard)
                .button_size(ButtonSize::ExtraSmall)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.job_panel_open = !this.job_panel_open;
                    cx.notify();
                }))
                .into_any_element(),
        );
        children.push(
            IconButton::new("title-log", symbol("terminal"), t!("titlebar.log"))
                .variant(IconButtonVariant::Standard)
                .button_size(ButtonSize::ExtraSmall)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.open_log_window(cx);
                }))
                .into_any_element(),
        );

        // Window controls (minimize, maximize, close) - custom drawn
        children.push(self.render_window_controls(window, cx).into_any_element());

        div()
            .id("qelvo-titlebar")
            .w_full()
            .flex_shrink_0()
            .pt(insets.top)
            .pl(insets.left)
            .pr(insets.right)
            .h(px(40.))
            .flex()
            .items_center()
            .gap(px(4.))
            .px(px(16.))
            .children(children)
            .into_any_element()
    }

    /// Custom window control buttons (minimize, maximize, close).
    fn render_window_controls(&self, _window: &mut Window, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .items_center()
            .gap(px(4.))
            .child(
                IconButton::new("win-min", symbol("minimize"), t!("common.minimize"))
                    .variant(IconButtonVariant::Standard)
                    .button_size(ButtonSize::ExtraSmall)
                    .on_click(cx.listener(move |_, _, window, _| {
                        window.minimize_window();
                    })),
            )
            .child(
                IconButton::new("win-max", symbol("fullscreen"), t!("app.maximize_restore"))
                    .variant(IconButtonVariant::Standard)
                    .button_size(ButtonSize::ExtraSmall)
                    .on_click(cx.listener(move |_, _, window, _| {
                        window.toggle_fullscreen();
                    })),
            )
            .child(
                IconButton::new("win-close", symbol("close"), t!("common.close"))
                    .variant(IconButtonVariant::Standard)
                    .button_size(ButtonSize::ExtraSmall)
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.quit();
                    })),
            )
    }

    /// Home page with left collapsed navigation bar.
    fn render_home_with_nav(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let content = self.render_home(window, cx);

        div()
            .flex()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .gap(px(crate::theme::PANEL_GAP))
            .child(
                // Left collapsed nav panel (floating, rounded)
                div()
                    .w(rem(crate::theme::RAIL_WIDTH))
                    .flex_shrink_0()
                    .h_full()
                    .min_h_0()
                    .rounded(px(crate::theme::PANEL_RADIUS))
                    .overflow_hidden()
                    .shadow_md()
                    .bg(color(ColorRole::SURFACE_CONTAINER_LOW)
                        .opacity(crate::theme::PANEL_OPACITY))
                    .child(self.render_collapsed_nav(cx)),
            )
            .child(
                // Main content panel (floating, rounded, more translucent)
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .rounded(px(crate::theme::PANEL_RADIUS))
                    .overflow_hidden()
                    .shadow_md()
                    .bg(color(ColorRole::SURFACE).opacity(crate::theme::PANEL_OPACITY))
                    .child(content),
            )
            .into_any_element()
    }

    /// Non-home pages: ONE floating panel split into two columns.
    /// Left (narrow): page title (small) + segmented card-group navigation.
    /// Right: the page content. Narrow windows stack the group on top.
    fn render_page_with_list_nav(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        page: Page,
        _title: String,
        width: f32,
    ) -> AnyElement {
        let content = match page {
            Page::Accounts => self.render_accounts(window, cx),
            Page::Instances => self.render_instances(window, cx),
            Page::Manage(tab) => self.render_manage(tab, window, cx),
            Page::Worlds(tab) => self.render_worlds(tab, window, cx),
            Page::Download(tab) => self.render_download(tab, window, cx),
            Page::ProjectDetail => self.render_project_detail(window, cx),
            Page::Settings(tab) => self.render_settings(tab, window, cx),
            Page::Multiplayer => self.render_multiplayer(window, cx),
            Page::Gallery => self.render_gallery(window, cx),
            Page::Home => unreachable!(),
        };

        let panel = |inner: AnyElement| {
            div()
                .flex()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .rounded(px(crate::theme::PANEL_RADIUS))
                .overflow_hidden()
                .shadow_md()
                .bg(color(ColorRole::SURFACE).opacity(crate::theme::PANEL_OPACITY))
                .child(inner)
                .into_any_element()
        };

        if width >= RAIL_BREAKPOINT {
            // Both columns are centered as one group inside the panel
            // when the window is wider than the group.
            panel(
                div()
                    .flex()
                    .justify_center()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .max_w(px(1120.))
                            .child(self.render_page_nav_column(page, cx))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .flex_1()
                                    .min_w_0()
                                    .min_h_0()
                                    .child(content),
                            ),
                    )
                    .into_any_element(),
            )
        } else {
            panel(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .child(self.render_page_nav_top(page, cx))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .child(content),
                    )
                    .into_any_element(),
            )
        }
    }

    /// Left column: small page title on top, segmented card-group below.
    fn render_page_nav_column(&self, current_page: Page, cx: &mut Context<Self>) -> AnyElement {
        div()
            .id("qelvo-page-nav-column")
            .w(px(240.))
            .flex_shrink_0()
            .h_full()
            .min_h_0()
            .flex()
            .flex_col()
            .px(rem(crate::theme::SP12))
            .pt(rem(crate::theme::SP24))
            .child(
                div()
                    .px(rem(crate::theme::SP12))
                    .pb(rem(crate::theme::SP12))
                    .text_size(rem(crate::theme::HEADLINE_SMALL.size))
                    .line_height(rem(crate::theme::HEADLINE_SMALL.line_height))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(color(ColorRole::ON_SURFACE))
                    .child(self.page_title_short(current_page.clone()).to_string()),
            )
            .child(self.render_segmented_nav_group(current_page, cx))
            .into_any_element()
    }

    /// Narrow form: small title + horizontal segmented pills on top.
    fn render_page_nav_top(&self, current_page: Page, cx: &mut Context<Self>) -> AnyElement {
        let is_accounts = matches!(current_page, Page::Accounts);
        let items = self.page_nav_items(current_page.clone());
        let mut row = div()
            .id("qelvo-page-nav-row")
            .flex()
            .items_center()
            .gap(rem(crate::theme::SP8))
            .overflow_x_scroll()
            .px(rem(crate::theme::SP16))
            .pb(rem(crate::theme::SP16));
        for (key, label, icon, selected, page) in items {
            let action = SidebarAction::Navigate(page);
            let account_mode = is_accounts.then(|| account_mode_for_key(&key));
            row =
                row.child(
                    div()
                        .id(ElementId::Name(format!("page-nav-pill-{key}").into()))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .gap(rem(crate::theme::SP8))
                        .h(px(40.))
                        .px(rem(crate::theme::SP16))
                        .rounded_full()
                        .bg(color(if selected {
                            ColorRole::SECONDARY_CONTAINER
                        } else {
                            ColorRole::SURFACE_CONTAINER_LOW
                        }))
                        .cursor_pointer()
                        .hover(|d| d.bg(color(ColorRole::ON_SURFACE).opacity(0.08)))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            if let Some(mode) = account_mode {
                                this.ui.accounts_add_mode = mode;
                            }
                            this.sidebar_activate(action.clone(), window, cx);
                            cx.notify();
                        }))
                        .child(collapsed_icon(icon, selected).size(px(20.)).color(color(
                            if selected {
                                ColorRole::ON_SECONDARY_CONTAINER
                            } else {
                                ColorRole::ON_SURFACE_VARIANT
                            },
                        )))
                        .child(
                            div()
                                .text_size(rem(crate::theme::LABEL_LARGE.size))
                                .line_height(rem(crate::theme::LABEL_LARGE.line_height))
                                .font_weight(if selected {
                                    FontWeight::MEDIUM
                                } else {
                                    FontWeight::NORMAL
                                })
                                .text_color(color(if selected {
                                    ColorRole::ON_SECONDARY_CONTAINER
                                } else {
                                    ColorRole::ON_SURFACE
                                }))
                                .child(label),
                        ),
                );
        }

        div()
            .flex_shrink_0()
            .child(
                div()
                    .px(rem(crate::theme::SP24))
                    .pt(rem(crate::theme::SP16))
                    .pb(rem(crate::theme::SP8))
                    .text_size(rem(crate::theme::HEADLINE_SMALL.size))
                    .line_height(rem(crate::theme::HEADLINE_SMALL.line_height))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(color(ColorRole::ON_SURFACE))
                    .child(self.page_title_short(current_page).to_string()),
            )
            .child(row)
            .into_any_element()
    }

    /// Segmented card group navigation (Material You expressive list):
    /// library segmented tiles, no hand-drawn dividers.
    fn render_segmented_nav_group(&self, current_page: Page, cx: &mut Context<Self>) -> AnyElement {
        let is_accounts = matches!(current_page, Page::Accounts);
        let items = self.page_nav_items(current_page);
        let mut tiles = Vec::new();
        for (key, label, icon, selected, page) in items {
            let action = SidebarAction::Navigate(page);
            let account_mode = is_accounts.then(|| account_mode_for_key(&key));
            tiles.push(
                ItemRow::new(ElementId::Name(format!("page-nav-{key}").into()), label)
                    .leading(leading_icon(icon, selected))
                    .selected(selected)
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        if let Some(mode) = account_mode {
                            this.ui.accounts_add_mode = mode;
                        }
                        this.sidebar_activate(action.clone(), window, cx);
                        cx.notify();
                    }))
                    .into_tile(),
            );
        }
        segmented_group(tiles).into_any_element()
    }

    /// Collapsed left navigation for the home page: a Material 3 Navigation
    /// Rail (80px wide) with icon + label destinations and a circular
    /// account avatar at the bottom.
    fn render_collapsed_nav(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .id("qelvo-collapsed-nav")
            .flex()
            .flex_col()
            .items_center()
            .w_full()
            .h_full()
            .min_h_0()
            .child(
                // Navigation destinations
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(rem(crate::theme::SP8))
                    .pt(rem(crate::theme::SP16))
                    .w_full()
                    .child(self.collapsed_nav_item("home", "home", true, cx))
                    .child(self.collapsed_nav_item("instances", "inventory_2", false, cx))
                    .child(self.collapsed_nav_item("download", "download", false, cx))
                    .child(self.collapsed_nav_item("multiplayer", "diversity_3", false, cx)),
            )
            .child(div().flex_1())
            .child(
                // Account button: circular avatar without a text label.
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .pb(rem(crate::theme::SP16))
                    .flex_shrink_0()
                    .child(self.collapsed_nav_account(cx)),
            )
            .into_any_element()
    }

    fn collapsed_nav_item(
        &self,
        key: &str,
        icon: &'static str,
        selected: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (page, label) = match key {
            "home" => (Page::Home, t!("app.home")),
            "instances" => (Page::Instances, t!("home.instance_list")),
            "download" => (Page::Download(DownloadTab::Game), t!("home.download")),
            "multiplayer" => (Page::Multiplayer, t!("home.multiplayer")),
            _ => (Page::Home, t!("app.home")),
        };
        let action = SidebarAction::Navigate(page);

        div()
            .id(ElementId::Name(format!("collapsed-nav-{key}").into()))
            .w_full()
            .px(rem(crate::theme::SP4))
            .py(rem(crate::theme::SP4))
            .rounded(rem(16.))
            .flex()
            .flex_col()
            .items_center()
            .gap(rem(crate::theme::SP4))
            .cursor_pointer()
            .hover(|d| d.bg(color(ColorRole::ON_SURFACE).opacity(0.06)))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.sidebar_activate(action.clone(), window, cx);
                cx.notify();
            }))
            .child(
                div()
                    .w(rem(56.))
                    .h(rem(32.))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(selected, |d| d.bg(color(ColorRole::SECONDARY_CONTAINER)))
                    .child(collapsed_icon(icon, selected).size(rem(24.)).color(color(
                        if selected {
                            ColorRole::ON_SECONDARY_CONTAINER
                        } else {
                            ColorRole::ON_SURFACE_VARIANT
                        },
                    ))),
            )
            .child(
                div()
                    .w_full()
                    .flex()
                    .justify_center()
                    .truncate()
                    .text_size(rem(crate::theme::LABEL_MEDIUM.size))
                    .line_height(rem(crate::theme::LABEL_MEDIUM.line_height))
                    .font_weight(if selected {
                        FontWeight::MEDIUM
                    } else {
                        FontWeight::NORMAL
                    })
                    .text_color(color(if selected {
                        ColorRole::ON_SURFACE
                    } else {
                        ColorRole::ON_SURFACE_VARIANT
                    }))
                    .child(label),
            )
            .into_any_element()
    }

    /// Account button at bottom of collapsed nav: circular, shows the
    /// selected account's skin head (front face of the 64x64 texture at
    /// uv 8,8..16,16, scaled 6x and cropped), or a person icon if none.
    fn collapsed_nav_account(&self, cx: &mut Context<Self>) -> AnyElement {
        let account = self.selected_account();
        let (tooltip, skin_path) = match account {
            Some(acc) => (
                t!("app.current_account", arg0 = (acc.username)),
                acc.skin_path.clone(),
            ),
            None => (t!("accounts.group").to_string(), None),
        };

        let head = skin_path
            .as_ref()
            .filter(|path| path.is_file())
            .and_then(|path| skin_head_image(path));
        let inner: AnyElement = match head {
            Some(image) => img(gpui_kit::gpui::ImageSource::Render(image))
                .w(rem(48.))
                .h(rem(48.))
                .rounded_full()
                .into_any_element(),
            None => div()
                .w(rem(48.))
                .h(rem(48.))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(color(ColorRole::SURFACE_CONTAINER_HIGH))
                .border_1()
                .border_color(color(ColorRole::OUTLINE_VARIANT))
                .child(
                    Icon::from(symbol(if account.is_some() {
                        "person"
                    } else {
                        "person_add"
                    }))
                    .size(rem(24.))
                    .color(color(ColorRole::ON_SURFACE)),
                )
                .into_any_element(),
        };

        div()
            .id("collapsed-nav-account")
            .cursor_pointer()
            .aria_label(tooltip)
            .on_click(cx.listener(|this, _, _, cx| {
                this.navigate(Page::Accounts, cx);
                cx.notify();
            }))
            .child(inner)
            .into_any_element()
    }

    fn page_nav_items(&self, current: Page) -> Vec<(String, String, &'static str, bool, Page)> {
        match current {
            Page::Settings(_) => vec![
                (
                    "settings-global".into(),
                    t!("instances.global_settings"),
                    "tune",
                    matches!(current, Page::Settings(SettingsTab::GlobalGame)),
                    Page::Settings(SettingsTab::GlobalGame),
                ),
                (
                    "settings-java".into(),
                    t!("settings.java"),
                    "coffee",
                    matches!(current, Page::Settings(SettingsTab::Java)),
                    Page::Settings(SettingsTab::Java),
                ),
                (
                    "settings-general".into(),
                    t!("home.general"),
                    "settings",
                    matches!(current, Page::Settings(SettingsTab::General)),
                    Page::Settings(SettingsTab::General),
                ),
                (
                    "settings-appearance".into(),
                    t!("settings.appearance"),
                    "palette",
                    matches!(current, Page::Settings(SettingsTab::Appearance)),
                    Page::Settings(SettingsTab::Appearance),
                ),
                (
                    "settings-download".into(),
                    t!("home.download"),
                    "download",
                    matches!(current, Page::Settings(SettingsTab::Download)),
                    Page::Settings(SettingsTab::Download),
                ),
                (
                    "settings-help".into(),
                    t!("settings.help_group"),
                    "help",
                    matches!(current, Page::Settings(SettingsTab::Help)),
                    Page::Settings(SettingsTab::Help),
                ),
                (
                    "settings-feedback".into(),
                    t!("home.feedback"),
                    "feedback",
                    matches!(current, Page::Settings(SettingsTab::Feedback)),
                    Page::Settings(SettingsTab::Feedback),
                ),
                (
                    "settings-about".into(),
                    t!("settings.about"),
                    "info",
                    matches!(current, Page::Settings(SettingsTab::About)),
                    Page::Settings(SettingsTab::About),
                ),
            ],
            Page::Manage(_) => vec![
                (
                    "manage-settings".into(),
                    t!("manage.game_settings"),
                    "tune",
                    matches!(current, Page::Manage(ManageTab::GameSettings)),
                    Page::Manage(ManageTab::GameSettings),
                ),
                (
                    "manage-auto".into(),
                    t!("manage.auto_install"),
                    "auto_awesome",
                    matches!(current, Page::Manage(ManageTab::AutoInstall)),
                    Page::Manage(ManageTab::AutoInstall),
                ),
                (
                    "manage-mods".into(),
                    t!("manage.mods"),
                    "extension",
                    matches!(current, Page::Manage(ManageTab::Mods)),
                    Page::Manage(ManageTab::Mods),
                ),
                (
                    "manage-resourcepacks".into(),
                    t!("manage.resourcepacks"),
                    "palette",
                    matches!(current, Page::Manage(ManageTab::ResourcePacks)),
                    Page::Manage(ManageTab::ResourcePacks),
                ),
                (
                    "manage-worlds".into(),
                    t!("manage.worlds"),
                    "public",
                    matches!(current, Page::Worlds(WorldTab::Info)),
                    Page::Worlds(WorldTab::Info),
                ),
                (
                    "manage-schematics".into(),
                    t!("manage.schematics"),
                    "grid_view",
                    matches!(current, Page::Manage(ManageTab::Schematics)),
                    Page::Manage(ManageTab::Schematics),
                ),
            ],
            Page::Worlds(_) => vec![
                (
                    "world-info".into(),
                    t!("app.info"),
                    "info",
                    matches!(current, Page::Worlds(WorldTab::Info)),
                    Page::Worlds(WorldTab::Info),
                ),
                (
                    "world-backups".into(),
                    t!("worlds.backups"),
                    "history",
                    matches!(current, Page::Worlds(WorldTab::Backups)),
                    Page::Worlds(WorldTab::Backups),
                ),
                (
                    "world-datapacks".into(),
                    t!("worlds.datapacks"),
                    "language",
                    matches!(current, Page::Worlds(WorldTab::DataPacks)),
                    Page::Worlds(WorldTab::DataPacks),
                ),
            ],
            Page::Download(_) => vec![
                (
                    "dl-game".into(),
                    t!("download.game"),
                    "sports_esports",
                    matches!(current, Page::Download(DownloadTab::Game)),
                    Page::Download(DownloadTab::Game),
                ),
                (
                    "dl-modpack".into(),
                    t!("download.modpack"),
                    "inventory",
                    matches!(current, Page::Download(DownloadTab::Modpack)),
                    Page::Download(DownloadTab::Modpack),
                ),
                (
                    "dl-mod".into(),
                    t!("manage.mods"),
                    "extension",
                    matches!(current, Page::Download(DownloadTab::Mod)),
                    Page::Download(DownloadTab::Mod),
                ),
                (
                    "dl-rp".into(),
                    t!("manage.resourcepacks"),
                    "palette",
                    matches!(current, Page::Download(DownloadTab::ResourcePack)),
                    Page::Download(DownloadTab::ResourcePack),
                ),
                (
                    "dl-shader".into(),
                    t!("download.shader"),
                    "flare",
                    matches!(current, Page::Download(DownloadTab::Shader)),
                    Page::Download(DownloadTab::Shader),
                ),
                (
                    "dl-world".into(),
                    t!("manage.worlds"),
                    "public",
                    matches!(current, Page::Download(DownloadTab::World)),
                    Page::Download(DownloadTab::World),
                ),
            ],
            Page::Accounts => {
                let mode = self.ui.accounts_add_mode;
                vec![
                    (
                        "acct-ms".into(),
                        t!("app.microsoft_account"),
                        "login",
                        matches!(mode, AccountsAddMode::Microsoft | AccountsAddMode::None),
                        Page::Accounts,
                    ),
                    (
                        "acct-offline".into(),
                        t!("accounts.kind_offline"),
                        "wifi_off",
                        matches!(mode, AccountsAddMode::Offline),
                        Page::Accounts,
                    ),
                    (
                        "acct-authlib".into(),
                        t!("accounts.kind_authlib"),
                        "dns",
                        matches!(mode, AccountsAddMode::Authlib),
                        Page::Accounts,
                    ),
                ]
            }
            Page::Instances => vec![
                (
                    "inst-list".into(),
                    t!("home.instance_list"),
                    "inventory_2",
                    true,
                    Page::Instances,
                ),
                (
                    "inst-folders".into(),
                    t!("app.folder_management"),
                    "folder",
                    false,
                    Page::Instances,
                ),
            ],
            _ => vec![],
        }
    }

    fn page_title_short(&self, page: Page) -> String {
        match page {
            Page::Settings(_) => t!("home.settings"),
            Page::Manage(_) => t!("manage.manage"),
            Page::Worlds(_) => t!("manage.worlds"),
            Page::Download(_) => t!("home.download"),
            Page::Accounts => t!("home.account"),
            Page::Instances => t!("home.instance"),
            Page::Multiplayer => t!("home.multiplayer"),
            Page::Gallery => t!("app.component_gallery"),
            Page::ProjectDetail => t!("download.details"),
            Page::Home => t!("app.home"),
        }
    }
}

fn account_mode_for_key(key: &str) -> AccountsAddMode {
    match key {
        "acct-offline" => AccountsAddMode::Offline,
        "acct-authlib" => AccountsAddMode::Authlib,
        _ => AccountsAddMode::Microsoft,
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
        let is_home = matches!(page, Page::Home);
        let width = f32::from(window.viewport_size().width);
        let insets = window.insets().effective();
        let title = page.clone().title(self);
        let font = "Google Sans".to_string();

        // ---- Layer 0: Window background (lowest opacity layer) ----
        // A distinct container tone (plus the user's background image when
        // set) so the floating panels above read as separate layers.
        let bg_opacity = self.settings.appearance.opacity.clamp(0.2, 1.0);
        let background = &self.settings.appearance.background;
        let custom_background = match background {
            qelvo_core::settings::BackgroundSetting::Image(path) if path.is_file() => {
                Some(path.clone())
            }
            _ => None,
        };
        let mut background_layer = div()
            .absolute()
            .inset_0()
            .bg(color(ColorRole::SURFACE_CONTAINER))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .bg(color(ColorRole::PRIMARY_CONTAINER).opacity(0.35)),
            );
        let mut has_backdrop = false;
        if let Some(path) = custom_background {
            has_backdrop = true;
            background_layer = background_layer.child(
                img(path)
                    .absolute()
                    .inset_0()
                    .size_full()
                    .object_fit(ObjectFit::Cover)
                    .opacity(bg_opacity),
            );
        } else if matches!(
            background,
            qelvo_core::settings::BackgroundSetting::Default
                | qelvo_core::settings::BackgroundSetting::Image(_)
        ) && let Some(image) = bundled_background_image()
        {
            has_backdrop = true;
            background_layer = background_layer.child(
                img(gpui_kit::gpui::ImageSource::Render(image))
                    .absolute()
                    .inset_0()
                    .size_full()
                    .object_fit(ObjectFit::Cover)
                    .opacity(bg_opacity),
            );
        }
        if has_backdrop {
            // Soft top scrim keeps the transparent title bar legible over
            // bright areas of the backdrop without dimming the whole photo.
            background_layer =
                background_layer.child(div().absolute().inset_0().bg(linear_gradient(
                    180.,
                    linear_color_stop(color(ColorRole::SURFACE).opacity(0.34), 0.0),
                    linear_color_stop(color(ColorRole::SURFACE).opacity(0.0), 0.2),
                )));
        }

        // ---- Layer 1: Title bar (custom, no border, on background) ----
        let title_bar = self.render_title_bar(window, cx, insets, title.clone(), is_home);

        // ---- Layer 2: Nav + Content (higher opacity) ----
        let nav_content = if is_home {
            self.render_home_with_nav(window, cx)
        } else {
            self.render_page_with_list_nav(window, cx, page, title, width)
        };

        let mut root = div()
            .id("qelvo-root")
            .relative()
            .size_full()
            .overflow_hidden()
            .flex()
            .flex_col()
            .bg(color(ColorRole::SURFACE)) // fallback, covered by background_layer
            .text_color(color(ColorRole::ON_SURFACE))
            .font_family(font)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _window, cx| {
                if event.keystroke.key == "escape"
                    && this.modal.is_none()
                    && this.login.is_none()
                    && this.nav_stack.len() > 1
                {
                    this.back(cx);
                }
            }))
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Back),
                cx.listener(|this, _, _, cx| {
                    if this.nav_stack.len() > 1 && this.modal.is_none() {
                        this.back(cx);
                    }
                }),
            )
            .child(background_layer)
            .child(title_bar)
            .child(
                div()
                    .relative()
                    .left(px(page_offset))
                    .opacity(page_opacity)
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .px(px(crate::theme::WINDOW_PANEL_MARGIN))
                    .pb(px(crate::theme::WINDOW_PANEL_MARGIN))
                    .child(nav_content),
            );

        root = self.render_overlays(root, window, cx);
        root
    }
}
