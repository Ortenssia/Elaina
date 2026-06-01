use super::models::LoreEntry;
use super::sqlite_memory::SQLiteMemoryRepository;
use crate::Result;
use rusqlite::params;

impl SQLiteMemoryRepository {
    pub fn impl_add_lore_entry(
        &self,
        key: &str,
        value: &str,
        is_active: bool,
        source: &str,
        secondary_keys: &str,
        priority: i32,
        insertion_position: &str,
        scan_depth: i32,
        scope: &str,
        match_mode: &str,
        case_sensitive: bool,
    ) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT OR REPLACE INTO world_book (key, value, is_active, source, secondary_keys, priority, insertion_position, scan_depth, scope, match_mode, case_sensitive)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                key.trim(),
                value.trim(),
                is_active as i32,
                source,
                secondary_keys.trim(),
                priority,
                insertion_position,
                scan_depth,
                scope,
                match_mode,
                case_sensitive as i32
            ],
        )?;
        Ok(())
    }

    pub fn impl_delete_lore_entry(&self, key: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM world_book WHERE key = ?1", params![key.trim()])?;
        Ok(())
    }

    pub fn impl_get_all_lore_entries(&self) -> Result<Vec<LoreEntry>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT key, value, is_active, source, COALESCE(secondary_keys,''),
                    COALESCE(priority,100), COALESCE(insertion_position,'in_context'),
                    COALESCE(scan_depth,5), COALESCE(scope,'global'),
                    COALESCE(match_mode,'substring'), COALESCE(case_sensitive,0)
             FROM world_book ORDER BY key ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(LoreEntry {
                key: row.get(0)?,
                value: row.get(1)?,
                is_active: row.get::<_, i32>(2)? != 0,
                source: row.get(3)?,
                secondary_keys: row.get(4)?,
                priority: row.get(5)?,
                insertion_position: row.get(6)?,
                scan_depth: row.get(7)?,
                scope: row.get(8)?,
                match_mode: row.get(9)?,
                case_sensitive: row.get::<_, i32>(10)? != 0,
            })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    pub fn impl_query_lore_entries(&self, text: &str) -> Result<Vec<LoreEntry>> {
        if text.trim().is_empty() {
            return Ok(vec![]);
        }
        let all = self.impl_get_all_lore_entries()?;
        let mut matched: Vec<LoreEntry> = all
            .into_iter()
            .filter(|e| {
                if !e.is_active {
                    return false;
                }
                if !is_lore_triggered(e, text) {
                    return false;
                }
                true
            })
            .collect();
        matched.sort_by_key(|e| -e.priority);
        Ok(matched)
    }
}

fn is_lore_triggered(entry: &LoreEntry, text: &str) -> bool {
    let keys: Vec<String> = entry.key.split(',').map(|s| s.trim().to_string()).collect();

    let any_primary = match entry.match_mode.as_str() {
        "word" => keys.iter().any(|k| {
            if k.is_empty() {
                return false;
            }
            let pattern = format!(r"(?i)\b{}\b", regex::escape(k));
            regex::Regex::new(&pattern)
                .map(|r| r.is_match(text))
                .unwrap_or(false)
        }),
        "regex" => keys.iter().any(|k| {
            if k.is_empty() {
                return false;
            }
            let flags = if entry.case_sensitive { "" } else { "(?i)" };
            let pattern = format!("{}{}", flags, k);
            regex::Regex::new(&pattern)
                .map(|r| r.is_match(text))
                .unwrap_or(false)
        }),
        "exact" => keys.iter().any(|k| {
            if k.is_empty() {
                return false;
            }
            if entry.case_sensitive {
                text == k
            } else {
                text.to_lowercase() == k.to_lowercase()
            }
        }),
        _ => {
            let text_cmp = if entry.case_sensitive {
                text.to_string()
            } else {
                text.to_lowercase()
            };
            keys.iter().any(|k| {
                if k.is_empty() {
                    return false;
                }
                let k_cmp = if entry.case_sensitive {
                    k.clone()
                } else {
                    k.to_lowercase()
                };
                text_cmp.contains(&k_cmp)
            })
        }
    };

    if !any_primary {
        return false;
    }

    if !entry.secondary_keys.trim().is_empty() {
        let secondary: Vec<String> = entry
            .secondary_keys
            .split(',')
            .map(|s| s.trim().to_string())
            .collect();
        let all_secondary = if entry.case_sensitive {
            secondary.iter().all(|k| k.is_empty() || text.contains(k))
        } else {
            let text_lower = text.to_lowercase();
            secondary
                .iter()
                .all(|k| k.is_empty() || text_lower.contains(&k.to_lowercase()))
        };
        if !all_secondary {
            return false;
        }
    }
    true
}
