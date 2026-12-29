//! Universal Structured Memory Ledger (`ST-Memory-Enhancement` style) for RP Theater.
//!
//! Provides card-agnostic 2D structured memory sheets (e.g. Time/Place, Characters/Relations,
//! Key Events, Items/Pacts) that work on ANY character card—including light/classic cards
//! without MVU schemas—via compact Markdown prompt injection, `<MemoryTableUpdate>`
//! incremental row ops, and LLM-driven backfill from recent chapters.

use std::sync::OnceLock;

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterMemoryTable {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub columns: Vec<String>,
    #[serde(default)]
    pub rows: Vec<Vec<String>>,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Clone, Default)]
pub struct MemoryTableUpdateResult {
    pub updated_tables: Vec<TheaterMemoryTable>,
    pub applied_ops: usize,
    pub cleaned_prose: String,
}

/// Curated default 6-sheet high-detail World & Status Memory Ledger suitable for any RP card.
/// Captures Scene/Sensory details, Spatial Map/Exits, Character Outfits & Live States,
/// Inventory & Item Storage, Active Quests/Promises, and Key Events/Foreshadowing.
pub fn default_theater_memory_tables() -> Vec<TheaterMemoryTable> {
    vec![
        TheaterMemoryTable {
            id: "tbl_scene".into(),
            name: "时空与场景".into(),
            columns: vec![
                "时间".into(),
                "地点与空间".into(),
                "环境与天气状态".into(),
                "在场人物与站位".into(),
                "当前局势与目标".into(),
            ],
            rows: Vec::new(),
            note: "始终保持 1 行最新状态：仅记录客观事实状态（当前时刻、具体子空间、客观天气/照明/环境条件、在场者站位与紧迫目标），严禁照搬正文感官形容词或比喻修辞".into(),
        },
        TheaterMemoryTable {
            id: "tbl_map".into(),
            name: "地图与区域".into(),
            columns: vec![
                "区域/地点名".into(),
                "所属/方位".into(),
                "连通路径".into(),
                "环境特征与设施".into(),
                "探索状态与隐藏线索".into(),
            ],
            rows: Vec::new(),
            note: "记录已出场或提及的空间地点、相邻通道/出入口、关键设施锁具与探索状态，防止空间拓扑漂移".into(),
        },
        TheaterMemoryTable {
            id: "tbl_characters".into(),
            name: "人物与实时状态".into(),
            columns: vec![
                "角色".into(),
                "外貌/衣装细节".into(),
                "身心状态与位置".into(),
                "对玩家态度/数值".into(),
                "掌握情报与未兑现承诺".into(),
            ],
            rows: Vec::new(),
            note: "按角色去重记录：重点保真当前衣装配饰、伤痕/体态/情绪状态、精确所在位置、信息差（已知/未知）及承诺".into(),
        },
        TheaterMemoryTable {
            id: "tbl_items".into(),
            name: "背包与物品".into(),
            columns: vec![
                "物品名称".into(),
                "持有者/存放处".into(),
                "数量与外观细节".into(),
                "状态/耐久".into(),
                "效果/来源与线索".into(),
            ],
            rows: Vec::new(),
            note: "追踪关键道具、衣物、信物与消耗品的精确归属/存放位置、材质外观细节、完好或消耗状态及来历".into(),
        },
        TheaterMemoryTable {
            id: "tbl_quests".into(),
            name: "任务与约定".into(),
            columns: vec![
                "事项/约定".into(),
                "相关人物".into(),
                "触发条件/期限".into(),
                "当前进度".into(),
                "潜在代价或奖励".into(),
            ],
            rows: Vec::new(),
            note: "追踪双方约定、委托、限时条件、禁忌规则与待查谜团的当前推进进度".into(),
        },
        TheaterMemoryTable {
            id: "tbl_events".into(),
            name: "重要事件与伏笔".into(),
            columns: vec![
                "时间/阶段".into(),
                "地点".into(),
                "关键经过与细节".into(),
                "已知后果与未解伏笔".into(),
            ],
            rows: Vec::new(),
            note: "按时间顺序留存高信息密度事件：保留具体人名、数字、关键证词、原话线索与未解伏笔".into(),
        },
    ]
}

/// Non-destructively upgrade an existing session's Memory Tables (e.g. legacy 4-sheet ledger)
/// to the full high-detail 6-sheet template while preserving every existing row and custom sheet.
pub fn upgrade_memory_tables_to_six_sheet_template(
    existing: &[TheaterMemoryTable],
) -> Vec<TheaterMemoryTable> {
    if existing.is_empty() {
        return default_theater_memory_tables();
    }
    let defaults = default_theater_memory_tables();
    let mut upgraded: Vec<TheaterMemoryTable> = Vec::with_capacity(existing.len().max(defaults.len()));
    let mut consumed_existing = vec![false; existing.len()];

    for def in &defaults {
        if let Some((idx, old)) = existing
            .iter()
            .enumerate()
            .find(|(i, t)| !consumed_existing[*i] && t.id == def.id)
        {
            consumed_existing[idx] = true;
            let mut merged = old.clone();
            // Upgrade legacy 4-sheet schemas in place without dropping existing cell data
            if old.columns.len() < def.columns.len() {
                let target_len = def.columns.len();
                merged.name = def.name.clone();
                merged.note = def.note.clone();
                let upgraded_rows: Vec<Vec<String>> = old
                    .rows
                    .iter()
                    .map(|row| match def.id.as_str() {
                        // Legacy tbl_scene: [时间, 地点, 氛围/天气, 当前目标]
                        // New    tbl_scene: [时间, 地点与空间, 氛围/感官细节, 在场人物与站位, 当前局势与目标]
                        "tbl_scene" if old.columns.len() == 4 => vec![
                            row.first().cloned().unwrap_or_default(),
                            row.get(1).cloned().unwrap_or_default(),
                            row.get(2).cloned().unwrap_or_default(),
                            String::new(),
                            row.get(3).cloned().unwrap_or_default(),
                        ],
                        // Legacy tbl_characters: [角色, 身份/特征, 对玩家态度, 近期动向]
                        // New    tbl_characters: [角色, 外貌/衣装细节, 身心状态与位置, 对玩家态度/数值, 掌握情报与未兑现承诺]
                        "tbl_characters" if old.columns.len() == 4 => vec![
                            row.first().cloned().unwrap_or_default(),
                            row.get(1).cloned().unwrap_or_default(),
                            row.get(3).cloned().unwrap_or_default(),
                            row.get(2).cloned().unwrap_or_default(),
                            String::new(),
                        ],
                        // Legacy tbl_items: [名称, 归属, 状态与用途]
                        // New    tbl_items: [物品名称, 持有者/存放处, 数量与外观细节, 状态/耐久, 效果/来源与线索]
                        "tbl_items" if old.columns.len() == 3 => vec![
                            row.first().cloned().unwrap_or_default(),
                            row.get(1).cloned().unwrap_or_default(),
                            String::new(),
                            String::new(),
                            row.get(2).cloned().unwrap_or_default(),
                        ],
                        // Legacy tbl_events: [阶段, 事件摘要, 伏笔/后果]
                        // New    tbl_events: [时间/阶段, 地点, 关键经过与细节, 已知后果与未解伏笔]
                        "tbl_events" if old.columns.len() == 3 => vec![
                            row.first().cloned().unwrap_or_default(),
                            String::new(),
                            row.get(1).cloned().unwrap_or_default(),
                            row.get(2).cloned().unwrap_or_default(),
                        ],
                        _ => normalize_row_len(row.clone(), target_len),
                    })
                    .collect();
                merged.columns = def.columns.clone();
                merged.rows = upgraded_rows;
            }
            upgraded.push(merged);
        } else {
            upgraded.push(def.clone());
        }
    }

    // Append any user-created custom sheets untouched
    for (idx, old) in existing.iter().enumerate() {
        if !consumed_existing[idx] {
            upgraded.push(old.clone());
        }
    }
    upgraded
}

/// Compact 2-sheet Memory Ledger (`地图与区域` + `重要事件与伏笔`) for cards that already
/// ship a native status bar / MVU panel, avoiding duplicate/conflicting Time, Outfit, Inventory,
/// and Quest channels while preserving spatial topology and long-arc event foreshadowing.
pub fn compact_spatial_event_memory_tables() -> Vec<TheaterMemoryTable> {
    default_theater_memory_tables()
        .into_iter()
        .filter(|t| matches!(t.id.as_str(), "tbl_map" | "tbl_events"))
        .collect()
}

/// Optional perspective-isolation and Single-Source-of-Truth filter scope used by
/// `format_memory_tables_for_prompt_scoped`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MemoryTablePerspectiveScope {
    /// When true (`RestrictedPresent`), hide/mask off-screen secrets and concealed tokens.
    pub enforce_perspective: bool,
    /// When true (e.g. `living_mind_four` Four-Mind is active), omit subjective attitude /
    /// psychology columns from `tbl_characters` in prompt injection so Four-Mind remains the
    /// sole source of truth for character psychology and attitudes.
    pub strip_psychology_columns: bool,
    /// Non-player characters currently present in the scene.
    pub present_non_player_actors: Vec<String>,
    /// Characters explicitly marked off-screen (`present == false`).
    pub offscreen_actors: Vec<String>,
    /// Tokens derived from concealed commitment details/blind spots (e.g. hiding spots).
    pub concealed_tokens: Vec<String>,
    /// Titles/tokens of commitments where ALL present non-player actors are `Unaware`.
    pub unaware_commitment_tokens: Vec<String>,
}

fn is_subjective_psychology_column(col: &str) -> bool {
    let trimmed = col.trim();
    trimmed.contains("对玩家态度")
        || trimmed.contains("态度")
        || trimmed.contains("心理")
        || trimmed.contains("好感")
        || trimmed.contains("情感倾向")
}

fn cell_matches_any_token_ci(text: &str, tokens: &[String]) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() || tokens.is_empty() {
        return false;
    }
    let lc = trimmed.to_ascii_lowercase();
    tokens.iter().any(|tok| {
        let t = tok.trim();
        t.chars().count() >= 2 && lc.contains(&t.to_ascii_lowercase())
    })
}

fn row_matches_any_token_ci(row: &[String], tokens: &[String]) -> bool {
    row.iter().any(|cell| cell_matches_any_token_ci(cell, tokens))
}

fn name_matches_list_ci(name: &str, list: &[String]) -> bool {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return false;
    }
    list.iter().any(|item| {
        let it = item.trim();
        !it.is_empty()
            && (trimmed.eq_ignore_ascii_case(it)
                || trimmed.to_ascii_lowercase().contains(&it.to_ascii_lowercase()))
    })
}

fn is_player_label_ci(name: &str) -> bool {
    matches!(
        name.trim().to_ascii_lowercase().as_str(),
        "玩家" | "用户" | "你" | "旅人" | "主角" | "player" | "user" | "protagonist"
    )
}

/// Render all non-empty (or header-only when auto-extract is active) memory sheets into a
/// compact, token-efficient Markdown ledger for LLM prompt injection.
pub fn format_memory_tables_for_prompt(
    tables: &[TheaterMemoryTable],
    include_empty_schemas: bool,
) -> String {
    format_memory_tables_for_prompt_scoped(tables, include_empty_schemas, None)
}

/// Perspective-scoped variant of `format_memory_tables_for_prompt`.
///
/// When `scope` is `None` (`Omniscient` or universal status disabled), output is 100%
/// byte-identical to `format_memory_tables_for_prompt`. When `scope` is `Some(...)`
/// (`RestrictedPresent`):
/// - `tbl_characters`: collapses off-screen characters' col 4 (`掌握情报与未兑现承诺`) and
///   masks any cell containing concealed tokens.
/// - `tbl_quests` / `tbl_items` / `tbl_events` / `tbl_map`: omits rows tied to concealed
///   commitments, unaware commitments, or off-screen-only actors.
pub fn format_memory_tables_for_prompt_scoped(
    tables: &[TheaterMemoryTable],
    include_empty_schemas: bool,
    scope: Option<&MemoryTablePerspectiveScope>,
) -> String {
    let mut sections = Vec::new();
    for table in tables {
        if table.columns.is_empty() {
            continue;
        }
        if table.rows.is_empty() && !include_empty_schemas {
            continue;
        }

        let filtered_rows: Vec<(usize, Vec<String>)> = if let Some(sc) =
            scope.filter(|s| s.enforce_perspective)
        {
            let mut out = Vec::new();
            for (row_idx, row) in table.rows.iter().enumerate() {
                match table.id.as_str() {
                    "tbl_characters" => {
                        let char_name = row.first().map(String::as_str).unwrap_or("").trim();
                        let is_offscreen = name_matches_list_ci(char_name, &sc.offscreen_actors)
                            || (!sc.present_non_player_actors.is_empty()
                                && !is_player_label_ci(char_name)
                                && !name_matches_list_ci(char_name, &sc.present_non_player_actors));
                        let secret_col_idx = table
                            .columns
                            .iter()
                            .position(|c| c.contains("掌握情报") || c.contains("承诺"))
                            .unwrap_or(4);
                        let mut next_row = row.clone();
                        if next_row.len() < table.columns.len() {
                            next_row.resize(table.columns.len(), String::new());
                        }
                        if is_offscreen {
                            if secret_col_idx < next_row.len()
                                && !next_row[secret_col_idx].trim().is_empty()
                            {
                                next_row[secret_col_idx] = "（未在场·视角屏蔽）".into();
                            }
                            for cell in &mut next_row {
                                if cell_matches_any_token_ci(cell, &sc.concealed_tokens)
                                    || cell_matches_any_token_ci(cell, &sc.unaware_commitment_tokens)
                                {
                                    *cell = "（视角屏蔽）".into();
                                }
                            }
                        } else {
                            for (c_idx, cell) in next_row.iter_mut().enumerate() {
                                if c_idx == secret_col_idx
                                    && (cell_matches_any_token_ci(cell, &sc.concealed_tokens)
                                        || cell_matches_any_token_ci(
                                            cell,
                                            &sc.unaware_commitment_tokens,
                                        ))
                                {
                                    *cell = "（隐秘细节已按在场视角屏蔽）".into();
                                } else if cell_matches_any_token_ci(cell, &sc.concealed_tokens) {
                                    *cell = "（视角屏蔽）".into();
                                }
                            }
                        }
                        out.push((row_idx, next_row));
                    }
                    "tbl_quests" => {
                        let mentions_concealed =
                            row_matches_any_token_ci(row, &sc.concealed_tokens)
                                || row_matches_any_token_ci(row, &sc.unaware_commitment_tokens);
                        let parties_cell = row.get(1).map(String::as_str).unwrap_or("");
                        let offscreen_only = !sc.offscreen_actors.is_empty()
                            && name_matches_list_ci(parties_cell, &sc.offscreen_actors)
                            && !name_matches_list_ci(parties_cell, &sc.present_non_player_actors);
                        if !mentions_concealed && !offscreen_only {
                            out.push((row_idx, row.clone()));
                        }
                    }
                    "tbl_items" | "tbl_events" | "tbl_map" => {
                        let mentions_concealed =
                            row_matches_any_token_ci(row, &sc.concealed_tokens)
                                || row_matches_any_token_ci(row, &sc.unaware_commitment_tokens);
                        if !mentions_concealed {
                            out.push((row_idx, row.clone()));
                        }
                    }
                    _ => {
                        if !row_matches_any_token_ci(row, &sc.concealed_tokens) {
                            out.push((row_idx, row.clone()));
                        }
                    }
                }
            }
            out
        } else {
            table
                .rows
                .iter()
                .enumerate()
                .map(|(i, r)| (i, r.clone()))
                .collect()
        };

        if filtered_rows.is_empty() && !include_empty_schemas {
            continue;
        }

        let strip_psych_cols = scope.is_some_and(|s| s.strip_psychology_columns)
            && table.id == "tbl_characters";
        let kept_col_indices: Vec<usize> = (0..table.columns.len())
            .filter(|&c_idx| !(strip_psych_cols && is_subjective_psychology_column(&table.columns[c_idx])))
            .collect();
        if kept_col_indices.is_empty() {
            continue;
        }

        let mut lines = Vec::new();
        lines.push(format!("## {}（id: {}）", table.name, table.id));
        if !table.note.trim().is_empty() {
            lines.push(format!("说明：{}", table.note.trim()));
        }
        let mut header_cells = vec!["#".to_string()];
        header_cells.extend(
            kept_col_indices
                .iter()
                .map(|&c_idx| escape_md_cell(&table.columns[c_idx])),
        );
        lines.push(format!("| {} |", header_cells.join(" | ")));
        let sep: Vec<&str> = std::iter::repeat("---").take(header_cells.len()).collect();
        lines.push(format!("| {} |", sep.join(" | ")));
        if filtered_rows.is_empty() {
            let empty_cells: Vec<&str> =
                std::iter::repeat("—").take(kept_col_indices.len()).collect();
            lines.push(format!("| - | {} |", empty_cells.join(" | ")));
        } else {
            for (row_idx, row) in filtered_rows {
                let mut cells = vec![row_idx.to_string()];
                for &col_idx in &kept_col_indices {
                    let val = row.get(col_idx).map(String::as_str).unwrap_or("");
                    cells.push(escape_md_cell(val));
                }
                lines.push(format!("| {} |", cells.join(" | ")));
            }
        }
        sections.push(lines.join("\n"));
    }
    sections.join("\n\n")
}

/// Hard character cap for the read-only MVU `stat_data` summary injected into Memory Ledger
/// prompts and sidecar backfill calls so MVU awareness stays compact and token-bounded.
pub const MAX_MVU_LEDGER_CONTEXT_CHARS: usize = 1500;
const MAX_MVU_LEAF_STRING_CHARS: usize = 80;
const MAX_MVU_ARRAY_ITEMS: usize = 6;
const MAX_MVU_ITEMS_PER_SECTION: usize = 16;
const MAX_MVU_WALK_DEPTH: usize = 6;

fn is_internal_mvu_key(key: &str) -> bool {
    let trimmed = key.trim();
    trimmed.is_empty() || trimmed.starts_with('$') || trimmed.starts_with('_')
}

fn compact_mvu_scalar_string(raw: &str, max_chars: usize) -> String {
    let collapsed = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let count = collapsed.chars().count();
    if count <= max_chars {
        collapsed
    } else {
        let keep = max_chars.saturating_sub(1);
        let clipped: String = collapsed.chars().take(keep).collect();
        format!("{}…", clipped.trim_end())
    }
}

fn format_mvu_array_preview(arr: &[Value]) -> Option<String> {
    if arr.is_empty() {
        return None;
    }
    // MVU commonly stores `[numeric_or_bool_value, "documentation string"]` 2-element tuples.
    if arr.len() == 2 && matches!(&arr[0], Value::Number(_) | Value::Bool(_)) && arr[1].is_string() {
        return match &arr[0] {
            Value::Number(n) => Some(n.to_string()),
            Value::Bool(b) => Some(if *b { "true" } else { "false" }.to_string()),
            _ => None,
        };
    }

    let mut items = Vec::new();
    for elem in arr.iter().take(MAX_MVU_ARRAY_ITEMS) {
        match elem {
            Value::Null => {}
            Value::Bool(b) => items.push(if *b { "true" } else { "false" }.to_string()),
            Value::Number(n) => items.push(n.to_string()),
            Value::String(s) => {
                let c = compact_mvu_scalar_string(s, 40);
                if !c.is_empty() {
                    items.push(c);
                }
            }
            Value::Object(map) => {
                let mut pairs = Vec::new();
                for (k, v) in map {
                    if is_internal_mvu_key(k) {
                        continue;
                    }
                    let val_str = match v {
                        Value::Number(n) => n.to_string(),
                        Value::Bool(b) => if *b { "true" } else { "false" }.to_string(),
                        Value::String(s) => compact_mvu_scalar_string(s, 24),
                        _ => continue,
                    };
                    if !val_str.is_empty() {
                        pairs.push(format!("{k}={val_str}"));
                    }
                    if pairs.len() >= 3 {
                        break;
                    }
                }
                if !pairs.is_empty() {
                    items.push(format!("{{{}}}", pairs.join(", ")));
                }
            }
            Value::Array(_) => {}
        }
    }
    if items.is_empty() {
        return None;
    }
    if arr.len() > MAX_MVU_ARRAY_ITEMS {
        items.push(format!("…+{}", arr.len() - MAX_MVU_ARRAY_ITEMS));
    }
    Some(format!("[{}]", items.join(", ")))
}

fn collect_mvu_section_leaves(
    prefix: &str,
    val: &Value,
    out: &mut Vec<String>,
    truncated_section: &mut bool,
    depth: usize,
) {
    if depth > MAX_MVU_WALK_DEPTH {
        *truncated_section = true;
        return;
    }
    if out.len() >= MAX_MVU_ITEMS_PER_SECTION {
        *truncated_section = true;
        return;
    }
    let push_entry = |out: &mut Vec<String>, prefix: &str, formatted: String| {
        if prefix.is_empty() {
            out.push(formatted);
        } else {
            out.push(format!("{prefix}={formatted}"));
        }
    };
    match val {
        Value::Null => {}
        Value::Bool(b) => push_entry(out, prefix, if *b { "true" } else { "false" }.to_string()),
        Value::Number(n) => push_entry(out, prefix, n.to_string()),
        Value::String(s) => {
            let compact = compact_mvu_scalar_string(s, MAX_MVU_LEAF_STRING_CHARS);
            if !compact.is_empty() {
                push_entry(out, prefix, compact);
            }
        }
        Value::Array(arr) => {
            if let Some(preview) = format_mvu_array_preview(arr) {
                push_entry(out, prefix, preview);
            }
        }
        Value::Object(map) => {
            for (k, v) in map {
                if is_internal_mvu_key(k) {
                    continue;
                }
                if out.len() >= MAX_MVU_ITEMS_PER_SECTION {
                    *truncated_section = true;
                    break;
                }
                let next = if prefix.is_empty() {
                    k.clone()
                } else {
                    format!("{prefix}.{k}")
                };
                collect_mvu_section_leaves(&next, v, out, truncated_section, depth + 1);
            }
        }
    }
}

/// Format an active MVU `stat_data` JSON object into a concise, bounded read-only summary
/// (capped at `MAX_MVU_LEDGER_CONTEXT_CHARS`, i.e. 1500 chars) suitable for Memory Ledger
/// protocols and sidecar extraction prompts.
///
/// Strips `$meta` / `$schema` / `_...` internal keys, skips empty sections, and returns an
/// empty string when `stat_data` is null, non-object, or contains no visible user keys.
pub fn format_mvu_readonly_context_for_ledger(stat_data: &Value) -> String {
    let Some(root) = stat_data.as_object() else {
        return String::new();
    };
    let mut lines: Vec<String> = Vec::new();
    for (section, val) in root {
        if is_internal_mvu_key(section) {
            continue;
        }
        let mut leaves = Vec::new();
        let mut truncated_section = false;
        collect_mvu_section_leaves("", val, &mut leaves, &mut truncated_section, 0);
        if leaves.is_empty() {
            continue;
        }
        let mut summary = leaves.join("; ");
        if truncated_section {
            summary.push_str("; …");
        }
        lines.push(format!("- {section}: {summary}"));
    }
    if lines.is_empty() {
        return String::new();
    }

    const TRUNC_SUFFIX: &str = "…(已截断)";
    let suffix_len = TRUNC_SUFFIX.chars().count();
    let mut out = String::new();
    let mut used_chars = 0usize;

    for line in lines {
        let sep_len = usize::from(!out.is_empty());
        let line_len = line.chars().count();
        if used_chars + sep_len + line_len <= MAX_MVU_LEDGER_CONTEXT_CHARS {
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(&line);
            used_chars += sep_len + line_len;
        } else {
            let budget = MAX_MVU_LEDGER_CONTEXT_CHARS.saturating_sub(used_chars + sep_len + suffix_len);
            if budget >= 12 {
                if !out.is_empty() {
                    out.push('\n');
                }
                let clipped: String = line.chars().take(budget).collect();
                out.push_str(clipped.trim_end());
                out.push_str(TRUNC_SUFFIX);
            } else if !out.is_empty() {
                if used_chars + 1 + suffix_len <= MAX_MVU_LEDGER_CONTEXT_CHARS {
                    out.push('\n');
                    out.push_str(TRUNC_SUFFIX);
                } else {
                    let keep = MAX_MVU_LEDGER_CONTEXT_CHARS.saturating_sub(suffix_len);
                    let clipped: String = out.chars().take(keep).collect();
                    out = format!("{}{}", clipped.trim_end(), TRUNC_SUFFIX);
                }
            } else {
                let keep = MAX_MVU_LEDGER_CONTEXT_CHARS.saturating_sub(suffix_len);
                let clipped: String = line.chars().take(keep).collect();
                out = format!("{}{}", clipped.trim_end(), TRUNC_SUFFIX);
            }
            break;
        }
    }
    out
}

/// Non-duplication guidance instructing the model not to duplicate raw MVU numeric stats,
/// attributes, or inventory counters in `tbl_characters` / `tbl_items` when an MVU status
/// panel is already active on the card.
pub fn build_mvu_ledger_non_duplication_instruction() -> &'static str {
    "【MVU 状态面板防重分工约束】当前角色卡已启用 MVU `stat_data` 状态变量面板，\
     请**切勿**在「人物与实时状态（tbl_characters）」或「背包与物品（tbl_items）」中重复抄录 MVU 已维护的原始数值属性、基础数值面板或纯数量计数器；\
     请将 6 联记忆表册聚焦于 MVU 无法覆盖的连续性事实：\
     空间与场景连续性（时空与场景）、地点连通与地图拓扑（地图与区域）、角色当前衣装/体态/位置与关系里程碑/信息差（人物与实时状态）、\
     关键叙事物品的存放处与来历线索（背包与物品）、双方承诺与任务推进（任务与约定）、关键剧情事件与未解伏笔（重要事件与伏笔）。"
}

/// Concise output protocol appended when automatic per-turn memory-table extraction is enabled.
pub fn build_memory_table_update_protocol(tables: &[TheaterMemoryTable]) -> String {
    let schema_hints: Vec<String> = tables
        .iter()
        .filter(|t| !t.columns.is_empty())
        .map(|t| format!("- 「{}」列：[{}]", t.name, t.columns.join(" / ")))
        .collect();
    if schema_hints.is_empty() {
        return String::new();
    }
    format!(
        "# 结构化记忆表册增量更新协议\n\
         如果本轮剧情发生了新的时间地点变更、地图区域/通道探索、人物衣装或身心状态变动、背包物品转移/消耗、约定进展或关键事件事实，请在正文末尾追加一个隐藏的 `<MemoryTableUpdate>` JSON 数组块（仅输出发生变化的增量操作；无变化则省略该块）：\n\
         可用分表：\n{}\n\
         严格事实铁律：所有单元格仅记录简洁、客观、可核验的状态事实（时间、地点、物品归属、具体动作、数值/关系变化与未兑现约定）；严禁照搬正文中的感官形容词、比喻、修辞意象或抒情描写（防止下轮出现感官回声循环）。\n\
         格式示例：\n\
         <MemoryTableUpdate>\n\
         [\n\
           {{\"op\":\"patch\",\"table\":\"人物与实时状态\",\"index\":0,\"patch\":{{\"外貌/衣装细节\":\"深蓝长风衣，左腕戴银链\",\"身心状态与位置\":\"情绪平稳、轻度疲惫，位于二楼书房\"}}}},\n\
           {{\"op\":\"update\",\"table\":\"时空与场景\",\"index\":0,\"row\":[\"21:30·雨夜\",\"钟楼二楼书房\",\"夜间降雨、台灯开启\",\"艾莉坐桌侧，玩家立窗前\",\"核对古籍密文\"]}},\n\
           {{\"op\":\"add\",\"table\":\"背包与物品\",\"row\":[\"青铜暗格钥匙\",\"玩家外套内袋\",\"1枚·星纹青铜钥匙\",\"完好\",\"艾莉交付，对应钟楼密室\"]}}\n\
         ]\n\
         </MemoryTableUpdate>\n\
         支持 op：`patch`（按列名局部修改已有行，最推荐，不覆盖未变动事实）、`add`（新增行）、`update`（整行更新，留空列自动保留原值）、`delete`（按 index 删除）。不要在正文中提及该标签。",
        schema_hints.join("\n")
    )
}

/// MVU-aware variant of `build_memory_table_update_protocol`.
///
/// When `mvu_active` is false and `mvu_context` is `None`/blank, returns the exact output of
/// `build_memory_table_update_protocol(tables)`. Otherwise appends the MVU non-duplication
/// guidance (and optional bounded read-only MVU summary).
pub fn build_memory_table_update_protocol_with_mvu(
    tables: &[TheaterMemoryTable],
    mvu_active: bool,
    mvu_context: Option<&str>,
) -> String {
    let base = build_memory_table_update_protocol(tables);
    if base.is_empty() {
        return base;
    }
    let trimmed_ctx = mvu_context.map(str::trim).filter(|s| !s.is_empty());
    if !mvu_active && trimmed_ctx.is_none() {
        return base;
    }
    let mut out = format!("{base}\n{}", build_mvu_ledger_non_duplication_instruction());
    if let Some(ctx) = trimmed_ctx {
        let bounded: String = ctx.chars().take(MAX_MVU_LEDGER_CONTEXT_CHARS).collect();
        out.push_str("\n当前 MVU 只读摘要（仅作对齐与防重参考，勿重复抄录原始数值）：\n");
        out.push_str(&bounded);
    }
    out
}

/// Extract and apply `<MemoryTableUpdate>...</MemoryTableUpdate>` operations to `tables`,
/// returning the updated tables, number of applied ops, and prose stripped of the tag.
pub fn extract_and_apply_memory_table_updates(
    raw_output: &str,
    tables: &[TheaterMemoryTable],
) -> MemoryTableUpdateResult {
    let mut updated = tables.to_vec();
    let mut applied_ops = 0usize;

    static BLOCK_RE: OnceLock<Regex> = OnceLock::new();
    let re = BLOCK_RE.get_or_init(|| {
        Regex::new(r"(?is)<MemoryTableUpdate(?:\s[^>]*)?>([\s\S]*?)</MemoryTableUpdate>")
            .expect("valid memory table update regex")
    });

    for caps in re.captures_iter(raw_output) {
        let body = caps.get(1).map(|m| m.as_str()).unwrap_or("");
        apply_memory_table_json_body(body, &mut updated, &mut applied_ops);
    }

    let cleaned_prose = strip_memory_table_tags(raw_output);
    MemoryTableUpdateResult {
        updated_tables: updated,
        applied_ops,
        cleaned_prose,
    }
}

/// Apply raw JSON array/object (e.g. from `<MemoryTableUpdate>` or LLM backfill reply) to `tables`.
pub fn apply_memory_table_json_body(
    raw_body: &str,
    tables: &mut Vec<TheaterMemoryTable>,
    applied_ops: &mut usize,
) {
    let mut body = raw_body.trim().to_string();
    if body.is_empty() {
        return;
    }

    static FENCE_RE: OnceLock<Regex> = OnceLock::new();
    let fence_re = FENCE_RE.get_or_init(|| {
        Regex::new(r"(?is)```(?:json|jsonc)?[ \t]*\r?\n([\s\S]*?)```").expect("valid fence regex")
    });
    if let Some(caps) = fence_re.captures(&body) {
        if let Some(inner) = caps.get(1) {
            body = inner.as_str().trim().to_string();
        }
    }

    // Extract outermost JSON array or object if surrounded by prose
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
            if let Some(arr) = map.get("ops").or_else(|| map.get("updates")).and_then(Value::as_array) {
                arr.iter().collect()
            } else {
                vec![&val]
            }
        }
        _ => return,
    };

    // Defer positional `delete` / `remove` ops until all `patch` / `update` / `add` ops in the
    // current batch (or before a `clear` barrier) have executed, then execute deduplicated delete
    // indices strictly descending per table so ascending multi-row deletes never shift and delete
    // the wrong row.
    let mut pending_deletes: std::collections::BTreeMap<usize, Vec<usize>> =
        std::collections::BTreeMap::new();
    let flush_pending_deletes =
        |pending: &mut std::collections::BTreeMap<usize, Vec<usize>>,
         tables: &mut Vec<TheaterMemoryTable>,
         applied_ops: &mut usize| {
            for (table_idx, mut row_indices) in std::mem::take(pending) {
                let Some(target) = tables.get_mut(table_idx) else {
                    continue;
                };
                row_indices.sort_unstable();
                row_indices.dedup();
                for idx in row_indices.into_iter().rev() {
                    if idx < target.rows.len() {
                        target.rows.remove(idx);
                        *applied_ops += 1;
                    }
                }
            }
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
        let Some(table_idx) = find_table_index(tables, table_key) else {
            continue;
        };

        if op == "delete" || op == "remove" {
            if let Some(idx) = obj
                .get("index")
                .or_else(|| obj.get("rowIndex"))
                .and_then(Value::as_u64)
                .map(|n| n as usize)
            {
                pending_deletes.entry(table_idx).or_default().push(idx);
            }
            continue;
        }
        if op == "clear" {
            flush_pending_deletes(&mut pending_deletes, tables, applied_ops);
            if !tables[table_idx].rows.is_empty() {
                tables[table_idx].rows.clear();
                *applied_ops += 1;
            }
            continue;
        }

        let target = &mut tables[table_idx];
        let col_len = target.columns.len().max(1);

        match op.as_str() {
            "add" | "insert" | "append" => {
                if let Some(row) = extract_row_values(obj.get("row").or_else(|| obj.get("values")), &target.columns) {
                    let norm = normalize_row_len(row, col_len);
                    // Avoid duplicate identical rows
                    if !target.rows.iter().any(|existing| existing == &norm) {
                        target.rows.push(norm);
                        *applied_ops += 1;
                    }
                }
            }
            "patch" | "merge" => {
                let patch_map = obj
                    .get("patch")
                    .or_else(|| obj.get("fields"))
                    .or_else(|| obj.get("row"))
                    .and_then(Value::as_object);
                if let Some(map) = patch_map {
                    let idx_opt = obj
                        .get("index")
                        .or_else(|| obj.get("rowIndex"))
                        .and_then(Value::as_u64)
                        .map(|n| n as usize);
                    let match_key = obj
                        .get("key")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(ToOwned::to_owned)
                        .or_else(|| {
                            target
                                .columns
                                .first()
                                .and_then(|c0| map.get(c0))
                                .map(json_cell_to_string)
                                .filter(|s| !s.is_empty())
                        });
                    let row_idx = idx_opt
                        .filter(|&i| i < target.rows.len())
                        .or_else(|| {
                            match_key.as_deref().and_then(|k| {
                                target
                                    .rows
                                    .iter()
                                    .position(|r| r.first().map(|s| s.trim()) == Some(k))
                            })
                        });
                    if let Some(idx) = row_idx {
                        let existing_row = &mut target.rows[idx];
                        if existing_row.len() < col_len {
                            existing_row.resize(col_len, String::new());
                        }
                        let mut changed = false;
                        for (col_name, val) in map {
                            if let Some(c_idx) = find_column_index(&target.columns, col_name) {
                                let next_val = json_cell_to_string(val);
                                if !is_preserve_placeholder(&next_val) {
                                    let resolved = if is_explicit_clear_token(&next_val) {
                                        String::new()
                                    } else {
                                        next_val
                                    };
                                    if existing_row[c_idx] != resolved {
                                        existing_row[c_idx] = resolved;
                                        changed = true;
                                    }
                                }
                            }
                        }
                        if changed {
                            *applied_ops += 1;
                        }
                    } else {
                        // Row not yet present: construct a new row from patch fields
                        let mut new_row = vec![String::new(); col_len];
                        let mut any_non_empty = false;
                        for (col_name, val) in map {
                            if let Some(c_idx) = find_column_index(&target.columns, col_name) {
                                let next_val = json_cell_to_string(val);
                                if !is_preserve_placeholder(&next_val) && !is_explicit_clear_token(&next_val) {
                                    new_row[c_idx] = next_val;
                                    any_non_empty = true;
                                }
                            }
                        }
                        if any_non_empty {
                            target.rows.push(new_row);
                            *applied_ops += 1;
                        }
                    }
                }
            }
            "update" | "upsert" | "replace" | "set" => {
                if let Some(row) = extract_row_values(obj.get("row").or_else(|| obj.get("values")), &target.columns) {
                    let norm = normalize_row_len(row, col_len);
                    let idx_opt = obj
                        .get("index")
                        .or_else(|| obj.get("rowIndex"))
                        .and_then(Value::as_u64)
                        .map(|n| n as usize);
                    if let Some(idx) = idx_opt {
                        if idx < target.rows.len() {
                            let merged = merge_preserving_details(&target.rows[idx], &norm);
                            target.rows[idx] = merged;
                            *applied_ops += 1;
                            continue;
                        }
                    }
                    // Fallback upsert by matching first column key (e.g. character/item/location name)
                    if let Some(first_key) = norm.first().map(|s| s.trim()).filter(|s| !s.is_empty()) {
                        if let Some(existing) = target
                            .rows
                            .iter_mut()
                            .find(|r| r.first().map(|s| s.trim()) == Some(first_key))
                        {
                            *existing = merge_preserving_details(existing, &norm);
                            *applied_ops += 1;
                            continue;
                        }
                    }
                    target.rows.push(norm);
                    *applied_ops += 1;
                }
            }
            _ => {}
        }
    }

    flush_pending_deletes(&mut pending_deletes, tables, applied_ops);
}

/// Extract and apply SillyTavern `st-memory-enhancement` `<tableEdit>` blocks
/// (`insertRow(tableIdx, {col: val})`, `updateRow(tableIdx, rowIdx, {col: val})`,
/// `deleteRow(tableIdx, rowIdx)`) onto `tables`. Malformed commands are safely ignored.
pub fn extract_and_apply_st_table_edit_updates(
    raw_output: &str,
    tables: &[TheaterMemoryTable],
) -> MemoryTableUpdateResult {
    let mut updated = tables.to_vec();
    let mut applied_ops = 0usize;

    static TABLE_EDIT_RE: OnceLock<Regex> = OnceLock::new();
    let re = TABLE_EDIT_RE.get_or_init(|| {
        Regex::new(r"(?is)<tableEdit(?:\s[^>]*)?>([\s\S]*?)</tableEdit>")
            .expect("valid tableEdit regex")
    });

    for caps in re.captures_iter(raw_output) {
        let body = caps.get(1).map(|m| m.as_str()).unwrap_or("");
        apply_st_table_edit_body(body, &mut updated, &mut applied_ops);
    }

    let cleaned_prose = strip_memory_table_tags(raw_output);
    MemoryTableUpdateResult {
        updated_tables: updated,
        applied_ops,
        cleaned_prose,
    }
}

fn apply_st_table_edit_body(
    raw_body: &str,
    tables: &mut [TheaterMemoryTable],
    applied_ops: &mut usize,
) {
    // Strip optional HTML comment wrapper (`<!-- ... -->`) commonly used by st-memory-enhancement.
    let body = raw_body
        .trim()
        .strip_prefix("<!--")
        .unwrap_or(raw_body.trim())
        .trim()
        .strip_suffix("-->")
        .unwrap_or_else(|| raw_body.trim())
        .trim();

    let calls = extract_table_edit_calls(body);
    let mut pending_deletes: std::collections::BTreeMap<usize, Vec<usize>> =
        std::collections::BTreeMap::new();
    for (func_name, args_raw) in calls {
        let args = split_top_level_call_args(&args_raw);
        match func_name.as_str() {
            "insertRow" => {
                let Some(table_idx) = args.first().and_then(|s| s.trim().parse::<usize>().ok())
                else {
                    continue;
                };
                let Some(obj_raw) = args.get(1) else {
                    continue;
                };
                let Some(map) = parse_table_edit_object(obj_raw) else {
                    continue;
                };
                let Some(target) = tables.get_mut(table_idx) else {
                    continue;
                };
                let col_len = target.columns.len().max(1);
                let mut new_row = vec![String::new(); col_len];
                let mut any_non_empty = false;
                for (k, v) in &map {
                    if let Some(c_idx) = resolve_table_edit_col_index(&target.columns, k) {
                        let cell = json_cell_to_string(v);
                        if !cell.is_empty() {
                            new_row[c_idx] = cell;
                            any_non_empty = true;
                        }
                    }
                }
                if any_non_empty && !target.rows.iter().any(|existing| existing == &new_row) {
                    target.rows.push(new_row);
                    *applied_ops += 1;
                }
            }
            "updateRow" => {
                let Some(table_idx) = args.first().and_then(|s| s.trim().parse::<usize>().ok())
                else {
                    continue;
                };
                let Some(row_idx) = args.get(1).and_then(|s| s.trim().parse::<usize>().ok())
                else {
                    continue;
                };
                let Some(obj_raw) = args.get(2) else {
                    continue;
                };
                let Some(map) = parse_table_edit_object(obj_raw) else {
                    continue;
                };
                let Some(target) = tables.get_mut(table_idx) else {
                    continue;
                };
                let col_len = target.columns.len().max(1);
                if row_idx >= target.rows.len() {
                    continue;
                }
                let row = &mut target.rows[row_idx];
                if row.len() < col_len {
                    row.resize(col_len, String::new());
                }
                let mut changed = false;
                for (k, v) in &map {
                    if let Some(c_idx) = resolve_table_edit_col_index(&target.columns, k) {
                        let next_val = json_cell_to_string(v);
                        if !is_preserve_placeholder(&next_val) {
                            let resolved = if is_explicit_clear_token(&next_val) {
                                String::new()
                            } else {
                                next_val
                            };
                            if row[c_idx] != resolved {
                                row[c_idx] = resolved;
                                changed = true;
                            }
                        }
                    }
                }
                if changed {
                    *applied_ops += 1;
                }
            }
            "deleteRow" => {
                let Some(table_idx) = args.first().and_then(|s| s.trim().parse::<usize>().ok())
                else {
                    continue;
                };
                let Some(row_idx) = args.get(1).and_then(|s| s.trim().parse::<usize>().ok())
                else {
                    continue;
                };
                pending_deletes.entry(table_idx).or_default().push(row_idx);
            }
            _ => {}
        }
    }

    for (table_idx, mut row_indices) in pending_deletes {
        let Some(target) = tables.get_mut(table_idx) else {
            continue;
        };
        row_indices.sort_unstable();
        row_indices.dedup();
        for row_idx in row_indices.into_iter().rev() {
            if row_idx < target.rows.len() {
                target.rows.remove(row_idx);
                *applied_ops += 1;
            }
        }
    }
}

fn resolve_table_edit_col_index(columns: &[String], key: &str) -> Option<usize> {
    let trimmed = key.trim();
    if let Ok(idx) = trimmed.parse::<usize>() {
        return (idx < columns.len()).then_some(idx);
    }
    find_column_index(columns, trimmed)
}

fn extract_table_edit_calls(body: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let bytes = body.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;

    while i < len {
        let mut matched_name: Option<&str> = None;
        for name in ["insertRow", "updateRow", "deleteRow"] {
            if body[i..].starts_with(name) {
                let prev_ok = i == 0
                    || !bytes[i - 1].is_ascii_alphanumeric() && bytes[i - 1] != b'_';
                if prev_ok {
                    matched_name = Some(name);
                    break;
                }
            }
        }
        let Some(func) = matched_name else {
            let ch = body[i..].chars().next().unwrap_or('\0');
            i += ch.len_utf8().max(1);
            continue;
        };
        let mut cur = i + func.len();
        while cur < len && bytes[cur].is_ascii_whitespace() {
            cur += 1;
        }
        if cur >= len || bytes[cur] != b'(' {
            i += func.len();
            continue;
        }
        let args_start = cur + 1;
        cur = args_start;
        let mut depth = 1i32;
        let mut quote: Option<u8> = None;
        while cur < len && depth > 0 {
            let b = bytes[cur];
            if let Some(q) = quote {
                if b == b'\\' {
                    cur += 2;
                    continue;
                }
                if b == q {
                    quote = None;
                }
                cur += 1;
                continue;
            }
            match b {
                b'"' | b'\'' => quote = Some(b),
                b'(' => depth += 1,
                b')' => depth -= 1,
                _ => {}
            }
            cur += 1;
        }
        if depth == 0 {
            let args_end = cur - 1;
            out.push((func.to_string(), body[args_start..args_end].to_string()));
            i = cur;
        } else {
            break;
        }
    }
    out
}

fn split_top_level_call_args(raw: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut cur = String::new();
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    let mut escaped = false;

    for ch in raw.chars() {
        if escaped {
            cur.push(ch);
            escaped = false;
            continue;
        }
        if let Some(q) = quote {
            cur.push(ch);
            if ch == '\\' {
                escaped = true;
            } else if ch == q {
                quote = None;
            }
            continue;
        }
        match ch {
            '\'' | '"' => {
                quote = Some(ch);
                cur.push(ch);
            }
            '(' | '[' | '{' => {
                depth += 1;
                cur.push(ch);
            }
            ')' | ']' | '}' => {
                depth -= 1;
                cur.push(ch);
            }
            ',' if depth == 0 => {
                args.push(cur.trim().to_string());
                cur.clear();
            }
            _ => cur.push(ch),
        }
    }
    let tail = cur.trim();
    if !tail.is_empty() {
        args.push(tail.to_string());
    }
    args
}

fn parse_table_edit_object(raw: &str) -> Option<serde_json::Map<String, Value>> {
    let trimmed = raw.trim();
    if !trimmed.starts_with('{') || !trimmed.ends_with('}') {
        return None;
    }
    if let Ok(Value::Object(map)) = serde_json::from_str::<Value>(trimmed) {
        return Some(map);
    }
    // YAML fallback handles JS object literals with unquoted numeric/ident keys or single quotes.
    let val = serde_yaml::from_str::<Value>(trimmed).ok()?;
    val.as_object().cloned()
}

/// Strip complete or incomplete trailing `<MemoryTableUpdate>` and `<tableEdit>` blocks from prose / stream preview.
pub fn strip_memory_table_tags(text: &str) -> String {
    static COMPLETE_RE: OnceLock<Regex> = OnceLock::new();
    static UNCLOSED_RE: OnceLock<Regex> = OnceLock::new();
    static TABLE_EDIT_COMPLETE_RE: OnceLock<Regex> = OnceLock::new();
    static TABLE_EDIT_UNCLOSED_RE: OnceLock<Regex> = OnceLock::new();
    static MULTI_NL_RE: OnceLock<Regex> = OnceLock::new();

    let complete = COMPLETE_RE.get_or_init(|| {
        Regex::new(r"(?is)<MemoryTableUpdate(?:\s[^>]*)?>[\s\S]*?</MemoryTableUpdate>")
            .expect("valid complete memory table regex")
    });
    let unclosed = UNCLOSED_RE.get_or_init(|| {
        Regex::new(r"(?is)<MemoryTableUpdate(?:\s[^>]*)?>[\s\S]*$")
            .expect("valid unclosed memory table regex")
    });
    let te_complete = TABLE_EDIT_COMPLETE_RE.get_or_init(|| {
        Regex::new(r"(?is)<tableEdit(?:\s[^>]*)?>[\s\S]*?</tableEdit>")
            .expect("valid complete tableEdit regex")
    });
    let te_unclosed = TABLE_EDIT_UNCLOSED_RE.get_or_init(|| {
        Regex::new(r"(?is)<tableEdit(?:\s[^>]*)?>[\s\S]*$")
            .expect("valid unclosed tableEdit regex")
    });
    let nl = MULTI_NL_RE.get_or_init(|| Regex::new(r"\n{3,}").expect("valid nl regex"));

    let mut out = complete.replace_all(text, "").into_owned();
    if out.to_ascii_lowercase().contains("<memorytableupdate") {
        out = unclosed.replace_all(&out, "").into_owned();
    }
    if out.to_ascii_lowercase().contains("<tableedit") {
        out = te_complete.replace_all(&out, "").into_owned();
        if out.to_ascii_lowercase().contains("<tableedit") {
            out = te_unclosed.replace_all(&out, "").into_owned();
        }
    }
    nl.replace_all(&out, "\n\n").trim().to_string()
}

/// Build an LLM prompt asking the summary/primary model to distill recent chapter prose
/// into incremental `<MemoryTableUpdate>` JSON operations for backfill / refresh.
pub fn build_memory_table_backfill_messages(
    tables: &[TheaterMemoryTable],
    chapter_excerpts: &[String],
    char_name: &str,
    user_name: &str,
) -> Vec<Value> {
    build_memory_table_backfill_messages_with_mvu(
        tables,
        chapter_excerpts,
        char_name,
        user_name,
        None,
    )
}

/// MVU-aware variant of `build_memory_table_backfill_messages`.
///
/// When `mvu_stat_data` contains active MVU variables, injects a bounded read-only MVU summary
/// alongside the non-duplication rule so sidecar extraction complements MVU `stat_data` instead
/// of duplicating raw numeric stats, attributes, or inventory counters.
/// For non-MVU cards (`None` or empty `stat_data`), output is identical to
/// `build_memory_table_backfill_messages`.
pub fn build_memory_table_backfill_messages_with_mvu(
    tables: &[TheaterMemoryTable],
    chapter_excerpts: &[String],
    char_name: &str,
    user_name: &str,
    mvu_stat_data: Option<&Value>,
) -> Vec<Value> {
    build_memory_table_backfill_messages_with_context(
        tables,
        chapter_excerpts,
        char_name,
        user_name,
        mvu_stat_data,
        None,
    )
}

/// Full-context variant of `build_memory_table_backfill_messages` that accepts both read-only
/// MVU `stat_data` and active-branch Chronicles (`chronicles_context`) so long sessions or
/// newly-enabled memory tables recover all unresolved historical debts, amounts, deadlines,
/// secrets, and commitments from earlier archived chapters.
pub fn build_memory_table_backfill_messages_with_context(
    tables: &[TheaterMemoryTable],
    chapter_excerpts: &[String],
    char_name: &str,
    user_name: &str,
    mvu_stat_data: Option<&Value>,
    chronicles_context: Option<&str>,
) -> Vec<Value> {
    let current_md = format_memory_tables_for_prompt(tables, true);
    let schema_list: Vec<String> = tables
        .iter()
        .map(|t| format!("- 「{}」（列：{}）", t.name, t.columns.join(" / ")))
        .collect();
    let mvu_summary = mvu_stat_data
        .map(format_mvu_readonly_context_for_ledger)
        .filter(|s| !s.is_empty());
    let chronicles_trimmed = chronicles_context.map(str::trim).filter(|s| !s.is_empty());

    let mut system = format!(
        "你是一位极其注重客观事实准确性的长篇互动小说世界账簿书记官。请通读近期剧情正文（及编年史前情，若有），对当前结构化记忆表册输出高精度增量更新。\n\
         主角/搭档：{char_name}；玩家角色：{user_name}。\n\
         请只输出一个合法的 JSON 数组（不要输出多余解释或 Markdown 包裹），数组中每项支持：\n\
         - 局部修改已有行（最推荐，保留未改动列事实）：{{\"op\":\"patch\",\"table\":\"表名\",\"index\":行号,\"patch\":{{\"列名\":\"最新值\"}}}}\n\
         - 整行更新/按首列去重更新：{{\"op\":\"update\",\"table\":\"表名\",\"index\":行号,\"row\":[列值...]}}\n\
         - 新增记录：{{\"op\":\"add\",\"table\":\"表名\",\"row\":[列值...]}}\n\
         - 删除过期/已彻底失效记录：{{\"op\":\"delete\",\"table\":\"表名\",\"index\":行号}}\n\
         可用分表与列定义：\n{}\n\
         客观事实铁律（禁止文学修辞与感官回声）：\n\
         0. **去修辞原则**：只记录中立、客观、可核验的实体状态事实（时间、地点、穿戴物品、伤势状态、位置拓扑、具体行动、数值与约定）。**严禁**照搬或改写正文中的感官形容词、比喻、通感、诗意意象或抒情修饰（例如气味/光影/触感修辞句），以防在 `@D1` 注入后诱发正文反复复读同一套感官描写；\n\
         1. 「时空与场景」始终保持 1 行最新状态（index=0）：客观写明时刻、具体房间/子空间、客观环境与天气条件（如“夜间降雨、室内开灯”）、在场人物与站位、当前紧迫目标；\n\
         2. 「地图与区域」按地点去重记录：写清所属区域与方位、连通路径/相邻出入口（如“北门→走廊；窗外→阳台”）、关键家具/设施/锁具，以及探索状态与隐藏线索；\n\
         3. 「人物与实时状态」按角色去重：客观保真当前衣装/配饰/发式/伤势与体态状态（换装、脱衣、沾污或受伤必须立刻更新；未提及变化则保留原事实切勿删空），并记录情绪状态词、精确所在位置、对玩家态度/数值、信息差（已知/未知秘密）和未兑现承诺；**更新「掌握情报与未兑现承诺」列时，凡既有未清债务、转账、未兑现承诺与未揭穿秘密必须合并保留，严禁用本轮新事件直接覆盖抹掉旧账**；\n\
         4. 「背包与物品」追踪每一件关键道具/衣物/信物/消耗品：写清当前持有者或具体存放处（如“玩家外套内袋”“主卧床头柜”）、数量与客观外观特征、状态（完好/装备中/破损/已消耗）、来源与用途；物品转移或消耗时用 patch 更新而非静默丢失；\n\
         5. 「任务与约定」与「重要事件与伏笔」务必保留具体人名、数字/金额（如借款、转账、保证金、积分）、关键证词、限时截止条件与未解伏笔，拒绝空泛概括；**凡尚未在正文中明确结清或了结的债务、转账、约定与暗线，严禁删除或因超过几幕而遗漏**；反之，**凡已在最新正文中明确完成、履约、交割、取消或被玩家明确叫停的事项，必须立刻用 `delete` 移除或将进度改写为「已完结/已取消」，严禁让过期旧待办与最新剧情打架**；严禁编造正文未出现的事实；\n\
         6. 优先用 `patch` 仅改发生变化的列；若所有分表均已准确无需变动，输出 `[]`。",
        schema_list.join("\n")
    );

    if let Some(_) = chronicles_trimmed {
        system.push_str(
            "\n7. **编年史历史回填要求**：下方提供了本分支的「编年史前情」，请务必逐条核对其中**尚未完结**的借款/转账金额、截止期限、隐秘身份/信息差、关键承诺与暗线伏笔，若当前「任务与约定」「重要事件与伏笔」或「人物与实时状态（掌握情报与未兑现承诺）」尚未录入，必须通过 `add` / `patch` 完整补全。",
        );
    }
    if mvu_summary.is_some() {
        let next_idx = if chronicles_trimmed.is_some() { 8 } else { 7 };
        system.push_str(&format!(
            "\n{next_idx}. {}",
            build_mvu_ledger_non_duplication_instruction()
        ));
    }

    let mut user_sections = vec![format!("# 当前记忆表册\n{current_md}")];
    if let Some(summary) = mvu_summary {
        user_sections.push(format!(
            "# 当前 MVU 状态变量只读摘要（stat_data，仅供对齐与防重，切勿重复抄录原始数值/属性/背包计数）\n{summary}"
        ));
    }
    if let Some(chronicles) = chronicles_trimmed {
        user_sections.push(format!(
            "# 本分支编年史前情（跨幕历史硬事实与未决账本来源，请核对未完结债务/约定/秘密并补齐至记忆表册）\n{chronicles}"
        ));
    }
    user_sections.push(format!(
        "# 近期剧情记录\n{}\n\n请输出增量更新 JSON 数组：",
        chapter_excerpts.join("\n\n---\n\n")
    ));

    vec![
        json!({ "role": "system", "content": system }),
        json!({ "role": "user", "content": user_sections.join("\n\n") }),
    ]
}

pub(crate) fn find_table_index(tables: &[TheaterMemoryTable], key: &str) -> Option<usize> {
    if let Some(pos) = tables
        .iter()
        .position(|t| t.id.eq_ignore_ascii_case(key) || t.name == key)
    {
        return Some(pos);
    }
    let lower = key.to_ascii_lowercase();
    if let Some(pos) = tables.iter().position(|t| {
        t.name.to_ascii_lowercase().contains(&lower) || lower.contains(&t.name.to_ascii_lowercase())
    }) {
        return Some(pos);
    }
    // Legacy 4-sheet & semantic alias fallback so old prompts/LLM habits map cleanly to 6-sheet IDs
    let alias_id = if lower.contains("人物") || lower.contains("角色") {
        Some("tbl_characters")
    } else if lower.contains("物品") || lower.contains("背包") || lower.contains("道具") {
        Some("tbl_items")
    } else if lower.contains("地图") || lower.contains("区域") || lower.contains("地点") {
        Some("tbl_map")
    } else if lower.contains("任务") || lower.contains("约定") || lower.contains("委托") {
        Some("tbl_quests")
    } else if lower.contains("事件") || lower.contains("伏笔") {
        Some("tbl_events")
    } else if lower.contains("场景") || lower.contains("时空") {
        Some("tbl_scene")
    } else {
        None
    };
    alias_id.and_then(|id| tables.iter().position(|t| t.id == id))
}

pub(crate) fn find_column_index(columns: &[String], key: &str) -> Option<usize> {
    let trimmed = key.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(idx) = columns.iter().position(|c| c == trimmed) {
        return Some(idx);
    }
    let lower = trimmed.to_ascii_lowercase();
    columns
        .iter()
        .position(|c| c.to_ascii_lowercase().contains(&lower) || lower.contains(&c.to_ascii_lowercase()))
}

pub(crate) fn is_preserve_placeholder(val: &str) -> bool {
    let t = val.trim();
    t.is_empty()
        || matches!(
            t,
            "—" | "-" | "不变" | "无变化" | "同前" | "保持不变" | "未变化" | "unchanged"
        )
}

pub(crate) fn is_explicit_clear_token(val: &str) -> bool {
    matches!(val.trim(), "清空" | "[清空]" | "<clear>")
}

fn merge_preserving_details(existing: &[String], incoming: &[String]) -> Vec<String> {
    let len = incoming.len().max(existing.len());
    let mut out = Vec::with_capacity(len);
    for i in 0..len {
        let inc = incoming.get(i).map(String::as_str).unwrap_or("");
        let prev = existing.get(i).cloned().unwrap_or_default();
        if is_preserve_placeholder(inc) {
            out.push(prev);
        } else if is_explicit_clear_token(inc) {
            out.push(String::new());
        } else {
            out.push(inc.to_string());
        }
    }
    out
}

pub(crate) fn extract_row_values(val: Option<&Value>, columns: &[String]) -> Option<Vec<String>> {
    match val? {
        Value::Array(arr) => Some(arr.iter().map(json_cell_to_string).collect()),
        Value::Object(map) => Some(
            columns
                .iter()
                .map(|col| map.get(col).map(json_cell_to_string).unwrap_or_default())
                .collect(),
        ),
        _ => None,
    }
}

pub(crate) fn json_cell_to_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.trim().to_string(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => if *b { "是" } else { "否" }.to_string(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

pub(crate) fn normalize_row_len(mut row: Vec<String>, len: usize) -> Vec<String> {
    if row.len() < len {
        row.resize(len, String::new());
    } else if row.len() > len {
        row.truncate(len);
    }
    row
}

fn escape_md_cell(raw: &str) -> String {
    let cleaned = raw.trim().replace('|', "｜").replace('\n', " ");
    if cleaned.is_empty() {
        "—".to_string()
    } else {
        cleaned
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_and_mutates_memory_tables_cleanly_and_strips_tags() {
        let mut tables = default_theater_memory_tables();
        assert_eq!(tables.len(), 6);
        let raw = r#"夜风穿过钟楼回廊，艾莉将青铜钥匙交到你手中。
<MemoryTableUpdate>
[
  {"op":"update","table":"时空与场景","index":0,"row":["深夜","西塔回廊","微雨、石阶湿滑","艾莉与旅人并立","开启藏书室暗门"]},
  {"op":"add","table":"地图与区域","row":["西塔回廊","钟楼二层西侧","南→楼梯间；北→藏书室暗门","雕花石窗、铜锁暗门","已探索，待开暗门"]},
  {"op":"add","table":"人物与实时状态","row":["艾莉","深蓝旅人斗篷、银质星尘胸针","警觉略疲，西塔回廊","信任","知晓暗门机关，约定同行"]},
  {"op":"add","table":"背包与物品","row":["青铜钥匙","旅人外套内袋","1枚·刻有星纹","完好","艾莉交付，可开藏书室暗门"]}
]
</MemoryTableUpdate>"#;

        let res = extract_and_apply_memory_table_updates(raw, &tables);
        assert_eq!(res.applied_ops, 4);
        assert_eq!(res.cleaned_prose, "夜风穿过钟楼回廊，艾莉将青铜钥匙交到你手中。");
        tables = res.updated_tables;
        assert_eq!(tables[0].rows[0][1], "西塔回廊");
        assert_eq!(tables[1].rows[0][0], "西塔回廊");
        assert_eq!(tables[2].rows[0][0], "艾莉");
        assert_eq!(tables[3].rows[0][0], "青铜钥匙");

        // Second turn uses `patch` on character (preserving outfit detail!) & updates item status
        let raw2 = r#"暗门应声开启，青铜钥匙断在锁芯中。
<MemoryTableUpdate>
[
  {"op":"patch","table":"人物与实时状态","index":0,"patch":{"对玩家态度/数值":"高度信任","身心状态与位置":"振奋，踏入暗室"}},
  {"op":"update","table":"背包与物品","index":0,"row":["青铜钥匙","暗门锁芯","","断裂损坏",""]}
]
</MemoryTableUpdate>"#;
        let res2 = extract_and_apply_memory_table_updates(raw2, &tables);
        assert_eq!(res2.applied_ops, 2);
        let char_sheet = res2.updated_tables.iter().find(|t| t.id == "tbl_characters").unwrap();
        assert_eq!(char_sheet.rows.len(), 1);
        assert_eq!(char_sheet.rows[0][1], "深蓝旅人斗篷、银质星尘胸针");
        assert_eq!(char_sheet.rows[0][3], "高度信任");

        let item_sheet = res2.updated_tables.iter().find(|t| t.id == "tbl_items").unwrap();
        assert_eq!(item_sheet.rows[0][1], "暗门锁芯");
        assert_eq!(item_sheet.rows[0][2], "1枚·刻有星纹");
        assert_eq!(item_sheet.rows[0][3], "断裂损坏");
        assert_eq!(item_sheet.rows[0][4], "艾莉交付，可开藏书室暗门");

        let md = format_memory_tables_for_prompt(&res2.updated_tables, false);
        assert!(md.contains("## 时空与场景"));
        assert!(md.contains("## 地图与区域"));
        assert!(md.contains("高度信任"));
        assert!(!md.contains("## 任务与约定"));
    }

    #[test]
    fn upgrades_legacy_four_sheet_tables_without_losing_rows() {
        let legacy = vec![
            TheaterMemoryTable {
                id: "tbl_scene".into(),
                name: "时空与场景".into(),
                columns: vec!["时间".into(), "地点".into(), "氛围/天气".into(), "当前目标".into()],
                rows: vec![vec!["黄昏".into(), "旧书店".into(), "尘香".into(), "寻书".into()]],
                note: String::new(),
            },
            TheaterMemoryTable {
                id: "tbl_items".into(),
                name: "物品与约定".into(),
                columns: vec!["名称".into(), "归属".into(), "状态与用途".into()],
                rows: vec![vec!["怀表".into(), "玩家".into(), "刻着旧历年份".into()]],
                note: String::new(),
            },
        ];
        let upgraded = upgrade_memory_tables_to_six_sheet_template(&legacy);
        assert_eq!(upgraded.len(), 6);
        assert_eq!(upgraded[0].columns.len(), 5);
        assert_eq!(upgraded[0].rows[0][1], "旧书店");
        assert_eq!(upgraded[0].rows[0][4], "寻书");
        assert_eq!(upgraded[1].id, "tbl_map");
        let items = upgraded.iter().find(|t| t.id == "tbl_items").unwrap();
        assert_eq!(items.columns.len(), 5);
        assert_eq!(items.rows[0][0], "怀表");
        assert_eq!(items.rows[0][1], "玩家");
        assert_eq!(items.rows[0][4], "刻着旧历年份");
    }

    #[test]
    fn memory_table_backfill_with_chronicles_includes_history_and_anti_overwrite_rules() {
        let tables = default_theater_memory_tables();
        let msgs = build_memory_table_backfill_messages_with_context(
            &tables,
            &["【龙傲天】去办公室赴会".into()],
            "女神堕落系统",
            "龙傲天",
            None,
            Some("## 【卷宗小结 · 第 60–69 幕】\n龙傲天以亲情卡转给顾清影三十万，顾清影次日需凑二十八万保证金。"),
        );
        let sys = msgs[0]["content"].as_str().unwrap_or("");
        let user = msgs[1]["content"].as_str().unwrap_or("");
        assert!(sys.contains("编年史历史回填要求"));
        assert!(sys.contains("严禁用本轮新事件直接覆盖抹掉旧账"));
        assert!(sys.contains("借款、转账、保证金"));
        assert!(user.contains("# 本分支编年史前情"));
        assert!(user.contains("三十万"));
    }

    #[test]
    fn strips_incomplete_streaming_memory_table_tag() {
        let partial = "她停下脚步望向远方。\n<MemoryTableUpdate>\n[{\"op\":\"add\"";
        assert_eq!(strip_memory_table_tags(partial), "她停下脚步望向远方。");
    }

    #[test]
    fn memory_table_prompts_forbid_sensory_adjectives_and_rhetorical_imagery() {
        let tables = default_theater_memory_tables();
        let proto = build_memory_table_update_protocol(&tables);
        assert!(proto.contains("严禁照搬正文中的感官形容词"));
        assert!(proto.contains("比喻"));

        let msgs = build_memory_table_backfill_messages(&tables, &["【角色】测试正文".into()], "伊蕾娜", "旅人");
        let sys = msgs[0]["content"].as_str().unwrap_or("");
        assert!(sys.contains("去修辞原则"));
        assert!(sys.contains("感官形容词"));
        assert!(sys.contains("比喻"));
    }

    #[test]
    fn format_mvu_readonly_context_strips_meta_handles_empty_and_respects_bound() {
        // Empty, null, non-object, and $meta-only objects all yield empty string
        assert_eq!(format_mvu_readonly_context_for_ledger(&Value::Null), "");
        assert_eq!(format_mvu_readonly_context_for_ledger(&json!({})), "");
        assert_eq!(format_mvu_readonly_context_for_ledger(&json!([1, 2, 3])), "");
        assert_eq!(
            format_mvu_readonly_context_for_ledger(&json!({
                "$meta": { "extensible": true, "strictTemplate": false },
                "$schema": "mvu-v1",
                "__internal": { "version": 2 },
                "_hidden": "secret"
            })),
            ""
        );

        // Normal MVU tree strips nested $meta/_ keys and unwraps MVU [val, "doc"] tuples
        let stat = json!({
            "$meta": { "extensible": true },
            "角色属性": {
                "$meta": { "comment": "internal" },
                "_debug": 999,
                "好感度": [72, "0-100范围"],
                "体力": 85,
                "当前心情": "略显警惕"
            },
            "背包": {
                "金币": 340,
                "随身物": ["魔杖", "旅途笔记"]
            }
        });
        let summary = format_mvu_readonly_context_for_ledger(&stat);
        assert!(summary.contains("角色属性"));
        assert!(summary.contains("好感度=72"));
        assert!(!summary.contains("0-100范围"));
        assert!(summary.contains("体力=85"));
        assert!(summary.contains("金币=340"));
        assert!(summary.contains("[魔杖, 旅途笔记]"));
        assert!(!summary.contains("$meta"));
        assert!(!summary.contains("_debug"));
        assert!(summary.chars().count() <= MAX_MVU_LEDGER_CONTEXT_CHARS);

        // Oversized stat_data is strictly bounded within MAX_MVU_LEDGER_CONTEXT_CHARS (1500)
        let mut huge = serde_json::Map::new();
        for i in 0..80 {
            huge.insert(
                format!("分区_{i:02}"),
                json!({
                    "$meta": { "drop": true },
                    "数值": i * 10,
                    "状态": format!("这是一段较长的状态描述文本用于触发截断上限校验_{i:02}")
                }),
            );
        }
        let bounded = format_mvu_readonly_context_for_ledger(&Value::Object(huge));
        assert!(!bounded.is_empty());
        assert!(bounded.chars().count() <= MAX_MVU_LEDGER_CONTEXT_CHARS);
        assert!(bounded.ends_with("…(已截断)"));
        assert!(!bounded.contains("$meta"));
    }

    #[test]
    fn mvu_aware_protocol_and_backfill_include_non_duplication_and_preserve_non_mvu_compat() {
        let tables = default_theater_memory_tables();
        let base_proto = build_memory_table_update_protocol(&tables);

        // Non-MVU call matches base protocol identically
        assert_eq!(
            build_memory_table_update_protocol_with_mvu(&tables, false, None),
            base_proto
        );
        assert_eq!(
            build_memory_table_update_protocol_with_mvu(&tables, false, Some("   ")),
            base_proto
        );

        // MVU active without context still appends non-duplication instruction
        let active_proto = build_memory_table_update_protocol_with_mvu(&tables, true, None);
        assert!(active_proto.starts_with(&base_proto));
        assert!(active_proto.contains("MVU"));
        assert!(active_proto.contains("tbl_characters"));
        assert!(active_proto.contains("tbl_items"));
        assert!(active_proto.contains("切勿"));
        assert!(active_proto.contains("地图拓扑"));
        assert!(active_proto.contains("任务推进"));

        // MVU active with read-only context embeds summary cleanly
        let stat = json!({
            "$meta": { "extensible": true },
            "伊蕾娜": { "好感度": [65, "关系值"], "魔力": 120 }
        });
        let mvu_ctx = format_mvu_readonly_context_for_ledger(&stat);
        let proto_with_ctx =
            build_memory_table_update_protocol_with_mvu(&tables, true, Some(&mvu_ctx));
        assert!(proto_with_ctx.contains("好感度=65"));
        assert!(proto_with_ctx.contains("魔力=120"));

        // Backfill messages: non-MVU / empty stat_data stays byte-identical
        let legacy_msgs = build_memory_table_backfill_messages(
            &tables,
            &["【伊蕾娜】走进书房。".into()],
            "伊蕾娜",
            "旅人",
        );
        let empty_mvu_msgs = build_memory_table_backfill_messages_with_mvu(
            &tables,
            &["【伊蕾娜】走进书房。".into()],
            "伊蕾娜",
            "旅人",
            Some(&json!({ "$meta": { "extensible": true } })),
        );
        assert_eq!(legacy_msgs, empty_mvu_msgs);

        // Backfill messages with real MVU stat_data inject non-duplication rule + read-only summary
        let mvu_msgs = build_memory_table_backfill_messages_with_mvu(
            &tables,
            &["【伊蕾娜】走进书房。".into()],
            "伊蕾娜",
            "旅人",
            Some(&stat),
        );
        let sys = mvu_msgs[0]["content"].as_str().unwrap_or("");
        let usr = mvu_msgs[1]["content"].as_str().unwrap_or("");
        assert!(sys.contains("MVU"));
        assert!(sys.contains("tbl_characters"));
        assert!(sys.contains("tbl_items"));
        assert!(usr.contains("当前 MVU 状态变量只读摘要"));
        assert!(usr.contains("好感度=65"));
        assert!(!usr.contains("$meta"));
    }

    #[test]
    fn parses_st_memory_enhancement_table_edit_blocks_safely() {
        let tables = default_theater_memory_tables();
        let raw = r#"窗外的雨渐渐停了，她收起油纸伞。
<tableEdit>
<!--
insertRow(2, {"0": "艾莉", "1": "黑色旅袍", "2": "位于书房", "3": "信赖", "4": "持有地图"})
updateRow(2, 0, {"2": "位于露台", "心情": "忽略未知列"})
insertRow(3, {"物品名称": "银质怀表", "持有者/存放处": "艾莉", "数量与外观细节": "1枚"})
insertRow(3, {"物品名称": "旧车票", "持有者/存放处": "旅人"})
deleteRow(3, 1)
insertRow(99, {"0": "越界表应安全忽略"})
updateRow(2, 99, {"0": "越界行应安全忽略"})
insertRow(2, {broken_json_not_valid
-->
</tableEdit>"#;

        let res = extract_and_apply_st_table_edit_updates(raw, &tables);
        assert_eq!(res.applied_ops, 5);
        assert_eq!(res.cleaned_prose, "窗外的雨渐渐停了，她收起油纸伞。");
        assert_eq!(res.updated_tables[2].rows.len(), 1);
        assert_eq!(res.updated_tables[2].rows[0][0], "艾莉");
        assert_eq!(res.updated_tables[2].rows[0][2], "位于露台");
        assert_eq!(res.updated_tables[3].rows.len(), 1);
        assert_eq!(res.updated_tables[3].rows[0][0], "银质怀表");

        // Unclosed streaming <tableEdit> is also stripped cleanly.
        assert_eq!(
            strip_memory_table_tags("正文片段\n<tableEdit>\n<!-- insertRow(0,"),
            "正文片段"
        );
    }

    #[test]
    fn batched_ascending_deletes_and_interleaved_patches_preserve_row_targets() {
        let mut tables = default_theater_memory_tables();
        let items_idx = tables.iter().position(|t| t.id == "tbl_items").unwrap();
        tables[items_idx].rows = vec![
            vec!["A_旧钥匙".into(), "背包".into(), "1".into(), "完好".into(), "旧".into()],
            vec!["B_银怀表".into(), "口袋".into(), "1".into(), "完好".into(), "重要".into()],
            vec!["C_干粮".into(), "背包".into(), "2".into(), "完好".into(), "补给".into()],
            vec!["D_地图".into(), "行囊".into(), "1".into(), "完好".into(), "关键".into()],
        ];

        // Ascending deletes (0, 2) + duplicate delete (0) + interleaved patch targeting original row 1 (B_银怀表)
        let json_raw = r#"<MemoryTableUpdate>
[
  {"op":"delete","table":"tbl_items","index":0},
  {"op":"patch","table":"tbl_items","index":1,"patch":{"状态":"略微划伤"}},
  {"op":"delete","table":"tbl_items","index":2},
  {"op":"delete","table":"tbl_items","index":0}
]
</MemoryTableUpdate>"#;
        let res = extract_and_apply_memory_table_updates(json_raw, &tables);
        assert_eq!(res.applied_ops, 3, "1 patch + 2 unique deletes");
        let after = &res.updated_tables[items_idx].rows;
        assert_eq!(after.len(), 2);
        assert_eq!(after[0][0], "B_银怀表");
        assert_eq!(after[0][3], "略微划伤");
        assert_eq!(after[1][0], "D_地图");

        // Same invariant for `<tableEdit>` ascending `deleteRow` + interleaved `updateRow`
        let st_raw = format!(
            "<tableEdit>\n<!--\ndeleteRow({items_idx}, 0)\nupdateRow({items_idx}, 1, {{\"3\": \"裂纹\"}})\ndeleteRow({items_idx}, 2)\ndeleteRow({items_idx}, 0)\n-->\n</tableEdit>"
        );
        let st_res = extract_and_apply_st_table_edit_updates(&st_raw, &tables);
        assert_eq!(st_res.applied_ops, 3);
        let st_after = &st_res.updated_tables[items_idx].rows;
        assert_eq!(st_after.len(), 2);
        assert_eq!(st_after[0][0], "B_银怀表");
        assert_eq!(st_after[0][3], "裂纹");
        assert_eq!(st_after[1][0], "D_地图");
    }

    #[test]
    fn compact_spatial_event_tables_and_four_mind_psychology_strip_prevent_channel_conflict() {
        let compact = compact_spatial_event_memory_tables();
        let ids: Vec<&str> = compact.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, vec!["tbl_map", "tbl_events"]);

        let mut full = default_theater_memory_tables();
        let char_idx = full.iter().position(|t| t.id == "tbl_characters").unwrap();
        full[char_idx].rows.push(vec![
            "结月缘".into(),
            "淡紫针织短裙、铂金婚戒".into(),
            "位于书房、轻度紧张".into(),
            "极度依恋但内心自责".into(),
            "已知丈夫幻想".into(),
        ]);

        // With Four-Mind active in Omniscient mode (`enforce_perspective=false`,
        // `strip_psychology_columns=true`), attitude column is stripped while physical outfit &
        // location stay intact.
        let scope = MemoryTablePerspectiveScope {
            enforce_perspective: false,
            strip_psychology_columns: true,
            ..Default::default()
        };
        let rendered = format_memory_tables_for_prompt_scoped(&full, false, Some(&scope));
        assert!(rendered.contains("淡紫针织短裙"));
        assert!(rendered.contains("位于书房"));
        assert!(
            !rendered.contains("对玩家态度/数值") && !rendered.contains("极度依恋但内心自责"),
            "subjective attitude column must be stripped when Four-Mind is active: {rendered}"
        );
    }
}
