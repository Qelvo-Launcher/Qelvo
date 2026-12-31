//! Application paths and Microsoft Client ID configuration.

use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct AppPaths {
    pub data_dir: PathBuf,
    pub config_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub default_game_dir: PathBuf,
}

impl AppPaths {
    pub fn detect() -> Self {
        if let Ok(override_root) = std::env::var("QELVO_HOME") {
            let root = PathBuf::from(override_root);
            return Self::from_root(
                root.join("data"),
                root.join("config"),
                root.join("cache"),
                root.join("games"),
            );
        }
        #[cfg(target_os = "windows")]
        {
            let base = std::env::var_os("APPDATA")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("."));
            let local = std::env::var_os("LOCALAPPDATA")
                .map(PathBuf::from)
                .unwrap_or_else(|| base.clone());
            return Self::from_root(
                base.join("Qelvo"),
                local.join("Qelvo").join("cache"),
                local.join("Qelvo").join("cache"),
                base.join("Qelvo").join("games"),
            );
        }
        #[cfg(target_os = "macos")]
        {
            let home = std::env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("."));
            let support = home.join("Library/Application Support/Qelvo");
            return Self::from_root(
                support.clone(),
                support.clone(),
                home.join("Library/Caches/Qelvo"),
                support.join("games"),
            );
        }
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        {
            let home = std::env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("."));
            let data = std::env::var_os("XDG_DATA_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| home.join(".local/share"));
            let config = std::env::var_os("XDG_CONFIG_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| home.join(".config"));
            let cache = std::env::var_os("XDG_CACHE_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| home.join(".cache"));
            let data_dir = data.join("qelvo");
            Self::from_root(
                data_dir.clone(),
                config.join("qelvo"),
                cache.join("qelvo"),
                data_dir.join("games"),
            )
        }
    }

    pub fn from_root(
        data_dir: PathBuf,
        config_dir: PathBuf,
        cache_dir: PathBuf,
        default_game_dir: PathBuf,
    ) -> Self {
        Self {
            data_dir,
            config_dir,
            cache_dir,
            default_game_dir,
        }
    }

    pub fn settings_file(&self) -> PathBuf {
        self.config_dir.join("settings.json")
    }
    pub fn accounts_file(&self) -> PathBuf {
        self.config_dir.join("accounts.json")
    }
    pub fn authlib_file(&self) -> PathBuf {
        self.config_dir.join("authlib_servers.json")
    }
    pub fn manifest_cache(&self) -> PathBuf {
        self.data_dir
            .join("versions")
            .join("version_manifest_v2.json")
    }
    pub fn logs_dir(&self) -> PathBuf {
        self.data_dir.join("logs")
    }
    pub fn client_id_file(&self) -> PathBuf {
        self.config_dir.join("microsoft.json")
    }

    pub fn ensure(&self) -> Result<()> {
        std::fs::create_dir_all(&self.data_dir)?;
        std::fs::create_dir_all(&self.config_dir)?;
        std::fs::create_dir_all(&self.cache_dir)?;
        std::fs::create_dir_all(self.logs_dir())?;
        Ok(())
    }
}

/// A Microsoft Client ID with provenance, never a borrowed one from another launcher.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClientIdConfig {
    pub client_id: Option<String>,
    pub placeholder: bool,
    pub source: String,
}

#[derive(Clone, Debug, Default, serde::Deserialize, serde::Serialize)]
struct MicrosoftConfigFile {
    client_id: Option<String>,
}

/// Read the Client ID from `QELVO_MS_CLIENT_ID`, then `<config>/microsoft.json`.
/// If neither contains a value the UI shows a clearly marked placeholder state.
pub fn load_client_id(paths: &AppPaths) -> Result<ClientIdConfig> {
    if let Ok(value) = std::env::var("QELVO_MS_CLIENT_ID") {
        let trimmed = value.trim().to_string();
        if !trimmed.is_empty() {
            return Ok(ClientIdConfig {
                client_id: Some(trimmed),
                placeholder: false,
                source: t!("core.config.environment_variable_qelvo_ms_client_id"),
            });
        }
    }
    let file = paths.client_id_file();
    if file.exists() {
        let bytes = std::fs::read(&file)
            .with_context(|| t!("core.accounts.could_not_read", arg0 = (file.display())))?;
        let parsed: MicrosoftConfigFile = serde_json::from_slice(&bytes)
            .context(t!("core.config.microsoft_json_format_error"))?;
        if let Some(id) = parsed
            .client_id
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
        {
            return Ok(ClientIdConfig {
                client_id: Some(id),
                placeholder: false,
                source: t!("core.config.configuration_file", arg0 = (file.display())),
            });
        }
    }
    Ok(ClientIdConfig {
        client_id: None,
        placeholder: true,
        source: t!("app.not_configured"),
    })
}

/// Save a user-provided Client ID into `microsoft.json`.
pub fn save_client_id(paths: &AppPaths, client_id: &str) -> Result<()> {
    let file = paths.client_id_file();
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let config = MicrosoftConfigFile {
        client_id: Some(client_id.trim().to_string()),
    };
    crate::hash::atomic_write(&file, &serde_json::to_vec_pretty(&config)?)
}

/// Return true when the path is inside `base` (after canonicalizing existing parts).
pub fn path_is_within(base: &Path, candidate: &Path) -> bool {
    match (base.canonicalize(), candidate.canonicalize()) {
        (Ok(b), Ok(c)) => c.starts_with(b),
        _ => candidate.starts_with(base),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_id_placeholder_and_file_loading() {
        let dir = std::env::temp_dir().join(format!("qelvo-config-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let paths = AppPaths::from_root(
            dir.join("data"),
            dir.join("config"),
            dir.join("cache"),
            dir.join("games"),
        );
        let config = load_client_id(&paths).unwrap();
        assert!(config.placeholder);
        assert!(config.client_id.is_none());
        save_client_id(&paths, " 12345678-aaaa-bbbb-cccc-1234567890ab ").unwrap();
        let config = load_client_id(&paths).unwrap();
        assert!(!config.placeholder);
        assert_eq!(
            config.client_id.as_deref(),
            Some("12345678-aaaa-bbbb-cccc-1234567890ab")
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
