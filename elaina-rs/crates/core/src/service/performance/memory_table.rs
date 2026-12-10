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

/// Curated default 4-sheet Grimoire Memory Ledger suitable for any narrative RP card.
pub fn default_theater_memory_tables() -> Vec<TheaterMemoryTable> {
    vec![
        TheaterMemoryTable {
            id: "tbl_scene".into(),
            name: "时空与场景".into(),
            columns: vec![
                "时间".into(),
                "地点".into(),
                "氛围/天气".into(),
                "当前目标".into(),
            ],
            rows: Vec::new(),
            note: "记录当前所处时间、地点与场景局势（通常保持 1 行最新状态）".into(),
        },
        TheaterMemoryTable {
            id: "tbl_characters".into(),
            name: "人物与关系".into(),
            columns: vec![
                "角色".into(),
                "身份/特征".into(),
                "对玩家态度".into(),
                "近期动向".into(),
            ],
            rows: Vec::new(),
            note: "记录已出场重要人物的关系变化、情绪立场与关键承诺".into(),
        },
        TheaterMemoryTable {
            id: "tbl_events".into(),
            name: "重要事件".into(),
            columns: vec!["阶段".into(), "事件摘要".into(), "伏笔/后果".into()],
            rows: Vec::new(),
            note: "按时间顺序记录已发生的关键剧情节点，避免长对话失忆".into(),
        },
        TheaterMemoryTable {
            id: "tbl_items".into(),
            name: "物品与约定".into(),
            columns: vec!["名称".into(), "归属".into(), "状态与用途".into()],
            rows: Vec::new(),
            note: "记录关键道具、信物、契约或未兑现的约定".into(),
        },
    ]
}

/// Render all non-empty (or header-only when auto-extract is active) memory sheets into a
/// compact, token-efficient Markdown ledger for LLM prompt injection.
pub fn format_memory_tables_for_prompt(
    tables: &[TheaterMemoryTable],
    include_empty_schemas: bool,
) -> String {
    let mut sections = Vec::new();
    for table in tables {
        if table.columns.is_empty() {
            continue;
        }
        if table.rows.is_empty() && !include_empty_schemas {
            continue;
        }
        let mut lines = Vec::new();
        lines.push(format!("## {}（id: {}）", table.name, table.id));
        if !table.note.trim().is_empty() {
            lines.push(format!("说明：{}", table.note.trim()));
        }
        let mut header_cells = vec!["#".to_string()];
        header_cells.extend(table.columns.iter().map(|c| escape_md_cell(c)));
        lines.push(format!("| {} |", header_cells.join(" | ")));
        let sep: Vec<&str> = std::iter::repeat("---").take(header_cells.len()).collect();
        lines.push(format!("| {} |", sep.join(" | ")));
        if table.rows.is_empty() {
            let empty_cells: Vec<&str> = std::iter::repeat("—").take(table.columns.len()).collect();
            lines.push(format!("| - | {} |", empty_cells.join(" | ")));
        } else {
            for (row_idx, row) in table.rows.iter().enumerate() {
                let mut cells = vec![row_idx.to_string()];
                for col_idx in 0..table.columns.len() {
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
         如果本轮剧情发生了新的时间地点变更、人物关系变动、重要事件或关键物品/约定变化，请在正文末尾追加一个隐藏的 `<MemoryTableUpdate>` JSON 数组块（仅输出发生变化的增量操作；无变化则省略该块）：\n\
         可用分表：\n{}\n\
         格式示例：\n\
         <MemoryTableUpdate>\n\
         [\n\
           {{\"op\":\"update\",\"table\":\"时空与场景\",\"index\":0,\"row\":[\"黄昏\",\"钟楼图书馆\",\"微雨\",\"寻找古籍\"]}},\n\
           {{\"op\":\"add\",\"table\":\"重要事件\",\"row\":[\"初遇\",\"与旅人在回廊立下探索约定\",\"待验证的密室钥匙\"]}}\n\
         ]\n\
         </MemoryTableUpdate>\n\
         支持 op：`add`（新增行）、`update`（按行号 index 修改，若表为空则自动新增）、`delete`（按 index 删除）。不要在正文中提及该标签。",
        schema_hints.join("\n")
    )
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
        let Some(target) = find_table_mut(tables, table_key) else {
            continue;
        };
        let col_len = target.columns.len().max(1);

        match op.as_str() {
            "add" | "insert" | "append" => {
                if let Some(row) = extract_row_values(obj.get("row").or_else(|| obj.get("values")), &target.columns) {
                    // Avoid duplicate identical rows
                    if !target.rows.iter().any(|existing| existing == &row) {
                        target.rows.push(normalize_row_len(row, col_len));
                        *applied_ops += 1;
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
                            target.rows[idx] = norm;
                            *applied_ops += 1;
                            continue;
                        }
                    }
                    // Fallback upsert by matching first column key (e.g. character name)
                    if let Some(first_key) = norm.first().map(|s| s.trim()).filter(|s| !s.is_empty()) {
                        if let Some(existing) = target
                            .rows
                            .iter_mut()
                            .find(|r| r.first().map(|s| s.trim()) == Some(first_key))
                        {
                            *existing = norm;
                            *applied_ops += 1;
                            continue;
                        }
                    }
                    target.rows.push(norm);
                    *applied_ops += 1;
                }
            }
            "delete" | "remove" => {
                if let Some(idx) = obj
                    .get("index")
                    .or_else(|| obj.get("rowIndex"))
                    .and_then(Value::as_u64)
                    .map(|n| n as usize)
                {
                    if idx < target.rows.len() {
                        target.rows.remove(idx);
                        *applied_ops += 1;
                    }
                }
            }
            "clear" => {
                if !target.rows.is_empty() {
                    target.rows.clear();
                    *applied_ops += 1;
                }
            }
            _ => {}
        }
    }
}

/// Strip complete or incomplete trailing `<MemoryTableUpdate>` blocks from prose / stream preview.
pub fn strip_memory_table_tags(text: &str) -> String {
    static COMPLETE_RE: OnceLock<Regex> = OnceLock::new();
    static UNCLOSED_RE: OnceLock<Regex> = OnceLock::new();
    static MULTI_NL_RE: OnceLock<Regex> = OnceLock::new();

    let complete = COMPLETE_RE.get_or_init(|| {
        Regex::new(r"(?is)<MemoryTableUpdate(?:\s[^>]*)?>[\s\S]*?</MemoryTableUpdate>")
            .expect("valid complete memory table regex")
    });
    let unclosed = UNCLOSED_RE.get_or_init(|| {
        Regex::new(r"(?is)<MemoryTableUpdate(?:\s[^>]*)?>[\s\S]*$")
            .expect("valid unclosed memory table regex")
    });
    let nl = MULTI_NL_RE.get_or_init(|| Regex::new(r"\n{3,}").expect("valid nl regex"));

    let mut out = complete.replace_all(text, "").into_owned();
    if out.to_ascii_lowercase().contains("<memorytableupdate") {
        out = unclosed.replace_all(&out, "").into_owned();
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
    let current_md = format_memory_tables_for_prompt(tables, true);
    let schema_list: Vec<String> = tables
        .iter()
        .map(|t| format!("- 「{}」（列：{}）", t.name, t.columns.join(" / ")))
        .collect();

    let system = format!(
        "你是一位严谨的奇幻冒险谭档案书记官。请根据提供的近期剧情，更新当前的结构化记忆表册。\n\
         主角/搭档：{char_name}；玩家角色：{user_name}。\n\
         请只输出一个合法的 JSON 数组（不要输出多余解释文字），数组中每项格式为：\n\
         - {{\"op\":\"update\",\"table\":\"表名\",\"index\":行号,\"row\":[列值...]}}\n\
         - {{\"op\":\"add\",\"table\":\"表名\",\"row\":[列值...]}}\n\
         - {{\"op\":\"delete\",\"table\":\"表名\",\"index\":行号}}\n\
         可用分表与列定义：\n{}\n\
         规则：\n\
         1. 「时空与场景」保持 1 行最新状态（用 update index=0）；\n\
         2. 「人物与关系」按出场角色去重更新；\n\
         3. 「重要事件」与「物品与约定」只记录真实发生或明确获得的关键信息，严禁编造；\n\
         4. 若表格已经准确无需变动，输出 `[]`。",
        schema_list.join("\n")
    );

    let user = format!(
        "# 当前记忆表册\n{current_md}\n\n# 近期剧情记录\n{}\n\n请输出增量更新 JSON 数组：",
        chapter_excerpts.join("\n\n---\n\n")
    );

    vec![
        json!({ "role": "system", "content": system }),
        json!({ "role": "user", "content": user }),
    ]
}

fn find_table_mut<'a>(
    tables: &'a mut [TheaterMemoryTable],
    key: &str,
) -> Option<&'a mut TheaterMemoryTable> {
    if let Some(pos) = tables
        .iter()
        .position(|t| t.id.eq_ignore_ascii_case(key) || t.name == key)
    {
        return tables.get_mut(pos);
    }
    let lower = key.to_ascii_lowercase();
    tables
        .iter_mut()
        .find(|t| t.name.to_ascii_lowercase().contains(&lower) || lower.contains(&t.name.to_ascii_lowercase()))
}

fn extract_row_values(val: Option<&Value>, columns: &[String]) -> Option<Vec<String>> {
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

fn json_cell_to_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.trim().to_string(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => if *b { "是" } else { "否" }.to_string(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn normalize_row_len(mut row: Vec<String>, len: usize) -> Vec<String> {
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
        let raw = r#"夜风穿过钟楼回廊，艾莉将青铜钥匙交到你手中。
<MemoryTableUpdate>
[
  {"op":"update","table":"时空与场景","index":0,"row":["深夜","西塔回廊","微雨","开启藏书室暗门"]},
  {"op":"add","table":"人物与关系","row":["艾莉","同行旅伴","信任","交出青铜钥匙"]},
  {"op":"add","table":"物品与约定","row":["青铜钥匙","旅人","可开启藏书室暗门"]}
]
</MemoryTableUpdate>"#;

        let res = extract_and_apply_memory_table_updates(raw, &tables);
        assert_eq!(res.applied_ops, 3);
        assert_eq!(res.cleaned_prose, "夜风穿过钟楼回廊，艾莉将青铜钥匙交到你手中。");
        tables = res.updated_tables;
        assert_eq!(tables[0].rows.len(), 1);
        assert_eq!(tables[0].rows[0][1], "西塔回廊");
        assert_eq!(tables[1].rows[0][0], "艾莉");
        assert_eq!(tables[3].rows[0][0], "青铜钥匙");

        // Second turn updates existing character row by key & deletes item row
        let raw2 = r#"暗门应声开启，青铜钥匙断在锁芯中。
<MemoryTableUpdate>
[
  {"op":"upsert","table":"人物与关系","row":{"角色":"艾莉","身份/特征":"同行旅伴","对玩家态度":"高度信任","近期动向":"一同踏入暗室"}},
  {"op":"delete","table":"物品与约定","index":0}
]
</MemoryTableUpdate>"#;
        let res2 = extract_and_apply_memory_table_updates(raw2, &tables);
        assert_eq!(res2.applied_ops, 2);
        assert_eq!(res2.updated_tables[1].rows.len(), 1);
        assert_eq!(res2.updated_tables[1].rows[0][2], "高度信任");
        assert_eq!(res2.updated_tables[3].rows.len(), 0);

        let md = format_memory_tables_for_prompt(&res2.updated_tables, false);
        assert!(md.contains("## 时空与场景"));
        assert!(md.contains("高度信任"));
        assert!(!md.contains("## 物品与约定"));
    }

    #[test]
    fn strips_incomplete_streaming_memory_table_tag() {
        let partial = "她停下脚步望向远方。\n<MemoryTableUpdate>\n[{\"op\":\"add\"";
        assert_eq!(strip_memory_table_tags(partial), "她停下脚步望向远方。");
    }
}
