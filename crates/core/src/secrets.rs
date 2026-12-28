//! Secret storage: the OS keychain when there is one, the plaintext settings
//! file otherwise. `Settings` decides which values are secret; this module only
//! moves strings in and out, so a headless host (or a test) can use a store
//! that keeps nothing.
//!
//! Accounts are stable names such as `key:DEEPSEEK_API_KEY`, `email:password`
//! or `google:refresh_token`. They must not contain the secret itself.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

/// Keychain service under which every account is filed.
const SERVICE: &str = "maddylab";
/// The earlier fork name filed accounts under `studybot`. Reads and deletes
/// look there too, so keys saved before the rename keep working; new writes
/// go to `SERVICE`.
#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
const LEGACY_SERVICES: &[&str] = &["studybot"];

/// Where secrets go. `Os` is the platform keychain; `Memory` and `None` exist
/// so tests and headless hosts never reach the user's real credentials.
#[derive(Clone)]
pub struct Secrets {
    backend: Backend,
}

#[derive(Clone)]
enum Backend {
    #[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
    Os,
    Memory(Arc<Mutex<BTreeMap<String, String>>>),
    None,
}

impl Secrets {
    /// The platform keychain, or a store that keeps nothing on a target
    /// without one.
    pub fn os() -> Self {
        #[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
        {
            Self {
                backend: Backend::Os,
            }
        }
        #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
        {
            Self::none()
        }
    }

    /// Settings stay in the TOML file, as on a headless host. `get` reports
    /// that no keychain is available, so nothing is stripped from the file.
    pub fn none() -> Self {
        Self {
            backend: Backend::None,
        }
    }

    /// A keychain in memory, so a test can prove the migration without
    /// touching the user's credentials.
    pub fn memory() -> Self {
        Self {
            backend: Backend::Memory(Arc::default()),
        }
    }

    /// The stored value, `Ok(None)` when the account is empty, or `Err` when
    /// this store cannot be read.
    pub(crate) fn get(&self, account: &str) -> Result<Option<String>, ()> {
        match &self.backend {
            #[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
            Backend::Os => {
                let entry = keyring::Entry::new(SERVICE, account).map_err(|_| ())?;
                match entry.get_password() {
                    Ok(value) => Ok(Some(value)),
                    Err(keyring::Error::NoEntry) => {
                        // A missing entry under an earlier name is the same as
                        // no entry; an unreadable one is not worth failing the
                        // load over.
                        for service in LEGACY_SERVICES {
                            let Ok(entry) = keyring::Entry::new(service, account) else {
                                continue;
                            };
                            if let Ok(value) = entry.get_password() {
                                return Ok(Some(value));
                            }
                        }
                        Ok(None)
                    }
                    Err(_) => Err(()),
                }
            }
            Backend::Memory(values) => Ok(values
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .get(account)
                .cloned()),
            Backend::None => Err(()),
        }
    }

    pub(crate) fn set(&self, account: &str, value: &str) -> Result<(), ()> {
        match &self.backend {
            #[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
            Backend::Os => keyring::Entry::new(SERVICE, account)
                .and_then(|entry| entry.set_password(value))
                .map_err(|_| ()),
            Backend::Memory(values) => {
                values
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .insert(account.to_string(), value.to_string());
                Ok(())
            }
            Backend::None => Err(()),
        }
    }

    pub(crate) fn delete(&self, account: &str) -> Result<(), ()> {
        match &self.backend {
            #[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
            Backend::Os => {
                let result = match keyring::Entry::new(SERVICE, account) {
                    Ok(entry) => match entry.delete_credential() {
                        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
                        Err(_) => Err(()),
                    },
                    Err(_) => Err(()),
                };
                // A stale entry under an earlier name is harmless once the
                // current one is gone, so removing it is best effort.
                for service in LEGACY_SERVICES {
                    if let Ok(entry) = keyring::Entry::new(service, account) {
                        let _ = entry.delete_credential();
                    }
                }
                result
            }
            Backend::Memory(values) => {
                values
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .remove(account);
                Ok(())
            }
            Backend::None => Err(()),
        }
    }
}

#[cfg(all(
    test,
    any(target_os = "windows", target_os = "macos", target_os = "linux")
))]
mod tests {
    use super::*;

    #[test]
    fn memory_round_trips_and_forgets() {
        let store = Secrets::memory();
        assert_eq!(store.get("key:A"), Ok(None));
        store.set("key:A", "secret").unwrap();
        assert_eq!(store.get("key:A"), Ok(Some("secret".into())));
        store.delete("key:A").unwrap();
        assert_eq!(store.get("key:A"), Ok(None));
        store.delete("key:A").unwrap();
    }

    #[test]
    fn a_store_that_keeps_nothing_reports_unavailable() {
        let store = Secrets::none();
        assert!(store.get("key:A").is_err());
        assert!(store.set("key:A", "secret").is_err());
    }
}
