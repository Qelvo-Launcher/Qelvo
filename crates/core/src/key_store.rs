//! System keyring storage for refresh tokens and proxy passwords.
//!
//! On Linux without a secret service (no D-Bus keyring daemon), calls fail
//! explicitly and the UI keeps only an in-memory login. There is deliberately
//! no plaintext fallback.

use anyhow::{Context, Result};
use std::collections::HashMap;
use std::sync::Mutex;

pub const KEYRING_SERVICE: &str = "qelvo";

pub trait SecretStore: Send + Sync {
    fn save(&self, key: &str, secret: &str) -> Result<()>;
    fn load(&self, key: &str) -> Result<Option<String>>;
    fn delete(&self, key: &str) -> Result<()>;
    fn available(&self) -> bool;
    fn backend_name(&self) -> &'static str;
}

/// Operating-system keyring via the `keyring` crate.
pub struct SystemKeyring {
    service: String,
}

impl SystemKeyring {
    pub fn new() -> Self {
        Self {
            service: KEYRING_SERVICE.to_string(),
        }
    }

    pub fn with_service(service: impl Into<String>) -> Self {
        Self {
            service: service.into(),
        }
    }
}

impl Default for SystemKeyring {
    fn default() -> Self {
        Self::new()
    }
}

impl SecretStore for SystemKeyring {
    fn save(&self, key: &str, secret: &str) -> Result<()> {
        let entry = keyring::Entry::new(&self.service, key).context("无法访问系统密钥环")?;
        entry.set_password(secret).context("写入系统密钥环失败")
    }

    fn load(&self, key: &str) -> Result<Option<String>> {
        let entry = keyring::Entry::new(&self.service, key).context("无法访问系统密钥环")?;
        match entry.get_password() {
            Ok(secret) => Ok(Some(secret)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(error) => Err(error).context("读取系统密钥环失败"),
        }
    }

    fn delete(&self, key: &str) -> Result<()> {
        let entry = keyring::Entry::new(&self.service, key).context("无法访问系统密钥环")?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(error) => Err(error).context("删除系统密钥环条目失败"),
        }
    }

    fn available(&self) -> bool {
        let probe = format!("qelvo-probe-{}", std::process::id());
        match self.save(&probe, "ok") {
            Ok(()) => {
                let _ = self.delete(&probe);
                true
            }
            Err(_) => false,
        }
    }

    fn backend_name(&self) -> &'static str {
        "system-keyring"
    }
}

/// In-memory store used when no system keyring service exists. Its contents
/// vanish when the application exits; it never writes plaintext files.
#[derive(Default)]
pub struct MemorySecretStore {
    entries: Mutex<HashMap<String, String>>,
}

impl SecretStore for MemorySecretStore {
    fn save(&self, key: &str, secret: &str) -> Result<()> {
        self.entries
            .lock()
            .unwrap()
            .insert(key.to_string(), secret.to_string());
        Ok(())
    }

    fn load(&self, key: &str) -> Result<Option<String>> {
        Ok(self.entries.lock().unwrap().get(key).cloned())
    }

    fn delete(&self, key: &str) -> Result<()> {
        self.entries.lock().unwrap().remove(key);
        Ok(())
    }

    fn available(&self) -> bool {
        true
    }

    fn backend_name(&self) -> &'static str {
        "memory"
    }
}

/// Storage facade that selects the system keyring when available, otherwise
/// keeps secrets in memory and exposes that fact to the UI.
pub struct SecretStorage {
    system: SystemKeyring,
    memory: MemorySecretStore,
    system_available: bool,
}

impl SecretStorage {
    pub fn detect() -> Self {
        let system = SystemKeyring::new();
        let system_available = system.available();
        Self {
            system,
            memory: MemorySecretStore::default(),
            system_available,
        }
    }

    pub fn system_available(&self) -> bool {
        self.system_available
    }

    pub fn warning_message(&self) -> Option<&'static str> {
        if self.system_available {
            None
        } else {
            Some(
                "未检测到系统密钥环服务：登录状态只保存在本次运行的内存中，关闭启动器后需要重新登录。不会退回明文保存。",
            )
        }
    }

    fn store(&self) -> &dyn SecretStore {
        if self.system_available {
            &self.system
        } else {
            &self.memory
        }
    }

    pub fn save(&self, key: &str, secret: &str) -> Result<()> {
        self.store().save(key, secret)
    }

    pub fn load(&self, key: &str) -> Result<Option<String>> {
        self.store().load(key)
    }

    pub fn delete(&self, key: &str) -> Result<()> {
        self.store().delete(key)
    }

    pub fn backend_name(&self) -> &'static str {
        self.store().backend_name()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_store_roundtrip() {
        let store = MemorySecretStore::default();
        store.save("refresh/uuid", "secret-token").unwrap();
        assert_eq!(
            store.load("refresh/uuid").unwrap().as_deref(),
            Some("secret-token")
        );
        store.delete("refresh/uuid").unwrap();
        assert!(store.load("refresh/uuid").unwrap().is_none());
    }

    #[test]
    fn storage_falls_back_to_memory_with_warning_when_needed() {
        let storage = SecretStorage {
            system: SystemKeyring::new(),
            memory: MemorySecretStore::default(),
            system_available: false,
        };
        storage.save("k", "v").unwrap();
        assert_eq!(storage.load("k").unwrap().as_deref(), Some("v"));
        assert_eq!(storage.backend_name(), "memory");
        assert!(storage.warning_message().is_some());
    }
}
