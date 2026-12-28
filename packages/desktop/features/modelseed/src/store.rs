//! Persistent account/settings storage and process-wide runtime credential snapshot.

use std::sync::{Mutex, OnceLock};

use crate::types::{ApiRouteMode, ModelseedSession, ModelseedSettings, RuntimeCredentials, StoredAccount};

static RUNTIME_CREDS: OnceLock<Mutex<Option<RuntimeCredentials>>> = OnceLock::new();

fn runtime_slot() -> &'static Mutex<Option<RuntimeCredentials>> {
    RUNTIME_CREDS.get_or_init(|| Mutex::new(None))
}

/// Process-wide active ModelSeed credentials for sidecar `opencode-cli.exe` env injection.
pub fn runtime_credentials() -> Option<RuntimeCredentials> {
    runtime_slot()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
}

pub fn set_runtime_credentials(creds: Option<RuntimeCredentials>) {
    if let Ok(mut guard) = runtime_slot().lock() {
        *guard = creds;
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use std::fs;
    use std::path::{Path, PathBuf};

    use serde_json::{Value, json};

    use super::*;

    pub fn data_dir() -> Option<PathBuf> {
        #[cfg(windows)]
        let base = std::env::var_os("APPDATA")
            .or_else(|| std::env::var_os("LOCALAPPDATA"))
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("USERPROFILE").map(|h| PathBuf::from(h).join("AppData").join("Roaming")));

        #[cfg(not(windows))]
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")));

        let dir = base?.join("modelseed-opencode");
        fs::create_dir_all(&dir).ok();
        Some(dir)
    }

    fn write_json_atomic(path: &Path, val: &Value) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|_| "storage_unavailable".to_owned())?;
        }
        let tmp = path.with_extension("tmp");
        let bytes = serde_json::to_vec_pretty(val).map_err(|_| "storage_unavailable".to_owned())?;
        fs::write(&tmp, bytes).map_err(|_| "storage_unavailable".to_owned())?;
        #[cfg(windows)]
        fs::remove_file(path).ok();
        fs::rename(&tmp, path).map_err(|_| "storage_unavailable".to_owned())
    }

    pub fn load_account() -> Option<StoredAccount> {
        let path = data_dir()?.join("account.json");
        let raw = fs::read(&path).ok()?;
        let v: Value = serde_json::from_slice(&raw).ok()?;
        let s = v.get("session")?;
        let access_token = s.get("access_token")?.as_str()?.to_owned();
        let refresh_token = s.get("refresh_token")?.as_str()?.to_owned();
        let access_expires_at = s.get("access_expires_at")?.as_i64()?;
        let session_id = s.get("session_id")?.as_str()?.to_owned();
        let session_expires_at = s.get("session_expires_at")?.as_i64()?;
        let user_id = s.get("user_id")?.as_i64()?;
        let device_id = v.get("device_id")?.as_str()?.to_owned();
        let api_key = v.get("api_key")?.as_str()?.to_owned();
        let key_expires_at = v.get("key_expires_at")?.as_i64()?;
        if access_token.is_empty() || api_key.is_empty() || device_id.is_empty() {
            return None;
        }
        Some(StoredAccount {
            device_id,
            api_key,
            key_expires_at,
            pending_ack: v
                .get("pending_ack")
                .and_then(Value::as_str)
                .filter(|x| !x.is_empty())
                .map(str::to_owned),
            selected_model: v
                .get("selected_model")
                .and_then(Value::as_str)
                .filter(|x| !x.is_empty())
                .map(str::to_owned),
            session: ModelseedSession {
                access_token,
                refresh_token,
                access_expires_at,
                session_id,
                session_expires_at,
                user_id,
            },
        })
    }

    pub fn save_account(acc: &StoredAccount) -> Result<(), String> {
        let path = data_dir()
            .ok_or_else(|| "storage_unavailable".to_owned())?
            .join("account.json");
        let val = json!({
            "device_id": acc.device_id,
            "api_key": acc.api_key,
            "key_expires_at": acc.key_expires_at,
            "pending_ack": acc.pending_ack,
            "selected_model": acc.selected_model,
            "session": {
                "access_token": acc.session.access_token,
                "refresh_token": acc.session.refresh_token,
                "access_expires_at": acc.session.access_expires_at,
                "session_id": acc.session.session_id,
                "session_expires_at": acc.session.session_expires_at,
                "user_id": acc.session.user_id,
            }
        });
        write_json_atomic(&path, &val)
    }

    pub fn clear_account() {
        if let Some(dir) = data_dir() {
            fs::remove_file(dir.join("account.json")).ok();
        }
        set_runtime_credentials(None);
    }

    pub fn load_settings() -> ModelseedSettings {
        let Some(path) = data_dir().map(|d| d.join("settings.json")) else {
            return ModelseedSettings::default();
        };
        let Ok(raw) = fs::read(&path) else {
            return ModelseedSettings::default();
        };
        let Ok(v) = serde_json::from_slice::<Value>(&raw) else {
            return ModelseedSettings::default();
        };
        ModelseedSettings {
            route_mode: v
                .get("route_mode")
                .and_then(Value::as_str)
                .map(ApiRouteMode::parse)
                .unwrap_or(ApiRouteMode::Auto),
            dismissed_welcome: v
                .get("dismissed_welcome")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        }
    }

    pub fn save_settings(settings: &ModelseedSettings) {
        if let Some(dir) = data_dir() {
            let val = json!({
                "route_mode": settings.route_mode.as_str(),
                "dismissed_welcome": settings.dismissed_welcome,
            });
            write_json_atomic(&dir.join("settings.json"), &val).ok();
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod native {
    use super::*;
    pub fn load_account() -> Option<StoredAccount> { None }
    pub fn save_account(_acc: &StoredAccount) -> Result<(), String> { Ok(()) }
    pub fn clear_account() { set_runtime_credentials(None); }
    pub fn load_settings() -> ModelseedSettings { ModelseedSettings::default() }
    pub fn save_settings(_settings: &ModelseedSettings) {}
}

pub use native::{clear_account, load_account, load_settings, save_account, save_settings};
