use serde::{Deserialize, Serialize};

use crate::api::types::{AccountSummary, InstanceSummary};

pub const SCHEMA_VERSION: u32 = 1;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LoaderRecord {
    pub kind: String,
    pub build: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct InstanceRecord {
    #[serde(default = "default_schema")]
    pub schema: u32,
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub loader: Option<LoaderRecord>,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub java_path: Option<String>,
    #[serde(default = "default_min_memory")]
    pub memory_min_mb: u32,
    #[serde(default = "default_max_memory")]
    pub memory_max_mb: u32,
    #[serde(default)]
    pub jvm_args: Vec<String>,
    #[serde(default)]
    pub game_args: Vec<String>,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub server: Option<String>,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    #[serde(default)]
    pub fullscreen: bool,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub last_played_at: Option<i64>,
}

fn default_schema() -> u32 {
    SCHEMA_VERSION
}

fn default_min_memory() -> u32 {
    1024
}

fn default_max_memory() -> u32 {
    4096
}

impl InstanceRecord {
    pub fn loader_kind(&self) -> String {
        self.loader
            .as_ref()
            .map(|loader| loader.kind.clone())
            .unwrap_or_default()
    }

    pub fn loader_build(&self) -> String {
        self.loader
            .as_ref()
            .map(|loader| loader.build.clone())
            .unwrap_or_default()
    }

    pub fn summary(&self, running: bool, mod_count: u32) -> InstanceSummary {
        InstanceSummary {
            id: self.id.clone(),
            name: self.name.clone(),
            version: self.version.clone(),
            loader_kind: self.loader_kind(),
            loader_build: self.loader_build(),
            icon: self.icon.clone(),
            created_at: self.created_at,
            last_played_at: self.last_played_at,
            running,
            mod_count,
            memory_max_mb: self.memory_max_mb,
            java_path: self.java_path.clone(),
            notes: self.notes.clone(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StoredAccount {
    /// offline | microsoft | yggdrasil | azauth
    pub kind: String,
    pub active: bool,
    #[serde(default)]
    pub api_root: Option<String>,
    pub account: crust_core::authenticator::Account,
}

impl StoredAccount {
    pub fn summary(&self) -> AccountSummary {
        let skin_url = self
            .account
            .profile
            .skins
            .first()
            .map(|skin| skin.url.clone());
        AccountSummary {
            id: self.account.uuid.clone(),
            name: self.account.name.clone(),
            uuid: self.account.uuid.clone(),
            kind: self.kind.clone(),
            skin_url,
            api_root: self.api_root.clone(),
            active: self.active,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct AccountsFile {
    #[serde(default)]
    pub accounts: Vec<StoredAccount>,
}
