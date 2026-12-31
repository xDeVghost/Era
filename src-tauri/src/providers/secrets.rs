use crate::db::Database;

const SERVICE_NAME: &str = "com.era.player";

/// Stores a secret in the OS keyring (Windows Credential Manager / Linux Secret Service)
/// with a safe SQLite fallback if the OS keyring is unavailable.
pub fn set_secret(db: &Database, key: &str, value: &str) -> Result<(), String> {
    if let Ok(entry) = keyring::Entry::new(SERVICE_NAME, key) {
        if entry.set_password(value).is_ok() {
            // Remove any stale fallback copy
            let _ = db.set_setting_json(&format!("secret_fb:{key}"), &String::new());
            return Ok(());
        }
    }
    db.set_setting_json(&format!("secret_fb:{key}"), &value.to_string())
}

pub fn get_secret(db: &Database, key: &str) -> Option<String> {
    if let Ok(entry) = keyring::Entry::new(SERVICE_NAME, key) {
        if let Ok(val) = entry.get_password() {
            if !val.is_empty() {
                return Some(val);
            }
        }
    }
    db.get_setting_json::<String>(&format!("secret_fb:{key}"))
        .filter(|s| !s.is_empty())
}

pub fn delete_secret(db: &Database, key: &str) {
    if let Ok(entry) = keyring::Entry::new(SERVICE_NAME, key) {
        let _ = entry.delete_credential();
    }
    let _ = db.set_setting_json(&format!("secret_fb:{key}"), &String::new());
}
