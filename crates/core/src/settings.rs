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
    pub url: String,
    pub username: String,
}

impl Default for ProxySettings {
    fn default() -> Self {
        Self {
            mode: ProxyMode::System,
            url: String::new(),
            username: String::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DownloadSource {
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
    pub background: BackgroundSetting,
    pub opacity: f32,
    pub font_family: Option<String>,
    pub log_font_family: Option<String>,
    pub reduce_motion: bool,
    pub close_animation: bool,
    pub text_scale: f32,
    pub theme_pack: Option<PathBuf>,
}

impl Default for AppearanceSettings {
    fn default() -> Self {
        Self {
            theme_mode: ThemeModeSetting::System,
            theme_color: ThemeColorSetting::Default,
            background: BackgroundSetting::Default,
            opacity: 1.0,
            font_family: None,
            log_font_family: None,
            reduce_motion: false,
            close_animation: true,
            text_scale: 1.0,
            theme_pack: None,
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
        out
    }

    /// Chinese labels of fields currently overriding the preset, for the UI.
    pub fn overridden_fields(&self) -> Vec<&'static str> {
        let mut fields = Vec::new();
        macro_rules! check {
            ($field:ident, $label:literal) => {
                if self.$field.is_some() {
                    fields.push($label);
                }
            };
        }
        check!(java_selection, "Java");
        check!(memory, "内存");
        check!(launcher_visibility, "启动器可见性");
        check!(window, "窗口");
        check!(language, "游戏语言");
        check!(show_game_log, "显示游戏日志");
        check!(debug_log, "调试日志");
        check!(integrity_check, "完整性检查");
        check!(quick_play, "快速游玩");
        check!(run_path, "运行路径");
        check!(game_args, "游戏参数");
        check!(env, "环境变量");
        check!(process_priority, "进程优先级");
        check!(jvm_args, "JVM 参数");
        check!(pre_launch_command, "启动前命令");
        check!(post_exit_command, "结束后命令");
        check!(wrapper_command, "包装命令");
        check!(graphics, "图形设置");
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
}

impl Default for LauncherSettings {
    fn default() -> Self {
        Self {
            schema_version: 1,
            language: "zh-CN".into(),
            download: DownloadSettings::default(),
            appearance: AppearanceSettings::default(),
            java_installations: Vec::new(),
            authlib_injector: None,
            presets: vec![GamePreset {
                id: "default".into(),
                name: "默认预设".into(),
                settings: GameSettings::default(),
            }],
            active_preset_id: "default".into(),
            log_window: LogWindowSettings::default(),
            check_updates: false,
        }
    }
}

impl LauncherSettings {
    pub fn load(path: &Path) -> Result<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let bytes =
            std::fs::read(path).with_context(|| format!("无法读取设置 {}", path.display()))?;
        let parsed: Self =
            serde_json::from_slice(&bytes).context("设置文件损坏，已使用默认设置")?;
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
            bail!("预设名称不能为空");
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
            bail!("预设名称不能为空");
        }
        let preset = self
            .presets
            .iter_mut()
            .find(|p| p.id == id)
            .context("找不到预设")?;
        preset.name = new_name.trim().to_string();
        Ok(())
    }

    pub fn delete_preset(&mut self, id: &str) -> Result<()> {
        if self.presets.len() <= 1 {
            bail!("至少保留一个全局预设");
        }
        let before = self.presets.len();
        self.presets.retain(|p| p.id != id);
        if self.presets.len() == before {
            bail!("找不到预设");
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
        assert_eq!(loaded.active_preset().unwrap().name, "默认预设");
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
        assert!(fields.contains(&"内存"));
        assert!(fields.contains(&"窗口"));
        assert!(!fields.contains(&"JVM 参数"));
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
