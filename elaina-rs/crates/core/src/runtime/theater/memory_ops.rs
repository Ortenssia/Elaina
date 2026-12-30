//! Theater memory ledger maintenance, sidecar sparks/impersonation, and chronicle archiving.

use super::*;
use crate::service::performance::memory_table::{
    extract_row_values, find_column_index, find_table_index, is_explicit_clear_token,
    is_preserve_placeholder, json_cell_to_string, normalize_row_len,
};

pub(crate) const PENDING_MEMORY_REFRESH_CAP: usize = 16;
pub(crate) const MAX_MANUAL_MEMORY_TABLE_TRACKER_ENTRIES: usize = 2048;

#[derive(Debug, Clone, Default)]
pub(crate) struct ManualMemoryTableEditRecord {
    pub(crate) field_revs: std::collections::HashMap<String, u64>,
}

fn is_manual_memory_key_touched(
    manual_guard: Option<(&ManualMemoryTableEditRecord, u64)>,
    key: &str,
) -> bool {
    let Some((rec, base_rev)) = manual_guard else {
        return false;
    };
    rec.field_revs.get(key).copied().unwrap_or(0) > base_rev
}

fn memory_table_row_identity(table_id: &str, row: &[String]) -> Option<String> {
    if table_id == "tbl_scene" {
        return Some("__singleton__".to_string());
    }
    if table_id == "tbl_events" {
        if let Some(summary) = row.get(2).map(|s| s.trim()).filter(|s| !s.is_empty()) {
            return Some(summary.to_ascii_lowercase());
        }
        let joined: String = row
            .iter()
            .map(|c| c.trim().to_ascii_lowercase())
            .collect::<Vec<_>>()
            .join("|");
        return (!joined.replace('|', "").is_empty()).then_some(joined);
    }
    row.first()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_ascii_lowercase())
}

fn find_memory_row_by_identity(
    table_id: &str,
    rows: &[Vec<String>],
    identity: &str,
) -> Option<usize> {
    if table_id == "tbl_scene" {
        return (!rows.is_empty()).then_some(0);
    }
    rows.iter()
        .position(|r| memory_table_row_identity(table_id, r).as_deref() == Some(identity))
}

fn record_manual_memory_table_edit(
    tracker: &BoundedManualEditTracker<ManualMemoryTableEditRecord>,
    session_id: &str,
    node_id: &str,
    prev: &[TheaterMemoryTable],
    next: &[TheaterMemoryTable],
) -> u64 {
    tracker.record_with(session_id, node_id, |rec, rev| {
        for old_tbl in prev {
            let Some(new_tbl) = next.iter().find(|t| t.id == old_tbl.id) else {
                continue;
            };
            for old_row in &old_tbl.rows {
                let Some(rk) = memory_table_row_identity(&old_tbl.id, old_row) else {
                    continue;
                };
                let Some(new_idx) = find_memory_row_by_identity(&new_tbl.id, &new_tbl.rows, &rk)
                else {
                    rec.field_revs
                        .insert(format!("tbl:{}.row:{rk}.deleted", old_tbl.id), rev);
                    continue;
                };
                let new_row = &new_tbl.rows[new_idx];
                let max_cols = old_row.len().max(new_row.len());
                for c in 0..max_cols {
                    let ov = old_row.get(c).map(|s| s.trim()).unwrap_or("");
                    let nv = new_row.get(c).map(|s| s.trim()).unwrap_or("");
                    if ov != nv {
                        rec.field_revs
                            .insert(format!("tbl:{}.row:{rk}.col:{c}", old_tbl.id), rev);
                    }
                }
            }
            for new_row in &new_tbl.rows {
                let Some(rk) = memory_table_row_identity(&new_tbl.id, new_row) else {
                    continue;
                };
                if find_memory_row_by_identity(&old_tbl.id, &old_tbl.rows, &rk).is_none() {
                    rec.field_revs
                        .insert(format!("tbl:{}.row:{rk}.added", new_tbl.id), rev);
                    for (c, val) in new_row.iter().enumerate() {
                        if !val.trim().is_empty() {
                            rec.field_revs
                                .insert(format!("tbl:{}.row:{rk}.col:{c}", new_tbl.id), rev);
                        }
                    }
                }
            }
        }
    })
}

fn row_is_manually_modified(
    manual_guard: Option<(&ManualMemoryTableEditRecord, u64)>,
    table_id: &str,
    row_key: &str,
    col_len: usize,
) -> bool {
    if is_manual_memory_key_touched(
        manual_guard,
        &format!("tbl:{table_id}.row:{row_key}.added"),
    ) {
        return true;
    }
    for c in 0..col_len {
        if is_manual_memory_key_touched(
            manual_guard,
            &format!("tbl:{table_id}.row:{row_key}.col:{c}"),
        ) {
            return true;
        }
    }
    false
}

/// 3-way conflict-safe application of `MemoryTableUpdate` JSON operations against `base_tables`
/// (captured at request launch time) and optional per-cell manual-edit revision guard:
/// - Resolves row identity against `base_tables` by stable key (never corrupts a reordered row).
/// - Never resurrects rows that existed in `base_tables` and were removed in `tables`.
/// - Never reverts cells modified in `tables` since `base_tables` (or manually edited).
/// - Unconflicted new rows and untouched cells still merge cleanly.
pub(crate) fn apply_memory_table_json_body_with_base(
    raw_body: &str,
    tables: &mut Vec<TheaterMemoryTable>,
    base_tables: &[TheaterMemoryTable],
    manual_guard: Option<(&ManualMemoryTableEditRecord, u64)>,
    applied_ops: &mut usize,
) {
    if manual_guard.is_none()
        && base_tables.iter().all(|t| t.rows.is_empty())
        && tables.iter().all(|t| t.rows.is_empty())
    {
        apply_memory_table_json_body(raw_body, tables, applied_ops);
        return;
    }
    let mut body = raw_body.trim().to_string();
    if body.is_empty() {
        return;
    }

    static FENCE_RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let fence_re = FENCE_RE.get_or_init(|| {
        regex::Regex::new(r"(?is)```(?:json|jsonc)?[ \t]*\r?\n([\s\S]*?)```")
            .expect("valid fence regex")
    });
    if let Some(caps) = fence_re.captures(&body) {
        if let Some(inner) = caps.get(1) {
            body = inner.as_str().trim().to_string();
        }
    }

    let parsed: Option<Value> = serde_json::from_str::<Value>(&body).ok().or_else(|| {
        let start = body.find('[')?;
        let end = body.rfind(']')?;
        (end > start)
            .then(|| serde_json::from_str::<Value>(&body[start..=end]).ok())
            .flatten()
    });
    let Some(val) = parsed else {
        return;
    };

    let ops: Vec<&Value> = match &val {
        Value::Array(arr) => arr.iter().collect(),
        Value::Object(map) => {
            if let Some(arr) = map
                .get("ops")
                .or_else(|| map.get("updates"))
                .and_then(Value::as_array)
            {
                arr.iter().collect()
            } else {
                vec![&val]
            }
        }
        _ => return,
    };

    for item in ops {
        let Some(obj) = item.as_object() else {
            continue;
        };
        let op = obj
            .get("op")
            .or_else(|| obj.get("action"))
            .and_then(Value::as_str)
            .unwrap_or("add")
            .trim()
            .to_ascii_lowercase();
        let table_key = obj
            .get("table")
            .or_else(|| obj.get("sheet"))
            .or_else(|| obj.get("tableId"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        if table_key.is_empty() {
            continue;
        }
        let Some(target_idx) = find_table_index(tables, table_key) else {
            continue;
        };
        let table_id = tables[target_idx].id.clone();
        let base_table = base_tables
            .iter()
            .find(|t| t.id == table_id)
            .or_else(|| {
                find_table_index(base_tables, table_key).map(|bi| &base_tables[bi])
            });
        let target = &mut tables[target_idx];
        let col_len = target.columns.len().max(1);

        match op.as_str() {
            "add" | "insert" | "append" => {
                let Some(row) =
                    extract_row_values(obj.get("row").or_else(|| obj.get("values")), &target.columns)
                else {
                    continue;
                };
                let norm = normalize_row_len(row, col_len);
                if table_id == "tbl_scene" {
                    let exact_in_base = base_table
                        .map(|bt| bt.rows.iter().any(|r| r == &norm))
                        .unwrap_or(false);
                    let exact_in_curr = target.rows.iter().any(|r| r == &norm);
                    if exact_in_curr || exact_in_base {
                        continue;
                    }
                    target.rows.push(norm);
                    *applied_ops += 1;
                    continue;
                }
                let row_id = memory_table_row_identity(&table_id, &norm);

                if let Some(ref rk) = row_id {
                    let in_base = base_table
                        .and_then(|bt| find_memory_row_by_identity(&table_id, &bt.rows, rk))
                        .is_some();
                    let in_curr = find_memory_row_by_identity(&table_id, &target.rows, rk).is_some();
                    if in_base && !in_curr {
                        // Existed in base and removed since launch -> NEVER resurrect.
                        continue;
                    }
                    if in_curr {
                        // Row with same stable key already exists -> never duplicate stale copy.
                        continue;
                    }
                    if is_manual_memory_key_touched(
                        manual_guard,
                        &format!("tbl:{table_id}.row:{rk}.deleted"),
                    ) {
                        continue;
                    }
                } else {
                    let exact_in_base = base_table
                        .map(|bt| bt.rows.iter().any(|r| r == &norm))
                        .unwrap_or(false);
                    let exact_in_curr = target.rows.iter().any(|r| r == &norm);
                    if exact_in_curr || exact_in_base {
                        continue;
                    }
                }

                target.rows.push(norm);
                *applied_ops += 1;
            }
            "patch" | "merge" => {
                let Some(map) = obj
                    .get("patch")
                    .or_else(|| obj.get("fields"))
                    .or_else(|| obj.get("row"))
                    .and_then(Value::as_object)
                else {
                    continue;
                };
                let idx_opt = obj
                    .get("index")
                    .or_else(|| obj.get("rowIndex"))
                    .and_then(Value::as_u64)
                    .map(|n| n as usize);
                let explicit_key = obj
                    .get("key")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_ascii_lowercase())
                    .or_else(|| {
                        let key_col_idx = if table_id == "tbl_events" { 2 } else { 0 };
                        target
                            .columns
                            .get(key_col_idx)
                            .and_then(|c| map.get(c))
                            .map(json_cell_to_string)
                            .filter(|s| !s.is_empty())
                            .map(|s| s.to_ascii_lowercase())
                    });

                // Resolve intended base row & stable identity key first (never trust raw index on
                // a potentially reordered current table).
                let (base_row_opt, resolved_identity): (Option<&Vec<String>>, Option<String>) =
                    if table_id == "tbl_scene" {
                        (
                            base_table.and_then(|bt| bt.rows.first()),
                            Some("__singleton__".to_string()),
                        )
                    } else if let Some(bi) = idx_opt {
                        if let Some(br) = base_table.and_then(|bt| bt.rows.get(bi)) {
                            let id = memory_table_row_identity(&table_id, br).or(explicit_key);
                            (Some(br), id)
                        } else if let Some(ref k) = explicit_key {
                            let br = base_table.and_then(|bt| {
                                find_memory_row_by_identity(&table_id, &bt.rows, k)
                                    .and_then(|i| bt.rows.get(i))
                            });
                            (br, Some(k.clone()))
                        } else {
                            // Stale out-of-range index with no stable key -> do not corrupt another row.
                            continue;
                        }
                    } else if let Some(ref k) = explicit_key {
                        let br = base_table.and_then(|bt| {
                            find_memory_row_by_identity(&table_id, &bt.rows, k)
                                .and_then(|i| bt.rows.get(i))
                        });
                        (br, Some(k.clone()))
                    } else {
                        (None, None)
                    };

                let curr_row_idx = if table_id == "tbl_scene" {
                    (!target.rows.is_empty()).then_some(0)
                } else if let Some(ref rk) = resolved_identity {
                    find_memory_row_by_identity(&table_id, &target.rows, rk)
                } else if let Some(br) = base_row_opt {
                    target.rows.iter().position(|r| r == br)
                } else {
                    None
                };

                if curr_row_idx.is_none() {
                    if base_row_opt.is_some() {
                        // Row existed in base and was removed in current -> NEVER resurrect.
                        continue;
                    }
                    if let Some(ref rk) = resolved_identity {
                        if is_manual_memory_key_touched(
                            manual_guard,
                            &format!("tbl:{table_id}.row:{rk}.deleted"),
                        ) {
                            continue;
                        }
                    }
                    // Brand-new row constructed from patch fields.
                    let mut new_row = vec![String::new(); col_len];
                    let mut any_non_empty = false;
                    for (col_name, val) in map {
                        if let Some(c_idx) = find_column_index(&target.columns, col_name) {
                            let next_val = json_cell_to_string(val);
                            if !is_preserve_placeholder(&next_val)
                                && !is_explicit_clear_token(&next_val)
                            {
                                new_row[c_idx] = next_val;
                                any_non_empty = true;
                            }
                        }
                    }
                    if any_non_empty {
                        target.rows.push(new_row);
                        *applied_ops += 1;
                    }
                    continue;
                }

                let cidx = curr_row_idx.unwrap();
                let rk = resolved_identity
                    .or_else(|| memory_table_row_identity(&table_id, &target.rows[cidx]))
                    .unwrap_or_default();
                let existing_row = &mut target.rows[cidx];
                if existing_row.len() < col_len {
                    existing_row.resize(col_len, String::new());
                }
                let mut changed = false;
                for (col_name, val) in map {
                    let Some(c_idx) = find_column_index(&target.columns, col_name) else {
                        continue;
                    };
                    let next_val = json_cell_to_string(val);
                    if is_preserve_placeholder(&next_val) {
                        continue;
                    }
                    let resolved = if is_explicit_clear_token(&next_val) {
                        String::new()
                    } else {
                        next_val
                    };
                    let base_cell = base_row_opt
                        .and_then(|r| r.get(c_idx))
                        .map(|s| s.trim())
                        .unwrap_or("");
                    if existing_row[c_idx].trim() != base_cell {
                        // Cell changed since launch (newer turn or manual edit) -> keep current!
                        continue;
                    }
                    if !rk.is_empty()
                        && is_manual_memory_key_touched(
                            manual_guard,
                            &format!("tbl:{table_id}.row:{rk}.col:{c_idx}"),
                        )
                    {
                        continue;
                    }
                    if existing_row[c_idx] != resolved {
                        existing_row[c_idx] = resolved;
                        changed = true;
                    }
                }
                if changed {
                    *applied_ops += 1;
                }
            }
            "update" | "upsert" | "replace" | "set" => {
                let Some(row) =
                    extract_row_values(obj.get("row").or_else(|| obj.get("values")), &target.columns)
                else {
                    continue;
                };
                let norm = normalize_row_len(row, col_len);
                let idx_opt = obj
                    .get("index")
                    .or_else(|| obj.get("rowIndex"))
                    .and_then(Value::as_u64)
                    .map(|n| n as usize);
                let norm_key = memory_table_row_identity(&table_id, &norm);

                let (base_row_opt, resolved_identity): (Option<&Vec<String>>, Option<String>) =
                    if table_id == "tbl_scene" {
                        (
                            base_table.and_then(|bt| bt.rows.first()),
                            Some("__singleton__".to_string()),
                        )
                    } else if let Some(ref nk) = norm_key {
                        // Prefer matching by stable row identity key first so reordered rows
                        // always map to the same entity rather than an unrelated row at `idx_opt`.
                        let br = base_table.and_then(|bt| {
                            find_memory_row_by_identity(&table_id, &bt.rows, nk)
                                .and_then(|i| bt.rows.get(i))
                                .or_else(|| {
                                    idx_opt.and_then(|bi| {
                                        bt.rows.get(bi).filter(|r| {
                                            memory_table_row_identity(&table_id, r).as_deref()
                                                == Some(nk.as_str())
                                        })
                                    })
                                })
                        });
                        (br, Some(nk.clone()))
                    } else if let Some(bi) = idx_opt {
                        let br = base_table.and_then(|bt| bt.rows.get(bi));
                        let id = br.and_then(|r| memory_table_row_identity(&table_id, r));
                        (br, id)
                    } else {
                        (None, None)
                    };

                let curr_row_idx = if table_id == "tbl_scene" {
                    (!target.rows.is_empty()).then_some(0)
                } else if let Some(ref rk) = resolved_identity {
                    find_memory_row_by_identity(&table_id, &target.rows, rk)
                } else if let Some(br) = base_row_opt {
                    target.rows.iter().position(|r| r == br)
                } else {
                    None
                };

                if let Some(cidx) = curr_row_idx {
                    let rk = resolved_identity
                        .or_else(|| memory_table_row_identity(&table_id, &target.rows[cidx]))
                        .unwrap_or_default();
                    let existing_row = &mut target.rows[cidx];
                    if existing_row.len() < col_len {
                        existing_row.resize(col_len, String::new());
                    }
                    let mut changed = false;
                    for c_idx in 0..col_len {
                        let inc = norm[c_idx].as_str();
                        if is_preserve_placeholder(inc) {
                            continue;
                        }
                        let resolved = if is_explicit_clear_token(inc) {
                            String::new()
                        } else {
                            inc.to_string()
                        };
                        let base_cell = base_row_opt
                            .and_then(|r| r.get(c_idx))
                            .map(|s| s.trim())
                            .unwrap_or("");
                        if existing_row[c_idx].trim() != base_cell {
                            continue;
                        }
                        if !rk.is_empty()
                            && is_manual_memory_key_touched(
                                manual_guard,
                                &format!("tbl:{table_id}.row:{rk}.col:{c_idx}"),
                            )
                        {
                            continue;
                        }
                        if existing_row[c_idx] != resolved {
                            existing_row[c_idx] = resolved;
                            changed = true;
                        }
                    }
                    if changed {
                        *applied_ops += 1;
                    }
                } else {
                    // Deleted-row protection: existed in base (or manually deleted) -> NEVER resurrect.
                    if base_row_opt.is_some() {
                        continue;
                    }
                    if let Some(ref rk) = resolved_identity {
                        if is_manual_memory_key_touched(
                            manual_guard,
                            &format!("tbl:{table_id}.row:{rk}.deleted"),
                        ) {
                            continue;
                        }
                    }
                    target.rows.push(norm);
                    *applied_ops += 1;
                }
            }
            "delete" | "remove" => {
                let idx_opt = obj
                    .get("index")
                    .or_else(|| obj.get("rowIndex"))
                    .and_then(Value::as_u64)
                    .map(|n| n as usize);
                let explicit_key = obj
                    .get("key")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_ascii_lowercase());

                let base_row = if let Some(ref k) = explicit_key {
                    base_table.and_then(|bt| {
                        find_memory_row_by_identity(&table_id, &bt.rows, k)
                            .and_then(|i| bt.rows.get(i))
                    })
                } else if let Some(bi) = idx_opt {
                    base_table.and_then(|bt| bt.rows.get(bi))
                } else {
                    None
                };

                let Some(br) = base_row else {
                    continue;
                };
                let rk = memory_table_row_identity(&table_id, br);
                let curr_idx = if let Some(ref k) = rk {
                    find_memory_row_by_identity(&table_id, &target.rows, k)
                } else {
                    target.rows.iter().position(|r| r == br)
                };
                let Some(ci) = curr_idx else {
                    continue;
                };
                // Only delete if row is still unmodified since `base_tables` and not manually edited.
                if target.rows[ci] != *br {
                    continue;
                }
                if let Some(ref k) = rk {
                    if row_is_manually_modified(manual_guard, &table_id, k, col_len) {
                        continue;
                    }
                }
                target.rows.remove(ci);
                *applied_ops += 1;
            }
            "clear" => {
                let Some(bt) = base_table else {
                    continue;
                };
                let before = target.rows.len();
                target.rows.retain(|row| {
                    let unchanged_from_base = bt.rows.iter().any(|br| br == row);
                    if !unchanged_from_base {
                        return true;
                    }
                    if let Some(rk) = memory_table_row_identity(&table_id, row) {
                        if row_is_manually_modified(manual_guard, &table_id, &rk, col_len) {
                            return true;
                        }
                    }
                    false
                });
                if target.rows.len() < before {
                    *applied_ops += 1;
                }
            }
            _ => {}
        }
    }
}

/// Enqueue a node ID into a session's FIFO Sidecar memory-refresh queue (deduplicated and
/// bounded to `cap` pending items). Presence of `session_id` in `queues` tracks whether a
/// background drainer worker is currently active for that session:
/// - Returns `true` when the caller MUST spawn a new drainer worker.
/// - Returns `false` when an active drainer worker is already running and will pick up `turn_id`.
pub(crate) fn enqueue_pending_memory_refresh(
    queues: &mut std::collections::HashMap<String, std::collections::VecDeque<String>>,
    session_id: &str,
    turn_id: &str,
    cap: usize,
) -> bool {
    let cap = cap.max(1);
    if let Some(queue) = queues.get_mut(session_id) {
        if !queue.iter().any(|id| id == turn_id) {
            while queue.len() >= cap {
                queue.pop_front();
            }
            queue.push_back(turn_id.to_string());
        }
        false
    } else {
        let mut queue = std::collections::VecDeque::with_capacity(cap.min(16));
        queue.push_back(turn_id.to_string());
        queues.insert(session_id.to_string(), queue);
        true
    }
}

/// Pop the next pending node ID in FIFO order for an active drainer worker.
/// When the queue is empty, removes `session_id` from `queues` under the same lock so no
/// concurrent enqueue can be stranded without a running worker.
pub(crate) fn pop_next_pending_memory_refresh(
    queues: &mut std::collections::HashMap<String, std::collections::VecDeque<String>>,
    session_id: &str,
) -> Option<String> {
    if let Some(queue) = queues.get_mut(session_id) {
        if let Some(next_tid) = queue.pop_front() {
            return Some(next_tid);
        }
        queues.remove(session_id);
    }
    None
}

/// Replay parsed Sidecar memory-table delta ops against the LATEST branch tables at `target_node_id`,
/// preserving concurrent manual edits and forward-propagating through descendant nodes so fast
/// consecutive turns never shadow earlier Sidecar results (while never leaking to sibling branches).
#[cfg(test)]
pub(crate) fn apply_sidecar_delta_and_propagate(
    target: &mut TheaterSession,
    target_node_id: &str,
    cleaned_reply: &str,
) -> usize {
    target.ensure_story_tree();
    let base_tables = {
        let mut t = target.resolve_branch_memory_tables(Some(target_node_id));
        if t.is_empty() {
            t = default_theater_memory_tables();
        }
        t
    };
    apply_sidecar_delta_and_propagate_with_base(
        target,
        target_node_id,
        cleaned_reply,
        &base_tables,
        None,
        None,
    )
}

/// Base-snapshot & source-fingerprint guarded Sidecar memory-table writeback and descendant
/// propagation. Discards cleanly when `target_node_id` was deleted or regenerated/edited
/// (fingerprint mismatch), preserves newer/manual cell and row edits on both `target_node_id`
/// and every descendant node, and never resurrects deleted rows.
pub(crate) fn apply_sidecar_delta_and_propagate_with_base(
    target: &mut TheaterSession,
    target_node_id: &str,
    cleaned_reply: &str,
    base_tables: &[TheaterMemoryTable],
    expected_source_fingerprint: Option<u64>,
    manual_session_rev: Option<(
        &BoundedManualEditTracker<ManualMemoryTableEditRecord>,
        &str,
        u64,
    )>,
) -> usize {
    target.ensure_story_tree();
    let live_fp = universal_state::story_node_content_fingerprint(target, target_node_id);
    if live_fp.is_none() || expected_source_fingerprint.is_some_and(|exp| live_fp != Some(exp)) {
        return 0;
    }

    let mut latest_at_tid = target.resolve_branch_memory_tables(Some(target_node_id));
    if latest_at_tid.is_empty() {
        latest_at_tid = default_theater_memory_tables();
    }
    let node_manual_rec =
        manual_session_rev.and_then(|(tracker, sid, _)| tracker.snapshot(sid, target_node_id));
    let node_guard = node_manual_rec
        .as_ref()
        .zip(manual_session_rev.map(|(_, _, rev)| rev))
        .map(|(rec, rev)| (rec, rev));

    let mut node_applied_ops = 0usize;
    apply_memory_table_json_body_with_base(
        cleaned_reply,
        &mut latest_at_tid,
        base_tables,
        node_guard,
        &mut node_applied_ops,
    );

    if node_applied_ops > 0 {
        if let Some(node) = target
            .story_nodes
            .iter_mut()
            .find(|n| n.id == target_node_id)
        {
            node.memory_tables = Some(latest_at_tid);
        }
    }

    // BFS over descendants of `target_node_id` in the story tree:
    // - Successors with `memory_tables: None` inherit from `target_node_id` automatically.
    // - Successors that already hold `Some(tables)` (e.g. concurrent manual edit or newer turn
    //   mutation) apply the delta through 3-way comparison against `base_tables` so newer/manual
    //   cell values and deleted rows are preserved while unconflicted updates still propagate.
    let mut total_applied_ops = node_applied_ops;
    let mut descendant_ids: std::collections::HashSet<String> = std::collections::HashSet::new();
    descendant_ids.insert(target_node_id.to_string());
    let mut queue: std::collections::VecDeque<String> = std::collections::VecDeque::new();
    queue.push_back(target_node_id.to_string());
    while let Some(parent_id) = queue.pop_front() {
        let child_ids: Vec<String> = target
            .story_nodes
            .iter()
            .filter(|n| n.parent_id.as_deref() == Some(parent_id.as_str()))
            .map(|n| n.id.clone())
            .collect();
        for cid in child_ids {
            if descendant_ids.insert(cid.clone()) {
                let child_manual_rec =
                    manual_session_rev.and_then(|(tracker, sid, _)| tracker.snapshot(sid, &cid));
                let child_guard = child_manual_rec
                    .as_ref()
                    .zip(manual_session_rev.map(|(_, _, rev)| rev))
                    .map(|(rec, rev)| (rec, rev));
                if let Some(child_node) = target.story_nodes.iter_mut().find(|n| n.id == cid) {
                    if let Some(ref mut child_tables) = child_node.memory_tables {
                        let mut child_ops = 0usize;
                        apply_memory_table_json_body_with_base(
                            cleaned_reply,
                            child_tables,
                            base_tables,
                            child_guard,
                            &mut child_ops,
                        );
                        total_applied_ops += child_ops;
                    }
                }
                queue.push_back(cid);
            }
        }
    }

    if total_applied_ops > 0
        && target
            .active_leaf_id
            .as_deref()
            .is_some_and(|leaf| descendant_ids.contains(leaf))
    {
        target.memory_tables =
            target.resolve_branch_memory_tables(target.active_leaf_id.as_deref());
    }
    total_applied_ops
}

/// Branch-locked writeback for manual AI memory-table refresh (`target_node_id.is_none()`):
/// - When `captured_leaf_id` is `Some(orig_leaf)`:
///   - If `orig_leaf` was deleted while the LLM ran, discards cleanly (`0` ops, untouched session).
///   - Otherwise applies delta onto `orig_leaf` and propagates to its descendants, updating
///     `target.memory_tables` ONLY if `target.active_leaf_id` is `orig_leaf` or a descendant.
///     An unrelated active branch B stays 100% untouched.
/// - When `captured_leaf_id` is `None` (0-node session): applies only if `target.active_leaf_id`
///   is still `None`.
#[cfg(test)]
pub(crate) fn apply_manual_memory_table_refresh(
    target: &mut TheaterSession,
    captured_leaf_id: Option<&str>,
    cleaned_reply: &str,
) -> usize {
    target.ensure_story_tree();
    let base_tables = {
        let mut t = target.resolve_branch_memory_tables(captured_leaf_id);
        if t.is_empty() {
            t = default_theater_memory_tables();
        }
        t
    };
    apply_manual_memory_table_refresh_with_base(
        target,
        captured_leaf_id,
        cleaned_reply,
        &base_tables,
        None,
        None,
    )
}

pub(crate) fn apply_manual_memory_table_refresh_with_base(
    target: &mut TheaterSession,
    captured_leaf_id: Option<&str>,
    cleaned_reply: &str,
    base_tables: &[TheaterMemoryTable],
    expected_source_fingerprint: Option<u64>,
    manual_session_rev: Option<(
        &BoundedManualEditTracker<ManualMemoryTableEditRecord>,
        &str,
        u64,
    )>,
) -> usize {
    target.ensure_story_tree();
    if let Some(orig_leaf) = captured_leaf_id {
        let applied_ops = apply_sidecar_delta_and_propagate_with_base(
            target,
            orig_leaf,
            cleaned_reply,
            base_tables,
            expected_source_fingerprint,
            manual_session_rev,
        );
        if applied_ops > 0 {
            target.memory_table_enabled = true;
        }
        applied_ops
    } else {
        if target.active_leaf_id.is_some() {
            return 0;
        }
        let mut latest_tables = target.resolve_branch_memory_tables(None);
        if latest_tables.is_empty() {
            latest_tables = default_theater_memory_tables();
        }
        let root_manual_rec =
            manual_session_rev.and_then(|(tracker, sid, _)| tracker.snapshot(sid, "__root__"));
        let root_guard = root_manual_rec
            .as_ref()
            .zip(manual_session_rev.map(|(_, _, rev)| rev))
            .map(|(rec, rev)| (rec, rev));
        let mut applied_ops = 0usize;
        apply_memory_table_json_body_with_base(
            cleaned_reply,
            &mut latest_tables,
            base_tables,
            root_guard,
            &mut applied_ops,
        );
        if applied_ops > 0 {
            target.memory_table_enabled = true;
            target.memory_tables = latest_tables;
        }
        applied_ops
    }
}

pub(super) fn collect_memory_table_turn_excerpts(
    active_turns: &[TheaterTurn],
    card_name: &str,
    persona_name: &str,
    is_incremental_sidecar: bool,
) -> Vec<String> {
    // Sidecar auto-update only feeds the latest 1-2 turns (with status blocks stripped) alongside
    // the current 6-table snapshot so background token cost stays minimal; manual full rebuild
    // retains the full 24,000-char scan window.
    let max_excerpt_chars = if is_incremental_sidecar { 6_000 } else { 24_000 };
    let max_stage_turns = if is_incremental_sidecar { 2 } else { usize::MAX };
    let mut excerpts: Vec<String> = Vec::new();
    let mut used_chars = 0usize;
    let mut stage_turns_seen = 0usize;
    for turn in active_turns.iter().rev() {
        if turn.role == "stage" {
            if stage_turns_seen >= max_stage_turns {
                break;
            }
            stage_turns_seen += 1;
        }
        let line = if turn.role == "user" {
            turn.user_input
                .as_deref()
                .map(|u| format!("【{persona_name}】{}", u.trim()))
                .unwrap_or_default()
        } else {
            let text = turn
                .beats
                .iter()
                .map(|b| strip_status_blocks_for_prompt(b.display_text.trim()))
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join("\n");
            if text.is_empty() {
                String::new()
            } else {
                format!("【{card_name}】{text}")
            }
        };
        if line.is_empty() {
            continue;
        }
        let len = line.chars().count();
        if !excerpts.is_empty() && used_chars + len > max_excerpt_chars {
            break;
        }
        used_chars += len;
        excerpts.push(line);
    }
    excerpts.reverse();
    excerpts
}

const MAX_CHRONICLES_FOR_MEMORY_BACKFILL_CHARS: usize = 8_000;

/// Returns true when the memory ledger is freshly enabled or missing core long-term sheets
/// (`tbl_quests` or `tbl_events` has 0 non-empty rows) so even automatic sidecar backfill
/// pulls active-branch Chronicles to recover historical debts, deadlines, and open threads.
pub(crate) fn tables_need_chronicle_backfill(tables: &[TheaterMemoryTable]) -> bool {
    let sheet_has_rows = |id: &str| {
        tables
            .iter()
            .find(|t| t.id == id)
            .is_some_and(|t| {
                t.rows
                    .iter()
                    .any(|r| r.iter().any(|c| !c.trim().is_empty()))
            })
    };
    !sheet_has_rows("tbl_quests") || !sheet_has_rows("tbl_events")
}

const CHRONICLE_BACKFILL_TIMELINE_NOTE: &str = "> 时序规则：以下编年史按幕区间记录历史快照；若较晚卷宗或最新对话已核销、查验或推进前序未决伏笔/待办，一律以较晚发生的剧情为准。";

const PRIOR_CHRONICLES_REFERENCE_HEADER: &str =
    "## 前序卷宗背景（只读参考，仅用于核对并核销前文未决伏笔，严禁重复复述前序剧情）";

const SUMMARIZE_STORY_SYS_PROMPT: &str = "你是资深的互动小说剧情书记官。请根据既有编年史、前情提要与最新对话记录，提炼一份高保真、客观、结构化的「前情提要」（控制在 400~800 字），用于长期剧情记忆维持。\n请分成两部分输出：\n【剧情脉络】\n按时间线列出核心剧情进展、人物关系与态度转折；\n【硬事实与未决账本】\n只保留截至最新一幕仍未解决的金额/借款/交易/筹码、限时约定与地点、关键道具归属、角色信息差/隐秘身份与未解伏笔（严禁省略具体数字、人名与截止时间）；前序编年史中已被最新对话核销、查验、揭穿或推进完结的伏笔与待办，必须归入【剧情脉络】并从未决账本中移除，严禁把已完结事项继续列为未决。\n严格客观事实要求：只记录中立、可核验的事件与状态事实，严禁照搬或复述正文中的感官形容词、比喻、修辞意象或文学抒情描写（防止记忆回声循环）。\n只输出纯中文摘要正文，不要输出任何客套话、不要输出 <think> 或多余标记。";

const ARCHIVE_CHRONICLE_BATCH_SYS_PROMPT: &str = "你是互动小说长篇卷宗书记官。请将下面这一阶段连续剧情压制成一份高保真、客观准确的「卷宗小结」（控制在 450~800 字），供后续对话在隐藏该阶段原文后维持无损长期记忆。\n请严格分成两部分输出：\n【剧情脉络】\n按时间先后交代核心事件、场景推进与人物态度/关系的关键转折；\n【硬事实与未决账本】\n逐条精确锁定：\n1. 具体金额/债务/转账/筹码/关键数值变动（严禁省略具体数字与对象，如“转给某人30万、次日需凑28万保证金”）；\n2. 重要承诺、约会/截止期限与具体地点；\n3. 关键道具归属与去向；\n4. 人物信息差、隐秘身份（谁知道/谁不知情）以及截至本阶段末仍未解决的伏笔与待办；\n5. 已核销前文伏笔：若本阶段剧情已查验、揭穿、履约、结清或推进了前序卷宗中的未决事项/道具/疑问，务必简明写清“已查验/已解决/已核销”的最终结果，供后续卷宗覆盖旧待办。\n严格客观事实要求：仅记录简洁、中立、可核验的状态与事件事实，严禁照搬正文中的感官形容词、比喻、修辞意象或抒情描写（防止记忆回声循环）；严禁脑补未发生的情节，严禁重复复述前序卷宗已有剧情，只输出纯中文正文，不要输出客套话或 <think> 标签。";

const CONSOLIDATE_CHRONICLES_SYS_PROMPT: &str = "你是互动小说总编纂官。请将下面多段「阶段小总结」通盘合并、去重并梳理成一份高保真的「阶段大总结」（控制在 800~1400 字）。\n请严格分成两部分输出：\n【阶段剧情总览】\n保留所有不可逆的关键剧情节点、人物关系定型与因果链，只压缩已经完结的日常过渡细节；\n【未决硬事实账本（严禁压缩蒸发）】\n凡在前文小总结中截至末幕仍未结清或了结的：具体债务/转账金额、限时截止期限与约定地点、关键道具归属、尚未揭穿的身份秘密与信息差、以及未收束的伏笔暗线，必须 100% 保留具体人名与数字，严禁在合并过程中抹平或省略。\n时序核销规则：合并多段小总结时，凡早期小总结中标注为“未查验/未决/待办”的事项，只要在较晚小总结中已被查验、解决、揭穿或结清，必须把最终结果归入【阶段剧情总览】并从【未决硬事实账本】中剔除，严禁把已核销的旧待办继续保留为未决。\n严格客观事实要求：仅保留简洁客观的事实记录，严禁照搬正文感官形容词、比喻或修辞意象；严禁编造，只输出纯中文大总结正文，不要输出客套话或 <think> 标签。";

/// Compose a compact, read-only reference of active-branch chronicles strictly preceding
/// `start_chapter` (`0 < end_chapter < start_chapter`), capped at `max_chars` (newest-first
/// selection restored to chronological order), so a new archive batch can explicitly record
/// when an earlier pending hook/item/debt was resolved.
pub(crate) fn compose_prior_chronicles_reference(
    session: &TheaterSession,
    path_set: &std::collections::HashSet<&str>,
    start_chapter: usize,
    max_chars: usize,
) -> String {
    if start_chapter <= 1 || max_chars == 0 {
        return String::new();
    }
    let header_len = PRIOR_CHRONICLES_REFERENCE_HEADER.chars().count();
    if max_chars <= header_len + 2 {
        return String::new();
    }
    let body_budget = max_chars - header_len - 2;

    let mut prior: Vec<&TheaterChronicleEntry> = session
        .active_chronicles_for_nodes(path_set)
        .into_iter()
        .filter(|c| c.end_chapter > 0 && c.end_chapter < start_chapter)
        .collect();
    if prior.is_empty() {
        return String::new();
    }
    prior.sort_by_key(|c| (c.end_chapter, c.start_chapter));

    let mut rev_blocks = Vec::new();
    let mut used = 0usize;
    for entry in prior.into_iter().rev() {
        let badge = if entry.tier == "grand" {
            "阶段大总结"
        } else {
            "卷宗小结"
        };
        let range = if entry.start_chapter > 0 && entry.end_chapter >= entry.start_chapter {
            format!("第 {}–{} 幕", entry.start_chapter, entry.end_chapter)
        } else {
            entry.title.clone()
        };
        let block = format!(
            "### 【{badge} · {range}】{}\n{}",
            entry.title.trim(),
            entry.content.trim()
        );
        let sep_len = if rev_blocks.is_empty() { 0 } else { 2 };
        let block_len = block.chars().count();
        if used + sep_len + block_len <= body_budget {
            used += sep_len + block_len;
            rev_blocks.push(block);
        } else if rev_blocks.is_empty() {
            let truncated = if body_budget >= 2 {
                let mut s: String = block.chars().take(body_budget - 1).collect();
                s.push('…');
                s
            } else {
                block.chars().take(body_budget).collect()
            };
            rev_blocks.push(truncated);
            break;
        } else {
            break;
        }
    }
    if rev_blocks.is_empty() {
        return String::new();
    }
    rev_blocks.reverse();
    format!("{PRIOR_CHRONICLES_REFERENCE_HEADER}\n\n{}", rev_blocks.join("\n\n"))
}

/// Compose active-branch Chronicles (prioritizing newest entries when capped) plus active
/// branch summary for Memory Ledger backfill and session summarization.
pub(crate) fn compose_branch_chronicles_for_memory_backfill(
    session: &TheaterSession,
    leaf_id: Option<&str>,
    max_chars: usize,
) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let path_nodes = session.path_node_refs(leaf_id);
    let path_set: std::collections::HashSet<&str> =
        path_nodes.iter().map(|n| n.id.as_str()).collect();
    let active_chronicles = session.active_chronicles_for_nodes(&path_set);

    let mut rev_blocks = Vec::new();
    let mut used = 0usize;
    let mut has_chronicle_block = false;

    let branch_summary = session.resolve_branch_story_summary(leaf_id);
    if !branch_summary.trim().is_empty() {
        let block = format!("## 【自由手记 / 前情摘要】\n{}", branch_summary.trim());
        let len = block.chars().count();
        if len <= max_chars {
            used += len;
            rev_blocks.push(block);
        }
    }

    for entry in active_chronicles.into_iter().rev() {
        let badge = if entry.tier == "grand" {
            "阶段大总结"
        } else {
            "卷宗小结"
        };
        let range = if entry.start_chapter > 0 && entry.end_chapter >= entry.start_chapter {
            format!("第 {}–{} 幕", entry.start_chapter, entry.end_chapter)
        } else {
            entry.title.clone()
        };
        let block = format!(
            "## 【{badge} · {range}】{}\n{}",
            entry.title.trim(),
            entry.content.trim()
        );
        let len = block.chars().count() + 2;
        if !rev_blocks.is_empty() && used + len > max_chars {
            break;
        }
        used += len;
        has_chronicle_block = true;
        rev_blocks.push(block);
    }
    rev_blocks.reverse();
    let body = rev_blocks.join("\n\n");
    if has_chronicle_block {
        let note_len = CHRONICLE_BACKFILL_TIMELINE_NOTE.chars().count();
        if note_len + 2 + body.chars().count() <= max_chars {
            return format!("{CHRONICLE_BACKFILL_TIMELINE_NOTE}\n\n{body}");
        }
    }
    body
}

/// Build sidecar/backfill memory-ledger messages for a branch, automatically injecting a
/// bounded read-only MVU `stat_data` summary and optional active-branch Chronicles context.
pub(super) fn build_branch_memory_table_backfill_messages(
    tables: &[TheaterMemoryTable],
    excerpts: &[String],
    active_turns: &[TheaterTurn],
    card: &CharacterCard,
    persona_name: &str,
    chronicles_context: Option<&str>,
) -> Vec<Value> {
    let active_stat_data = resolve_branch_stat_data(active_turns, card);
    crate::service::performance::memory_table::build_memory_table_backfill_messages_with_context(
        tables,
        excerpts,
        &card.name,
        persona_name,
        active_stat_data.as_ref(),
        chronicles_context,
    )
}

/// Append a Single-Source-of-Truth boundary note to the Memory Table sidecar prompt when
/// `living_mind_four` (Four-Mind) is enabled so the ledger never writes subjective attitudes,
/// psychological diagnoses, or motive guesses that fight Four-Mind.
pub(super) fn append_consciousness_memory_table_boundary_note(
    messages: &mut Vec<Value>,
    session: &TheaterSession,
) {
    let four_mind_active = session.persona_analyzer_enabled
        && session
            .persona_analyzer_config
            .as_ref()
            .and_then(|c| c.template_id.as_deref())
            .is_some_and(|t| t.eq_ignore_ascii_case("living_mind_four"));
    if !four_mind_active {
        return;
    }
    const FOUR_MIND_BOUNDARY_NOTE: &str = "\n【四元意识单一事实源分工】本存档已开启「四元意识」引擎负责角色的深层心理、态度、爱欲张力与主观动机；\
        请勿在记忆表册（尤其是「人物与实时状态」）中写入主观心理评价、好感猜测、内心动机或情绪长篇剖析。\
        记忆表册仅保留可客观核验的物理与时空事实（衣装、伤势、确切房间位置、地图连通、物品归属与硬性事件节点）。";
    if let Some(sys_msg) = messages
        .iter_mut()
        .find(|m| m.get("role").and_then(Value::as_str) == Some("system"))
    {
        if let Some(existing) = sys_msg.get("content").and_then(Value::as_str) {
            let merged = format!("{existing}{FOUR_MIND_BOUNDARY_NOTE}");
            sys_msg["content"] = Value::String(merged);
        }
    }
}

/// Append a concise Phase 5B deterministic ledger non-duplication note to the Memory Table
/// sidecar extraction prompt whenever the active branch has authoritative resource/obligation
/// ledger records, preventing Memory Tables from contradicting settled/known ledger truth.
pub(super) fn append_ledger_memory_table_non_duplication_note(
    messages: &mut Vec<Value>,
    session: &TheaterSession,
    leaf_id: Option<&str>,
) {
    let Some(ref journal) = session.resource_ledger else {
        return;
    };
    let ancestor_ids: Vec<String> = session
        .path_node_refs(leaf_id)
        .into_iter()
        .map(|n| n.id.clone())
        .collect();
    let Ok(ledger_state) =
        crate::domain::stage::replay_resource_ledger_for_path(journal, &ancestor_ids)
    else {
        return;
    };
    let Some(note) =
        crate::domain::stage::build_ledger_memory_table_non_duplication_note(&ledger_state)
    else {
        return;
    };
    let trimmed = note.trim();
    if trimmed.is_empty() {
        return;
    }
    if let Some(sys_msg) = messages
        .first_mut()
        .filter(|m| m.get("role").and_then(Value::as_str) == Some("system"))
    {
        if let Some(content) = sys_msg.get("content").and_then(Value::as_str) {
            let merged = format!("{content}\n\n{trimmed}");
            if let Some(obj) = sys_msg.as_object_mut() {
                obj.insert("content".into(), Value::String(merged));
            }
            return;
        }
    }
    messages.insert(0, json!({ "role": "system", "content": trimmed }));
}

impl TheaterManager {
    /// One-click AI distillation of the active story branch into `session.story_summary`.
    /// Never called automatically behind the user's back.
    pub fn update_memory_tables(
        &self,
        session_id: &str,
        tables: Option<Vec<TheaterMemoryTable>>,
        enabled: Option<bool>,
        auto_extract: Option<bool>,
        update_mode: Option<TheaterMemoryTableUpdateMode>,
        init_default: bool,
        upgrade_template: bool,
    ) -> Result<TheaterSession> {
        let mut catalog = self.lock_catalog();
        let target = catalog
            .sessions
            .get_mut(session_id)
            .ok_or_else(|| AppError::NotFound(format!("Theater session '{session_id}' not found")))?;
        target.ensure_story_tree();
        let prev_tables = target.resolve_branch_memory_tables(target.active_leaf_id.as_deref());
        let mut tables_manually_mutated = false;
        if init_default {
            target.memory_tables = default_theater_memory_tables();
            tables_manually_mutated = true;
        } else if upgrade_template {
            target.memory_tables = upgrade_memory_tables_to_six_sheet_template(&target.memory_tables);
            tables_manually_mutated = true;
        } else if let Some(next_tables) = tables {
            target.memory_tables = next_tables;
            tables_manually_mutated = true;
        }
        if let Some(flag) = enabled {
            target.memory_table_enabled = flag;
            if flag && target.memory_tables.is_empty() {
                target.memory_tables = default_theater_memory_tables();
            }
        }
        if let Some(mode) = update_mode {
            target.memory_table_update_mode = mode;
            target.memory_table_auto_extract = mode != TheaterMemoryTableUpdateMode::Manual;
        } else if let Some(auto) = auto_extract {
            target.memory_table_auto_extract = auto;
            if !auto {
                target.memory_table_update_mode = TheaterMemoryTableUpdateMode::Manual;
            } else if target.memory_table_update_mode == TheaterMemoryTableUpdateMode::Manual {
                target.memory_table_update_mode = TheaterMemoryTableUpdateMode::Sidecar;
            }
        }
        // Keep the active leaf node snapshot synchronized so manual/backfill edits stay branch-bound.
        let tracked_leaf_id = target
            .active_leaf_id
            .clone()
            .unwrap_or_else(|| "__root__".to_string());
        if tables_manually_mutated {
            record_manual_memory_table_edit(
                &self.manual_memory_table_edits,
                session_id,
                &tracked_leaf_id,
                &prev_tables,
                &target.memory_tables,
            );
        }
        if let Some(leaf_id) = target.active_leaf_id.clone() {
            if let Some(node) = target.story_nodes.iter_mut().find(|n| n.id == leaf_id) {
                node.memory_tables = Some(target.memory_tables.clone());
            }
        }
        target.updated_at = Utc::now().to_rfc3339();
        let cloned = target.clone();
        self.save_single_session(&mut catalog, session_id)?;
        Ok(cloned)
    }

    /// Use the summary/sidecar (or primary) LLM to distill recent active-branch chapters into
    /// incremental row updates for the session's structured Memory Ledger.
    pub async fn refresh_memory_tables(
        &self,
        session_id: &str,
        config: &RuntimeConfig,
    ) -> Result<Value> {
        self.refresh_memory_tables_for_node(session_id, None, config)
            .await
    }

    /// Branch-safe sidecar Memory Ledger sync. When `target_node_id` is supplied (post-turn
    /// background mode), updates that node's snapshot directly and only refreshes session-level
    /// `memory_tables` if the user is still on that branch.
    pub async fn refresh_memory_tables_for_node(
        &self,
        session_id: &str,
        target_node_id: Option<&str>,
        config: &RuntimeConfig,
    ) -> Result<Value> {
        {
            let mut active = self
                .refreshing_memory_sessions
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if !active.insert(session_id.to_string()) {
                return Err(AppError::Other("当前篇章正在同步记忆表册，请稍候。".into()));
            }
        }
        struct RefreshGuard<'a> {
            set: &'a Mutex<std::collections::HashSet<String>>,
            id: String,
        }
        impl Drop for RefreshGuard<'_> {
            fn drop(&mut self) {
                let mut active = self.set.lock().unwrap_or_else(|e| e.into_inner());
                active.remove(&self.id);
            }
        }
        let _guard = RefreshGuard {
            set: &self.refreshing_memory_sessions,
            id: session_id.to_string(),
        };

        let (
            session,
            card,
            persona,
            preset_framing,
            active_turns,
            resolved_leaf_id,
            base_tables_opt,
            source_fingerprint,
            launch_manual_rev,
        ) = {
            let mut catalog = self.lock_catalog();
            let launch_manual_rev = self.current_manual_memory_table_rev();
            let mut session_clone = catalog
                .sessions
                .get_cloned(session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            session_clone.ensure_story_tree();
            let leaf_id = target_node_id
                .map(ToOwned::to_owned)
                .or_else(|| session_clone.active_leaf_id.clone());
            let source_fingerprint = leaf_id
                .as_deref()
                .and_then(|nid| universal_state::story_node_content_fingerprint(&session_clone, nid));
            let active_turns = session_clone.turns_for_node_path(leaf_id.as_deref());
            let branch_tables = session_clone.resolve_branch_memory_tables(leaf_id.as_deref());
            let card = catalog
                .cards
                .get_cloned(&session_clone.card_id)
                .ok_or_else(|| AppError::NotFound("Theater card missing".into()))?;
            let persona = resolve_effective_persona(&catalog, Some(&session_clone));
            let preset_framing =
                resolve_sidecar_preset_framing(&catalog, &session_clone, &card, &persona);
            (
                session_clone,
                card,
                persona,
                preset_framing,
                active_turns,
                leaf_id,
                branch_tables,
                source_fingerprint,
                launch_manual_rev,
            )
        };

        let base_tables = if base_tables_opt.is_empty() {
            default_theater_memory_tables()
        } else {
            base_tables_opt
        };

        let excerpts = collect_memory_table_turn_excerpts(
            &active_turns,
            &card.name,
            &persona.name,
            target_node_id.is_some(),
        );
        if excerpts.is_empty() {
            return Err(AppError::Parse("当前篇章尚无可供梳理的剧情正文。".into()));
        }

        let include_chronicles =
            target_node_id.is_none() || tables_need_chronicle_backfill(&base_tables);
        let chronicles_context = if include_chronicles {
            let text = compose_branch_chronicles_for_memory_backfill(
                &session,
                resolved_leaf_id.as_deref(),
                MAX_CHRONICLES_FOR_MEMORY_BACKFILL_CHARS,
            );
            (!text.trim().is_empty()).then_some(text)
        } else {
            None
        };

        let mut messages = build_branch_memory_table_backfill_messages(
            &base_tables,
            &excerpts,
            &active_turns,
            &card,
            &persona.name,
            chronicles_context.as_deref(),
        );
        append_ledger_memory_table_non_duplication_note(
            &mut messages,
            &session,
            resolved_leaf_id.as_deref(),
        );
        append_consciousness_memory_table_boundary_note(&mut messages, &session);
        apply_sidecar_preset_framing(&mut messages, &preset_framing);
        let mut ledger_sampling = crate::domain::stage::SamplingParams::default();
        ledger_sampling.temperature = Some(0.25);
        ledger_sampling.max_tokens = Some(if chronicles_context.is_some() { 3072 } else { 2048 });
        let (cleaned_reply, _used_provider, _used_model) = Self::chat_sidecar_once_with_failover(
            Some(&session),
            config,
            None,
            &messages,
            &ledger_sampling,
            SanitizeProfile::SidecarStructured,
            "记忆表格",
            true,
        )
        .await?;

        // Replay delta ops inside the catalog lock against the LATEST branch memory tables
        // so manual edits or concurrent turns submitted while Sidecar ran are never clobbered.
        let (updated_session, applied_ops) = {
            let mut catalog = self.lock_catalog();
            let (changed, (cloned, applied_ops)) = catalog
                .sessions
                .mutate_if_changed(session_id, |target| {
                    target.ensure_story_tree();
                    let applied_ops = if let Some(tid) = target_node_id {
                        apply_sidecar_delta_and_propagate_with_base(
                            target,
                            tid,
                            &cleaned_reply,
                            &base_tables,
                            source_fingerprint,
                            Some((&self.manual_memory_table_edits, session_id, launch_manual_rev)),
                        )
                    } else {
                        apply_manual_memory_table_refresh_with_base(
                            target,
                            resolved_leaf_id.as_deref(),
                            &cleaned_reply,
                            &base_tables,
                            source_fingerprint,
                            Some((&self.manual_memory_table_edits, session_id, launch_manual_rev)),
                        )
                    };
                    if applied_ops > 0 {
                        target.updated_at = Utc::now().to_rfc3339();
                        (true, (target.clone(), applied_ops))
                    } else {
                        (false, (target.clone(), 0))
                    }
                })
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            if changed {
                self.save_single_session(&mut catalog, session_id)?;
            }
            (cloned, applied_ops)
        };
        Ok(json!({
            "session": serialize_session_for_ipc(&updated_session)?,
            "appliedOps": applied_ops,
        }))
    }

    pub(crate) fn session_has_story_node(&self, session_id: &str, node_id: &str) -> bool {
        let mut catalog = self.lock_catalog();
        let Some(session) = catalog.sessions.get(session_id) else {
            return false;
        };
        session.story_nodes.iter().any(|n| n.id == node_id)
            || (session.story_nodes.is_empty() && session.turns.iter().any(|t| t.id == node_id))
    }

    /// Spawn optional fire-and-forget post-turn maintenance tasks:
    /// 1) Zero-intrusion Sidecar memory-table sync (when enabled & mode == Sidecar), serialized
    ///    through a per-session FIFO queue so rapid consecutive turns are never dropped.
    /// 2) Auto-archive batch + automatic `small` -> `grand` chronicle consolidation (when enabled).
    pub(super) fn spawn_post_turn_memory_maintenance(
        self: &Arc<Self>,
        updated_session: &TheaterSession,
        turn_id: &str,
        config: &RuntimeConfig,
        event_bus: &EventBus,
    ) {
        if updated_session.memory_table_enabled
            && updated_session.effective_memory_table_mode()
                == TheaterMemoryTableUpdateMode::Sidecar
        {
            let should_spawn = {
                let mut queues = self
                    .pending_memory_refresh_nodes
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                enqueue_pending_memory_refresh(
                    &mut queues,
                    &updated_session.id,
                    turn_id,
                    PENDING_MEMORY_REFRESH_CAP,
                )
            };
            if should_spawn {
                let mgr = Arc::clone(self);
                let sid = updated_session.id.clone();
                let cfg = config.clone();
                let bus = event_bus.clone();
                tokio::spawn(async move {
                    struct DrainerPanicGuard<'a> {
                        queues: &'a Mutex<
                            std::collections::HashMap<String, std::collections::VecDeque<String>>,
                        >,
                        session_id: String,
                        armed: bool,
                    }
                    impl Drop for DrainerPanicGuard<'_> {
                        fn drop(&mut self) {
                            if self.armed {
                                let mut map =
                                    self.queues.lock().unwrap_or_else(|e| e.into_inner());
                                map.remove(&self.session_id);
                            }
                        }
                    }

                    let mut guard = DrainerPanicGuard {
                        queues: &mgr.pending_memory_refresh_nodes,
                        session_id: sid.clone(),
                        armed: true,
                    };

                    loop {
                        let next_tid = {
                            let mut queues = mgr
                                .pending_memory_refresh_nodes
                                .lock()
                                .unwrap_or_else(|e| e.into_inner());
                            pop_next_pending_memory_refresh(&mut queues, &sid)
                        };
                        let Some(next_tid) = next_tid else {
                            guard.armed = false;
                            break;
                        };

                        if !mgr.session_has_story_node(&sid, &next_tid) {
                            continue;
                        }

                        // If a manual refresh is currently in-flight for this session, wait briefly
                        // for it to release `refreshing_memory_sessions` instead of dropping this turn.
                        for _ in 0..300 {
                            let busy = mgr
                                .refreshing_memory_sessions
                                .lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .contains(&sid);
                            if !busy {
                                break;
                            }
                            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
                        }

                        if !mgr.session_has_story_node(&sid, &next_tid) {
                            continue;
                        }

                        match mgr
                            .refresh_memory_tables_for_node(&sid, Some(&next_tid), &cfg)
                            .await
                        {
                            Ok(val) => {
                                let ops = val.get("appliedOps").and_then(Value::as_u64).unwrap_or(0);
                                if ops > 0 {
                                    emit_theater_event(
                                        &bus,
                                        EventKind::OutputDelta,
                                        OperationStatus::Delta,
                                        json!({
                                            "domain": "theater",
                                            "event": "memory_tables_updated",
                                            "sessionId": sid,
                                            "turnId": next_tid,
                                            "appliedOps": ops,
                                        }),
                                    );
                                }
                            }
                            Err(err) => {
                                tracing::warn!(
                                    session_id = %sid,
                                    turn_id = %next_tid,
                                    "Theater Sidecar memory table sync failed: {err}"
                                );
                                emit_theater_event(
                                    &bus,
                                    EventKind::StateChanged,
                                    OperationStatus::Delta,
                                    json!({
                                        "domain": "theater",
                                        "event": "memory_tables_error",
                                        "sessionId": sid,
                                        "turnId": next_tid,
                                        "error": err.to_string(),
                                    }),
                                );
                            }
                        }
                    }
                });
            }
        }

        if updated_session.compaction.auto_archive_enabled {
            let target_leaf_id = updated_session.active_leaf_id.clone();
            let path_nodes = updated_session.path_to_node(target_leaf_id.as_deref());
            let ordered_ids: Vec<&str> = path_nodes.iter().map(|n| n.id.as_str()).collect();
            let hidden = updated_session.hidden_node_ids_for_stage_order(&ordered_ids);
            let unarchived_count = path_nodes
                .iter()
                .filter(|n| !hidden.contains(n.id.as_str()))
                .count();
            let trigger_threshold = updated_session
                .compaction
                .keep_recent_raw_chapters
                .saturating_add(updated_session.compaction.archive_batch_size);
            if unarchived_count >= trigger_threshold {
                let mgr = Arc::clone(self);
                let sid = updated_session.id.clone();
                let cfg = config.clone();
                let bus = event_bus.clone();
                let consolidate_threshold =
                    updated_session.compaction.auto_consolidate_threshold.max(2);
                tokio::spawn(async move {
                    match mgr
                        .archive_batch_for_leaf(&sid, target_leaf_id.as_deref(), None, None, &cfg)
                        .await
                    {
                        Ok(val) => {
                            emit_theater_event(
                                &bus,
                                EventKind::OutputDelta,
                                OperationStatus::Delta,
                                json!({
                                    "domain": "theater",
                                    "event": "chronicle_archived",
                                    "sessionId": sid,
                                    "entry": val.get("entry").cloned().unwrap_or(Value::Null),
                                }),
                            );
                            // Auto-roll branch-exclusive small chronicles into a grand arc when
                            // threshold is reached on the pinned branch (never destroying shared
                            // pre-fork small chronicles still referenced by sibling branches).
                            // Inspect the in-memory session directly instead of round-tripping
                            // the full serialized IPC session JSON back into `TheaterSession`.
                            let small_count = {
                                let mut catalog = mgr.lock_catalog();
                                catalog
                                    .sessions
                                    .get(&sid)
                                    .map(|s| {
                                        select_consolidatable_small_chronicles(
                                            s,
                                            target_leaf_id.as_deref(),
                                        )
                                        .len()
                                    })
                                    .unwrap_or(0)
                            };
                            if small_count >= consolidate_threshold {
                                match mgr
                                    .consolidate_chronicles_for_leaf(
                                        &sid,
                                        target_leaf_id.as_deref(),
                                        &cfg,
                                    )
                                    .await
                                {
                                    Ok(grand_val) => {
                                        emit_theater_event(
                                            &bus,
                                            EventKind::OutputDelta,
                                            OperationStatus::Delta,
                                            json!({
                                                "domain": "theater",
                                                "event": "chronicle_consolidated",
                                                "sessionId": sid,
                                                "entry": grand_val.get("entry").cloned().unwrap_or(Value::Null),
                                            }),
                                        );
                                    }
                                    Err(err) => {
                                        tracing::warn!(
                                            session_id = %sid,
                                            "Theater auto chronicle consolidation failed: {err}"
                                        );
                                    }
                                }
                            }
                        }
                        Err(err) => {
                            tracing::warn!(
                                session_id = %sid,
                                "Theater auto chronicle archive failed: {err}"
                            );
                        }
                    }
                });
            }
        }
    }
    /// Draft or expand an in-character `{{user}}` reply / action into the composer (Impersonate).
    ///
    /// Uses a compact, HTML-stripped recent-turn context with the active preset's sidecar framing,
    /// model-aware thinking policy, 45s timeout, and automatic fallback model — avoiding dumping
    /// 50k+ tokens of full card lorebook / HTML widget `<style>` rules into a short drafting call.
    pub async fn impersonate_reply(
        &self,
        session_id: &str,
        hint: Option<&str>,
        config: &RuntimeConfig,
        _local_e5: LocalE5Embedder,
        _repo: &Arc<dyn MemoryRepo>,
    ) -> Result<Value> {
        let (session, card, persona, preset_framing, context_turns, branch_summary) = {
            let mut catalog = self.lock_catalog();
            let mut session_clone = catalog
                .sessions
                .get_cloned(session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            session_clone.ensure_story_tree();
            let leaf_id = session_clone.active_leaf_id.clone();
            let context_turns = session_clone.turns_for_node_path(leaf_id.as_deref());
            let branch_summary = session_clone.resolve_branch_story_summary(leaf_id.as_deref());
            let card = catalog
                .cards
                .get_cloned(&session_clone.card_id)
                .ok_or_else(|| AppError::NotFound("Theater card missing".into()))?;
            let persona = resolve_effective_persona(&catalog, Some(&session_clone));
            let preset_framing =
                resolve_sidecar_preset_framing(&catalog, &session_clone, &card, &persona);
            (
                session_clone,
                card,
                persona,
                preset_framing,
                context_turns,
                branch_summary,
            )
        };

        let messages = build_impersonate_messages(
            session.current_scene_tag.as_deref(),
            &card,
            &persona,
            &context_turns,
            &branch_summary,
            hint,
            &preset_framing,
        );

        let (client, eff_provider, eff_model) =
            Self::resolve_sidecar_client_and_model(&session, None, config)?;
        let sampling = crate::domain::stage::SamplingParams {
            temperature: Some(0.8),
            max_tokens: Some(2048),
            ..Default::default()
        };

        const IMPERSONATE_TIMEOUT_SECS: u64 = 45;
        let call_impersonate_once = |target_client: crate::infra::providers::openai_compat_client::OpenAiCompatClient,
                                     target_model: String,
                                     msgs: Vec<Value>,
                                     samp: crate::domain::stage::SamplingParams| async move {
            let thinking = sidecar_thinking_mode_for(target_client.api_type(), &target_model);
            let raw_reply = tokio::time::timeout(
                std::time::Duration::from_secs(IMPERSONATE_TIMEOUT_SECS),
                target_client.chat_raw_messages_once(&target_model, &msgs, Some(&samp), thinking),
            )
            .await
            .map_err(|_| {
                AppError::Other(format!("玩家代写请求超时（{IMPERSONATE_TIMEOUT_SECS}s）。"))
            })??;
            let draft = clean_impersonate_draft(&raw_reply.content)?;
            if draft.is_empty() {
                return Err(AppError::Parse("模型未能生成有效的代写草稿，请重试。".into()));
            }
            Ok(draft)
        };

        let draft = match call_impersonate_once(
            client.clone(),
            eff_model.clone(),
            messages.clone(),
            sampling.clone(),
        )
        .await
        {
            Ok(draft) => draft,
            Err(primary_err) => {
                tracing::warn!(
                    provider = %eff_provider,
                    model = %eff_model,
                    "impersonate_reply primary attempt failed: {primary_err}"
                );
                if let Some((fb_client, fb_provider, fb_model)) =
                    Self::resolve_fallback_analyzer_client_and_model(
                        &session,
                        config,
                        &eff_provider,
                        &eff_model,
                    )
                {
                    tracing::warn!(
                        primary_provider = %eff_provider,
                        primary_model = %eff_model,
                        fallback_provider = %fb_provider,
                        fallback_model = %fb_model,
                        "impersonate_reply switching to fallback provider/model"
                    );
                    match call_impersonate_once(fb_client, fb_model, messages, sampling).await {
                        Ok(draft) => draft,
                        Err(fb_err) => {
                            tracing::warn!(
                                fallback_provider = %fb_provider,
                                "impersonate_reply fallback attempt failed: {fb_err}"
                            );
                            return Err(primary_err);
                        }
                    }
                } else {
                    return Err(primary_err);
                }
            }
        };

        Ok(json!({ "draft": draft }))
    }

    /// Generate 3–4 plot-grounded continuation sparks via the lightweight sidecar/summary
    /// model (falling back to the active model) without polluting the main story Prompt Cache.
    /// Persists canonical `suggested_actions` onto the target story node ONLY for default/`综合`
    /// style requests so directional style chips never overwrite canonical options on disk.
    pub async fn generate_sparks(
        &self,
        session_id: &str,
        node_id: Option<&str>,
        style_hint: Option<&str>,
        config: &RuntimeConfig,
    ) -> Result<Value> {
        let (
            session,
            card,
            persona,
            preset_framing,
            active_turns,
            active_stat_data,
            branch_summary,
            resolved_node_id,
        ) = {
            let mut catalog = self.lock_catalog();
            let mut session_clone = catalog
                .sessions
                .get_cloned(session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            session_clone.ensure_story_tree();
            let target_nid = node_id
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .or_else(|| session_clone.active_leaf_id.clone());
            let turns = session_clone.turns_for_node_path(target_nid.as_deref());
            let branch_summary = session_clone.resolve_branch_story_summary(target_nid.as_deref());
            let card = catalog
                .cards
                .get_cloned(&session_clone.card_id)
                .ok_or_else(|| AppError::NotFound("Theater card missing".into()))?;
            let active_stat_data = resolve_branch_stat_data(&turns, &card);
            let persona = resolve_effective_persona(&catalog, Some(&session_clone));
            let preset_framing =
                resolve_sidecar_preset_framing(&catalog, &session_clone, &card, &persona);
            (
                session_clone,
                card,
                persona,
                preset_framing,
                turns,
                active_stat_data,
                branch_summary,
                target_nid,
            )
        };

        if active_turns.is_empty() {
            return Err(AppError::Parse("当前篇章尚无正文可供生成续写灵感。".into()));
        }

        let (client, eff_provider, eff_model) =
            Self::resolve_sidecar_client_and_model(&session, None, config)?;

        let messages = build_generate_sparks_messages(
            session.current_scene_tag.as_deref(),
            active_stat_data.as_ref(),
            &card,
            &persona,
            &active_turns,
            &branch_summary,
            style_hint,
            &preset_framing,
        );
        let sampling = crate::domain::stage::SamplingParams {
            temperature: Some(0.82),
            max_tokens: Some(1536),
            ..Default::default()
        };

        const SPARKS_TIMEOUT_SECS: u64 = 45;
        let call_sparks_once = |target_client: crate::infra::providers::openai_compat_client::OpenAiCompatClient,
                                target_model: String,
                                msgs: Vec<Value>,
                                samp: crate::domain::stage::SamplingParams| async move {
            let thinking = sidecar_thinking_mode_for(target_client.api_type(), &target_model);
            let raw_reply = tokio::time::timeout(
                std::time::Duration::from_secs(SPARKS_TIMEOUT_SECS),
                target_client.chat_raw_messages_once(&target_model, &msgs, Some(&samp), thinking),
            )
            .await
            .map_err(|_| {
                AppError::Other(format!("续写灵感请求超时（{SPARKS_TIMEOUT_SECS}s）。"))
            })??;
            let sanitized =
                sanitize_output(&raw_reply.content, SanitizeProfile::SidecarStructured);
            if let Some(err_kind) = sanitized.proxy_error {
                return Err(AppError::Other(err_kind.sidecar_message_for("续写灵感")));
            }
            let sparks = parse_generated_sparks_list(&sanitized.clean_text);
            if sparks.is_empty() {
                return Err(AppError::Parse(
                    "副模型未返回有效选项（疑似被上游渠道拦截或返回了非选项 HTML 页面），请换用其他副模型或重试。".into(),
                ));
            }
            Ok(sparks)
        };

        let (sparks, used_provider, used_model) = match call_sparks_once(
            client.clone(),
            eff_model.clone(),
            messages.clone(),
            sampling.clone(),
        )
        .await
        {
            Ok(sparks) => (sparks, eff_provider, eff_model),
            Err(primary_err) => {
                tracing::warn!(
                    provider = %eff_provider,
                    model = %eff_model,
                    "generate_sparks primary attempt failed: {primary_err}"
                );
                if let Some((fb_client, fb_provider, fb_model)) =
                    Self::resolve_fallback_analyzer_client_and_model(
                        &session,
                        config,
                        &eff_provider,
                        &eff_model,
                    )
                {
                    tracing::warn!(
                        primary_provider = %eff_provider,
                        primary_model = %eff_model,
                        fallback_provider = %fb_provider,
                        fallback_model = %fb_model,
                        "generate_sparks switching to fallback provider/model"
                    );
                    match call_sparks_once(fb_client, fb_model.clone(), messages, sampling).await {
                        Ok(sparks) => (sparks, fb_provider, fb_model),
                        Err(fb_err) => {
                            tracing::warn!(
                                fallback_provider = %fb_provider,
                                fallback_model = %fb_model,
                                "generate_sparks fallback attempt failed: {fb_err}"
                            );
                            return Err(primary_err);
                        }
                    }
                } else {
                    return Err(primary_err);
                }
            }
        };

        // Persist canonical sparks onto the target node ONLY for default / `综合` requests so
        // directional style chips (`意外转折`, `情感拉近`, etc.) never overwrite canonical options.
        let updated_session = if should_persist_canonical_sparks(style_hint) {
            let mut catalog = self.lock_catalog();
            let sess = catalog
                .sessions
                .get_mut(session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            apply_generated_sparks_to_session(sess, resolved_node_id.as_deref(), style_hint, &sparks);
            let cloned = sess.clone();
            self.save_single_session(&mut catalog, session_id)?;
            cloned
        } else {
            let mut catalog = self.lock_catalog();
            catalog.sessions.get_cloned(session_id).unwrap_or(session)
        };

        Ok(json!({
            "sparks": sparks,
            "modelUsed": format!("{used_provider} · {used_model}"),
            "session": serialize_session_for_ipc(&updated_session)?,
        }))
    }


    pub async fn summarize_session(
        self: &Arc<Self>,
        session_id: &str,
        config: &RuntimeConfig,
    ) -> Result<Value> {
        let (session, card, persona, preset_framing, active_turns, captured_leaf_id) = {
            let mut catalog = self.lock_catalog();
            let mut session_clone = catalog
                .sessions
                .get_cloned(session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            session_clone.ensure_story_tree();
            let leaf_id = session_clone.active_leaf_id.clone();
            let turns = session_clone.turns_for_node_path(leaf_id.as_deref());
            let card = catalog
                .cards
                .get_cloned(&session_clone.card_id)
                .ok_or_else(|| AppError::NotFound("Theater card missing".into()))?;
            let persona = resolve_effective_persona(&catalog, Some(&session_clone));
            let preset_framing =
                resolve_sidecar_preset_framing(&catalog, &session_clone, &card, &persona);
            (
                session_clone,
                card,
                persona,
                preset_framing,
                turns,
                leaf_id,
            )
        };

        if active_turns.is_empty() {
            return Err(AppError::Parse("当前篇章尚无对话记录可供提炼摘要。".into()));
        }

        // Collect recent active transcript up to ~18,000 chars with status blocks stripped
        // so repeated status panels never distort or bloat the summary.
        let mut transcript_parts: Vec<String> = Vec::new();
        let mut used_chars = 0usize;
        for turn in active_turns.iter().rev() {
            let entry = if turn.role == "user" {
                turn.user_input
                    .as_deref()
                    .map(|u| format!("【{}】{}", persona.name, u.trim()))
                    .unwrap_or_default()
            } else {
                let text = turn
                    .beats
                    .iter()
                    .map(|b| strip_status_blocks_for_prompt(b.display_text.trim()))
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join("\n");
                if text.is_empty() {
                    String::new()
                } else {
                    format!("【{}】{}", card.name, text)
                }
            };
            if entry.is_empty() {
                continue;
            }
            let len = entry.chars().count();
            if !transcript_parts.is_empty() && used_chars + len > 18_000 {
                break;
            }
            used_chars += len;
            transcript_parts.push(entry);
        }
        transcript_parts.reverse();

        let sys_prompt = SUMMARIZE_STORY_SYS_PROMPT;
        let mut user_payload = String::new();
        let existing_chronicles = compose_branch_chronicles_for_memory_backfill(
            &session,
            captured_leaf_id.as_deref(),
            6_000,
        );
        if !existing_chronicles.trim().is_empty() {
            user_payload.push_str("## 本分支既有编年史与前情提要\n");
            user_payload.push_str(existing_chronicles.trim());
            user_payload.push_str("\n\n");
        }
        user_payload.push_str("## 当前剧情对话记录\n");
        user_payload.push_str(&transcript_parts.join("\n\n"));

        let mut summary_messages = vec![
            json!({ "role": "system", "content": sys_prompt }),
            json!({ "role": "user", "content": user_payload }),
        ];
        apply_sidecar_preset_framing(&mut summary_messages, &preset_framing);
        let summary_sampling = crate::domain::stage::SamplingParams {
            temperature: Some(0.25),
            max_tokens: Some(3072),
            ..Default::default()
        };
        let (final_summary, _used_provider, _used_model) = Self::chat_sidecar_once_with_failover(
            Some(&session),
            config,
            None,
            &summary_messages,
            &summary_sampling,
            SanitizeProfile::SidecarPlainText,
            "剧情摘要",
            true,
        )
        .await?;

        // Pin the generated summary to `captured_leaf_id` from before the LLM await so switching
        // branches mid-summarization never overwrites another branch's summary.
        let updated_session = {
            let mut catalog = self.lock_catalog();
            let target = catalog
                .sessions
                .get_mut(session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            target.ensure_story_tree();
            if let Some(ref leaf_id) = captured_leaf_id {
                if target.story_nodes.iter().any(|n| n.id == *leaf_id) {
                    target
                        .branch_summaries
                        .insert(leaf_id.clone(), final_summary.clone());
                }
                if target.active_leaf_id.as_deref() == Some(leaf_id.as_str()) {
                    target.story_summary = final_summary.clone();
                } else if !target.branch_summaries.is_empty() {
                    target.story_summary =
                        target.resolve_branch_story_summary(target.active_leaf_id.as_deref());
                }
            } else {
                target.set_branch_story_summary(final_summary.clone());
            }
            target.updated_at = Utc::now().to_rfc3339();
            let cloned = target.clone();
            self.save_single_session(&mut catalog, session_id)?;
            cloned
        };

        Ok(json!({
            "session": serialize_session_for_ipc(&updated_session)?,
            "summary": final_summary,
        }))
    }

    /// Resolve the active primary RP `(provider, model)` for this session so sidecar
    /// routing and failover can keep primary RP channels strictly isolated.
    pub(super) fn resolve_active_primary_route(
        session: &TheaterSession,
        config: &RuntimeConfig,
    ) -> (String, String) {
        let clients = build_clients(config);
        let (default_provider, default_model) = resolve_theater_default_route(config);
        let provider = session
            .provider_override
            .as_deref()
            .map(str::trim)
            .filter(|p| !p.is_empty() && clients.contains_key(*p))
            .unwrap_or(default_provider)
            .trim()
            .to_string();
        let model = session
            .model_override
            .as_deref()
            .map(str::trim)
            .filter(|m| !m.is_empty())
            .unwrap_or(default_model)
            .trim()
            .to_string();
        (provider, model)
    }

    /// Unified sidecar / utility model resolver for all non-main-RP Theater tasks
    /// (impersonate, sparks, memory tables, chronicles, consciousness, universal status, CG distill).
    ///
    /// Hierarchy:
    /// 1. Explicit task-level override `(provider, model)`
    /// 2. Session dedicated sidecar (`session.compaction.summary_provider` / `summary_model`)
    /// 3. Global dedicated sidecar (`config.memory_primary`)
    /// 4. Active primary RP route (only when no dedicated sidecar is configured anywhere)
    ///
    /// Note: `config.reason_backup` is strictly reserved for failover in
    /// `resolve_fallback_analyzer_client_and_model` and never hijacks primary sidecar routing.
    pub(super) fn resolve_sidecar_client_and_model(
        session: &TheaterSession,
        task_override: Option<(Option<&str>, Option<&str>)>,
        config: &RuntimeConfig,
    ) -> Result<(
        crate::infra::providers::openai_compat_client::OpenAiCompatClient,
        String,
        String,
    )> {
        let clients = build_clients(config);

        if let Some((ov_prov, ov_model)) = task_override {
            if let Some(p) = ov_prov
                .map(str::trim)
                .filter(|s| !s.is_empty() && clients.contains_key(*s))
            {
                let m = ov_model
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned)
                    .or_else(|| {
                        session
                            .compaction
                            .summary_model
                            .as_deref()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(ToOwned::to_owned)
                    })
                    .or_else(|| {
                        let mm = config.memory_primary.model.trim();
                        (!mm.is_empty()).then(|| mm.to_string())
                    })
                    .unwrap_or_else(|| config.reason_primary.model.clone());
                if !m.trim().is_empty() {
                    if let Some(client) = clients.get(p).cloned() {
                        return Ok((client, p.to_string(), m));
                    }
                }
            }
        }

        let dedicated_provider = session
            .compaction
            .summary_provider
            .as_deref()
            .map(str::trim)
            .filter(|p| !p.is_empty() && clients.contains_key(*p));
        let dedicated_model = session
            .compaction
            .summary_model
            .as_deref()
            .map(str::trim)
            .filter(|m| !m.is_empty());
        if let (Some(p), Some(m)) = (dedicated_provider, dedicated_model) {
            if let Some(client) = clients.get(p).cloned() {
                return Ok((client, p.to_string(), m.to_string()));
            }
        }

        if config.memory_primary.is_enabled() {
            let p = config.memory_primary.provider.trim();
            let m = config.memory_primary.model.trim();
            if let Some(client) = clients.get(p).cloned() {
                return Ok((client, p.to_string(), m.to_string()));
            }
        }

        let (active_primary_prov, active_primary_model) =
            Self::resolve_active_primary_route(session, config);
        let client = clients
            .get(&active_primary_prov)
            .cloned()
            .ok_or_else(|| AppError::Config("请先在设置中配置可用推理模型或专用副模型。".into()))?;
        Ok((client, active_primary_prov, active_primary_model))
    }

    pub(super) fn resolve_summary_client_and_model(
        session: &TheaterSession,
        config: &RuntimeConfig,
    ) -> Result<(crate::infra::providers::openai_compat_client::OpenAiCompatClient, String)> {
        let (client, _provider, model) =
            Self::resolve_sidecar_client_and_model(session, None, config)?;
        Ok((client, model))
    }

    /// Unified one-shot sidecar LLM executor with automatic single-hop failover.
    ///
    /// Executes the primary sidecar route (or card-only route when `session` is `None`).
    /// On HTTP/transport failure, proxy/safety sanitization failure, or empty output
    /// (when `require_non_empty` is true), attempts one failover call via
    /// `resolve_fallback_analyzer_client_and_model` (or card-only `reason_backup`),
    /// recomputing `sidecar_thinking_mode_for` for the fallback client/model.
    ///
    /// Returns `(cleaned_text, used_provider, used_model)`.
    #[allow(clippy::too_many_arguments)]
    pub(super) async fn chat_sidecar_once_with_failover(
        session: Option<&TheaterSession>,
        config: &RuntimeConfig,
        task_override: Option<(Option<&str>, Option<&str>)>,
        messages: &[Value],
        sampling: &crate::domain::stage::SamplingParams,
        profile: SanitizeProfile,
        task_label: &str,
        require_non_empty: bool,
    ) -> Result<(String, String, String)> {
        let (primary_client, primary_provider, primary_model) = match session {
            Some(sess) => Self::resolve_sidecar_client_and_model(sess, task_override, config)?,
            None => super::world_laws_ops::resolve_card_only_sidecar_client_and_model(config)?,
        };

        #[allow(clippy::too_many_arguments)]
        async fn run_sidecar_attempt(
            client: &crate::infra::providers::openai_compat_client::OpenAiCompatClient,
            provider: &str,
            model: &str,
            messages: &[Value],
            sampling: &crate::domain::stage::SamplingParams,
            profile: SanitizeProfile,
            task_label: &str,
            require_non_empty: bool,
        ) -> Result<String> {
            let thinking = sidecar_thinking_mode_for(client.api_type(), model);
            let raw_reply = client
                .chat_raw_messages_once(model, messages, Some(sampling), thinking)
                .await
                .map_err(|err| {
                    AppError::Other(format!(
                        "{task_label}调用失败（{provider} · {model}）：{err}"
                    ))
                })?;
            let sanitized = sanitize_output(&raw_reply.content, profile);
            if let Some(err_kind) = sanitized.proxy_error {
                return Err(AppError::Other(format!(
                    "{}（{provider} · {model}）",
                    err_kind.sidecar_message_for(task_label)
                )));
            }
            let clean = if matches!(profile, SanitizeProfile::SidecarPlainText) {
                sanitized.clean_text.trim().to_string()
            } else {
                sanitized.clean_text
            };
            if require_non_empty && clean.trim().is_empty() {
                return Err(AppError::Other(format!(
                    "{task_label}模型返回了空内容（{provider} · {model}），请稍后重试。"
                )));
            }
            Ok(clean)
        }

        match run_sidecar_attempt(
            &primary_client,
            &primary_provider,
            &primary_model,
            messages,
            sampling,
            profile,
            task_label,
            require_non_empty,
        )
        .await
        {
            Ok(clean) => Ok((clean, primary_provider, primary_model)),
            Err(primary_err) => {
                tracing::warn!(
                    task = task_label,
                    provider = %primary_provider,
                    model = %primary_model,
                    "Sidecar primary attempt failed: {primary_err}"
                );
                let fallback = match session {
                    Some(sess) => Self::resolve_fallback_analyzer_client_and_model(
                        sess,
                        config,
                        &primary_provider,
                        &primary_model,
                    ),
                    None => {
                        super::world_laws_ops::resolve_card_only_fallback_sidecar_client_and_model(
                            config,
                            &primary_provider,
                            &primary_model,
                        )
                    }
                };
                if let Some((fb_client, fb_provider, fb_model)) = fallback {
                    tracing::warn!(
                        task = task_label,
                        primary_provider = %primary_provider,
                        primary_model = %primary_model,
                        fallback_provider = %fb_provider,
                        fallback_model = %fb_model,
                        "Sidecar switching to fallback provider/model"
                    );
                    match run_sidecar_attempt(
                        &fb_client,
                        &fb_provider,
                        &fb_model,
                        messages,
                        sampling,
                        profile,
                        task_label,
                        require_non_empty,
                    )
                    .await
                    {
                        Ok(clean) => Ok((clean, fb_provider, fb_model)),
                        Err(fb_err) => {
                            tracing::warn!(
                                task = task_label,
                                fallback_provider = %fb_provider,
                                fallback_model = %fb_model,
                                "Sidecar fallback attempt failed: {fb_err}"
                            );
                            Err(AppError::Other(format!(
                                "{primary_err}；备用路线回退同样失败：{fb_err}"
                            )))
                        }
                    }
                } else {
                    Err(primary_err)
                }
            }
        }
    }

    /// Batch-archive the oldest unarchived chapters along the active story branch into a
    /// locked `small` chronicle entry and mark those chapters hidden from future `chatHistory`
    /// (preserving a static prompt prefix for high cloud Prompt Cache hit rates).
    pub async fn archive_batch(
        self: &Arc<Self>,
        session_id: &str,
        batch_size_override: Option<usize>,
        keep_recent_override: Option<usize>,
        config: &RuntimeConfig,
    ) -> Result<Value> {
        self.archive_batch_for_leaf(
            session_id,
            None,
            batch_size_override,
            keep_recent_override,
            config,
        )
        .await
    }

    /// Pin-aware `archive_batch` variant that operates on an explicit `target_leaf_id` (falling
    /// back to `session.active_leaf_id` when `None`) and verifies node existence + content
    /// fingerprints before writing back so mid-flight branch switches, edits, or deletions never
    /// corrupt the active branch.
    pub async fn archive_batch_for_leaf(
        self: &Arc<Self>,
        session_id: &str,
        target_leaf_id: Option<&str>,
        batch_size_override: Option<usize>,
        keep_recent_override: Option<usize>,
        config: &RuntimeConfig,
    ) -> Result<Value> {
        {
            let mut active = self
                .archiving_sessions
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if !active.insert(session_id.to_string()) {
                return Err(AppError::Other("当前篇章正在归档卷宗中，请稍候。".into()));
            }
        }
        struct ArchiveGuard<'a> {
            set: &'a Mutex<std::collections::HashSet<String>>,
            id: String,
        }
        impl Drop for ArchiveGuard<'_> {
            fn drop(&mut self) {
                let mut active = self.set.lock().unwrap_or_else(|e| e.into_inner());
                active.remove(&self.id);
            }
        }
        let _guard = ArchiveGuard {
            set: &self.archiving_sessions,
            id: session_id.to_string(),
        };

        let (session, card, persona, preset_framing, pinned_leaf_id, path_nodes) = {
            let mut catalog = self.lock_catalog();
            let mut session_clone = catalog
                .sessions
                .get_cloned(session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            session_clone.ensure_story_tree();
            let pinned_leaf_id = target_leaf_id
                .map(ToOwned::to_owned)
                .or_else(|| session_clone.active_leaf_id.clone());
            if let Some(ref leaf) = pinned_leaf_id {
                if !session_clone.story_nodes.iter().any(|n| n.id == *leaf) {
                    return Err(AppError::NotFound(format!(
                        "目标归档分支节点 '{leaf}' 不存在，已放弃归档。"
                    )));
                }
            }
            let path_nodes = session_clone.path_to_node(pinned_leaf_id.as_deref());
            let card = catalog
                .cards
                .get_cloned(&session_clone.card_id)
                .ok_or_else(|| AppError::NotFound("Theater card missing".into()))?;
            let persona = resolve_effective_persona(&catalog, Some(&session_clone));
            let preset_framing =
                resolve_sidecar_preset_framing(&catalog, &session_clone, &card, &persona);
            (
                session_clone,
                card,
                persona,
                preset_framing,
                pinned_leaf_id,
                path_nodes,
            )
        };

        let keep_recent = keep_recent_override
            .unwrap_or(session.compaction.keep_recent_raw_chapters)
            .clamp(1, 40);
        let batch_size = batch_size_override
            .unwrap_or(session.compaction.archive_batch_size)
            .clamp(2, 50);

        let ordered_ids: Vec<&str> = path_nodes.iter().map(|n| n.id.as_str()).collect();
        let hidden = session.hidden_node_ids_for_stage_order(&ordered_ids);
        let unarchived_indexed: Vec<(usize, &TheaterStoryNode)> = path_nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| !hidden.contains(n.id.as_str()))
            .collect();

        if unarchived_indexed.len() <= keep_recent {
            return Err(AppError::Parse(format!(
                "当前仅有 {} 幕未归档原文，尚未超出保留的最近 {} 幕原文水位。",
                unarchived_indexed.len(),
                keep_recent
            )));
        }
        let eligible_count = unarchived_indexed.len() - keep_recent;
        let take_count = eligible_count.min(batch_size);
        let batch_slice = &unarchived_indexed[..take_count];
        let start_chapter = batch_slice.first().map(|(i, _)| i + 1).unwrap_or(1);
        let end_chapter = batch_slice.last().map(|(i, _)| i + 1).unwrap_or(start_chapter);
        let covered_node_ids: Vec<String> = batch_slice.iter().map(|(_, n)| n.id.clone()).collect();
        let covered_fingerprints =
            capture_covered_node_fingerprints(&session, &covered_node_ids).ok_or_else(|| {
                AppError::Other("归档目标节点快照采集失败，已取消归档。".into())
            })?;

        let mut transcript_parts = Vec::new();
        for (idx, node) in batch_slice {
            let mut block = format!("--- 第 {} 幕 ---\n", idx + 1);
            if let Some(u) = node.user_input.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                block.push_str(&format!("【{}】{}\n", persona.name, u));
            }
            let prose = node
                .stage_turn
                .beats
                .iter()
                .map(|b| strip_status_blocks_for_prompt(b.display_text.trim()))
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join("\n");
            if !prose.is_empty() {
                block.push_str(&format!("【{}】{}", card.name, prose));
            }
            transcript_parts.push(block);
        }
        let transcript = transcript_parts.join("\n\n");
        let default_sys_prompt = ARCHIVE_CHRONICLE_BATCH_SYS_PROMPT;
        let sys_prompt = session
            .compaction
            .custom_summary_prompt
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(default_sys_prompt);
        let path_set: std::collections::HashSet<&str> = ordered_ids.iter().copied().collect();
        let prior_reference =
            compose_prior_chronicles_reference(&session, &path_set, start_chapter, 1_500);
        let user_payload = if prior_reference.is_empty() {
            format!(
                "待归档区间：第 {start_chapter}–{end_chapter} 幕（共 {take_count} 幕）\n\n## 本阶段原始剧情记录\n{transcript}"
            )
        } else {
            format!(
                "待归档区间：第 {start_chapter}–{end_chapter} 幕（共 {take_count} 幕）\n\n{prior_reference}\n\n## 本阶段原始剧情记录\n{transcript}"
            )
        };
        let mut archive_messages = vec![
            json!({ "role": "system", "content": sys_prompt }),
            json!({ "role": "user", "content": user_payload }),
        ];
        apply_sidecar_preset_framing(&mut archive_messages, &preset_framing);
        let archive_sampling = crate::domain::stage::SamplingParams {
            temperature: Some(0.25),
            max_tokens: Some(3072),
            ..Default::default()
        };
        let (content, _used_provider, _used_model) = Self::chat_sidecar_once_with_failover(
            Some(&session),
            config,
            None,
            &archive_messages,
            &archive_sampling,
            SanitizeProfile::SidecarPlainText,
            "编年史归档",
            true,
        )
        .await?;

        let now = Utc::now().to_rfc3339();
        let entry = TheaterChronicleEntry {
            id: new_protocol_id("chron"),
            title: format!("第 {start_chapter}–{end_chapter} 幕小结"),
            tier: "small".into(),
            covered_node_ids,
            start_chapter,
            end_chapter,
            content,
            hide_covered_turns: true,
            enabled: true,
            created_at: now.clone(),
        };

        let updated_session = {
            let mut catalog = self.lock_catalog();
            let target = catalog
                .sessions
                .get_mut(session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            commit_archived_chronicle(
                target,
                pinned_leaf_id.as_deref(),
                &covered_fingerprints,
                entry.clone(),
                now,
            )?;
            let cloned = target.clone();
            self.save_single_session(&mut catalog, session_id)?;
            cloned
        };

        Ok(json!({
            "session": serialize_session_for_ipc(&updated_session)?,
            "entry": entry,
        }))
    }

    /// Consolidate >=2 branch-exclusive active `small` chronicles on the active story branch
    /// into a single coherent `grand` arc summary, keeping the union of covered node IDs hidden
    /// while NEVER deleting any `small` chronicle still referenced by a sibling branch.
    pub async fn consolidate_chronicles(
        self: &Arc<Self>,
        session_id: &str,
        config: &RuntimeConfig,
    ) -> Result<Value> {
        self.consolidate_chronicles_for_leaf(session_id, None, config)
            .await
    }

    /// Pin-aware `consolidate_chronicles` variant operating on `target_leaf_id` (or
    /// `session.active_leaf_id` when `None`), protecting sibling-referenced `small` chronicles
    /// both before and after the async LLM await and verifying node existence + content
    /// fingerprints before write-back.
    pub async fn consolidate_chronicles_for_leaf(
        self: &Arc<Self>,
        session_id: &str,
        target_leaf_id: Option<&str>,
        config: &RuntimeConfig,
    ) -> Result<Value> {
        {
            let mut active = self
                .archiving_sessions
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if !active.insert(session_id.to_string()) {
                return Err(AppError::Other("当前篇章正在归档或合并卷宗中，请稍候。".into()));
            }
        }
        struct ArchiveGuard<'a> {
            set: &'a Mutex<std::collections::HashSet<String>>,
            id: String,
        }
        impl Drop for ArchiveGuard<'_> {
            fn drop(&mut self) {
                let mut active = self.set.lock().unwrap_or_else(|e| e.into_inner());
                active.remove(&self.id);
            }
        }
        let _guard = ArchiveGuard {
            set: &self.archiving_sessions,
            id: session_id.to_string(),
        };

        let (session, preset_framing, pinned_leaf_id, small_entries, total_active_smalls) = {
            let mut catalog = self.lock_catalog();
            let (session_clone, pinned_leaf, smalls, total_smalls) = {
                let mut session = catalog
                    .sessions
                    .get_cloned(session_id)
                    .ok_or_else(|| {
                        AppError::NotFound(format!("Theater session '{session_id}' not found"))
                    })?;
                session.ensure_story_tree();
                let pinned_leaf = target_leaf_id
                    .map(ToOwned::to_owned)
                    .or_else(|| session.active_leaf_id.clone());
                if let Some(ref leaf) = pinned_leaf {
                    if !session.story_nodes.iter().any(|n| n.id == *leaf) {
                        return Err(AppError::NotFound(format!(
                            "目标合并分支节点 '{leaf}' 不存在，已放弃合并卷宗。"
                        )));
                    }
                }
                let path_nodes = session.path_to_node(pinned_leaf.as_deref());
                let node_set: std::collections::HashSet<&str> =
                    path_nodes.iter().map(|n| n.id.as_str()).collect();
                let total_smalls = session
                    .active_chronicles_for_nodes(&node_set)
                    .into_iter()
                    .filter(|c| c.tier == "small")
                    .count();
                let smalls =
                    select_consolidatable_small_chronicles(&session, pinned_leaf.as_deref());
                (session, pinned_leaf, smalls, total_smalls)
            };
            let card = catalog.cards.get_cloned(&session_clone.card_id);
            let persona = resolve_effective_persona(&catalog, Some(&session_clone));
            let preset_framing = resolve_sidecar_preset_framing_opt(
                &catalog,
                &session_clone,
                card.as_ref(),
                &persona,
            );
            (
                session_clone,
                preset_framing,
                pinned_leaf,
                smalls,
                total_smalls,
            )
        };

        if small_entries.len() < 2 {
            if total_active_smalls >= 2 {
                return Err(AppError::Parse(
                    "分叉点之前的共享「小总结」仍被其他平行分支引用，已受保护；当前分支独有的活跃「小总结」不足 2 条，暂不可合并为阶段「大总结」。".into(),
                ));
            }
            return Err(AppError::Parse(
                "当前分支至少需要 2 条活跃「小总结」才可合并为阶段「大总结」。".into(),
            ));
        }

        let start_chapter = small_entries
            .iter()
            .filter(|c| c.start_chapter > 0)
            .map(|c| c.start_chapter)
            .min()
            .unwrap_or(1);
        let end_chapter = small_entries
            .iter()
            .map(|c| c.end_chapter)
            .max()
            .unwrap_or(start_chapter);

        let mut merged_ids: Vec<String> = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for c in &small_entries {
            for nid in &c.covered_node_ids {
                if seen.insert(nid.clone()) {
                    merged_ids.push(nid.clone());
                }
            }
        }
        let covered_fingerprints = capture_covered_node_fingerprints(&session, &merged_ids)
            .ok_or_else(|| AppError::Other("合并卷宗目标节点快照采集失败，已取消合并。".into()))?;
        let small_ids_to_replace: std::collections::HashSet<String> =
            small_entries.iter().map(|c| c.id.clone()).collect();

        let source_text = small_entries
            .iter()
            .map(|c| format!("### {}\n{}", c.title, c.content))
            .collect::<Vec<_>>()
            .join("\n\n");

        let sys_prompt = CONSOLIDATE_CHRONICLES_SYS_PROMPT;
        let mut consolidate_messages = vec![
            json!({ "role": "system", "content": sys_prompt }),
            json!({ "role": "user", "content": source_text }),
        ];
        apply_sidecar_preset_framing(&mut consolidate_messages, &preset_framing);
        let consolidate_sampling = crate::domain::stage::SamplingParams {
            temperature: Some(0.25),
            max_tokens: Some(3584),
            ..Default::default()
        };
        let (content, _used_provider, _used_model) = Self::chat_sidecar_once_with_failover(
            Some(&session),
            config,
            None,
            &consolidate_messages,
            &consolidate_sampling,
            SanitizeProfile::SidecarPlainText,
            "编年史大总结",
            true,
        )
        .await?;

        let now = Utc::now().to_rfc3339();
        let grand_entry = TheaterChronicleEntry {
            id: new_protocol_id("grand"),
            title: format!("第 {start_chapter}–{end_chapter} 幕阶段大总结"),
            tier: "grand".into(),
            covered_node_ids: merged_ids,
            start_chapter,
            end_chapter,
            content,
            hide_covered_turns: true,
            enabled: true,
            created_at: now.clone(),
        };

        let (updated_session, replaced_count) = {
            let mut catalog = self.lock_catalog();
            let target = catalog
                .sessions
                .get_mut(session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            let replaced = commit_consolidated_chronicle(
                target,
                pinned_leaf_id.as_deref(),
                &covered_fingerprints,
                &small_ids_to_replace,
                grand_entry.clone(),
                now,
            )?;
            let cloned = target.clone();
            self.save_single_session(&mut catalog, session_id)?;
            (cloned, replaced)
        };

        Ok(json!({
            "session": serialize_session_for_ipc(&updated_session)?,
            "entry": grand_entry,
            "replacedCount": replaced_count,
        }))
    }
}

/// Compute the set of node IDs on `target_leaf_id`'s branch that are also ancestors of at least
/// one sibling-branch node outside that branch. Any `small` chronicle covering one of these nodes
/// is shared with a sibling branch and MUST NOT be deleted when consolidating the current branch.
pub(crate) fn sibling_referenced_branch_node_ids<'a>(
    session: &'a TheaterSession,
    branch_node_set: &std::collections::HashSet<&'a str>,
) -> (std::collections::HashSet<&'a str>, bool) {
    let parent_map: std::collections::HashMap<&str, Option<&str>> = session
        .story_nodes
        .iter()
        .map(|n| (n.id.as_str(), n.parent_id.as_deref()))
        .collect();
    let mut sibling_referenced: std::collections::HashSet<&str> = std::collections::HashSet::new();
    let mut has_sibling_nodes = false;

    for node in &session.story_nodes {
        if branch_node_set.contains(node.id.as_str()) {
            continue;
        }
        has_sibling_nodes = true;
        let mut cursor = node.parent_id.as_deref();
        let mut visited: std::collections::HashSet<&str> = std::collections::HashSet::new();
        while let Some(curr) = cursor {
            if !visited.insert(curr) {
                break;
            }
            if branch_node_set.contains(curr) {
                if !sibling_referenced.insert(curr) {
                    // Ancestors above `curr` were already marked by a previous sibling walk.
                    break;
                }
            }
            cursor = parent_map.get(curr).copied().flatten();
        }
    }

    (sibling_referenced, has_sibling_nodes)
}

/// Select active `small` chronicles on `target_leaf_id`'s branch whose `covered_node_ids` are
/// strictly exclusive to that branch (never referenced by any sibling branch outside it).
pub(crate) fn select_consolidatable_small_chronicles(
    session: &TheaterSession,
    target_leaf_id: Option<&str>,
) -> Vec<TheaterChronicleEntry> {
    let path_nodes = session.path_to_node(target_leaf_id);
    let branch_node_set: std::collections::HashSet<&str> =
        path_nodes.iter().map(|n| n.id.as_str()).collect();
    let (sibling_referenced, has_sibling_nodes) =
        sibling_referenced_branch_node_ids(session, &branch_node_set);

    session
        .active_chronicles_for_nodes(&branch_node_set)
        .into_iter()
        .filter(|c| {
            if c.tier != "small" {
                return false;
            }
            if c.covered_node_ids.is_empty() {
                return !has_sibling_nodes;
            }
            !c.covered_node_ids
                .iter()
                .any(|nid| sibling_referenced.contains(nid.as_str()))
        })
        .cloned()
        .collect()
}

pub(crate) fn capture_covered_node_fingerprints(
    session: &TheaterSession,
    node_ids: &[String],
) -> Option<Vec<(String, u64)>> {
    let mut out = Vec::with_capacity(node_ids.len());
    for nid in node_ids {
        let fp = universal_state::story_node_content_fingerprint(session, nid)?;
        out.push((nid.clone(), fp));
    }
    Some(out)
}

pub(crate) fn verify_pinned_leaf_and_fingerprints(
    session: &TheaterSession,
    target_leaf_id: Option<&str>,
    expected_fingerprints: &[(String, u64)],
) -> bool {
    if let Some(leaf) = target_leaf_id {
        if !session.story_nodes.iter().any(|n| n.id == leaf) {
            return false;
        }
    }
    let path_nodes = session.path_to_node(target_leaf_id);
    let branch_node_set: std::collections::HashSet<&str> =
        path_nodes.iter().map(|n| n.id.as_str()).collect();
    for (nid, expected_fp) in expected_fingerprints {
        if !branch_node_set.contains(nid.as_str()) {
            return false;
        }
        if universal_state::story_node_content_fingerprint(session, nid) != Some(*expected_fp) {
            return false;
        }
    }
    true
}

pub(crate) fn commit_archived_chronicle(
    target: &mut TheaterSession,
    target_leaf_id: Option<&str>,
    expected_fingerprints: &[(String, u64)],
    entry: TheaterChronicleEntry,
    now: String,
) -> Result<()> {
    target.ensure_story_tree();
    if !verify_pinned_leaf_and_fingerprints(target, target_leaf_id, expected_fingerprints) {
        return Err(AppError::Other(
            "目标分支节点在归档期间已变更或删除，已安全放弃写入过时卷宗。".into(),
        ));
    }
    target.chronicles.push(entry);
    target.updated_at = now;
    Ok(())
}

pub(crate) fn commit_consolidated_chronicle(
    target: &mut TheaterSession,
    target_leaf_id: Option<&str>,
    expected_fingerprints: &[(String, u64)],
    small_ids_to_replace: &std::collections::HashSet<String>,
    grand_entry: TheaterChronicleEntry,
    now: String,
) -> Result<usize> {
    target.ensure_story_tree();
    if !verify_pinned_leaf_and_fingerprints(target, target_leaf_id, expected_fingerprints) {
        return Err(AppError::Other(
            "目标分支节点在合并卷宗期间已变更或删除，已安全放弃写入过时大总结。".into(),
        ));
    }
    // Re-check live sibling-branch references at write-back time so a concurrent fork off a
    // covered node during the async LLM call can NEVER cause a shared `small` chronicle to be
    // deleted.
    let live_consolidatable_ids: std::collections::HashSet<String> =
        select_consolidatable_small_chronicles(target, target_leaf_id)
            .into_iter()
            .map(|c| c.id)
            .collect();
    if small_ids_to_replace
        .iter()
        .any(|id| !live_consolidatable_ids.contains(id))
    {
        return Err(AppError::Other(
            "合并卷宗期间检测到平行分支新增或源小结变动，已保护共享小结并取消覆盖。".into(),
        ));
    }
    let before = target.chronicles.len();
    target
        .chronicles
        .retain(|c| !small_ids_to_replace.contains(&c.id));
    let replaced = before.saturating_sub(target.chronicles.len());
    target.chronicles.push(grand_entry);
    target.updated_at = now;
    Ok(replaced)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sidecar_delta_replay_preserves_manual_edits_propagates_to_none_successors_and_isolates_branches() {
        let root = std::env::temp_dir().join(format!(
            "elaina_sidecar_replay_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let mgr = TheaterManager::new(&root);
        let mut sess = mgr.create_session(BUILTIN_ELAINA_CARD_ID, None, None).unwrap();
        sess.ensure_story_tree();

        let root_node_id = sess.story_nodes[0].id.clone();
        let mut init_tables = default_theater_memory_tables();
        init_tables[0].rows.push(vec!["手动保留行".into(), "保留值".into()]);
        sess.story_nodes[0].memory_tables = Some(init_tables.clone());
        sess.memory_tables = init_tables.clone();

        // Turn N (`node_n`) has `memory_tables: None`; Turn N+1 (`node_n1`) arrives before Sidecar finishes (`memory_tables: None`).
        // Sibling branch (`node_sib`) forks off root and must NOT receive Turn N's Sidecar updates.
        let template_node = sess.story_nodes[0].clone();
        let make_node = |id: &str, parent: &str, mt: Option<Vec<TheaterMemoryTable>>| {
            let mut n = template_node.clone();
            n.id = id.into();
            n.parent_id = Some(parent.into());
            n.user_input = Some("continue".into());
            n.stage_turn.id = id.into();
            n.memory_tables = mt;
            n.variables = None;
            n.lorebook_state = None;
            n
        };

        sess.story_nodes.push(make_node("node_n", &root_node_id, None));
        sess.story_nodes.push(make_node("node_n1", "node_n", None));
        sess.story_nodes.push(make_node("node_sib", &root_node_id, None));
        sess.active_leaf_id = Some("node_n1".into());

        // Simulate Sidecar completing for `node_n` after `node_n1` is already active.
        let table_id = sess.memory_tables[0].id.clone();
        let delta_json = json!([
            {
                "op": "add",
                "table": table_id,
                "row": ["Sidecar新增行", "新状态"]
            }
        ])
        .to_string();

        let applied = apply_sidecar_delta_and_propagate(&mut sess, "node_n", &delta_json);
        assert_eq!(applied, 1);

        // Both the pre-existing manual row AND the new Sidecar row must exist on active leaf `node_n1` and `session.memory_tables`.
        let resolved_n1 = sess.resolve_branch_memory_tables(Some("node_n1"));
        assert!(resolved_n1[0].rows.iter().any(|r| r.first().map(String::as_str) == Some("手动保留行")));
        assert!(resolved_n1[0].rows.iter().any(|r| r.first().map(String::as_str) == Some("Sidecar新增行")));
        assert!(sess.memory_tables[0].rows.iter().any(|r| r.first().map(String::as_str) == Some("Sidecar新增行")));

        // Sibling branch must NOT see `node_n`'s Sidecar row.
        let resolved_sib = sess.resolve_branch_memory_tables(Some("node_sib"));
        assert!(!resolved_sib[0].rows.iter().any(|r| r.first().map(String::as_str) == Some("Sidecar新增行")));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn branch_memory_table_backfill_injects_mvu_context_only_when_stat_data_exists() {
        let tables = default_theater_memory_tables();
        let excerpts = vec!["【伊蕾娜】她把钥匙放回柜台，转身走向二楼。".to_string()];
        let mut card = CharacterCard {
            id: "card_mvu_test".into(),
            name: "伊蕾娜".into(),
            character_version: String::new(),
            source_update_url: None,
            description: String::new(),
            personality: String::new(),
            scenario: String::new(),
            first_mes: String::new(),
            mes_example: String::new(),
            system_prompt: String::new(),
            creator_notes: String::new(),
            post_history_instructions: String::new(),
            alternate_greetings: Vec::new(),
            tags: Vec::new(),
            visual_kind: crate::domain::stage::CharacterVisualKind::LayeredRig,
            avatar_path: None,
            expression_sprites: BTreeMap::new(),
            voice_binding: None,
            memory_scope: MemoryScope::Isolated,
            lorebook: Vec::new(),
            linked_worldbooks: Vec::new(),
            regex_scripts: Vec::new(),
            tavern_helper_scripts: Vec::new(),
            ruby_analyzer_config: None,
            ..Default::default()
        };

        // 1. Non-MVU card + no turn stat_data -> byte-identical to legacy backfill prompt
        let non_mvu_msgs = build_branch_memory_table_backfill_messages(
            &tables,
            &excerpts,
            &[],
            &card,
            "旅人",
            None,
        );
        let legacy_msgs = crate::service::performance::build_memory_table_backfill_messages(
            &tables,
            &excerpts,
            &card.name,
            "旅人",
        );
        assert_eq!(non_mvu_msgs, legacy_msgs);

        // 2. MVU card with [initvar] lorebook fallback -> injects bounded MVU context + non-duplication rule
        let initvar_entry: LorebookEntry = serde_json::from_value(json!({
            "id": "initvar_1",
            "name": "[initvar] 状态初始化",
            "keys": [],
            "content": "```json\n{\"$meta\":{\"extensible\":true},\"伊蕾娜\":{\"好感度\":[55,\"初始值\"],\"金币\":120}}\n```",
            "enabled": false
        }))
        .unwrap();
        card.lorebook.push(initvar_entry);

        let initvar_msgs = build_branch_memory_table_backfill_messages(
            &tables,
            &excerpts,
            &[],
            &card,
            "旅人",
            None,
        );
        let sys = initvar_msgs[0]["content"].as_str().unwrap_or("");
        let usr = initvar_msgs[1]["content"].as_str().unwrap_or("");
        assert!(sys.contains("MVU"));
        assert!(sys.contains("tbl_characters"));
        assert!(usr.contains("好感度=55"));
        assert!(usr.contains("金币=120"));
        assert!(!usr.contains("$meta"));

        // 3. Branch turn with live stat_data takes precedence over [initvar]
        let live_turn: TheaterTurn = serde_json::from_value(json!({
            "id": "turn_live",
            "role": "stage",
            "statData": {
                "$meta": { "extensible": true },
                "伊蕾娜": { "好感度": 88, "金币": 45 }
            },
            "createdAt": ""
        }))
        .unwrap();
        let live_msgs = build_branch_memory_table_backfill_messages(
            &tables,
            &excerpts,
            &[live_turn],
            &card,
            "旅人",
            None,
        );
        let live_usr = live_msgs[1]["content"].as_str().unwrap_or("");
        assert!(live_usr.contains("好感度=88"));
        assert!(live_usr.contains("金币=45"));
        assert!(!live_usr.contains("好感度=55"));
    }

    #[test]
    fn clean_impersonate_draft_strips_status_blocks_options_stage_and_game_tags() {
        let raw = concat!(
            "<think>先想想玩家怎么回应</think>\n",
            "<game>\n",
            "我收起桌上那枚发烫的怀表，抬眼望向她：「先别急着走，把刚才没说完的话讲完。」\n",
            "</game>\n",
            "<stage mood=\"tense\" camera=\"close_up\"/>\n",
            "[STATUS]\n好感度: 72\n体力: 90\n[/STATUS]\n",
            "<options>\n<option>追问怀表来历</option>\n<option>转身离开</option>\n</options>"
        );
        let cleaned = clean_impersonate_draft(raw).expect("clean draft");
        assert!(cleaned.contains("我收起桌上那枚发烫的怀表"));
        assert!(!cleaned.contains("<game>"));
        assert!(!cleaned.contains("</game>"));
        assert!(!cleaned.contains("[STATUS]"));
        assert!(!cleaned.contains("好感度"));
        assert!(!cleaned.contains("<options>"));
        assert!(!cleaned.contains("追问怀表来历"));
        assert!(!cleaned.contains("<stage"));
        assert!(!cleaned.contains("<think>"));
    }

    #[test]
    fn sidecar_thinking_mode_preserves_default_for_gemini_and_reasoning_on_openai_relays() {
        use crate::infra::loader::config::ProviderApiType;
        assert_eq!(sidecar_thinking_mode_for(ProviderApiType::Gemini, "gemini-2.5-flash"), None);
        assert_eq!(sidecar_thinking_mode_for(ProviderApiType::VertexAi, "gemini-3-pro"), None);
        // Gemini / codename models routed via OpenaiChat third-party relays must NOT send thinking=disabled.
        assert_eq!(
            sidecar_thinking_mode_for(ProviderApiType::OpenaiChat, "gemini-4-hydrogen-preview"),
            None
        );
        assert_eq!(
            sidecar_thinking_mode_for(ProviderApiType::OpenaiChat, "gemini-3-pro"),
            None
        );
        assert_eq!(
            sidecar_thinking_mode_for(ProviderApiType::OpenaiChat, "gemini-2.5-pro"),
            None
        );
        assert_eq!(
            sidecar_thinking_mode_for(ProviderApiType::OpenaiChat, "openai/o3-mini"),
            None
        );
        assert_eq!(
            sidecar_thinking_mode_for(ProviderApiType::OpenaiChat, "gpt-5"),
            None
        );
        assert_eq!(
            sidecar_thinking_mode_for(ProviderApiType::OpenaiChat, "deepseek-reasoner"),
            None
        );
        // Non-Gemini non-mandatory-thinking models still disable thinking on lightweight sidecars.
        assert_eq!(
            sidecar_thinking_mode_for(ProviderApiType::OpenaiChat, "deepseek-chat"),
            Some("disabled")
        );
        assert_eq!(
            sidecar_thinking_mode_for(ProviderApiType::OpenaiChat, "qwen3-235b-a22b"),
            Some("disabled")
        );
        assert_eq!(
            sidecar_thinking_mode_for(ProviderApiType::Anthropic, "claude-sonnet-4-5"),
            Some("disabled")
        );
    }

    #[test]
    fn build_impersonate_messages_strips_html_styles_and_applies_preset_framing() {
        let mut card = CharacterCard::default();
        card.name = "测试卡".into();
        card.description = "<style>.card{color:red}</style>一段正常角色简介".into();
        let persona = UserPersona {
            id: "p1".into(),
            name: "玩家甲".into(),
            description: "冷静果断。".into(),
            avatar_path: None,
            updated_at: String::new(),
        };
        let turn: TheaterTurn = serde_json::from_value(json!({
            "id": "t1",
            "role": "stage",
            "beats": [{
                "schemaId": "elaina.stage-beat.v1",
                "sequence": 1,
                "surface": "theater",
                "speakerId": "char",
                "displayText": "她停下脚步看向你。\n<style>.widget{display:block;}</style><div class=\"widget\">状态面板</div>\n[CG]角色|SFW|abc[/CG]",
                "speechText": "",
                "speechLanguage": "zh",
                "emotion": "neutral",
                "motion": "none",
                "pauseAfterMs": 0,
                "finalBeat": true
            }],
            "createdAt": ""
        }))
        .unwrap();
        let framing = SidecarPresetFraming {
            preset_name: Some("测试预设".into()),
            system_framing: "虚构创作授权文本".into(),
            framing_block_count: 1,
            ..Default::default()
        };
        let msgs = build_impersonate_messages(
            Some("客厅"),
            &card,
            &persona,
            &[turn],
            "此前两人在大厅碰面。",
            Some("故意把钥匙收进衣袋，反问她刚才去了哪里"),
            &framing,
        );
        assert_eq!(msgs.len(), 4);
        let sys = msgs[0]["content"].as_str().unwrap_or("");
        let usr = msgs.last().and_then(|m| m["content"].as_str()).unwrap_or("");
        assert!(sys.contains("虚构创作授权文本"));
        assert!(sys.contains("测试预设"));
        assert!(usr.contains("她停下脚步看向你"));
        assert!(usr.contains("故意把钥匙收进衣袋"));
        assert!(!usr.contains("<style>"));
        assert!(!usr.contains(".widget"));
        assert!(!usr.contains("[CG]"));
        assert!(!usr.contains(".card{color:red}"));
    }

    #[test]
    fn sidecar_routing_and_failover_strictly_isolate_primary_rp_model() {
        let mut cfg = RuntimeConfig::default();
        for (name, url, key, models) in [
            ("Ortensia", "https://primary.example/v1", "k1", vec!["gemini-4-hydrogen"]),
            ("DeepSeek", "https://api.deepseek.com", "k2", vec!["deepseek-flash", "deepseek-v4-pro"]),
            ("Gemini", "https://gemini.example/v1beta", "k3", vec!["gemini-4-neon"]),
        ] {
            let pcfg: crate::infra::loader::config::ProviderConfig = serde_json::from_value(json!({
                "base_url": url,
                "api_key": key,
                "enabled_models": models
            }))
            .unwrap();
            cfg.providers.insert(name.into(), pcfg);
        }
        cfg.reason_primary.provider = "Ortensia".into();
        cfg.reason_primary.model = "gemini-4-hydrogen".into();
        cfg.memory_primary.provider = "DeepSeek".into();
        cfg.memory_primary.model = "deepseek-flash".into();
        cfg.reason_backup.provider = "DeepSeek".into();
        cfg.reason_backup.model = "deepseek-v4-pro".into();

        let root = std::env::temp_dir().join(format!(
            "elaina_sidecar_iso_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mgr = TheaterManager::new(&root);
        let mut sess = mgr.create_session(BUILTIN_ELAINA_CARD_ID, None, None).unwrap();
        sess.provider_override = Some("Ortensia".into());
        sess.model_override = Some("gemini-4-hydrogen".into());

        // 1. Even with empty per-session summary_provider, sidecar resolves to global `memory_primary` (DeepSeek)
        let (_, prov, model) =
            TheaterManager::resolve_sidecar_client_and_model(&sess, None, &cfg).unwrap();
        assert_eq!(prov, "DeepSeek");
        assert_eq!(model, "deepseek-flash");

        // 2. When primary sidecar (`deepseek-flash`) fails, failover picks `reason_backup` (`deepseek-v4-pro`)
        let (_, fb1_prov, fb1_model) = TheaterManager::resolve_fallback_analyzer_client_and_model(
            &sess,
            &cfg,
            "DeepSeek",
            "deepseek-flash",
        )
        .expect("should fall back to DeepSeek backup");
        assert_eq!(fb1_prov, "DeepSeek");
        assert_eq!(fb1_model, "deepseek-v4-pro");

        // 3. When BOTH DeepSeek models are unavailable (e.g. only 1 dedicated sidecar configured),
        //    failover MUST return None instead of leaking calls onto active primary `Ortensia` or unrelated `Gemini`!
        cfg.reason_backup.provider.clear();
        cfg.reason_backup.model.clear();
        let fb_none = TheaterManager::resolve_fallback_analyzer_client_and_model(
            &sess,
            &cfg,
            "DeepSeek",
            "deepseek-flash",
        );
        assert!(
            fb_none.is_none(),
            "sidecar failover must NEVER touch active primary RP model or unrelated providers when dedicated sidecar is configured"
        );

        // 4. When session summary_provider is empty AND global memory_primary is disabled,
        //    primary sidecar MUST follow active primary RP route (`Ortensia / gemini-4-hydrogen`),
        //    NEVER hijacked by `config.reason_backup` (`DeepSeek / deepseek-v4-pro`);
        //    while `reason_backup` remains strictly reserved for failover!
        cfg.memory_primary.provider.clear();
        cfg.memory_primary.model.clear();
        cfg.reason_backup.provider = "DeepSeek".into();
        cfg.reason_backup.model = "deepseek-v4-pro".into();
        let (_, primary_follow_prov, primary_follow_model) =
            TheaterManager::resolve_sidecar_client_and_model(&sess, None, &cfg).unwrap();
        assert_eq!(
            primary_follow_prov, "Ortensia",
            "reason_backup must never hijack primary sidecar resolution when memory_primary is disabled"
        );
        assert_eq!(primary_follow_model, "gemini-4-hydrogen");

        let (_, fb_from_primary_prov, fb_from_primary_model) =
            TheaterManager::resolve_fallback_analyzer_client_and_model(
                &sess,
                &cfg,
                "Ortensia",
                "gemini-4-hydrogen",
            )
            .expect("reason_backup must still serve as failover when active primary fails");
        assert_eq!(fb_from_primary_prov, "DeepSeek");
        assert_eq!(fb_from_primary_model, "deepseek-v4-pro");

        let _ = std::fs::remove_dir_all(&root);
    }

    async fn read_full_http_request(stream: &mut tokio::net::TcpStream) {
        use tokio::io::AsyncReadExt;
        let mut buf = Vec::with_capacity(4096);
        let mut chunk = [0u8; 1024];
        let mut header_end: Option<usize> = None;
        let mut content_length: usize = 0;
        loop {
            let n = match stream.read(&mut chunk).await {
                Ok(0) | Err(_) => break,
                Ok(n) => n,
            };
            buf.extend_from_slice(&chunk[..n]);
            if header_end.is_none() {
                if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    let end = pos + 4;
                    header_end = Some(end);
                    let headers = String::from_utf8_lossy(&buf[..pos]);
                    for line in headers.lines() {
                        if let Some((k, v)) = line.split_once(':') {
                            if k.trim().eq_ignore_ascii_case("content-length") {
                                content_length = v.trim().parse::<usize>().unwrap_or(0);
                            }
                        }
                    }
                }
            }
            if let Some(end) = header_end {
                if buf.len() >= end + content_length {
                    break;
                }
            }
        }
    }

    #[tokio::test]
    async fn chat_sidecar_once_with_failover_recovers_from_primary_http_402() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use tokio::io::AsyncWriteExt;

        let primary_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let primary_addr = primary_listener.local_addr().unwrap();
        let backup_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let backup_addr = backup_listener.local_addr().unwrap();

        let primary_hits = Arc::new(AtomicUsize::new(0));
        let backup_hits = Arc::new(AtomicUsize::new(0));

        let primary_hits_srv = Arc::clone(&primary_hits);
        let primary_task = tokio::spawn(async move {
            // Handle 2 sequential requests (first triggers failover, second verifies no-fallback error naming).
            for _ in 0..2 {
                let Ok((mut socket, _)) = primary_listener.accept().await else {
                    break;
                };
                primary_hits_srv.fetch_add(1, Ordering::SeqCst);
                read_full_http_request(&mut socket).await;
                let body = r#"{"error":{"message":"Insufficient Balance","type":"insufficient_balance"}}"#;
                let resp = format!(
                    "HTTP/1.1 402 Payment Required\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = socket.write_all(resp.as_bytes()).await;
                let _ = socket.flush().await;
                let _ = socket.shutdown().await;
            }
        });

        let backup_hits_srv = Arc::clone(&backup_hits);
        let backup_task = tokio::spawn(async move {
            if let Ok((mut socket, _)) = backup_listener.accept().await {
                backup_hits_srv.fetch_add(1, Ordering::SeqCst);
                read_full_http_request(&mut socket).await;
                let body = json!({
                    "id": "chatcmpl-backup-ok",
                    "object": "chat.completion",
                    "choices": [{
                        "index": 0,
                        "message": {
                            "role": "assistant",
                            "content": "备用路线成功接管并生成剧情摘要。"
                        },
                        "finish_reason": "stop"
                    }]
                })
                .to_string();
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = socket.write_all(resp.as_bytes()).await;
                let _ = socket.flush().await;
                let _ = socket.shutdown().await;
            }
        });

        let mut cfg = RuntimeConfig::default();
        let primary_cfg: crate::infra::loader::config::ProviderConfig = serde_json::from_value(json!({
            "base_url": format!("http://127.0.0.1:{}/v1", primary_addr.port()),
            "api_key": "test-primary-key",
            "enabled_models": ["primary-402-model"]
        }))
        .unwrap();
        let backup_cfg: crate::infra::loader::config::ProviderConfig = serde_json::from_value(json!({
            "base_url": format!("http://127.0.0.1:{}/v1", backup_addr.port()),
            "api_key": "test-backup-key",
            "enabled_models": ["backup-ok-model"]
        }))
        .unwrap();
        cfg.providers.insert("PrimaryBroke".into(), primary_cfg);
        cfg.providers.insert("BackupHealthy".into(), backup_cfg);
        cfg.reason_primary.provider = "PrimaryBroke".into();
        cfg.reason_primary.model = "primary-402-model".into();
        cfg.reason_backup.provider = "BackupHealthy".into();
        cfg.reason_backup.model = "backup-ok-model".into();

        let root = std::env::temp_dir().join(format!(
            "elaina_sidecar_402_failover_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mgr = TheaterManager::new(&root);
        let sess = mgr.create_session(BUILTIN_ELAINA_CARD_ID, None, None).unwrap();

        let messages = vec![
            json!({ "role": "system", "content": "提炼摘要。" }),
            json!({ "role": "user", "content": "主角推开旅店大门。" }),
        ];
        let sampling = crate::domain::stage::SamplingParams {
            temperature: Some(0.2),
            max_tokens: Some(128),
            ..Default::default()
        };

        // 1. Primary returns HTTP 402 -> fails over seamlessly to BackupHealthy/backup-ok-model.
        let (clean, used_prov, used_model) = TheaterManager::chat_sidecar_once_with_failover(
            Some(&sess),
            &cfg,
            None,
            &messages,
            &sampling,
            SanitizeProfile::SidecarPlainText,
            "剧情摘要",
            true,
        )
        .await
        .expect("primary HTTP 402 should fail over to healthy backup route");
        assert_eq!(clean, "备用路线成功接管并生成剧情摘要。");
        assert_eq!(used_prov, "BackupHealthy");
        assert_eq!(used_model, "backup-ok-model");
        assert_eq!(primary_hits.load(Ordering::SeqCst), 1);
        assert_eq!(backup_hits.load(Ordering::SeqCst), 1);

        // 2. When no fallback exists, error clearly names the failing (provider · model).
        cfg.reason_backup.provider.clear();
        cfg.reason_backup.model.clear();
        cfg.providers.remove("BackupHealthy");
        let err = TheaterManager::chat_sidecar_once_with_failover(
            Some(&sess),
            &cfg,
            None,
            &messages,
            &sampling,
            SanitizeProfile::SidecarPlainText,
            "剧情摘要",
            true,
        )
        .await
        .expect_err("without fallback, HTTP 402 must surface clear provider/model error");
        let err_msg = err.to_string();
        assert!(
            err_msg.contains("PrimaryBroke") && err_msg.contains("primary-402-model"),
            "error should explicitly name failing provider and model: {err_msg}"
        );
        assert_eq!(primary_hits.load(Ordering::SeqCst), 2);

        let _ = primary_task.await;
        let _ = backup_task.await;
        let _ = std::fs::remove_dir_all(&root);
    }
}

fn should_persist_canonical_sparks(style_hint: Option<&str>) -> bool {
    style_hint
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map_or(true, |s| s == "综合")
}

fn apply_generated_sparks_to_session(
    sess: &mut TheaterSession,
    resolved_node_id: Option<&str>,
    style_hint: Option<&str>,
    sparks: &[String],
) -> bool {
    if !should_persist_canonical_sparks(style_hint) {
        return false;
    }
    sess.ensure_story_tree();
    if let Some(nid) = resolved_node_id {
        if let Some(node) = sess.story_nodes.iter_mut().find(|n| n.id == nid) {
            node.stage_turn.suggested_actions = sparks.to_vec();
        }
    } else if let Some(last_node) = sess.story_nodes.last_mut() {
        last_node.stage_turn.suggested_actions = sparks.to_vec();
    }
    sess.rebuild_active_turns();
    true
}

fn strip_sparks_visible_prose(raw: &str) -> String {
    static BACKGROUND_BLOCK_RE: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| {
            regex::Regex::new(r"(?is)<background\b[^>]*>[\s\S]*?(?:</background\s*>|$)")
                .expect("valid background strip regex")
        });
    static COMMENT_BLOCK_RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"(?is)<comment\b[^>]*>[\s\S]*?(?:</comment\s*>|$)")
            .expect("valid comment strip regex")
    });
    static THINK_BLOCK_RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(
            r"(?is)<(?:think_nya~?|report_nya~?|think|thought|thinking|cot)\b[^>]*>[\s\S]*?(?:</(?:think_nya~?|report_nya~?|think|thought|thinking|cot)\s*>|$)",
        )
        .expect("valid think/cot strip regex")
    });
    static DETAILS_BLOCK_RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"(?is)<details\b[^>]*>[\s\S]*?(?:</details\s*>|$)")
            .expect("valid details strip regex")
    });
    static OPTIONS_BLOCK_RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(
            r"(?is)<(?:option_list|options_list|action_options|action_list|choice_list|options|choices|suggestions|ta_choices|tw_choices)\b[^>]*>[\s\S]*?(?:</(?:option_list|options_list|action_options|action_list|choice_list|options|choices|suggestions|ta_choices|tw_choices)\s*>|$)",
        )
        .expect("valid options strip regex")
    });
    static SUMMARY_BLOCK_RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"(?is)<summary\b[^>]*>[\s\S]*?(?:</summary\s*>|$)")
            .expect("valid summary strip regex")
    });
    static GAME_WRAPPER_RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"(?is)</?(?:game|game_content)\b[^>]*>")
            .expect("valid game wrapper strip regex")
    });

    let mut text = THINK_BLOCK_RE.replace_all(raw, "").into_owned();
    text = BACKGROUND_BLOCK_RE.replace_all(&text, "").into_owned();
    text = COMMENT_BLOCK_RE.replace_all(&text, "").into_owned();
    text = DETAILS_BLOCK_RE.replace_all(&text, "").into_owned();
    text = OPTIONS_BLOCK_RE.replace_all(&text, "").into_owned();
    text = SUMMARY_BLOCK_RE.replace_all(&text, "").into_owned();
    text = GAME_WRAPPER_RE.replace_all(&text, "").into_owned();
    strip_html_widgets_for_sidecar_excerpt(&text)
}

#[allow(clippy::too_many_arguments)]
fn build_generate_sparks_messages(
    current_scene_tag: Option<&str>,
    active_stat_data: Option<&Value>,
    card: &CharacterCard,
    persona: &UserPersona,
    active_turns: &[TheaterTurn],
    branch_summary: &str,
    style_hint: Option<&str>,
    preset_framing: &SidecarPresetFraming,
) -> Vec<Value> {
    let mut recent_parts: Vec<String> = Vec::new();
    let mut used_chars = 0usize;
    let mut seen_stage_turn = false;

    for turn in active_turns.iter().rev() {
        if recent_parts.len() >= 6 {
            break;
        }
        let entry = if turn.role == "user" {
            turn.user_input
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|u| {
                    let snippet: String = u.chars().take(600).collect();
                    format!("【玩家 {}】{snippet}", persona.name)
                })
                .unwrap_or_default()
        } else {
            let mut beat_texts = Vec::new();
            for beat in &turn.beats {
                let cleaned = strip_sparks_visible_prose(&beat.display_text);
                if !cleaned.is_empty() {
                    beat_texts.push(cleaned);
                }
            }
            let joined = beat_texts.join("\n");
            let trimmed = joined.trim();
            if trimmed.is_empty() {
                String::new()
            } else {
                let per_turn_cap = if !seen_stage_turn { 2_200 } else { 900 };
                seen_stage_turn = true;
                let char_count = trimmed.chars().count();
                let snippet: String = if char_count > per_turn_cap {
                    // Always tail-slice so the ending, door knock, dialogue, and cliffhanger survive.
                    trimmed.chars().skip(char_count - per_turn_cap).collect()
                } else {
                    trimmed.to_string()
                };
                format!("【剧情】{snippet}")
            }
        };
        if entry.is_empty() {
            continue;
        }
        let len = entry.chars().count();
        if !recent_parts.is_empty() && used_chars + len > 4_400 {
            break;
        }
        used_chars += len;
        recent_parts.push(entry);
    }
    recent_parts.reverse();

    let style_clean = style_hint
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "综合")
        .unwrap_or("综合（兼顾情感互动、观察试探、推进剧情与制造小变数）");

    let groundings = extract_live_scene_groundings_from_stat_data(active_stat_data, &persona.name);
    let live_location = groundings
        .location
        .as_deref()
        .or_else(|| current_scene_tag.map(str::trim).filter(|s| !s.is_empty()))
        .unwrap_or("当前场景");

    let persona_desc_clean = strip_html_widgets_for_sidecar_excerpt(&persona.description);
    let persona_desc: String = persona_desc_clean.chars().take(480).collect();
    let branch_summary_clean = strip_sparks_visible_prose(branch_summary);
    let branch_summary_excerpt: String = branch_summary_clean.trim().chars().take(600).collect();
    let player_label = if persona.name.trim().is_empty() {
        "玩家"
    } else {
        persona.name.trim()
    };

    let sys_prompt = format!(
        "你是互动剧场的续写灵感策划助手。根据最近几幕可见正文与玩家输入，为「{player_label}」构思 4 条贴合当下情境、彼此走向截然不同的简短续写灵感。\n\
         要求：\n\
         1. 严格输出纯 JSON 字符串数组，例如：[\"[推进剧情] 顺着方才的话头问清眼下的安排并提议下一步去向\", \"[顺势回应] 轻声应下，顺势观察对方神色变化\", ...]。\n\
         2. 必须包含 1 条以 [推进剧情] 开头的灵感，其余 3 条使用不同 2~4 字方括号方向标签（如 [顺势回应] / [试探拉扯] / [意外变数] / [温情互动]），每条标签后接 14~38 字具体可执行的玩家行动或台词。\n\
         3. 【严格防全知边界】全部 4 条灵感必须严格限定在「{player_label}」当前亲眼所见、亲耳所闻、亲身经历的有限视角内，严禁泄露、暗示、猜测或主动探查「{player_label}」尚不知晓的隐秘设定、上锁暗格/柜子、未翻看的包/手机内容、NPC 未说出口的内心独白、世界书隐藏情报或场外动向。\n\
         4. 紧密承接最后一幕结尾可见的物件、情绪、对话与眼前动静，绝不写空洞万金油，绝不混淆当前地点与在场角色。\n\
         5. 不要输出任何解释、Markdown 代码块外的文字或思维链。"
    );

    let mut header_lines = vec![
        format!("角色卡：{}", card.name),
        format!("玩家称呼：{}", persona.name),
        format!("当前地点：{live_location}"),
    ];
    if let Some(ref story_time) = groundings.story_time {
        header_lines.push(format!("当前时间：{story_time}"));
    }
    if !groundings.present_actors.is_empty() {
        header_lines.push(format!(
            "当前在场角色：{}",
            groundings.present_actors.join("、")
        ));
    }
    header_lines.push(format!("期望方向：{style_clean}"));

    let mut sections: Vec<String> = vec![header_lines.join("\n")];
    if !persona_desc.is_empty() {
        sections.push(format!("## 玩家设定\n{persona_desc}"));
    }
    if !branch_summary_excerpt.is_empty() {
        sections.push(format!("## 前情摘要\n{branch_summary_excerpt}"));
    }
    if !recent_parts.is_empty() {
        sections.push(format!("## 最近剧情\n{}", recent_parts.join("\n\n")));
    }

    let mut messages = vec![
        json!({ "role": "system", "content": sys_prompt }),
        json!({ "role": "user", "content": sections.join("\n\n") }),
    ];
    apply_sidecar_preset_framing(&mut messages, preset_framing);
    messages
}

fn strip_html_widgets_for_sidecar_excerpt(raw: &str) -> String {
    static STYLE_SCRIPT_BLOCK_RE: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| {
            regex::Regex::new(r"(?is)<(?:style|script|details)\b[^>]*>[\s\S]*?</(?:style|script|details)\s*>")
                .expect("valid style/script/details strip regex")
        });
    static CG_TAG_RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"(?is)\[CG\][\s\S]*?\[/CG[\]>]").expect("valid CG tag strip regex")
    });
    static HTML_TAG_RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"(?is)</?[a-z][a-z0-9_-]*(?:\s+[^>]*)?>").expect("valid html tag strip regex")
    });
    static MULTI_BLANK_RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"\n{3,}").expect("valid blank line collapse regex")
    });

    let mut text = strip_direct_narrative_tags_for_stream(raw);
    text = strip_mvu_tags_for_display_and_history(&text);
    text = strip_memory_table_tags(&text);
    text = strip_status_blocks_for_prompt(&text);
    text = STYLE_SCRIPT_BLOCK_RE.replace_all(&text, "").into_owned();
    text = CG_TAG_RE.replace_all(&text, "").into_owned();
    text = HTML_TAG_RE.replace_all(&text, "").into_owned();
    text = MULTI_BLANK_RE.replace_all(&text, "\n\n").into_owned();
    text.trim().to_string()
}

fn build_impersonate_messages(
    current_scene_tag: Option<&str>,
    card: &CharacterCard,
    persona: &UserPersona,
    context_turns: &[TheaterTurn],
    branch_summary: &str,
    hint: Option<&str>,
    preset_framing: &SidecarPresetFraming,
) -> Vec<Value> {
    let mut recent_parts: Vec<String> = Vec::new();
    let mut used_chars = 0usize;
    let mut seen_stage_turn = false;
    for turn in context_turns.iter().rev() {
        if recent_parts.len() >= 6 {
            break;
        }
        let entry = if turn.role == "user" {
            turn.user_input
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|u| {
                    let snippet: String = u.chars().take(600).collect();
                    format!("【玩家 {}】{snippet}", persona.name)
                })
                .unwrap_or_default()
        } else {
            let joined = turn
                .beats
                .iter()
                .map(|b| strip_html_widgets_for_sidecar_excerpt(&b.display_text))
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join("\n");
            let trimmed = joined.trim();
            if trimmed.is_empty() {
                String::new()
            } else {
                let per_turn_cap = if !seen_stage_turn { 2_200 } else { 900 };
                seen_stage_turn = true;
                let char_count = trimmed.chars().count();
                let snippet: String = if char_count > per_turn_cap {
                    // Preserve the tail of the latest turn so immediate cues/dialogue are never cut off.
                    trimmed
                        .chars()
                        .skip(char_count - per_turn_cap)
                        .collect()
                } else {
                    trimmed.to_string()
                };
                format!("【剧情】{snippet}")
            }
        };
        if entry.is_empty() {
            continue;
        }
        let len = entry.chars().count();
        if !recent_parts.is_empty() && used_chars + len > 4_800 {
            break;
        }
        used_chars += len;
        recent_parts.push(entry);
    }
    recent_parts.reverse();

    let hint_clean = hint.map(str::trim).filter(|s| !s.is_empty());
    let sys_prompt = match hint_clean {
        Some(_) => format!(
            "你是互动剧场的「玩家代写 / 灵感扩写」助手。请完全站在玩家角色「{}」的视角，紧接最近一幕剧情，将玩家提供的意图提示扩写为一段自然、具体、有画面感的动作与台词（100~260字）。\n要求：\n1. 忠实保留意图提示里的所有动作细节、语气、节奏与目的，不要擅自软化、说教或改写立场。\n2. 只写玩家「{}」的发言、神态与动作，严禁替「{}」或其他 NPC 决定反应或接话。\n3. 严格只输出纯文本正文，严禁输出任何 HTML/CSS（<style>/<div>）、状态栏（[STATUS]/<status>）、舞台标签（<stage>）、选项块（<options>）、变量更新（<UpdateVariable>）、<game> 外壳、思维链或元解释。",
            persona.name, persona.name, card.name
        ),
        None => format!(
            "你是互动剧场的「玩家代写」助手。请完全站在玩家角色「{}」的视角，紧接最近一幕剧情，写出一段自然、生动、推动剧情发展的发言与动作描写（80~220字）。\n要求：\n1. 只写玩家「{}」的发言、神态与动作，严禁替「{}」或其他 NPC 决定反应或接话。\n2. 严格只输出纯文本正文，严禁输出任何 HTML/CSS（<style>/<div>）、状态栏（[STATUS]/<status>）、舞台标签（<stage>）、选项块（<options>）、变量更新（<UpdateVariable>）、<game> 外壳、思维链或元解释。",
            persona.name, persona.name, card.name
        ),
    };

    let card_brief_clean = strip_html_widgets_for_sidecar_excerpt(&card.description);
    let card_brief: String = card_brief_clean.chars().take(300).collect();
    let persona_desc: String = persona.description.trim().chars().take(600).collect();
    let summary_excerpt: String = branch_summary.trim().chars().take(600).collect();

    let mut sections: Vec<String> = Vec::new();
    sections.push(format!(
        "角色卡：{}\n玩家角色：{}\n当前场景：{}",
        card.name,
        persona.name,
        current_scene_tag.unwrap_or("当前场景"),
    ));
    if !persona_desc.is_empty() {
        sections.push(format!("## 玩家设定\n{persona_desc}"));
    }
    if !card_brief.is_empty() {
        sections.push(format!("## 背景简述\n{card_brief}"));
    }
    if !summary_excerpt.is_empty() {
        sections.push(format!("## 前情摘要\n{summary_excerpt}"));
    }
    if !recent_parts.is_empty() {
        sections.push(format!("## 最近剧情\n{}", recent_parts.join("\n\n")));
    }
    match hint_clean {
        Some(h) => sections.push(format!(
            "## 玩家意图提示（请据此扩写为玩家「{}」的完整行动与台词）\n{h}",
            persona.name
        )),
        None => sections.push(format!(
            "请以玩家「{}」的视角直接输出下一句发言与动作：",
            persona.name
        )),
    }

    let mut messages = vec![
        json!({ "role": "system", "content": sys_prompt }),
        json!({ "role": "user", "content": sections.join("\n\n") }),
    ];
    apply_sidecar_preset_framing(&mut messages, preset_framing);
    messages
}

fn clean_impersonate_draft(raw: &str) -> Result<String> {
    static IMPERSONATE_OPTIONS_BLOCK_RE: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| {
            regex::Regex::new(
                r"(?is)<(?:option_list|options_list|action_options|action_list|choice_list|options|choices|suggestions|ta_choices|tw_choices)\b[^>]*>[\s\S]*?(?:</(?:option_list|options_list|action_options|action_list|choice_list|options|choices|suggestions|ta_choices|tw_choices)\s*>|$)",
            )
            .expect("valid impersonate options strip regex")
        });
    static WRAPPER_TAG_RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"(?is)</?(?:game|story|content|reply|response)\b[^>]*>")
            .expect("valid impersonate wrapper strip regex")
    });

    let sanitized = sanitize_output(raw, SanitizeProfile::SidecarPlainText);
    if let Some(err_kind) = sanitized.proxy_error {
        return Err(AppError::Other(err_kind.sidecar_message_for("玩家代写")));
    }
    let mut text = strip_direct_narrative_tags_for_stream(&sanitized.clean_text);
    text = strip_mvu_tags_for_display_and_history(&text);
    text = strip_memory_table_tags(&text);
    text = strip_status_blocks_for_prompt(&text);
    text = IMPERSONATE_OPTIONS_BLOCK_RE
        .replace_all(&text, "")
        .into_owned();
    text = WRAPPER_TAG_RE.replace_all(&text, "").into_owned();
    Ok(text.trim().to_string())
}

#[cfg(test)]
mod chronicle_backfill_tests {
    use super::*;

    #[test]
    fn tables_need_chronicle_backfill_triggers_when_quests_or_events_empty() {
        let mut tables = default_theater_memory_tables();
        assert!(tables_need_chronicle_backfill(&tables));
        if let Some(q) = tables.iter_mut().find(|t| t.id == "tbl_quests") {
            q.rows.push(vec!["30万借款".into(), "顾清影".into(), "次日".into(), "待收".into(), "".into()]);
        }
        assert!(
            tables_need_chronicle_backfill(&tables),
            "still needs chronicle backfill while tbl_events is empty"
        );
        if let Some(e) = tables.iter_mut().find(|t| t.id == "tbl_events") {
            e.rows.push(vec!["第3天".into(), "办公室".into(), "转三十万".into(), "未决".into()]);
        }
        assert!(!tables_need_chronicle_backfill(&tables));
    }

    #[test]
    fn compose_branch_chronicles_for_memory_backfill_preserves_newest_and_isolates_branch() {
        let tmp = std::env::temp_dir().join(format!(
            "elaina_chron_backfill_{}",
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let mgr = TheaterManager::new(&tmp);
        let mut sess = mgr.create_session(BUILTIN_ELAINA_CARD_ID, None, None).unwrap();
        let root_id = sess.active_leaf_id.clone().unwrap();
        sess.chronicles.push(TheaterChronicleEntry {
            id: "c_other_branch".into(),
            title: "平行分支卷宗".into(),
            tier: "small".into(),
            covered_node_ids: vec!["other_node_99".into()],
            start_chapter: 1,
            end_chapter: 10,
            content: "OTHER_BRANCH_LEAK".into(),
            hide_covered_turns: true,
            enabled: true,
            created_at: String::new(),
        });
        sess.chronicles.push(TheaterChronicleEntry {
            id: "c_active".into(),
            title: "第 60–69 幕小结".into(),
            tier: "small".into(),
            covered_node_ids: vec![root_id.clone()],
            start_chapter: 60,
            end_chapter: 69,
            content: "龙傲天向顾清影转账三十万，次日需凑二十八万保证金。".into(),
            hide_covered_turns: true,
            enabled: true,
            created_at: String::new(),
        });

        let composed =
            compose_branch_chronicles_for_memory_backfill(&sess, Some(&root_id), 8000);
        assert!(composed.contains("三十万"));
        assert!(composed.contains("二十八万保证金"));
        assert!(composed.contains("时序规则"));
        assert!(!composed.contains("OTHER_BRANCH_LEAK"));

        // Tight budget preserves the newest chronicle without starving it for the timeline header.
        let tight = compose_branch_chronicles_for_memory_backfill(&sess, Some(&root_id), 80);
        assert!(tight.contains("三十万"));
        assert!(!tight.contains("时序规则"));

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn compose_prior_chronicles_reference_filters_active_branch_strictly_before_start_and_caps_chars() {
        let tmp = std::env::temp_dir().join(format!(
            "elaina_prior_chron_ref_{}",
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let mgr = TheaterManager::new(&tmp);
        let mut sess = mgr.create_session(BUILTIN_ELAINA_CARD_ID, None, None).unwrap();
        let root_id = sess.active_leaf_id.clone().unwrap();
        let mut path_set = std::collections::HashSet::new();
        path_set.insert(root_id.as_str());

        // Empty when no chronicles exist.
        assert!(compose_prior_chronicles_reference(&sess, &path_set, 11, 1_500).is_empty());

        sess.chronicles.push(TheaterChronicleEntry {
            id: "c_sibling".into(),
            title: "平行分支卷宗".into(),
            tier: "small".into(),
            covered_node_ids: vec!["sibling_node_99".into()],
            start_chapter: 1,
            end_chapter: 10,
            content: "SIBLING_BRANCH_MUST_NOT_APPEAR".into(),
            hide_covered_turns: true,
            enabled: true,
            created_at: String::new(),
        });
        sess.chronicles.push(TheaterChronicleEntry {
            id: "c_zero_end".into(),
            title: "无效区间".into(),
            tier: "small".into(),
            covered_node_ids: vec![root_id.clone()],
            start_chapter: 0,
            end_chapter: 0,
            content: "ZERO_END_MUST_NOT_APPEAR".into(),
            hide_covered_turns: true,
            enabled: true,
            created_at: String::new(),
        });
        sess.chronicles.push(TheaterChronicleEntry {
            id: "c_1_10".into(),
            title: "第 1–10 幕小结".into(),
            tier: "small".into(),
            covered_node_ids: vec![root_id.clone()],
            start_chapter: 1,
            end_chapter: 10,
            content: "未决伏笔：浴室带锁小柜实物与钥匙未查验。".into(),
            hide_covered_turns: true,
            enabled: true,
            created_at: String::new(),
        });
        sess.chronicles.push(TheaterChronicleEntry {
            id: "c_11_18".into(),
            title: "第 11–18 幕小结".into(),
            tier: "small".into(),
            covered_node_ids: vec![root_id.clone()],
            start_chapter: 11,
            end_chapter: 18,
            content: "已核销前文伏笔：第 14 幕已打开浴室带锁小柜并取走密信。".into(),
            hide_covered_turns: true,
            enabled: true,
            created_at: String::new(),
        });
        sess.chronicles.push(TheaterChronicleEntry {
            id: "c_19_24".into(),
            title: "第 19–24 幕小结".into(),
            tier: "small".into(),
            covered_node_ids: vec![root_id.clone()],
            start_chapter: 19,
            end_chapter: 24,
            content: "CURRENT_OR_FUTURE_BATCH_MUST_NOT_APPEAR".into(),
            hide_covered_turns: true,
            enabled: true,
            created_at: String::new(),
        });

        // Batch starting at chapter 1 has no prior chronicles.
        assert!(compose_prior_chronicles_reference(&sess, &path_set, 1, 1_500).is_empty());

        // Batch starting at chapter 19 sees 1..=10 and 11..=18 in chronological order, and nothing else.
        let ref_19 = compose_prior_chronicles_reference(&sess, &path_set, 19, 1_500);
        assert!(ref_19.starts_with(PRIOR_CHRONICLES_REFERENCE_HEADER));
        assert!(ref_19.contains("浴室带锁小柜实物与钥匙未查验"));
        assert!(ref_19.contains("第 14 幕已打开浴室带锁小柜"));
        assert!(
            ref_19.find("第 1–10 幕").unwrap() < ref_19.find("第 11–18 幕").unwrap(),
            "prior chronicles must be ordered chronologically"
        );
        assert!(!ref_19.contains("SIBLING_BRANCH_MUST_NOT_APPEAR"));
        assert!(!ref_19.contains("ZERO_END_MUST_NOT_APPEAR"));
        assert!(!ref_19.contains("CURRENT_OR_FUTURE_BATCH_MUST_NOT_APPEAR"));
        assert!(ref_19.chars().count() <= 1_500);

        // Strict 1,500-char cap prioritizes the newest prior chronicle when older ones overflow.
        sess.chronicles.push(TheaterChronicleEntry {
            id: "c_old_huge".into(),
            title: "超长早期卷宗".into(),
            tier: "small".into(),
            covered_node_ids: vec![root_id.clone()],
            start_chapter: 1,
            end_chapter: 5,
            content: "早期旧详情。".repeat(350),
            hide_covered_turns: true,
            enabled: true,
            created_at: String::new(),
        });
        let capped = compose_prior_chronicles_reference(&sess, &path_set, 19, 1_500);
        assert!(capped.chars().count() <= 1_500);
        assert!(capped.contains("第 14 幕已打开浴室带锁小柜"));
        assert!(!capped.contains("超长早期卷宗"));

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn chronicle_and_summary_prompts_enforce_resolved_hook_reconciliation() {
        assert!(ARCHIVE_CHRONICLE_BATCH_SYS_PROMPT.contains("截至本阶段末仍未解决"));
        assert!(ARCHIVE_CHRONICLE_BATCH_SYS_PROMPT.contains("5. 已核销前文伏笔"));
        assert!(ARCHIVE_CHRONICLE_BATCH_SYS_PROMPT.contains("已查验/已解决/已核销"));

        assert!(CONSOLIDATE_CHRONICLES_SYS_PROMPT.contains("阶段剧情总览"));
        assert!(CONSOLIDATE_CHRONICLES_SYS_PROMPT.contains("未决硬事实账本"));
        assert!(CONSOLIDATE_CHRONICLES_SYS_PROMPT.contains("剔除"));
        assert!(CONSOLIDATE_CHRONICLES_SYS_PROMPT.contains("严禁把已核销的旧待办继续保留为未决"));

        assert!(SUMMARIZE_STORY_SYS_PROMPT.contains("只保留截至最新一幕仍未解决"));
        assert!(SUMMARIZE_STORY_SYS_PROMPT.contains("从未决账本中移除"));
    }

    #[test]
    fn build_generate_sparks_messages_tail_slices_strips_markup_and_uses_live_stat_data() {
        let mut card = CharacterCard::default();
        card.name = "汐歌流光".into();
        card.description = "<style>.card{color:blue}</style>港湾庄园与魔法海潮物语。".into();
        let persona = UserPersona {
            id: "p_violet".into(),
            name: "薇尔莉特".into(),
            description: "敏锐冷静的贵族少女，擅长察言观色。".into(),
            avatar_path: None,
            updated_at: String::new(),
        };
        let head_filler = format!(
            "UNIQUE_HEAD_OPENING_MARKER_SHOULD_BE_TRIMMED {}",
            "中段铺垫环境描写与琐碎对话过渡段落。".repeat(200)
        );
        assert!(head_filler.chars().count() > 3_500);
        let long_raw_turn = format!(
            "<background>旧背景标注不应泄漏</background>\n\
             <game>\n{head_filler}\n\
             <style>.status-box{{display:flex}}</style><div class=\"status-box\">HTML状态卡片</div>\n\
             就在201室门外忽然传来三声急促的敲门声，西奥隔着木门焦急喊道：「薇尔莉特小姐，楼下大厅出事了！」\n\
             </game>\n\
             <summary>昨夜四人在201室共度一夜，清晨收到菲奥娜的信件。</summary>\n\
             <comment>作者附注：这轮埋下敲门伏笔</comment>\n\
             <options><option>旧选项不应混入</option></options>"
        );
        assert!(long_raw_turn.chars().count() > 3_500);

        let stage_turn: TheaterTurn = serde_json::from_value(json!({
            "id": "turn_36",
            "role": "stage",
            "beats": [{
                "schemaId": "elaina.stage-beat.v1",
                "sequence": 1,
                "surface": "theater",
                "speakerId": "char",
                "displayText": long_raw_turn,
                "speechText": "",
                "speechLanguage": "zh",
                "emotion": "tense",
                "motion": "none",
                "pauseAfterMs": 0,
                "finalBeat": true
            }],
            "createdAt": ""
        }))
        .unwrap();

        let active_stat_data = json!({
            "世界": {
                "当前地点": ["二楼201室", "清晨卧室"],
                "日期": "1602-08-02",
                "时间": "07:20"
            },
            "角色": {
                "洛蕾莱": { "在场": true },
                "妮蔻": { "在场": [true, "在床边"] },
                "菲奥娜": { "在场": false }
            }
        });
        let framing = SidecarPresetFraming::default();

        let msgs = build_generate_sparks_messages(
            Some("misty_harbor_pier"),
            Some(&active_stat_data),
            &card,
            &persona,
            &[stage_turn],
            "此前众人从港湾返回庄园201室过夜。",
            Some("意外转折"),
            &framing,
        );
        assert_eq!(msgs.len(), 4);
        let usr = msgs.last().and_then(|m| m["content"].as_str()).unwrap_or("");
        assert!(
            usr.contains("三声急促的敲门声") && usr.contains("楼下大厅出事了"),
            "latest turn must be tail-sliced so the cliffhanger/door knock survives"
        );
        assert!(
            !usr.contains("UNIQUE_HEAD_OPENING_MARKER_SHOULD_BE_TRIMMED"),
            "early head filler beyond 2200 chars must be trimmed away"
        );
        assert!(!usr.contains("<game>") && !usr.contains("</game>"));
        assert!(!usr.contains("旧背景标注不应泄漏"));
        assert!(!usr.contains("作者附注：这轮埋下敲门伏笔"));
        assert!(
            !usr.contains("<style>") && !usr.contains(".status-box") && !usr.contains("<div"),
            "HTML tags and style blocks must be stripped from sparks context"
        );
        assert!(!usr.contains("旧选项不应混入"));
        assert!(
            usr.contains("二楼201室"),
            "live statData location must override stale current_scene_tag"
        );
        assert!(
            !usr.contains("misty_harbor_pier"),
            "stale Turn-1 current_scene_tag must not appear when statData has live location"
        );
        assert!(usr.contains("1602-08-02 07:20"));
        let present_line = usr
            .lines()
            .find(|l| l.starts_with("当前在场角色："))
            .expect("present actors line");
        assert!(present_line.contains("洛蕾莱") && present_line.contains("妮蔻"));
        assert!(
            !present_line.contains("菲奥娜"),
            "offscreen NPC must not be listed as present: {present_line}"
        );
        assert!(usr.contains("敏锐冷静的贵族少女"));
        assert!(usr.contains("此前众人从港湾返回庄园201室过夜"));
        assert!(
            !usr.contains("昨夜四人在201室共度一夜"),
            "omniscient <summary> block must NOT be fed into sparks prompt"
        );
    }

    #[test]
    fn generate_sparks_messages_enforces_anti_omniscience_and_omits_card_desc_and_hidden_blocks() {
        let mut card = CharacterCard::default();
        card.name = "海棠重置版".into();
        card.description = "作者秘密设定：浴室带锁小柜里藏着未公开的项圈与手机备份。".into();
        let persona = UserPersona {
            id: "p_user".into(),
            name: "林澈".into(),
            description: "普通住客".into(),
            avatar_path: None,
            updated_at: String::new(),
        };
        let raw_turn = concat!(
            "<think_nya~>内心规划：其实浴室带锁小柜里有隐藏道具</think_nya~>",
            "<report_nya~>隐藏报告：未翻看的手机里存着秘密</report_nya~>",
            "<cot>思考链：主角目前还不知道浴室带锁小柜的秘密</cot>",
            "<background>场外动向：海棠私下在隔壁锁好了柜子</background>",
            "<game>海棠端着一杯温水走进客厅，轻轻放在茶几上，抬头问你今晚想吃什么。</game>",
            "<summary>全知摘要：海棠在浴室带锁小柜藏了日记与备用钥匙。</summary>",
            "<comment>作者评论：别让玩家过早发现暗格</comment>",
            "<details><summary>折叠调试</summary>隐藏暗格内容不应泄露</details>",
            "<options><option>直接撬开浴室带锁小柜</option></options>"
        );
        let stage_turn: TheaterTurn = serde_json::from_value(json!({
            "id": "turn_9",
            "role": "stage",
            "beats": [{
                "schemaId": "elaina.stage-beat.v1",
                "sequence": 1,
                "surface": "theater",
                "speakerId": "char",
                "displayText": raw_turn,
                "speechText": "",
                "speechLanguage": "zh",
                "emotion": "calm",
                "motion": "none",
                "pauseAfterMs": 0,
                "finalBeat": true
            }],
            "createdAt": ""
        }))
        .unwrap();
        let framing = SidecarPresetFraming::default();

        let msgs = build_generate_sparks_messages(
            Some("客厅"),
            None,
            &card,
            &persona,
            &[stage_turn],
            "",
            None,
            &framing,
        );
        assert_eq!(msgs.len(), 4);
        let sys = msgs[0]["content"].as_str().unwrap_or("");
        let usr = msgs.last().and_then(|m| m["content"].as_str()).unwrap_or("");

        assert!(
            sys.contains("严格防全知边界")
                && sys.contains("亲眼所见")
                && sys.contains("[推进剧情]"),
            "sparks sys_prompt must enforce protagonist finite-knowledge boundary and [推进剧情]"
        );
        assert!(
            !sys.contains("方才藏起的细节") && !sys.contains("未解伏笔"),
            "sparks sys_prompt must not encourage poking hidden secrets"
        );
        assert!(
            usr.contains("海棠端着一杯温水走进客厅"),
            "visible prose must remain in sparks prompt"
        );
        for forbidden in [
            "浴室带锁小柜",
            "作者秘密设定",
            "未公开的项圈",
            "未翻看的手机",
            "隔壁锁好了柜子",
            "全知摘要",
            "作者评论",
            "隐藏暗格内容不应泄露",
            "近期回合摘要",
        ] {
            assert!(
                !usr.contains(forbidden),
                "sparks prompt leaked forbidden omniscient source '{forbidden}': {usr}"
            );
        }
    }

    #[test]
    fn non_default_spark_style_does_not_overwrite_canonical_suggested_actions() {
        let tmp = std::env::temp_dir().join(format!(
            "elaina_sparks_persist_{}",
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let mgr = TheaterManager::new(&tmp);
        let mut sess = mgr.create_session(BUILTIN_ELAINA_CARD_ID, None, None).unwrap();
        let leaf_id = sess.active_leaf_id.clone().unwrap();
        let canonical = vec![
            "[原版选项1] 开门询问西奥".to_string(),
            "[原版选项2] 先安抚房间里的大家".to_string(),
        ];
        if let Some(node) = sess.story_nodes.iter_mut().find(|n| n.id == leaf_id) {
            node.stage_turn.suggested_actions = canonical.clone();
        }
        sess.rebuild_active_turns();

        let twist_sparks = vec!["[意外转折] 从阳台翻窗绕到走廊后方".to_string()];
        for non_canonical in ["意外转折", "情感拉近", "推进剧情", "试探拉扯"] {
            let persisted = apply_generated_sparks_to_session(
                &mut sess,
                Some(&leaf_id),
                Some(non_canonical),
                &twist_sparks,
            );
            assert!(
                !persisted,
                "style '{non_canonical}' must NOT persist over canonical suggested_actions"
            );
            let current = &sess
                .story_nodes
                .iter()
                .find(|n| n.id == leaf_id)
                .unwrap()
                .stage_turn
                .suggested_actions;
            assert_eq!(current, &canonical);
        }

        let refreshed_default = vec!["[顺势回应] 披上外衣开门迎客".to_string()];
        assert!(apply_generated_sparks_to_session(
            &mut sess,
            Some(&leaf_id),
            Some("综合"),
            &refreshed_default,
        ));
        assert_eq!(
            sess.story_nodes
                .iter()
                .find(|n| n.id == leaf_id)
                .unwrap()
                .stage_turn
                .suggested_actions,
            refreshed_default
        );

        let refreshed_none = vec!["[试探拉扯] 隔着门缝反问来意".to_string()];
        assert!(apply_generated_sparks_to_session(
            &mut sess,
            Some(&leaf_id),
            None,
            &refreshed_none,
        ));
        assert_eq!(
            sess.story_nodes
                .iter()
                .find(|n| n.id == leaf_id)
                .unwrap()
                .stage_turn
                .suggested_actions,
            refreshed_none
        );

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
