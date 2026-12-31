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
        let entry = keyring::Entry::new(&self.service, key)
            .context(t!("core.keystore.could_not_access_the_system_keyring"))?;
        entry
            .set_password(secret)
            .context(t!("core.keystore.failed_to_write_to_the_system"))
    }

    fn load(&self, key: &str) -> Result<Option<String>> {
        let entry = keyring::Entry::new(&self.service, key)
            .context(t!("core.keystore.could_not_access_the_system_keyring"))?;
        match entry.get_password() {
            Ok(secret) => Ok(Some(secret)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(error) => Err(error).context(t!("core.keystore.failed_to_read_from_the_system")),
        }
    }

    fn delete(&self, key: &str) -> Result<()> {
        let entry = keyring::Entry::new(&self.service, key)
            .context(t!("core.keystore.could_not_access_the_system_keyring"))?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(error) => {
                Err(error).context(t!("core.keystore.failed_to_delete_the_system_keyring"))
            }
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

    pub fn warning_message(&self) -> Option<String> {
        if self.system_available {
            None
        } else {
            Some(t!("diagnostics.no_keyring_body"))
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
