use crate::interface::LoreEntry;
use crate::{AppError, Result};
use serde::Deserialize;
use std::collections::HashSet;
use std::path::Path;

const SUPPORTED_VERSION: u32 = 1;
const MAX_ENTRIES: usize = 64;
const MAX_TRIGGERS_PER_ENTRY: usize = 16;
const MAX_TRIGGER_CHARS: usize = 64;
const MAX_VALUE_CHARS: usize = 1_200;
const MAX_TOTAL_VALUE_CHARS: usize = 40_000;
const MAX_SOURCE_NOTES: usize = 8;
const MAX_SOURCE_NOTE_CHARS: usize = 256;

#[derive(Debug, Clone)]
pub struct CanonicalWorldBook {
    pub source: String,
    pub entries: Vec<LoreEntry>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ManifestDocument {
    version: u32,
    entries: Vec<ManifestEntry>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ManifestEntry {
    id: String,
    triggers: Vec<String>,
    value: String,
    #[serde(default = "default_priority")]
    priority: i32,
    #[serde(default = "default_scan_depth")]
    scan_depth: i32,
    #[serde(default)]
    source_notes: Vec<String>,
}

fn default_priority() -> i32 {
    100
}

fn default_scan_depth() -> i32 {
    5
}

pub fn load_canonical_world_book(path: &Path, character_id: &str) -> Result<CanonicalWorldBook> {
    let canonical_character_id = character_id.trim();
    if !is_canonical_id(canonical_character_id) {
        return Err(AppError::Config(format!(
            "Canonical World Book character id is invalid: {character_id:?}"
        )));
    }

    let raw = std::fs::read_to_string(path).map_err(|error| {
        AppError::Config(format!(
            "Failed to read canonical World Book {}: {error}",
            path.display()
        ))
    })?;
    let document: ManifestDocument = serde_yaml::from_str(&raw).map_err(|error| {
        AppError::Config(format!(
            "Failed to parse canonical World Book {}: {error}",
            path.display()
        ))
    })?;

    if document.version != SUPPORTED_VERSION {
        return Err(AppError::Config(format!(
            "Unsupported canonical World Book version {} in {}; expected {}",
            document.version,
            path.display(),
            SUPPORTED_VERSION
        )));
    }
    if document.entries.is_empty() || document.entries.len() > MAX_ENTRIES {
        return Err(AppError::Config(format!(
            "Canonical World Book {} must contain 1..={MAX_ENTRIES} entries",
            path.display()
        )));
    }

    let mut entry_ids = HashSet::new();
    let mut trigger_keys = HashSet::new();
    let mut runtime_entries = Vec::with_capacity(document.entries.len());
    let mut total_value_chars = 0usize;
    let managed_source = format!("canon.character.{canonical_character_id}");

    for entry in document.entries {
        let id = entry.id.trim();
        if !is_canonical_id(id) || !entry_ids.insert(id.to_ascii_lowercase()) {
            return Err(AppError::Config(format!(
                "Canonical World Book entry id is invalid or duplicated: {:?}",
                entry.id
            )));
        }
        if entry.triggers.is_empty() || entry.triggers.len() > MAX_TRIGGERS_PER_ENTRY {
            return Err(AppError::Config(format!(
                "Canonical World Book entry {id} must contain 1..={MAX_TRIGGERS_PER_ENTRY} triggers"
            )));
        }

        let mut normalized_triggers = Vec::with_capacity(entry.triggers.len());
        let mut local_triggers = HashSet::new();
        for trigger in entry.triggers {
            let trigger = trigger.trim();
            let trigger_chars = trigger.chars().count();
            if trigger_chars == 0
                || trigger_chars > MAX_TRIGGER_CHARS
                || trigger.contains(',')
                || trigger.chars().any(char::is_control)
            {
                return Err(AppError::Config(format!(
                    "Canonical World Book entry {id} has an invalid trigger: {trigger:?}"
                )));
            }
            let folded = trigger.to_lowercase();
            if !local_triggers.insert(folded.clone()) || !trigger_keys.insert(folded) {
                return Err(AppError::Config(format!(
                    "Canonical World Book trigger is duplicated: {trigger:?}"
                )));
            }
            normalized_triggers.push(trigger.to_string());
        }

        let value = entry.value.trim();
        let value_chars = value.chars().count();
        if value_chars == 0 || value_chars > MAX_VALUE_CHARS {
            return Err(AppError::Config(format!(
                "Canonical World Book entry {id} value must contain 1..={MAX_VALUE_CHARS} characters"
            )));
        }
        total_value_chars += value_chars;
        if total_value_chars > MAX_TOTAL_VALUE_CHARS {
            return Err(AppError::Config(format!(
                "Canonical World Book values exceed the {MAX_TOTAL_VALUE_CHARS}-character budget"
            )));
        }
        if !(0..=1_000).contains(&entry.priority) || !(0..=12).contains(&entry.scan_depth) {
            return Err(AppError::Config(format!(
                "Canonical World Book entry {id} has an invalid priority or scanDepth"
            )));
        }
        if entry.source_notes.len() > MAX_SOURCE_NOTES
            || entry.source_notes.iter().any(|note| {
                let note = note.trim();
                note.is_empty()
                    || note.chars().count() > MAX_SOURCE_NOTE_CHARS
                    || note.chars().any(char::is_control)
            })
        {
            return Err(AppError::Config(format!(
                "Canonical World Book entry {id} has invalid sourceNotes"
            )));
        }

        runtime_entries.push(LoreEntry {
            key: normalized_triggers.join(","),
            value: value.to_string(),
            is_active: true,
            source: managed_source.clone(),
            secondary_keys: String::new(),
            priority: entry.priority,
            insertion_position: "in_context".into(),
            scan_depth: entry.scan_depth,
            scope: "global".into(),
            match_mode: "substring".into(),
            case_sensitive: false,
        });
    }

    Ok(CanonicalWorldBook {
        source: managed_source,
        entries: runtime_entries,
    })
}

fn is_canonical_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"._-".contains(&byte)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(1);

    fn temp_manifest(contents: &str) -> std::path::PathBuf {
        let id = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "elaina_canonical_world_book_{}_{}.yaml",
            std::process::id(),
            id
        ));
        std::fs::write(&path, contents).expect("write manifest fixture");
        path
    }

    #[test]
    fn canonical_world_book_loads_production_manifest_without_source_notes_in_values() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../..")
            .join("Characters/Elaina/World/Canon/world_book.yaml");
        let book = load_canonical_world_book(&path, "elaina").expect("production manifest");

        assert_eq!(book.source, "canon.character.elaina");
        assert_eq!(book.entries.len(), 61);
        assert!(book
            .entries
            .iter()
            .any(|entry| entry.key.contains("旅行日记")));
        assert!(book
            .entries
            .iter()
            .any(|entry| entry.key.contains("时钟乡罗斯特洛夫")));
        assert!(book
            .entries
            .iter()
            .any(|entry| entry.key.contains("魔法的极限")));
        assert!(book
            .entries
            .iter()
            .any(|entry| entry.key.contains("用睡眠时间付款")));
        assert!(book.entries.iter().any(|entry| {
            entry.key.contains("讲讲你的旅途")
                && entry.value.contains("魔法使之国")
                && entry.value.contains("王立瑟雷斯特利亚")
        }));
        assert!(book.entries.iter().all(|entry| entry.source == book.source));
        assert!(book.entries.iter().all(|entry| {
            !entry.value.contains("sourceNotes")
                && !entry.value.contains("official:")
                && !entry.value.contains("local:")
        }));
    }

    #[test]
    fn canonical_world_book_rejects_duplicate_triggers_and_unknown_fields() {
        let duplicate = temp_manifest(
            "version: 1\nentries:\n  - id: first\n    triggers: [伊蕾娜]\n    value: first\n  - id: second\n    triggers: [伊蕾娜]\n    value: second\n",
        );
        let unknown = temp_manifest(
            "version: 1\nentries:\n  - id: first\n    triggers: [伊蕾娜]\n    value: first\n    prompt: injected\n",
        );

        assert!(load_canonical_world_book(&duplicate, "elaina").is_err());
        assert!(load_canonical_world_book(&unknown, "elaina").is_err());

        let _ = std::fs::remove_file(duplicate);
        let _ = std::fs::remove_file(unknown);
    }

    #[test]
    fn canonical_world_book_rejects_invalid_ids_and_oversized_values() {
        let oversized = "x".repeat(MAX_VALUE_CHARS + 1);
        let path = temp_manifest(&format!(
            "version: 1\nentries:\n  - id: invalid/id\n    triggers: [key]\n    value: {oversized}\n"
        ));

        assert!(load_canonical_world_book(&path, "elaina").is_err());
        assert!(load_canonical_world_book(&path, "Elaina").is_err());

        let _ = std::fs::remove_file(path);
    }
}
