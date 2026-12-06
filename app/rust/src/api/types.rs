use serde::{Deserialize, Serialize};

/// User-facing settings. Kept as plain JSON so it stays easy to inspect and
/// migrate. Secrets (CurseForge / Modrinth tokens) are stored in the same file
/// with restrictive permissions on Unix; move them to the OS keychain before a
/// stable release.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Settings {
    pub game_root: String,
    pub language: String,
    pub theme_mode: String,
    pub seed_color: Option<u32>,
    pub download_concurrency: u32,
    pub default_memory_mb: u32,
    pub default_java: Option<String>,
    #[serde(default)]
    pub default_jvm_args: Vec<String>,
    pub close_on_launch: bool,
    pub curseforge_api_key: Option<String>,
    pub modrinth_token: Option<String>,
    pub show_snapshots: bool,
    pub show_old_versions: bool,
    #[serde(default = "default_download_mirror")]
    pub download_mirror: String,
    pub max_concurrent_tasks: u32,
}

fn default_download_mirror() -> String {
    "auto".to_owned()
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            game_root: String::new(),
            language: "zh-CN".to_owned(),
            theme_mode: "system".to_owned(),
            seed_color: None,
            download_concurrency: 16,
            default_memory_mb: 4096,
            default_java: None,
            default_jvm_args: Vec::new(),
            close_on_launch: false,
            curseforge_api_key: None,
            modrinth_token: None,
            show_snapshots: true,
            show_old_versions: true,
            download_mirror: default_download_mirror(),
            max_concurrent_tasks: 4,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct AppSnapshot {
    pub data_dir: String,
    pub game_root: String,
    pub instances: Vec<InstanceSummary>,
    pub accounts: Vec<AccountSummary>,
    pub settings: Settings,
    pub running_instances: Vec<String>,
    pub version: String,
    pub os: String,
    pub arch: String,
}

#[derive(Clone, Debug, Default)]
pub struct InstanceSummary {
    pub id: String,
    pub name: String,
    pub version: String,
    pub loader_kind: String,
    pub loader_build: String,
    pub icon: Option<String>,
    pub created_at: i64,
    pub last_played_at: Option<i64>,
    pub running: bool,
    pub mod_count: u32,
    pub memory_max_mb: u32,
    pub java_path: Option<String>,
    pub notes: String,
}

#[derive(Clone, Debug, Default)]
pub struct InstanceDetail {
    pub summary: InstanceSummary,
    pub game_dir: String,
    pub java_path: Option<String>,
    pub memory_min_mb: u32,
    pub memory_max_mb: u32,
    pub jvm_args: Vec<String>,
    pub game_args: Vec<String>,
    pub notes: String,
    pub server: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub fullscreen: bool,
    pub log_path: String,
}

#[derive(Clone, Debug, Default)]
pub struct CreateInstanceRequest {
    pub name: String,
    pub version: String,
    pub loader_kind: String,
    pub loader_build: String,
    pub icon: Option<String>,
    pub memory_max_mb: u32,
}

#[derive(Clone, Debug, Default)]
pub struct UpdateInstanceRequest {
    pub id: String,
    pub name: Option<String>,
    pub version: Option<String>,
    pub loader_kind: Option<String>,
    pub loader_build: Option<String>,
    pub icon: Option<String>,
    pub java_path: Option<String>,
    pub clear_java_path: bool,
    pub memory_min_mb: Option<u32>,
    pub memory_max_mb: Option<u32>,
    pub jvm_args: Option<Vec<String>>,
    pub game_args: Option<Vec<String>>,
    pub notes: Option<String>,
    pub server: Option<String>,
    pub clear_server: bool,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub fullscreen: Option<bool>,
}

#[derive(Clone, Debug, Default)]
pub struct AccountSummary {
    pub id: String,
    pub name: String,
    pub uuid: String,
    pub kind: String,
    pub skin_url: Option<String>,
    pub api_root: Option<String>,
    pub active: bool,
}

#[derive(Clone, Debug, Default)]
pub struct VersionInfo {
    pub id: String,
    pub kind: String,
    pub release_time: String,
    pub url: String,
}

#[derive(Clone, Debug, Default)]
pub struct LoaderBuildInfo {
    pub kind: String,
    pub version: String,
    pub game_version: String,
    pub stable: bool,
}

#[derive(Clone, Debug, Default)]
pub struct ModItem {
    pub file_name: String,
    pub name: String,
    pub version: String,
    pub loader: String,
    pub description: String,
    pub enabled: bool,
    pub size: i64,
    pub icon_path: Option<String>,
    pub mod_id: Option<String>,
    pub authors: Vec<String>,
    pub dependencies: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct PackItem {
    pub file_name: String,
    pub name: String,
    pub description: String,
    pub icon_path: Option<String>,
    pub enabled: bool,
    pub size: i64,
}

#[derive(Clone, Debug, Default)]
pub struct WorldItem {
    pub folder: String,
    pub name: String,
    pub size: i64,
    pub last_modified: i64,
    pub icon_path: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct ScreenshotItem {
    pub file_name: String,
    pub path: String,
    pub size: i64,
    pub last_modified: i64,
}

#[derive(Clone, Debug, Default)]
pub struct ContentHit {
    pub id: String,
    pub slug: String,
    pub title: String,
    pub description: String,
    pub author: String,
    pub downloads: i64,
    pub icon_url: Option<String>,
    pub categories: Vec<String>,
    pub game_versions: Vec<String>,
    pub project_type: String,
}

#[derive(Clone, Debug, Default)]
pub struct ContentDependency {
    pub project_id: Option<String>,
    pub version_id: Option<String>,
    pub dependency_type: String,
}

/// A required prerequisite resolved against a specific instance. The UI uses
/// this to show which prerequisites are already installed and to install the
/// missing ones directly, without sending the user back to search.
#[derive(Clone, Debug, Default)]
pub struct DependencyInfo {
    pub source: String,
    pub project_id: String,
    pub version_id: String,
    pub name: String,
    pub version_number: String,
    pub file_name: String,
    pub download_url: String,
    pub sha1: String,
    pub file_size: i64,
    pub dependency_type: String,
    pub installed: bool,
    pub installed_version: String,
    pub installed_version_id: String,
    pub installed_file_name: String,
    pub installable: bool,
}

/// One prerequisite project and the versions the user can choose from.
#[derive(Clone, Debug, Default)]
pub struct DependencyGroup {
    pub dependency: DependencyInfo,
    pub versions: Vec<DependencyInfo>,
}

#[derive(Clone, Debug, Default)]
pub struct ImportedMods {
    pub count: u32,
    pub file_names: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct TerracottaConfigInfo {
    pub binary_path: Option<String>,
    pub public_nodes: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct TerracottaMemberInfo {
    pub machine_id: String,
    pub name: String,
    pub vendor: String,
    pub kind: String,
}

#[derive(Clone, Debug, Default)]
pub struct TerracottaStatus {
    pub installed: bool,
    pub running: bool,
    pub starting: bool,
    pub busy: bool,
    pub installing: bool,
    pub download_progress: Option<f64>,
    /// idle | waiting | host-scanning | host-starting | host-ok |
    /// guest-connecting | guest-starting | guest-ok | exception
    pub state: String,
    pub version: Option<String>,
    pub room: Option<String>,
    pub url: Option<String>,
    pub difficulty: Option<String>,
    pub exception_type: Option<u32>,
    pub members: Vec<TerracottaMemberInfo>,
    pub binary_path: Option<String>,
    pub error: Option<String>,
    pub log_tail: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct ContentVersion {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub version_number: String,
    pub game_versions: Vec<String>,
    pub loaders: Vec<String>,
    pub download_url: String,
    pub file_name: String,
    pub sha1: String,
    pub file_size: i64,
    pub dependencies: Vec<ContentDependency>,
}

#[derive(Clone, Debug, Default)]
pub struct ModUpdate {
    pub file_name: String,
    pub name: String,
    pub current_version: String,
    pub latest_version: String,
    pub download_url: String,
    pub sha1: String,
    pub project_id: String,
    pub dependencies: Vec<ContentDependency>,
}

#[derive(Clone, Debug, Default)]
pub struct JavaInfo {
    pub path: String,
    pub version: String,
    pub vendor: String,
    pub arch: String,
    pub major: u32,
}

#[derive(Clone, Debug, Default)]
pub struct ServerStatusInfo {
    pub host: String,
    pub port: u16,
    pub online: bool,
    pub players: i64,
    pub max_players: i64,
    pub version: String,
    pub motd: String,
    pub latency_ms: i64,
    pub icon_data_url: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct DeviceCodeInfo {
    pub flow_id: String,
    pub user_code: String,
    pub verification_uri: String,
    pub verification_uri_complete: String,
    pub expires_in: i64,
    pub message: String,
}

#[derive(Clone, Debug, Default)]
pub struct ImportResult {
    pub instance_id: String,
    pub task_id: String,
    pub name: String,
}

#[derive(Clone, Debug, Default)]
pub struct TaskFileInfo {
    /// Display name, usually the file name.
    pub name: String,
    /// Absolute path, also used as the identity when merging updates.
    pub path: String,
    pub current: i64,
    pub total: i64,
    pub done: bool,
}

#[derive(Clone, Debug, Default)]
pub struct TaskInfo {
    pub id: String,
    pub kind: String,
    /// Instance this task belongs to, when the task is instance-scoped.
    pub instance_id: Option<String>,
    pub title: String,
    pub status: String,
    pub current: i64,
    pub total: i64,
    pub message: String,
    pub error: Option<String>,
    pub started_at: i64,
    pub finished_at: Option<i64>,
    /// Current download speed in bytes per second.
    pub speed: f64,
    /// Files announced by the active download stage with per-file progress.
    pub files: Vec<TaskFileInfo>,
}

#[derive(Clone, Debug, Default)]
pub struct CoreEvent {
    /// task | log | instances | accounts | toast | state
    pub kind: String,
    pub task_id: Option<String>,
    pub instance_id: Option<String>,
    pub current: i64,
    pub total: i64,
    pub message: String,
    /// info | warning | error | success
    pub level: String,
    pub done: bool,
}

#[derive(Clone, Debug, Default)]
pub struct InstanceFiles {
    pub mods: Vec<ModItem>,
    pub resource_packs: Vec<PackItem>,
    pub shader_packs: Vec<PackItem>,
    pub worlds: Vec<WorldItem>,
    pub screenshots: Vec<ScreenshotItem>,
}
