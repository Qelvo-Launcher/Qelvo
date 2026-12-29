//! Persistent and transient UI state models.

use qelvo_core::curseforge::CurseForgeMod;
use qelvo_core::download::{CancellationToken, DownloadProgress};
use qelvo_core::modrinth::{ModrinthProject, ModrinthVersion, ProjectType, SearchHit};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AccountKind {
    Microsoft,
    Offline,
    Authlib { server: String },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AccountRecord {
    pub id: String,
    pub username: String,
    pub uuid: String,
    pub kind: AccountKind,
    #[serde(default)]
    pub skin_model: String,
    #[serde(default)]
    pub skin_path: Option<std::path::PathBuf>,
    #[serde(default)]
    pub xuid: Option<String>,
    #[serde(skip)]
    pub access_token: String,
    #[serde(skip)]
    pub refresh_token: String,
}

impl AccountRecord {
    pub fn is_microsoft(&self) -> bool {
        self.kind == AccountKind::Microsoft
    }
    pub fn kind_label(&self) -> &'static str {
        use crate::i18n as t;
        match &self.kind {
            AccountKind::Microsoft => t::ACCOUNTS_KIND_MSA,
            AccountKind::Offline => t::ACCOUNTS_KIND_OFFLINE,
            AccountKind::Authlib { .. } => t::ACCOUNTS_KIND_AUTHLIB,
        }
    }
    pub fn to_core(&self) -> qelvo_core::accounts::MinecraftAccount {
        qelvo_core::accounts::MinecraftAccount {
            username: self.username.clone(),
            uuid: self.uuid.clone(),
            access_token: self.access_token.clone(),
            refresh_token: self.refresh_token.clone(),
            xuid: self.xuid.clone().unwrap_or_default(),
            user_type: if self.kind == AccountKind::Microsoft {
                "msa".into()
            } else {
                "legacy".into()
            },
            skin_model: self.skin_model.clone(),
            skins: Vec::new(),
            capes: Vec::new(),
            offline: matches!(self.kind, AccountKind::Offline),
            authlib_server: match &self.kind {
                AccountKind::Authlib { server } => Some(server.clone()),
                _ => None,
            },
        }
    }
    pub fn from_core(account: &qelvo_core::accounts::MinecraftAccount) -> Self {
        let kind = if let Some(server) = &account.authlib_server {
            AccountKind::Authlib {
                server: server.clone(),
            }
        } else if account.offline {
            AccountKind::Offline
        } else {
            AccountKind::Microsoft
        };
        Self {
            id: format!("acct-{}", qelvo_core::instances::now_millis()),
            username: account.username.clone(),
            uuid: account.uuid.clone(),
            kind,
            skin_model: account.skin_model.clone(),
            skin_path: None,
            xuid: (!account.xuid.is_empty()).then(|| account.xuid.clone()),
            access_token: account.access_token.clone(),
            refresh_token: account.refresh_token.clone(),
        }
    }
}

pub struct LoginDialog {
    pub user_code: Option<String>,
    pub verification_url: String,
    pub status: String,
    pub failure: Option<crate::runtime::LoginFailure>,
    pub cancel: CancellationToken,
    pub waiting: bool,
    pub expires_at: Option<std::time::Instant>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum JobState {
    Running,
    Done(String),
    Failed(String),
    Cancelled,
}

pub struct DownloadJob {
    pub id: u64,
    pub title: String,
    pub progress: DownloadProgress,
    pub state: JobState,
    pub cancel: CancellationToken,
    pub target_instance: Option<String>,
    pub retry: Option<Box<dyn Fn(u64, CancellationToken) -> crate::runtime::Command>>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ProjectSource {
    Modrinth,
    CurseForge,
}

pub struct ProjectDetailState {
    pub request_id: u64,
    pub source: ProjectSource,
    pub project: Option<ModrinthProject>,
    pub versions: Vec<ModrinthVersion>,
    pub selected_version: usize,
    pub loading: bool,
    pub error: Option<String>,
    pub curse_mod: Option<CurseForgeMod>,
    pub curse_files: Vec<qelvo_core::curseforge::CurseForgeModFile>,
    pub project_type: ProjectType,
    pub selected_file: usize,
}

#[derive(Default)]
pub struct ModpackState {
    pub path: String,
    pub info: Option<qelvo_core::modpack::ModpackInfo>,
    pub status: String,
    pub installing: bool,
}

#[derive(Default)]
pub struct SearchState {
    pub loading: bool,
    pub error: Option<String>,
    pub status: Option<String>,
    pub hits: Vec<SearchHit>,
    pub total_hits: u32,
    pub page: u32,
    pub query_sent: String,
    pub source: String,
    pub curse_hits: Vec<CurseForgeMod>,
    pub request_id: u64,
    pub sort: u8,
}

pub struct LogState {
    pub lines: Vec<String>,
    pub max_lines: usize,
    pub game_running: bool,
    pub last_exit: Option<i32>,
    pub crash: Option<qelvo_core::crash::CrashReport>,
    pub auto_scroll: bool,
    pub wrap: bool,
    pub always_on_top: bool,
    pub log_path: Option<String>,
    pub game_pid: Option<u32>,
}

pub fn load_json<T: for<'de> Deserialize<'de>>(path: &std::path::Path) -> Option<T> {
    let bytes = std::fs::read(path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

pub fn save_json<T: Serialize>(path: &std::path::Path, value: &T) -> anyhow::Result<()> {
    qelvo_core::hash::atomic_write(path, &serde_json::to_vec_pretty(value)?)
}
