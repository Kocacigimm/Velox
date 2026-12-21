//! OS keychain access for secrets that should not live in the SQLite database.

const SERVICE: &str = "velox";
/// Service name used before the app was renamed; secrets are migrated once.
const LEGACY_SERVICE: &str = "velo";

fn read_secret(service: &str, account: &str) -> Option<String> {
    keyring::Entry::new(service, account)
        .ok()?
        .get_password()
        .ok()
        .filter(|k| !k.trim().is_empty())
}

fn entry(account: &str) -> Result<keyring::Entry, keyring::Error> {
    keyring::Entry::new(SERVICE, account)
}

/// Returns the stored secret for an account, migrating pre-rename entries.
pub fn load_key(account: &str) -> Option<String> {
    if let Some(value) = read_secret(SERVICE, account) {
        return Some(value);
    }
    let legacy = read_secret(LEGACY_SERVICE, account)?;
    if let Ok(entry) = entry(account) {
        let _ = entry.set_password(&legacy);
    }
    Some(legacy)
}

/// Stores a secret in the OS keychain. Returns false when no keychain backend
/// is available (the caller then keeps it in the settings database).
pub fn save_key(account: &str, key: &str) -> bool {
    entry(account)
        .and_then(|e| e.set_password(key))
        .is_ok()
}

pub fn delete_key(account: &str) {
    if let Ok(e) = entry(account) {
        let _ = e.delete_credential();
    }
}
