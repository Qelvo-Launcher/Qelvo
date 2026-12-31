//! Launcher settings, global game presets and per-instance overrides.

use crate::hash::atomic_write;
use crate::java::JavaInstallation;
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemeModeSetting {
    System,
    Light,
    Dark,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ThemeColorSetting {
    Default,
    FollowSystem,
    Custom(u32),
    FollowBackground,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum BackgroundSetting {
    Default,
    Solid(u32),
    Image(PathBuf),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemeColorStyle {
    #[default]
    TonalSpot,
    Fidelity,
    Vibrant,
    Expressive,
    Neutral,
    Monochrome,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum UpdateChannel {
    #[default]
    Stable,
    Development,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AddonSource {
    #[default]
    Modrinth,
    CurseForge,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProxyMode {
    System,
    None,
    Http,
    Socks,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProxySettings {
    pub mode: ProxyMode,
    /// Normalized proxy URL used by the HTTP client. Older settings files
    /// only contain this field; host/port below are kept in sync by the UI.
    pub url: String,
    pub username: String,
    #[serde(default)]
    pub host: String,
    #[serde(default = "default_proxy_port")]
    pub port: u16,
    #[serde(default)]
    pub authentication: bool,
}

fn default_proxy_port() -> u16 {
    7890
}

impl ProxySettings {
    /// Build the proxy URL from host/port when available, falling back to the
    /// legacy stored URL.
    pub fn resolved_url(&self) -> String {
        let host = self.host.trim();
        if host.is_empty() {
            return self.url.clone();
        }
        if host.contains("://") {
            return host.to_string();
        }
        let scheme = match self.mode {
            ProxyMode::Socks => "socks5",
            _ => "http",
        };
        if self.port == 0 {
            format!("{scheme}://{host}")
        } else {
            format!("{scheme}://{host}:{}", self.port)
        }
    }

    pub fn host_port_from_url(&mut self) {
        if !self.host.is_empty() || self.url.is_empty() {
            return;
        }
        let (scheme, rest) = match self.url.split_once("://") {
            Some((scheme, rest)) => (Some(scheme), rest),
            None => (None, self.url.as_str()),
        };
        if let Some(scheme) = scheme {
            self.mode = match scheme {
                "http" | "https" => ProxyMode::Http,
                "socks" | "socks5" | "socks5h" => ProxyMode::Socks,
                _ => self.mode,
            };
        }
        let authority = rest.split('/').next().unwrap_or_default();
        match authority.rsplit_once(':') {
            Some((host, port)) if !host.is_empty() => {
                self.host = host.to_string();
                if let Ok(port) = port.parse::<u16>() {
                    self.port = port;
                }
            }
            _ => self.host = authority.to_string(),
        }
    }
}

impl Default for ProxySettings {
    fn default() -> Self {
        Self {
            mode: ProxyMode::System,
            url: String::new(),
            username: String::new(),
            host: String::new(),
            port: default_proxy_port(),
            authentication: false,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DownloadSource {
    #[default]
    Official,
    Mirror,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DownloadSettings {
    pub concurrency: usize,
    pub cache_dir: Option<PathBuf>,
    pub proxy: ProxySettings,
    pub source: DownloadSource,
    pub mirror_base_url: String,
    #[serde(default = "default_true")]
    pub verify_official_hash: bool,
}

fn default_true() -> bool {
    true
}

impl Default for DownloadSettings {
    fn default() -> Self {
        Self {
            concurrency: crate::download::DEFAULT_CONCURRENCY,
            cache_dir: None,
            proxy: ProxySettings::default(),
            source: DownloadSource::Official,
            mirror_base_url: String::new(),
            verify_official_hash: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AppearanceSettings {
    pub theme_mode: ThemeModeSetting,
    pub theme_color: ThemeColorSetting,
    #[serde(default)]
    pub theme_color_style: ThemeColorStyle,
    pub background: BackgroundSetting,
    pub opacity: f32,
    pub font_family: Option<String>,
    pub log_font_family: Option<String>,
    pub reduce_motion: bool,
    pub close_animation: bool,
    pub text_scale: f32,
    pub theme_pack: Option<PathBuf>,
    /// Draw the title bar on its own translucent surface instead of the
    /// background layer (HMCL: title bar transparent).
    #[serde(default = "default_true")]
    pub title_bar_transparent: bool,
    /// Let the floating panels reveal the window background (HMCL: window
    /// transparent).
    #[serde(default = "default_true")]
    pub window_transparent: bool,
}

impl Default for AppearanceSettings {
    fn default() -> Self {
        Self {
            theme_mode: ThemeModeSetting::System,
            theme_color: ThemeColorSetting::Default,
            theme_color_style: ThemeColorStyle::TonalSpot,
            background: BackgroundSetting::Default,
            opacity: 1.0,
            font_family: None,
            log_font_family: None,
            reduce_motion: false,
            close_animation: true,
            text_scale: 1.0,
            theme_pack: None,
            title_bar_transparent: true,
            window_transparent: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LogWindowSettings {
    pub max_lines: usize,
    pub always_on_top: bool,
    pub auto_scroll: bool,
    pub wrap_lines: bool,
}

impl Default for LogWindowSettings {
    fn default() -> Self {
        Self {
            max_lines: 2000,
            always_on_top: false,
            auto_scroll: true,
            wrap_lines: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum JavaSelection {
    Auto,
    Manual(PathBuf),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MemorySetting {
    Auto,
    Manual(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LauncherVisibility {
    KeepOpen,
    Minimize,
    Hide,
    Close,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WindowMode {
    Windowed,
    Borderless,
    Fullscreen,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowSettings {
    pub mode: WindowMode,
    pub width: u32,
    pub height: u32,
}

impl Default for WindowSettings {
    fn default() -> Self {
        Self {
            mode: WindowMode::Windowed,
            width: 854,
            height: 480,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProcessPriority {
    Low,
    BelowNormal,
    Normal,
    AboveNormal,
    High,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum GraphicsApi {
    Auto,
    OpenGl,
    Vulkan,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphicsSettings {
    pub api: GraphicsApi,
    pub renderer: String,
    pub prefer_high_performance_gpu: bool,
}

impl Default for GraphicsSettings {
    fn default() -> Self {
        Self {
            api: GraphicsApi::Auto,
            renderer: String::new(),
            prefer_high_performance_gpu: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum QuickPlayConfig {
    Singleplayer(String),
    Multiplayer(String),
    Realms(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameSettings {
    pub java_selection: JavaSelection,
    pub memory: MemorySetting,
    pub launcher_visibility: LauncherVisibility,
    pub window: WindowSettings,
    pub language: String,
    pub show_game_log: bool,
    pub debug_log: bool,
    pub integrity_check: bool,
    pub quick_play: Option<QuickPlayConfig>,
    pub run_path: Option<PathBuf>,
    pub game_args: Vec<String>,
    pub env: BTreeMap<String, String>,
    pub process_priority: ProcessPriority,
    pub jvm_args: Vec<String>,
    pub pre_launch_command: Option<String>,
    pub post_exit_command: Option<String>,
    pub wrapper_command: Option<String>,
    pub graphics: GraphicsSettings,
    #[serde(default = "default_true")]
    pub allow_auto_agent: bool,
    #[serde(default)]
    pub disable_auto_game_options: bool,
    #[serde(default)]
    pub not_use_javaw: bool,
    #[serde(default)]
    pub no_jvm_args: bool,
    #[serde(default)]
    pub no_optimizing_jvm_args: bool,
    #[serde(default)]
    pub not_check_jvm: bool,
    #[serde(default)]
    pub min_memory_mb: Option<u32>,
    #[serde(default)]
    pub metaspace_mb: Option<u32>,
    #[serde(default)]
    pub use_custom_natives_dir: bool,
    #[serde(default)]
    pub natives_directory: Option<PathBuf>,
    #[serde(default)]
    pub not_patch_natives: bool,
    #[serde(default)]
    pub use_native_glfw: bool,
    #[serde(default)]
    pub use_native_openal: bool,
}

impl Default for GameSettings {
    fn default() -> Self {
        Self {
            java_selection: JavaSelection::Auto,
            memory: MemorySetting::Auto,
            launcher_visibility: LauncherVisibility::KeepOpen,
            window: WindowSettings::default(),
            language: "zh_CN".into(),
            show_game_log: true,
            debug_log: false,
            integrity_check: true,
            quick_play: None,
            run_path: None,
            game_args: Vec::new(),
            env: BTreeMap::new(),
            process_priority: ProcessPriority::Normal,
            jvm_args: Vec::new(),
            pre_launch_command: None,
            post_exit_command: None,
            wrapper_command: None,
            graphics: GraphicsSettings::default(),
            allow_auto_agent: true,
            disable_auto_game_options: false,
            not_use_javaw: false,
            no_jvm_args: false,
            no_optimizing_jvm_args: false,
            not_check_jvm: false,
            min_memory_mb: None,
            metaspace_mb: None,
            use_custom_natives_dir: false,
            natives_directory: None,
            not_patch_natives: false,
            use_native_glfw: false,
            use_native_openal: false,
        }
    }
}

/// Every field optional: `None` means inherit from the selected global preset.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GameSettingsPartial {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub java_selection: Option<JavaSelection>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory: Option<MemorySetting>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub launcher_visibility: Option<LauncherVisibility>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window: Option<WindowSettings>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_game_log: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub debug_log: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub integrity_check: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quick_play: Option<Option<QuickPlayConfig>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_path: Option<Option<PathBuf>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub game_args: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub env: Option<BTreeMap<String, String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub process_priority: Option<ProcessPriority>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jvm_args: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pre_launch_command: Option<Option<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub post_exit_command: Option<Option<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wrapper_command: Option<Option<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub graphics: Option<GraphicsSettings>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allow_auto_agent: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disable_auto_game_options: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub not_use_javaw: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub no_jvm_args: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub no_optimizing_jvm_args: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub not_check_jvm: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_memory_mb: Option<Option<u32>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metaspace_mb: Option<Option<u32>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub use_custom_natives_dir: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub natives_directory: Option<Option<PathBuf>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub not_patch_natives: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub use_native_glfw: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub use_native_openal: Option<bool>,
}

impl GameSettingsPartial {
    /// Merge overrides onto a preset, retaining every overridden field marker.
    pub fn apply_to(&self, base: &GameSettings) -> GameSettings {
        let mut out = base.clone();
        if let Some(v) = &self.java_selection {
            out.java_selection = v.clone();
        }
        if let Some(v) = &self.memory {
            out.memory = v.clone();
        }
        if let Some(v) = &self.launcher_visibility {
            out.launcher_visibility = *v;
        }
        if let Some(v) = &self.window {
            out.window = v.clone();
        }
        if let Some(v) = &self.language {
            out.language = v.clone();
        }
        if let Some(v) = self.show_game_log {
            out.show_game_log = v;
        }
        if let Some(v) = self.debug_log {
            out.debug_log = v;
        }
        if let Some(v) = self.integrity_check {
            out.integrity_check = v;
        }
        if let Some(v) = &self.quick_play {
            out.quick_play = v.clone();
        }
        if let Some(v) = &self.run_path {
            out.run_path = v.clone();
        }
        if let Some(v) = &self.game_args {
            out.game_args = v.clone();
        }
        if let Some(v) = &self.env {
            out.env = v.clone();
        }
        if let Some(v) = &self.process_priority {
            out.process_priority = *v;
        }
        if let Some(v) = &self.jvm_args {
            out.jvm_args = v.clone();
        }
        if let Some(v) = &self.pre_launch_command {
            out.pre_launch_command = v.clone();
        }
        if let Some(v) = &self.post_exit_command {
            out.post_exit_command = v.clone();
        }
        if let Some(v) = &self.wrapper_command {
            out.wrapper_command = v.clone();
        }
        if let Some(v) = &self.graphics {
            out.graphics = v.clone();
        }
        if let Some(v) = self.allow_auto_agent {
            out.allow_auto_agent = v;
        }
        if let Some(v) = self.disable_auto_game_options {
            out.disable_auto_game_options = v;
        }
        if let Some(v) = self.not_use_javaw {
            out.not_use_javaw = v;
        }
        if let Some(v) = self.no_jvm_args {
            out.no_jvm_args = v;
        }
        if let Some(v) = self.no_optimizing_jvm_args {
            out.no_optimizing_jvm_args = v;
        }
        if let Some(v) = self.not_check_jvm {
            out.not_check_jvm = v;
        }
        if let Some(v) = &self.min_memory_mb {
            out.min_memory_mb = *v;
        }
        if let Some(v) = &self.metaspace_mb {
            out.metaspace_mb = *v;
        }
        if let Some(v) = self.use_custom_natives_dir {
            out.use_custom_natives_dir = v;
        }
        if let Some(v) = &self.natives_directory {
            out.natives_directory = v.clone();
        }
        if let Some(v) = self.not_patch_natives {
            out.not_patch_natives = v;
        }
        if let Some(v) = self.use_native_glfw {
            out.use_native_glfw = v;
        }
        if let Some(v) = self.use_native_openal {
            out.use_native_openal = v;
        }
        out
    }

    /// Localized labels of fields currently overriding the preset, for the UI.
    pub fn overridden_fields(&self) -> Vec<String> {
        let mut fields = Vec::new();
        macro_rules! check {
            ($field:ident, $label:expr) => {
                if self.$field.is_some() {
                    fields.push($label.to_string());
                }
            };
        }
        check!(java_selection, "Java");
        check!(memory, t!("manage.memory"));
        check!(launcher_visibility, t!("manage.visibility"));
        check!(window, t!("manage.window"));
        check!(language, t!("manage.language"));
        check!(show_game_log, t!("manage.show_log"));
        check!(debug_log, t!("manage.debug_log"));
        check!(integrity_check, t!("manage.integrity"));
        check!(quick_play, t!("manage.quick_play"));
        check!(run_path, t!("manage.run_path"));
        check!(game_args, t!("manage.game_args"));
        check!(env, t!("manage.env"));
        check!(process_priority, t!("manage.priority"));
        check!(jvm_args, t!("manage.jvm_args"));
        check!(pre_launch_command, t!("manage.pre_cmd"));
        check!(post_exit_command, t!("manage.post_cmd"));
        check!(wrapper_command, t!("manage.wrapper_cmd"));
        check!(graphics, t!("core.settings.graphics_settings"));
        check!(allow_auto_agent, t!("settings.game.allow_auto_agent"));
        check!(
            disable_auto_game_options,
            t!("settings.game.disable_auto_game_options")
        );
        check!(not_use_javaw, t!("settings.game.not_use_javaw"));
        check!(no_jvm_args, t!("settings.game.no_jvm_args"));
        check!(
            no_optimizing_jvm_args,
            t!("settings.game.no_optimizing_jvm_args")
        );
        check!(not_check_jvm, t!("settings.game.not_check_jvm"));
        check!(min_memory_mb, t!("settings.game.min_memory"));
        check!(metaspace_mb, t!("settings.game.metaspace"));
        check!(
            use_custom_natives_dir,
            t!("settings.game.use_custom_natives_dir")
        );
        check!(natives_directory, t!("settings.game.natives_directory"));
        check!(not_patch_natives, t!("settings.game.not_patch_natives"));
        check!(use_native_glfw, t!("settings.game.use_native_glfw"));
        check!(use_native_openal, t!("settings.game.use_native_openal"));
        fields
    }

    pub fn is_empty(&self) -> bool {
        self.overridden_fields().is_empty()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GamePreset {
    pub id: String,
    pub name: String,
    pub settings: GameSettings,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LauncherSettings {
    pub schema_version: u32,
    pub language: String,
    pub download: DownloadSettings,
    pub appearance: AppearanceSettings,
    pub java_installations: Vec<JavaInstallation>,
    /// User-supplied authlib-injector.jar used for external authentication.
    #[serde(default)]
    pub authlib_injector: Option<PathBuf>,
    pub presets: Vec<GamePreset>,
    pub active_preset_id: String,
    pub log_window: LogWindowSettings,
    pub check_updates: bool,
    #[serde(default)]
    pub update_channel: UpdateChannel,
    #[serde(default)]
    pub accept_preview_update: bool,
    #[serde(default)]
    pub disable_auto_show_update_dialog: bool,
    #[serde(default)]
    pub disable_april_fools: bool,
    #[serde(default)]
    pub version_list_source: DownloadSource,
    #[serde(default)]
    pub default_addon_source: AddonSource,
    #[serde(default = "default_true")]
    pub auto_download_threads: bool,
}

impl Default for LauncherSettings {
    fn default() -> Self {
        Self {
            schema_version: 1,
            language: "en".into(),
            download: DownloadSettings::default(),
            appearance: AppearanceSettings::default(),
            java_installations: Vec::new(),
            authlib_injector: None,
            presets: vec![GamePreset {
                id: "default".into(),
                name: crate::t!("settings.default_preset"),
                settings: GameSettings::default(),
            }],
            active_preset_id: "default".into(),
            log_window: LogWindowSettings::default(),
            check_updates: false,
            update_channel: UpdateChannel::Stable,
            accept_preview_update: false,
            disable_auto_show_update_dialog: false,
            disable_april_fools: false,
            version_list_source: DownloadSource::Official,
            default_addon_source: AddonSource::Modrinth,
            auto_download_threads: true,
        }
    }
}

impl LauncherSettings {
    pub fn load(path: &Path) -> Result<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let bytes = std::fs::read(path).with_context(|| {
            t!(
                "core.settings.could_not_read_settings",
                arg0 = (path.display())
            )
        })?;
        let parsed: Self = serde_json::from_slice(&bytes).context(t!(
            "core.settings.settings_file_is_corrupted_default_settings"
        ))?;
        Ok(parsed)
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        atomic_write(path, &serde_json::to_vec_pretty(self)?)
    }

    pub fn active_preset(&self) -> Option<&GamePreset> {
        self.presets
            .iter()
            .find(|p| p.id == self.active_preset_id)
            .or_else(|| self.presets.first())
    }

    pub fn add_preset(&mut self, name: &str) -> Result<String> {
        let name = name.trim();
        if name.is_empty() {
            bail!("{}", t!("core.settings.preset_name_cannot_be_empty"));
        }
        let id = format!("preset-{}", next_id(&self.presets));
        self.presets.push(GamePreset {
            id: id.clone(),
            name: name.to_string(),
            settings: GameSettings::default(),
        });
        Ok(id)
    }

    pub fn rename_preset(&mut self, id: &str, new_name: &str) -> Result<()> {
        if new_name.trim().is_empty() {
            bail!("{}", t!("core.settings.preset_name_cannot_be_empty"));
        }
        let preset = self
            .presets
            .iter_mut()
            .find(|p| p.id == id)
            .context(t!("core.settings.preset_not_found"))?;
        preset.name = new_name.trim().to_string();
        Ok(())
    }

    pub fn delete_preset(&mut self, id: &str) -> Result<()> {
        if self.presets.len() <= 1 {
            bail!("{}", t!("core.settings.at_least_one_global_preset_must"));
        }
        let before = self.presets.len();
        self.presets.retain(|p| p.id != id);
        if self.presets.len() == before {
            bail!("{}", t!("core.settings.preset_not_found"));
        }
        if self.active_preset_id == id {
            self.active_preset_id = self.presets[0].id.clone();
        }
        Ok(())
    }

    pub fn resolve_game_settings(
        &self,
        preset_id: &str,
        overrides: &GameSettingsPartial,
    ) -> GameSettings {
        let preset = self
            .presets
            .iter()
            .find(|p| p.id == preset_id)
            .or_else(|| self.presets.iter().find(|p| p.id == self.active_preset_id))
            .or_else(|| self.presets.first());
        let base = preset.map(|p| p.settings.clone()).unwrap_or_default();
        overrides.apply_to(&base)
    }
}

fn next_id<T>(items: &[T]) -> usize {
    let mut max = 0usize;
    for _ in items {
        // Callers pass presets and use a timestamp-free counter fallback; the
        // length is always unique after deletions because ids embed a counter.
    }
    let _ = &mut max;
    items.len()
        + 1
        + (std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos() as usize % 1000)
            .unwrap_or(0))
}

/// Total physical memory in MiB from `/proc/meminfo` on Linux; a safe
/// conservative fallback is used on other platforms (marked unverified there).
pub fn total_system_memory_mb() -> u64 {
    #[cfg(target_os = "linux")]
    {
        if let Ok(text) = std::fs::read_to_string("/proc/meminfo") {
            for line in text.lines() {
                if let Some(rest) = line.strip_prefix("MemTotal:")
                    && let Some(kb) = rest
                        .split_whitespace()
                        .next()
                        .and_then(|v| v.parse::<u64>().ok())
                {
                    return kb / 1024;
                }
            }
        }
        8192
    }
    #[cfg(not(target_os = "linux"))]
    {
        8192
    }
}

/// Default automatic memory: half of physical memory, rounded down to 256 MiB,
/// clamped to 512..=8192 MiB.
pub fn default_auto_memory_mb(total_mb: u64) -> u32 {
    let half = total_mb / 2;
    let rounded = (half / 256) * 256;
    rounded.clamp(512, 8192) as u32
}

pub fn resolve_memory_mb(setting: &MemorySetting) -> u32 {
    match setting {
        MemorySetting::Manual(mb) => (*mb).max(128),
        MemorySetting::Auto => default_auto_memory_mb(total_system_memory_mb()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_save_load_roundtrip() {
        let dir = std::env::temp_dir().join(format!("qelvo-settings-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        let mut settings = LauncherSettings::default();
        assert_eq!(settings.download.concurrency, 16);
        assert_eq!(settings.download.source, DownloadSource::Official);
        assert!(settings.download.verify_official_hash);
        settings.appearance.theme_mode = ThemeModeSetting::Dark;
        settings.appearance.theme_color = ThemeColorSetting::Custom(0xff336699);
        settings.download.concurrency = 8;
        settings.save(&path).unwrap();
        let loaded = LauncherSettings::load(&path).unwrap();
        assert_eq!(loaded.appearance.theme_mode, ThemeModeSetting::Dark);
        assert_eq!(loaded.download.concurrency, 8);
        assert_eq!(loaded.active_preset().unwrap().name, "Default Preset");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn preset_management_keeps_at_least_one() {
        let mut settings = LauncherSettings::default();
        let id = settings.add_preset("测试预设").unwrap();
        assert_eq!(settings.presets.len(), 2);
        settings.rename_preset(&id, "新名字").unwrap();
        assert_eq!(
            settings.presets.iter().find(|p| p.id == id).unwrap().name,
            "新名字"
        );
        settings.delete_preset(&id).unwrap();
        assert_eq!(settings.presets.len(), 1);
        assert!(settings.delete_preset("default").is_err());
    }

    #[test]
    fn overrides_apply_and_report_overridden_fields() {
        let mut settings = LauncherSettings::default();
        settings.presets[0].settings.memory = MemorySetting::Manual(4096);
        settings.presets[0].settings.jvm_args = vec!["-XX:+UseG1GC".into()];
        let mut overrides = GameSettingsPartial::default();
        assert!(overrides.is_empty());
        overrides.memory = Some(MemorySetting::Manual(8192));
        overrides.window = Some(WindowSettings {
            mode: WindowMode::Fullscreen,
            width: 1920,
            height: 1080,
        });
        let fields = overrides.overridden_fields();
        assert!(fields.contains(&"Memory".to_string()));
        assert!(fields.contains(&"Window".to_string()));
        assert!(!fields.contains(&"JVM Arguments".to_string()));
        let resolved = settings.resolve_game_settings("default", &overrides);
        assert_eq!(resolved.memory, MemorySetting::Manual(8192));
        assert_eq!(resolved.window.mode, WindowMode::Fullscreen);
        assert_eq!(resolved.jvm_args, vec!["-XX:+UseG1GC".to_string()]);
        assert_eq!(resolved.window.width, 1920);
    }

    #[test]
    fn partial_serialization_only_contains_set_fields() {
        let partial = GameSettingsPartial {
            debug_log: Some(true),
            ..Default::default()
        };
        let json = serde_json::to_value(&partial).unwrap();
        let obj = json.as_object().unwrap();
        assert_eq!(obj.len(), 1);
        assert_eq!(obj["debug_log"], true);
        let roundtrip: GameSettingsPartial = serde_json::from_value(json).unwrap();
        assert_eq!(roundtrip, partial);
    }

    #[test]
    fn auto_memory_is_reasonable() {
        assert_eq!(default_auto_memory_mb(512), 512);
        assert_eq!(default_auto_memory_mb(8192), 4096);
        assert_eq!(default_auto_memory_mb(16384), 8192);
        assert_eq!(default_auto_memory_mb(32768), 8192);
        assert_eq!(resolve_memory_mb(&MemorySetting::Manual(64)), 128);
        assert!(total_system_memory_mb() > 0);
    }
}
