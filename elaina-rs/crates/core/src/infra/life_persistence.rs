use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::domain::life::state::LifeState;

pub const CURRENT_LIFE_STATE_VERSION: &str = "life-state-v1";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum LifePersistenceKind {
    Current,
    Migrated,
    Recovered,
    Missing,
    Corrupt,
    UnsupportedFuture,
    SaveFailed,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LifePersistenceStatus {
    pub kind: LifePersistenceKind,
    pub writable: bool,
    pub detail: String,
    pub backup_path: Option<String>,
    pub preserved_corrupt_path: Option<String>,
}

impl LifePersistenceStatus {
    fn new(kind: LifePersistenceKind, writable: bool, detail: impl Into<String>) -> Self {
        Self {
            kind,
            writable,
            detail: detail.into(),
            backup_path: None,
            preserved_corrupt_path: None,
        }
    }

    pub fn current(detail: impl Into<String>) -> Self {
        Self::new(LifePersistenceKind::Current, true, detail)
    }
}

#[derive(Debug, Clone)]
pub struct LifeStateLoadOutcome {
    pub state: Option<LifeState>,
    pub status: LifePersistenceStatus,
}

enum ParseFailure {
    Invalid(String),
    UnsupportedFuture(String),
}

/// Persist LifeState through a flushed sibling temporary file and keep one
/// previous-good backup. Unknown future schemas are never overwritten.
pub fn save_life_state(state: &LifeState, path: &Path) -> Result<LifePersistenceStatus, String> {
    if state.version != CURRENT_LIFE_STATE_VERSION {
        return Err(format!(
            "refusing to save unsupported life state version '{}'",
            state.version
        ));
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create life dir: {e}"))?;
    }

    if path.exists() {
        let existing = fs::read(path).map_err(|e| format!("read existing life state: {e}"))?;
        if let Err(ParseFailure::UnsupportedFuture(version)) = parse_state(&existing) {
            return Err(format!(
                "refusing to overwrite unsupported future life state version '{version}'"
            ));
        }
    }

    let json =
        serde_json::to_vec_pretty(state).map_err(|e| format!("serialize life state: {e}"))?;
    let temp_path = temp_path(path);
    write_synced(&temp_path, &json)?;

    let backup = backup_path(path);
    if path.exists() {
        let existing = fs::read(path).map_err(|e| format!("read life state for backup: {e}"))?;
        if parse_state(&existing).is_ok() {
            write_synced(&backup, &existing)?;
        }
    }

    if let Err(rename_error) = fs::rename(&temp_path, path) {
        replace_with_rollback(&temp_path, path).map_err(|fallback_error| {
            let _ = fs::remove_file(&temp_path);
            format!("replace life state: {rename_error}; fallback replace failed: {fallback_error}")
        })?;
    }

    let mut status = LifePersistenceStatus::current("life state saved atomically");
    if backup.exists() {
        status.backup_path = Some(backup.to_string_lossy().to_string());
    }
    Ok(status)
}

/// Load LifeState with explicit schema, recovery, and corruption status.
pub fn load_life_state(path: &Path) -> LifeStateLoadOutcome {
    if !path.exists() {
        return LifeStateLoadOutcome {
            state: None,
            status: LifePersistenceStatus::new(
                LifePersistenceKind::Missing,
                true,
                "life state file does not exist",
            ),
        };
    }

    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) => {
            return LifeStateLoadOutcome {
                state: None,
                status: LifePersistenceStatus::new(
                    LifePersistenceKind::Corrupt,
                    false,
                    format!("read life state: {error}"),
                ),
            };
        }
    };

    match parse_state(&bytes) {
        Ok((state, migrated)) => LifeStateLoadOutcome {
            state: Some(state),
            status: LifePersistenceStatus::new(
                if migrated {
                    LifePersistenceKind::Migrated
                } else {
                    LifePersistenceKind::Current
                },
                true,
                if migrated {
                    "loaded and normalized legacy life-state-v1 data"
                } else {
                    "loaded current life state"
                },
            ),
        },
        Err(ParseFailure::UnsupportedFuture(version)) => LifeStateLoadOutcome {
            state: None,
            status: LifePersistenceStatus::new(
                LifePersistenceKind::UnsupportedFuture,
                false,
                format!("unsupported future life state version '{version}'"),
            ),
        },
        Err(ParseFailure::Invalid(error)) => recover_corrupt_state(path, error),
    }
}

fn recover_corrupt_state(path: &Path, error: String) -> LifeStateLoadOutcome {
    let preserved = corrupt_path(path);
    let preserved_path = fs::copy(path, &preserved)
        .ok()
        .map(|_| preserved.to_string_lossy().to_string());
    let backup = backup_path(path);

    if let Ok(bytes) = fs::read(&backup) {
        if let Ok((state, _)) = parse_state(&bytes) {
            if let Ok(mut status) = save_life_state(&state, path) {
                status.kind = LifePersistenceKind::Recovered;
                status.detail = format!("recovered previous-good backup after corruption: {error}");
                status.backup_path = Some(backup.to_string_lossy().to_string());
                status.preserved_corrupt_path = preserved_path;
                return LifeStateLoadOutcome {
                    state: Some(state),
                    status,
                };
            }
        }
    }

    let mut status = LifePersistenceStatus::new(
        LifePersistenceKind::Corrupt,
        false,
        format!("life state is unreadable and no valid backup was available: {error}"),
    );
    status.backup_path = backup
        .exists()
        .then(|| backup.to_string_lossy().to_string());
    status.preserved_corrupt_path = preserved_path;
    LifeStateLoadOutcome {
        state: None,
        status,
    }
}

fn parse_state(bytes: &[u8]) -> Result<(LifeState, bool), ParseFailure> {
    let mut value: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|e| ParseFailure::Invalid(e.to_string()))?;
    let version = value
        .get("version")
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned);
    match version.as_deref() {
        Some(CURRENT_LIFE_STATE_VERSION) => {}
        Some(other) => return Err(ParseFailure::UnsupportedFuture(other.to_string())),
        None => {
            value["version"] = serde_json::Value::String(CURRENT_LIFE_STATE_VERSION.into());
        }
    }
    let mut state: LifeState =
        serde_json::from_value(value).map_err(|e| ParseFailure::Invalid(e.to_string()))?;
    let migrated = version.is_none();
    state.version = CURRENT_LIFE_STATE_VERSION.into();
    Ok((state, migrated))
}

fn write_synced(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut file = OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .open(path)
        .map_err(|e| format!("open '{}': {e}", path.display()))?;
    file.write_all(bytes)
        .map_err(|e| format!("write '{}': {e}", path.display()))?;
    file.sync_all()
        .map_err(|e| format!("flush '{}': {e}", path.display()))
}

fn replace_with_rollback(temp: &Path, path: &Path) -> Result<(), String> {
    let rollback = path.with_extension("json.replace-old");
    if rollback.exists() {
        fs::remove_file(&rollback).map_err(|e| format!("remove stale rollback: {e}"))?;
    }
    if path.exists() {
        fs::rename(path, &rollback).map_err(|e| format!("stage current state: {e}"))?;
    }
    match fs::rename(temp, path) {
        Ok(()) => {
            let _ = fs::remove_file(rollback);
            Ok(())
        }
        Err(error) => {
            if rollback.exists() {
                let _ = fs::rename(&rollback, path);
            }
            Err(error.to_string())
        }
    }
}

fn backup_path(path: &Path) -> PathBuf {
    path.with_extension("json.bak")
}

fn temp_path(path: &Path) -> PathBuf {
    path.with_extension(format!(
        "json.tmp.{}.{}",
        std::process::id(),
        Utc::now().timestamp_nanos_opt().unwrap_or_default()
    ))
}

fn corrupt_path(path: &Path) -> PathBuf {
    path.with_extension(format!(
        "json.corrupt.{}",
        Utc::now().format("%Y%m%dT%H%M%S%.3fZ")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_path(name: &str) -> PathBuf {
        std::env::temp_dir()
            .join(format!(
                "elaina_life_persistence_{}_{}",
                name,
                Utc::now().timestamp_nanos_opt().unwrap_or_default()
            ))
            .join("life_state.json")
    }

    #[test]
    fn atomic_save_and_load_current_state() {
        let path = test_path("roundtrip");
        let mut state = LifeState::default();
        state.tick_count = 42;
        let saved = save_life_state(&state, &path).unwrap();
        assert_eq!(saved.kind, LifePersistenceKind::Current);
        let loaded = load_life_state(&path);
        assert_eq!(loaded.status.kind, LifePersistenceKind::Current);
        assert_eq!(loaded.state.unwrap().tick_count, 42);
    }

    #[test]
    fn orphaned_temp_file_does_not_replace_canonical_state() {
        let path = test_path("interrupted");
        let mut state = LifeState::default();
        state.tick_count = 7;
        save_life_state(&state, &path).unwrap();
        fs::write(path.with_extension("json.tmp.interrupted"), b"partial").unwrap();
        assert_eq!(load_life_state(&path).state.unwrap().tick_count, 7);
    }

    #[test]
    fn corrupt_canonical_is_preserved_and_backup_is_recovered() {
        let path = test_path("recovery");
        let mut first = LifeState::default();
        first.tick_count = 11;
        save_life_state(&first, &path).unwrap();
        let mut second = first.clone();
        second.tick_count = 12;
        save_life_state(&second, &path).unwrap();
        fs::write(&path, b"{not-json").unwrap();

        let loaded = load_life_state(&path);
        assert_eq!(loaded.status.kind, LifePersistenceKind::Recovered);
        assert_eq!(loaded.state.unwrap().tick_count, 11);
        assert!(loaded.status.preserved_corrupt_path.is_some());
    }

    #[test]
    fn missing_version_is_migrated_as_v1() {
        let path = test_path("migration");
        let state = LifeState::default();
        let mut value = serde_json::to_value(state).unwrap();
        value.as_object_mut().unwrap().remove("version");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();

        let loaded = load_life_state(&path);
        assert_eq!(loaded.status.kind, LifePersistenceKind::Migrated);
        assert_eq!(loaded.state.unwrap().version, CURRENT_LIFE_STATE_VERSION);
    }

    #[test]
    fn future_schema_is_reported_and_never_overwritten() {
        let path = test_path("future");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let future = br#"{"version":"life-state-v99","future":true}"#;
        fs::write(&path, future).unwrap();

        let loaded = load_life_state(&path);
        assert_eq!(loaded.status.kind, LifePersistenceKind::UnsupportedFuture);
        assert!(!loaded.status.writable);
        assert!(save_life_state(&LifeState::default(), &path).is_err());
        assert_eq!(fs::read(&path).unwrap(), future);
    }
}
