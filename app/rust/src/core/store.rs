use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use directories::ProjectDirs;

use crate::api::types::Settings;
use crate::core::model::{AccountsFile, InstanceRecord};

pub struct Store {
    pub data_dir: PathBuf,
    pub settings_path: PathBuf,
    pub accounts_path: PathBuf,
}

impl Store {
    pub fn new() -> Result<Self> {
        // Reverse-DNS identity, kept in sync with the platform app id
        // (bundle identifier / GTK application id): top.helloswx.qelvo.
        let project = ProjectDirs::from("top", "helloswx", "qelvo")
            .context("cannot determine the Qelvo data directory")?;
        let data_dir = project.data_dir().to_path_buf();
        fs::create_dir_all(&data_dir)?;
        let store = Self {
            settings_path: data_dir.join("settings.json"),
            accounts_path: data_dir.join("accounts.json"),
            data_dir,
        };
        let mut settings = store.load_settings()?;
        if settings.game_root.trim().is_empty() {
            settings.game_root = store
                .data_dir
                .join("minecraft")
                .to_string_lossy()
                .to_string();
            store.save_settings(&settings)?;
        }
        Ok(store)
    }

    pub fn cache_dir(&self) -> PathBuf {
        self.data_dir.join("cache")
    }

    pub fn load_settings(&self) -> Result<Settings> {
        if !self.settings_path.exists() {
            return Ok(Settings::default());
        }
        let raw = fs::read_to_string(&self.settings_path)
            .with_context(|| format!("reading {}", self.settings_path.display()))?;
        let mut settings: Settings = serde_json::from_str(&raw).unwrap_or_default();
        if settings.language.trim().is_empty() {
            settings.language = "zh-CN".to_owned();
        }
        if settings.theme_mode.trim().is_empty() {
            settings.theme_mode = "system".to_owned();
        }
        if settings.download_concurrency == 0 {
            settings.download_concurrency = 16;
        }
        if settings.default_memory_mb < 512 {
            settings.default_memory_mb = 4096;
        }
        if settings.download_mirror.trim().is_empty() {
            settings.download_mirror = "auto".to_owned();
        }
        Ok(settings)
    }

    pub fn save_settings(&self, settings: &Settings) -> Result<()> {
        write_private_json(&self.settings_path, settings)
    }

    pub fn load_accounts(&self) -> Result<AccountsFile> {
        if !self.accounts_path.exists() {
            return Ok(AccountsFile::default());
        }
        let raw = fs::read_to_string(&self.accounts_path)
            .with_context(|| format!("reading {}", self.accounts_path.display()))?;
        Ok(serde_json::from_str(&raw).unwrap_or_default())
    }

    pub fn save_accounts(&self, accounts: &AccountsFile) -> Result<()> {
        write_private_json(&self.accounts_path, accounts)
    }

    pub fn instances_dir(&self, game_root: &Path) -> PathBuf {
        game_root.join("instances")
    }

    pub fn instance_dir(&self, game_root: &Path, id: &str) -> Result<PathBuf> {
        validate_id(id)?;
        Ok(self.instances_dir(game_root).join(id))
    }

    pub fn instance_file(&self, game_root: &Path, id: &str) -> Result<PathBuf> {
        Ok(self.instance_dir(game_root, id)?.join("instance.json"))
    }

    pub fn create_instance_dirs(&self, game_root: &Path, id: &str) -> Result<PathBuf> {
        let dir = self.instance_dir(game_root, id)?;
        for child in [
            "mods",
            "resourcepacks",
            "shaderpacks",
            "saves",
            "logs",
            "config",
            "backups",
        ] {
            fs::create_dir_all(dir.join(child))?;
        }
        Ok(dir)
    }

    pub fn load_instance(&self, game_root: &Path, id: &str) -> Result<InstanceRecord> {
        let path = self.instance_file(game_root, id)?;
        let raw = fs::read_to_string(&path)
            .with_context(|| format!("instance {} does not exist", id))?;
        let record: InstanceRecord = serde_json::from_str(&raw)
            .with_context(|| format!("invalid instance metadata {}", path.display()))?;
        Ok(record)
    }

    pub fn save_instance(&self, game_root: &Path, record: &InstanceRecord) -> Result<()> {
        let path = self.instance_file(game_root, &record.id)?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let raw = serde_json::to_vec_pretty(record)?;
        fs::write(path, raw)?;
        Ok(())
    }

    pub fn list_instances(&self, game_root: &Path) -> Result<Vec<InstanceRecord>> {
        let dir = self.instances_dir(game_root);
        if !dir.exists() {
            fs::create_dir_all(&dir)?;
            return Ok(Vec::new());
        }
        let mut records = Vec::new();
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            if !entry.file_type()?.is_dir() {
                continue;
            }
            let name = entry.file_name();
            let Some(_name) = name.to_str() else { continue };
            let record_path = entry.path().join("instance.json");
            if !record_path.exists() {
                continue;
            }
            let Ok(raw) = fs::read_to_string(&record_path) else {
                continue;
            };
            if let Ok(record) = serde_json::from_str::<InstanceRecord>(&raw) {
                records.push(record);
            }
        }
        records.sort_by(|a, b| {
            b.last_played_at
                .unwrap_or(b.created_at)
                .cmp(&a.last_played_at.unwrap_or(a.created_at))
        });
        Ok(records)
    }

    pub fn unique_instance_id(&self, game_root: &Path, name: &str) -> String {
        let slug: String = name
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_ascii_lowercase()
                } else if c.is_whitespace() || c == '-' || c == '_' {
                    '-'
                } else {
                    '\0'
                }
            })
            .filter(|c| *c != '\0')
            .collect();
        let mut slug = slug.trim_matches('-').to_owned();
        while slug.contains("--") {
            slug = slug.replace("--", "-");
        }
        if slug.is_empty() {
            slug = "instance".to_owned();
        }
        let suffix = uuid::Uuid::new_v4().simple().to_string();
        let suffix = &suffix[..8];
        let mut candidate = format!("{slug}-{suffix}");
        let mut counter = 2;
        while self
            .instances_dir(game_root)
            .join(&candidate)
            .exists()
        {
            candidate = format!("{slug}-{suffix}-{counter}");
            counter += 1;
        }
        candidate
    }
}

pub fn validate_id(id: &str) -> Result<()> {
    if id.is_empty()
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        bail!("invalid instance id: {id}");
    }
    Ok(())
}

#[cfg(unix)]
pub fn write_private_json<T: serde::Serialize>(path: &Path, value: &T) -> Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    {
        let mut file = fs::OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .mode(0o600)
            .open(&tmp)?;
        file.write_all(&serde_json::to_vec_pretty(value)?)?;
        file.sync_all()?;
    }
    fs::rename(&tmp, path)?;
    Ok(())
}

#[cfg(not(unix))]
pub fn write_private_json<T: serde::Serialize>(path: &Path, value: &T) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, serde_json::to_vec_pretty(value)?)?;
    fs::rename(&tmp, path)?;
    Ok(())
}
