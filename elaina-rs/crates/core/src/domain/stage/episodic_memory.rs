//! Pure, deterministic, zero-LLM Episodic Memory & Pending Event Tracker for Theater.
//!
//! Derives branch-local pending/in-progress/resolved episodic events (`Invitation`, `Promise`,
//! `Commission`, `DebtOrContract`, `Confrontation`) from existing structured commitments,
//! resource-ledger obligations, inline `<summary>` tags, `stat_data`, and turn signals —
//! strictly zero additional LLM calls and zero outer-layer dependencies.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::budget::estimate_domain_tokens;
use super::resource_ledger::{LedgerObligation, LedgerObligationStatus, LedgerQuantityState};
use super::universal_state::{TheaterCommitmentStatus, TheaterUniversalCommitment};

pub const EPISODIC_CUE_DEFAULT_MAX_TOKENS: usize = 600;
pub const EPISODIC_CUE_HARD_MAX_TOKENS: usize = 800;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EpisodicEventKind {
    Invitation,
    Promise,
    Commission,
    DebtOrContract,
    Confrontation,
}

impl EpisodicEventKind {
    pub fn label_zh(self) -> &'static str {
        match self {
            Self::Invitation => "邀约",
            Self::Promise => "承诺",
            Self::Commission => "委托",
            Self::DebtOrContract => "契约",
            Self::Confrontation => "冲突",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EpisodicEventStatus {
    Pending,
    InProgress,
    Resolved,
}

impl EpisodicEventStatus {
    pub fn label_zh(self) -> &'static str {
        match self {
            Self::Pending => "未决",
            Self::InProgress => "进行中",
            Self::Resolved => "已结清",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EpisodicEvent {
    pub id: String,
    pub kind: EpisodicEventKind,
    pub status: EpisodicEventStatus,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub initiator: Option<String>,
    #[serde(default)]
    pub targets: Vec<String>,
    #[serde(default)]
    pub companions: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scheduled_time: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest_update: Option<String>,
    #[serde(default)]
    pub evidence_floors: Vec<usize>,
    #[serde(default)]
    pub witnesses: Vec<String>,
    #[serde(default)]
    pub last_updated_floor: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlockedPerspectiveDossierTrace {
    pub task_id: String,
    pub subject_actor: String,
    pub reason: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_floor: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EpisodicContinuityTrace {
    pub injected: bool,
    pub estimated_tokens: usize,
    pub max_tokens: usize,
    pub active_event_count: usize,
    pub resolved_event_count: usize,
    #[serde(default)]
    pub events: Vec<EpisodicEvent>,
    pub stale_dossier_count: usize,
    pub max_dossier_lag_floors: usize,
    #[serde(default)]
    pub blocked_perspective_dossiers: Vec<BlockedPerspectiveDossierTrace>,
}

#[derive(Debug, Clone, Default)]
pub struct EpisodicTurnSignal {
    pub node_id: String,
    /// 1-based floor index along the active branch.
    pub floor: usize,
    pub user_input: Option<String>,
    /// Extracted inline `<summary>...</summary>` text if present.
    pub summary_text: Option<String>,
    /// Compact sanitized assistant prose for fallback extraction.
    pub assistant_prose: String,
    pub scene_location: Option<String>,
    pub scene_time: Option<String>,
    pub present_actors: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct EpisodicExtractionInput<'a> {
    pub player_name: &'a str,
    pub known_actors: &'a [String],
    pub commitments: &'a [TheaterUniversalCommitment],
    pub obligations: &'a [LedgerObligation],
    pub turns: &'a [EpisodicTurnSignal],
    pub node_floor_map: &'a BTreeMap<String, usize>,
}

#[derive(Debug, Clone, Default)]
pub struct EpisodicExtractionResult {
    pub active_events: Vec<EpisodicEvent>,
    pub resolved_events: Vec<EpisodicEvent>,
}

/// Strip all balanced `<details ...>...</details>` foldout blocks (supporting nesting) so HTML
/// status panels and collapsible UI headers are never misread as story summaries or prose cues.
pub fn strip_details_blocks(raw: &str) -> String {
    if raw.is_empty() || !raw.as_bytes().contains(&b'<') {
        return raw.to_string();
    }
    let lower = raw.to_ascii_lowercase();
    if !lower.contains("<details") {
        return raw.to_string();
    }
    let bytes = lower.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(raw.len());
    let mut pos = 0usize;
    let mut depth = 0usize;
    let mut top_open_start: Option<usize> = None;

    while pos < len {
        if bytes[pos] == b'<' {
            // Match `<details` followed by whitespace, `>`, or `/`.
            if lower[pos..].starts_with("<details") {
                let after = pos + "<details".len();
                let boundary_ok = after < len
                    && (bytes[after].is_ascii_whitespace()
                        || bytes[after] == b'>'
                        || bytes[after] == b'/');
                if boundary_ok {
                    if let Some(rel_gt) = lower[after..].find('>') {
                        if depth == 0 {
                            top_open_start = Some(pos);
                        }
                        depth += 1;
                        pos = after + rel_gt + 1;
                        continue;
                    }
                }
            } else if lower[pos..].starts_with("</details") {
                let after = pos + "</details".len();
                let boundary_ok =
                    after < len && (bytes[after].is_ascii_whitespace() || bytes[after] == b'>');
                if boundary_ok {
                    if let Some(rel_gt) = lower[after..].find('>') {
                        if depth > 0 {
                            depth -= 1;
                            if depth == 0 {
                                top_open_start = None;
                                out.push('\n');
                            }
                            pos = after + rel_gt + 1;
                            continue;
                        }
                    }
                }
            }
        }
        if depth == 0 {
            let ch = raw[pos..].chars().next().unwrap();
            out.push(ch);
            pos += ch.len_utf8();
        } else {
            let ch = raw[pos..].chars().next().unwrap();
            pos += ch.len_utf8();
        }
    }

    // If an unclosed `<details>` reached EOF, preserve the tail so malformed HTML never silently
    // erases an entire turn.
    if depth > 0 {
        if let Some(start) = top_open_start {
            out.push_str(&raw[start..]);
        }
    }
    out
}

/// Extract genuine top-level story summary tags (`<summary>`, `<summary_nya>`, `<summary_nya~>`,
/// `<recap>`) after stripping all paired `<details>...</details>` HTML foldout blocks so UI
/// foldout labels like `<details><summary>点击展开角色状态</summary>...</details>` are NEVER
/// misread as story recaps.
pub fn extract_inline_summary_tag(raw: &str) -> Option<String> {
    if raw.trim().is_empty() {
        return None;
    }
    let cleaned = strip_details_blocks(raw);
    let lower = cleaned.to_ascii_lowercase();
    let mut parts: Vec<String> = Vec::new();
    const TAG_NAMES: &[&str] = &["summary_nya~", "summary_nya", "summary", "recap"];

    let mut cursor = 0usize;
    while cursor < cleaned.len() {
        let Some(rel_lt) = lower[cursor..].find('<') else {
            break;
        };
        let open_start = cursor + rel_lt;
        let rest = &lower[open_start + 1..];
        let matched_tag = TAG_NAMES.iter().copied().find(|tag| {
            if !rest.starts_with(tag) {
                return false;
            }
            let after_len = tag.len();
            rest.as_bytes()
                .get(after_len)
                .is_some_and(|&b| b == b'>' || b.is_ascii_whitespace())
        });
        let Some(tag) = matched_tag else {
            cursor = open_start + 1;
            continue;
        };
        let Some(rel_gt) = lower[open_start..].find('>') else {
            break;
        };
        let body_start = open_start + rel_gt + 1;
        let close_needle = format!("</{tag}>");
        let Some(rel_close) = lower[body_start..].find(&close_needle) else {
            cursor = body_start;
            continue;
        };
        let body_end = body_start + rel_close;
        let body = cleaned[body_start..body_end].trim();
        if !body.is_empty() {
            parts.push(body.to_string());
        }
        cursor = body_end + close_needle.len();
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("\n"))
    }
}

fn normalize_key(raw: &str) -> String {
    raw.trim()
        .chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, '·' | '•' | '「' | '」' | '【' | '】'))
        .flat_map(|c| c.to_lowercase())
        .collect()
}

fn push_unique_actor(list: &mut Vec<String>, candidate: &str) {
    let trimmed = candidate.trim();
    if trimmed.is_empty() {
        return;
    }
    let key = normalize_key(trimmed);
    if key.is_empty() {
        return;
    }
    if !list.iter().any(|existing| normalize_key(existing) == key) {
        list.push(trimmed.to_string());
    }
}

fn push_unique_floor(floors: &mut Vec<usize>, floor: usize) {
    if floor == 0 {
        return;
    }
    if !floors.contains(&floor) {
        floors.push(floor);
        floors.sort_unstable();
    }
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    let clean = text
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if clean.chars().count() <= max_chars {
        return clean;
    }
    let mut out: String = clean.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}

fn classify_text_event_kind(text: &str) -> Option<EpisodicEventKind> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();

    // Check debt/contract first when explicit financial/legal terms appear.
    const DEBT_KW: &[&str] = &[
        "借据", "欠款", "借款", "债务", "还钱", "偿还", "抵押", "契约", "合同", "定金", "利息",
        "赊账", "赔款", "账单", "到期", "debt", "loan", "contract", "repay",
    ];
    if DEBT_KW.iter().any(|k| lower.contains(k)) {
        return Some(EpisodicEventKind::DebtOrContract);
    }

    const INVITATION_KW: &[&str] = &[
        "邀请", "邀约", "约好", "约了", "相约", "赴约", "应约", "共进", "来做客", "来我", "来一趟",
        "来见", "见面", "晚宴", "茶会", "聚餐", "请他", "请她", "请你", "邀她", "邀他", "邀你",
        "约她", "约他", "约你", "约去", "定下约", "invite", "invited", "appointment",
    ];
    if INVITATION_KW.iter().any(|k| lower.contains(k)) {
        return Some(EpisodicEventKind::Invitation);
    }

    const COMMISSION_KW: &[&str] = &[
        "委托", "托付", "拜托", "调查", "查明", "打听", "雇佣", "委派", "任务", "代办",
        "commission", "investigate",
    ];
    if COMMISSION_KW.iter().any(|k| lower.contains(k)) {
        return Some(EpisodicEventKind::Commission);
    }

    const CONFRONTATION_KW: &[&str] = &[
        "对峙", "摊牌", "质问", "讨说法", "算账", "审问", "交涉", "当面说清", "当面对质",
        "confront", "showdown",
    ];
    if CONFRONTATION_KW.iter().any(|k| lower.contains(k)) {
        return Some(EpisodicEventKind::Confrontation);
    }

    const PROMISE_KW: &[&str] = &[
        "答应", "承诺", "保证", "发誓", "约定", "说好", "一言为定", "promise", "promised",
    ];
    if PROMISE_KW.iter().any(|k| lower.contains(k)) {
        return Some(EpisodicEventKind::Promise);
    }

    None
}

fn find_trigger_byte_pos(clause: &str, kind: EpisodicEventKind) -> Option<usize> {
    let kws: &[&str] = match kind {
        EpisodicEventKind::Invitation => &[
            "邀请", "邀约", "相约", "约好", "约了", "赴约", "应约", "共进", "来做客", "晚宴",
            "茶会", "聚餐", "邀", "约", "请",
        ],
        EpisodicEventKind::Promise => &["答应", "承诺", "保证", "发誓", "约定", "说好"],
        EpisodicEventKind::Commission => &["委托", "托付", "拜托", "雇佣", "委派", "调查", "查明"],
        EpisodicEventKind::DebtOrContract => &[
            "借据", "欠款", "借款", "债务", "偿还", "抵押", "契约", "合同", "定金", "赔款",
        ],
        EpisodicEventKind::Confrontation => &[
            "对峙", "摊牌", "质问", "讨说法", "算账", "审问", "交涉", "当面说清",
        ],
    };
    kws.iter().filter_map(|k| clause.find(k)).min()
}

fn find_actor_positions(text: &str, all_actors: &[String], player_name: &str) -> Vec<(usize, String)> {
    let mut hits: Vec<(usize, String)> = Vec::new();
    for actor in all_actors {
        let a = actor.trim();
        if a.is_empty() {
            continue;
        }
        if let Some(pos) = text.find(a) {
            hits.push((pos, a.to_string()));
        }
    }
    let p = player_name.trim();
    if !p.is_empty() && !hits.iter().any(|(_, a)| normalize_key(a) == normalize_key(p)) {
        // Second-person pronoun "你" in narrative refers to player_name.
        if let Some(pos) = text.find('你') {
            hits.push((pos, p.to_string()));
        }
    }
    hits.sort_by_key(|(pos, _)| *pos);
    // Deduplicate overlapping matches by keeping earliest distinct actor.
    let mut deduped: Vec<(usize, String)> = Vec::new();
    for (pos, name) in hits {
        if !deduped
            .iter()
            .any(|(_, existing)| normalize_key(existing) == normalize_key(&name))
        {
            deduped.push((pos, name));
        }
    }
    deduped
}

fn extract_location_hint(clause: &str, fallback_scene_loc: Option<&str>) -> Option<String> {
    const PLACE_SUFFIXES: &[&str] = &[
        "书房", "茶室", "茶楼", "酒馆", "酒庄", "包厢", "包间", "会客厅", "客厅", "房间",
        "卧室", "宿舍", "公寓", "咖啡馆", "咖啡厅", "餐厅", "饭店", "礼堂", "办公室", "宅邸",
        "别墅", "庄园", "花园", "天台", "走廊", "门厅", "门口", "画室", "图书馆", "教室",
        "会议室", "诊所", "医院", "车站", "码头", "港口", "集市", "广场", "神殿", "教堂",
        "别院", "凉亭", "雅间", "楼上", "楼下", "工作室", "实验室",
    ];
    for suf in PLACE_SUFFIXES {
        if let Some(idx) = clause.find(suf) {
            // Grab up to 4 preceding non-punctuation chars to preserve modifiers like "二楼茶室" or "私人书房".
            let prefix = &clause[..idx];
            let mut prefix_chars: Vec<char> = Vec::new();
            for ch in prefix.chars().rev() {
                if matches!(
                    ch,
                    '，' | '。' | '、' | '；' | '：' | '！' | '？' | ',' | '.' | ' ' | '\t' | '\n'
                        | '在' | '到' | '去' | '来' | '进' | '入' | '于' | '往' | '向' | '从'
                        | '至' | '回' | '抵' | '达'
                ) || prefix_chars.len() >= 4
                {
                    break;
                }
                prefix_chars.push(ch);
            }
            prefix_chars.reverse();
            let mut loc: String = prefix_chars.into_iter().collect();
            loc.push_str(suf);
            return Some(loc);
        }
    }
    fallback_scene_loc
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
}

fn extract_time_hint(clause: &str, fallback_scene_time: Option<&str>) -> Option<String> {
    const TIME_MARKERS: &[&str] = &[
        "今晚八点", "今晚九点", "今晚七点", "明晚八点", "明晚", "今晚", "今夜", "明夜", "明早",
        "明晨", "明天下午", "明天晚上", "明天上午", "明天", "次日", "后天", "周末", "下周",
        "星期一", "星期二", "星期三", "星期四", "星期五", "星期六", "星期日", "星期天",
        "礼拜一", "礼拜二", "礼拜三", "礼拜四", "礼拜五", "礼拜六", "礼拜日", "礼拜天",
        "周一", "周二", "周三", "周四", "周五", "周六", "周日",
        "三日后", "三天后", "两日后", "两天后", "傍晚", "午后", "下午", "深夜", "午夜", "拂晓",
        "清晨", "正午", "黄昏", "月底", "年底", "到期前", "期限前",
    ];
    for m in TIME_MARKERS {
        if clause.contains(m) {
            return Some((*m).to_string());
        }
    }
    let _ = fallback_scene_time;
    None
}

fn has_companion_cue(clause: &str) -> bool {
    const COMPANION_KW: &[&str] = &[
        "陪同", "陪着", "陪同", "同行", "随行", "一起", "一同", "一道", "带着", "结伴", "伴随",
        "陪",
    ];
    COMPANION_KW.iter().any(|k| clause.contains(k))
}

fn has_in_progress_cue(clause: &str) -> bool {
    const ARRIVAL_KW: &[&str] = &[
        "抵达", "到达", "来到", "赶到", "如约而至", "如约", "应约", "门外", "门口", "进屋",
        "进门", "进入房间", "推门", "推开门", "请进", "迎上来", "催促", "催着", "催她进",
        "催他进", "催你进", "入座", "坐下", "碰面", "会面", "见到", "已经到了", "等在",
        "拉着进了", "领进", "带进", "步入", "走进", "踏入",
    ];
    ARRIVAL_KW.iter().any(|k| clause.contains(k))
}

fn has_discussion_or_prep_cue(clause: &str) -> bool {
    const PREP_KW: &[&str] = &[
        "赴约", "邀约", "约定", "商量", "商议", "讨论", "准备去", "出发去", "动身", "前往",
        "陪同", "同行", "带路", "去见", "谈起", "提起",
    ];
    PREP_KW.iter().any(|k| clause.contains(k))
}

fn has_negated_resolution(clause: &str) -> bool {
    const NEG_KW: &[&str] = &[
        "还没", "尚未", "未曾", "未能", "没有", "并未", "不肯", "拒绝", "无力", "拖欠", "推迟",
        "not yet", "haven't", "failed to",
    ];
    NEG_KW.iter().any(|k| clause.contains(k))
}

fn has_resolution_cue(clause: &str, kind: EpisodicEventKind) -> bool {
    if has_negated_resolution(clause) {
        return false;
    }
    let lower = clause.to_ascii_lowercase();
    const COMMON_RES: &[&str] = &[
        "告一段落", "圆满结束", "正式结束", "作废", "取消", "撤销", "撤回", "爽约", "不了了之",
        "已经解决", "彻底解决", "履行完毕", "兑现完毕", "达成和解", "resolved", "cancelled",
        "canceled", "fulfilled", "completed",
    ];
    if COMMON_RES.iter().any(|k| lower.contains(k)) {
        return true;
    }
    match kind {
        EpisodicEventKind::DebtOrContract => [
            "还清", "结清", "付清", "已偿还", "全额偿还", "销账", "免除债务", "豁免", "清偿",
            "撕毁借据", "归还借据", "settled", "paid off", "waived",
        ]
        .iter()
        .any(|k| lower.contains(k)),
        EpisodicEventKind::Invitation => [
            "散场", "赴约结束", "告别离开", "各自离开", "送客", "辞行", "结束会面", "晚宴结束",
            "茶会结束",
        ]
        .iter()
        .any(|k| lower.contains(k)),
        EpisodicEventKind::Commission => [
            "完成委托", "交付完毕", "查明真相", "任务完成", "交差", "结案",
        ]
        .iter()
        .any(|k| lower.contains(k)),
        EpisodicEventKind::Promise => ["兑现", "履约", "如约完成", "信守承诺", "承诺已实现"]
            .iter()
            .any(|k| lower.contains(k)),
        EpisodicEventKind::Confrontation => {
            ["和解", "说清了", "握手言和", "对峙结束", "风波平息"]
                .iter()
                .any(|k| lower.contains(k))
        }
    }
}

fn split_clauses(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for ch in text.chars() {
        if matches!(ch, '。' | '！' | '？' | '；' | '\n' | '\r') {
            let trimmed = cur.trim();
            if !trimmed.is_empty() {
                out.push(trimmed.to_string());
            }
            cur.clear();
        } else {
            cur.push(ch);
        }
    }
    let trimmed = cur.trim();
    if !trimmed.is_empty() {
        out.push(trimmed.to_string());
    }
    out
}

fn locations_compatible(a: &str, b: &str) -> bool {
    a.contains(b) || b.contains(a)
}

fn schedules_compatible(a: &str, b: &str) -> bool {
    a.contains(b) || b.contains(a)
}

fn has_substantive_title_overlap(clause: &str, ev: &EpisodicEvent) -> bool {
    let clause_norm = normalize_key(clause);
    let title_norm = normalize_key(&ev.title);
    if title_norm.chars().count() >= 4 && clause_norm.contains(&title_norm) {
        return true;
    }
    if let Some(ref loc) = ev.location {
        let lk = normalize_key(loc);
        if lk.chars().count() >= 2 && clause_norm.contains(&lk) {
            return true;
        }
    }
    false
}

fn clause_relates_to_event(clause: &str, ev: &EpisodicEvent, clause_actors: &[(usize, String)]) -> bool {
    // Hard conflict guard: if the clause explicitly states a different location or a different
    // schedule than `ev`, it refers to a distinct event rather than updating `ev`.
    if let (Some(ref ev_loc), Some(clause_loc)) =
        (&ev.location, extract_location_hint(clause, None))
    {
        let ek = normalize_key(ev_loc);
        let ck = normalize_key(&clause_loc);
        if !ek.is_empty() && !ck.is_empty() && !locations_compatible(&ek, &ck) {
            return false;
        }
    }
    if let (Some(ref ev_time), Some(clause_time)) = (&ev.scheduled_time, extract_time_hint(clause, None))
    {
        let ek = normalize_key(ev_time);
        let ck = normalize_key(&clause_time);
        if !ek.is_empty() && !ck.is_empty() && !schedules_compatible(&ek, &ck) {
            return false;
        }
    }
    // If the clause introduces a brand-new invitation/event with a disjoint non-initiator target,
    // do not fold it into `ev` during Pass 1.
    let init_key = ev.initiator.as_deref().map(normalize_key).unwrap_or_default();
    let ev_non_init_targets: BTreeSet<String> = ev
        .targets
        .iter()
        .map(|t| normalize_key(t))
        .filter(|k| !k.is_empty() && *k != init_key)
        .collect();
    if !ev_non_init_targets.is_empty() && !clause_actors.is_empty() {
        let clause_non_init: BTreeSet<String> = clause_actors
            .iter()
            .map(|(_, a)| normalize_key(a))
            .filter(|k| !k.is_empty() && *k != init_key)
            .collect();
        if !clause_non_init.is_empty()
            && !clause_non_init.iter().any(|a| ev_non_init_targets.contains(a))
            && ["邀请", "邀约", "约好", "约了", "相约"]
                .iter()
                .any(|k| clause.contains(k))
        {
            return false;
        }
    }

    if let Some(ref init) = ev.initiator {
        if !init.is_empty() && clause.contains(init.as_str()) {
            return true;
        }
    }
    if let Some(ref loc) = ev.location {
        if loc.chars().count() >= 2 && clause.contains(loc.as_str()) {
            return true;
        }
    }
    for t in &ev.targets {
        if !t.is_empty() && clause.contains(t.as_str()) {
            // Require at least an event-domain keyword when matching only on target/player.
            if matches!(
                ev.kind,
                EpisodicEventKind::Invitation | EpisodicEventKind::Promise
            ) && (has_in_progress_cue(clause) || has_discussion_or_prep_cue(clause))
            {
                return true;
            }
        }
    }
    let title_core: String = ev
        .title
        .chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, '「' | '」' | '《' | '》' | '·' | ':'))
        .collect();
    if title_core.chars().count() >= 3 && clause.contains(&title_core) {
        return true;
    }
    false
}

#[allow(clippy::too_many_arguments)]
fn find_matching_active_event_idx(
    events: &[EpisodicEvent],
    kind: EpisodicEventKind,
    initiator: Option<&str>,
    targets: &[String],
    companions: &[String],
    location: Option<&str>,
    scheduled_time: Option<&str>,
    clause: &str,
    turn_floor: usize,
) -> Option<usize> {
    let init_key = initiator.map(normalize_key).unwrap_or_default();
    let loc_key = location.map(normalize_key).unwrap_or_default();
    let time_key = scheduled_time.map(normalize_key).unwrap_or_default();

    // Target set (excluding initiator) and non-initiator participant set (targets ∪ companions \ {initiator}).
    let clause_target_keys: BTreeSet<String> = targets
        .iter()
        .map(|t| normalize_key(t))
        .filter(|k| !k.is_empty() && *k != init_key)
        .collect();
    let clause_non_init: BTreeSet<String> = targets
        .iter()
        .chain(companions.iter())
        .map(|t| normalize_key(t))
        .filter(|k| !k.is_empty() && *k != init_key)
        .collect();

    events.iter().position(|ev| {
        if ev.status == EpisodicEventStatus::Resolved {
            return false;
        }
        let kind_compatible = ev.kind == kind
            || (matches!(
                ev.kind,
                EpisodicEventKind::Invitation | EpisodicEventKind::Promise
            ) && matches!(
                kind,
                EpisodicEventKind::Invitation | EpisodicEventKind::Promise
            ));
        if !kind_compatible {
            return false;
        }

        let ev_init = ev.initiator.as_deref().map(normalize_key).unwrap_or_default();
        let ev_loc = ev.location.as_deref().map(normalize_key).unwrap_or_default();
        let ev_time = ev
            .scheduled_time
            .as_deref()
            .map(normalize_key)
            .unwrap_or_default();
        let ev_target_keys: BTreeSet<String> = ev
            .targets
            .iter()
            .map(|t| normalize_key(t))
            .filter(|k| !k.is_empty() && *k != ev_init)
            .collect();
        let ev_non_init: BTreeSet<String> = ev
            .targets
            .iter()
            .chain(ev.companions.iter())
            .map(|t| normalize_key(t))
            .filter(|k| !k.is_empty() && *k != ev_init)
            .collect();

        // Hard non-merge guard (a): both have non-empty targets with zero overlap.
        if !clause_target_keys.is_empty()
            && !ev_target_keys.is_empty()
            && !clause_target_keys.iter().any(|t| ev_target_keys.contains(t))
        {
            return false;
        }
        // Hard non-merge guard (b): both have non-empty locations that do not match/contain.
        if !loc_key.is_empty() && !ev_loc.is_empty() && !locations_compatible(&loc_key, &ev_loc) {
            return false;
        }
        // Hard non-merge guard (c): both have non-empty scheduled times that conflict/differ.
        if !time_key.is_empty()
            && !ev_time.is_empty()
            && !schedules_compatible(&time_key, &ev_time)
        {
            return false;
        }

        let same_init = !init_key.is_empty() && init_key == ev_init;
        let locations_match =
            !loc_key.is_empty() && !ev_loc.is_empty() && locations_compatible(&loc_key, &ev_loc);
        // Participant overlap strictly EXCLUDES initiator!
        let non_init_overlap = ev_non_init.iter().any(|p| clause_non_init.contains(p));

        if !clause_target_keys.is_empty() && !ev_target_keys.is_empty() {
            (same_init && (non_init_overlap || locations_match))
                || (locations_match && non_init_overlap)
        } else {
            // Targets missing on at least one side: NEVER merge solely because initiator matches.
            // Require matching location, non-initiator participant overlap with matching location,
            // or close floors with substantive title/entity overlap.
            if locations_match && (same_init || non_init_overlap) {
                true
            } else {
                same_init
                    && turn_floor.saturating_sub(ev.last_updated_floor) <= 2
                    && has_substantive_title_overlap(clause, ev)
            }
        }
    })
}

fn format_quantity(q: &LedgerQuantityState, unit: &str) -> String {
    q.format_display(unit)
}

/// Deterministically extract and merge branch-scoped episodic events from structured
/// commitments, resource-ledger obligations, and branch turn signals (zero LLM calls).
pub fn extract_branch_episodic_events(
    input: &EpisodicExtractionInput<'_>,
) -> EpisodicExtractionResult {
    let mut events: Vec<EpisodicEvent> = Vec::new();
    let mut all_actors: Vec<String> = Vec::new();
    for a in input.known_actors {
        push_unique_actor(&mut all_actors, a);
    }
    if !input.player_name.trim().is_empty() {
        push_unique_actor(&mut all_actors, input.player_name);
    }
    // Sort longer actor names first so compound names match before short prefixes.
    all_actors.sort_by(|a, b| b.chars().count().cmp(&a.chars().count()));

    // 1. Ingest branch commitments from Universal World State.
    for (idx, c) in input.commitments.iter().enumerate() {
        let title = c.title.trim();
        let detail = c.detail.trim();
        if title.is_empty() && detail.is_empty() {
            continue;
        }
        let status = match c.status {
            TheaterCommitmentStatus::Active | TheaterCommitmentStatus::Postponed => {
                EpisodicEventStatus::Pending
            }
            TheaterCommitmentStatus::Fulfilled
            | TheaterCommitmentStatus::Broken
            | TheaterCommitmentStatus::Cancelled => EpisodicEventStatus::Resolved,
        };
        let combined = format!("{title} {detail}");
        let kind = classify_text_event_kind(&combined).unwrap_or(EpisodicEventKind::Promise);
        let mut floors = Vec::new();
        if let Some(nid) = c.origin_node_id.as_deref() {
            if let Some(&f) = input.node_floor_map.get(nid) {
                push_unique_floor(&mut floors, f);
            }
        }
        if let Some(nid) = c.updated_node_id.as_deref() {
            if let Some(&f) = input.node_floor_map.get(nid) {
                push_unique_floor(&mut floors, f);
            }
        }
        let last_floor = floors.last().copied().unwrap_or(0);
        let initiator = c.parties.first().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        let targets: Vec<String> = c
            .parties
            .iter()
            .skip(1)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        let latest = if !c.status_note.trim().is_empty() {
            Some(truncate_chars(&c.status_note, 90))
        } else if !detail.is_empty() {
            Some(truncate_chars(detail, 90))
        } else {
            None
        };
        events.push(EpisodicEvent {
            id: if c.id.trim().is_empty() {
                format!("ep_commit_{idx}")
            } else {
                format!("ep_commit_{}", c.id.trim())
            },
            kind,
            status,
            title: truncate_chars(if title.is_empty() { detail } else { title }, 48),
            initiator,
            targets,
            companions: Vec::new(),
            scheduled_time: (!c.deadline.trim().is_empty()).then(|| c.deadline.trim().to_string()),
            location: extract_location_hint(&combined, None),
            reason: (!detail.is_empty()).then(|| truncate_chars(detail, 90)),
            latest_update: latest,
            evidence_floors: floors,
            witnesses: Vec::new(),
            last_updated_floor: last_floor,
        });
    }

    // 2. Ingest branch resource-ledger obligations (settled/waived/cancelled -> Resolved).
    for (idx, ob) in input.obligations.iter().enumerate() {
        let status = match ob.status {
            LedgerObligationStatus::Open | LedgerObligationStatus::Disputed => {
                EpisodicEventStatus::Pending
            }
            LedgerObligationStatus::PartiallySettled => EpisodicEventStatus::InProgress,
            LedgerObligationStatus::Fulfilled
            | LedgerObligationStatus::Waived
            | LedgerObligationStatus::Cancelled => EpisodicEventStatus::Resolved,
        };
        let mut floors = Vec::new();
        if let Some(nid) = ob.created_at_node_id.as_deref() {
            if let Some(&f) = input.node_floor_map.get(nid) {
                push_unique_floor(&mut floors, f);
            }
        }
        if let Some(nid) = ob.updated_at_node_id.as_deref() {
            if let Some(&f) = input.node_floor_map.get(nid) {
                push_unique_floor(&mut floors, f);
            }
        }
        let last_floor = floors.last().copied().unwrap_or(0);
        let rem_str = format_quantity(&ob.remaining, &ob.unit);
        let latest = match status {
            EpisodicEventStatus::Resolved => Some(format!("已结清（{}）", ob.title.trim())),
            _ => Some(format!("尚余 {rem_str}")),
        };
        let mut targets = Vec::new();
        if !ob.debtor.trim().is_empty() {
            push_unique_actor(&mut targets, &ob.debtor);
        }
        events.push(EpisodicEvent {
            id: if ob.id.trim().is_empty() {
                format!("ep_ob_{idx}")
            } else {
                format!("ep_ob_{}", ob.id.trim())
            },
            kind: EpisodicEventKind::DebtOrContract,
            status,
            title: truncate_chars(ob.title.trim(), 48),
            initiator: (!ob.creditor.trim().is_empty()).then(|| ob.creditor.trim().to_string()),
            targets,
            companions: Vec::new(),
            scheduled_time: ob.due_hint.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(ToOwned::to_owned),
            location: None,
            reason: (!ob.evidence_note.trim().is_empty()).then(|| truncate_chars(&ob.evidence_note, 90)),
            latest_update: latest,
            evidence_floors: floors,
            witnesses: Vec::new(),
            last_updated_floor: last_floor,
        });
    }

    // 3. Chronologically scan branch turns for new events, arc progression, and resolution.
    let mut next_turn_event_seq = 1usize;
    for turn in input.turns {
        let mut combined_clauses: Vec<(String, bool /* is_user_input */)> = Vec::new();
        if let Some(ref sum) = turn.summary_text {
            for c in split_clauses(sum) {
                combined_clauses.push((c, false));
            }
        }
        if let Some(ref ui) = turn.user_input {
            for c in split_clauses(ui) {
                combined_clauses.push((c, true));
            }
        }
        // Keep bounded clean prose signals even when a short summary exists so genuine events
        // in prose are never silently dropped by a brief summary or foldout label.
        if !turn.assistant_prose.trim().is_empty() {
            let cleaned_prose = strip_details_blocks(&turn.assistant_prose);
            let cap = if turn
                .summary_text
                .as_deref()
                .map(str::trim)
                .unwrap_or("")
                .is_empty()
            {
                1200
            } else {
                600
            };
            let bounded_prose: String = cleaned_prose.chars().take(cap).collect();
            for c in split_clauses(&bounded_prose) {
                if !combined_clauses.iter().any(|(existing, _)| existing == &c) {
                    combined_clauses.push((c, false));
                }
            }
        }

        // First: advance or resolve existing active events based on this floor's clauses.
        let mut consumed_clauses: Vec<bool> = vec![false; combined_clauses.len()];
        for (c_idx, (clause, _is_user)) in combined_clauses.iter().enumerate() {
            let actor_hits = find_actor_positions(clause, &all_actors, input.player_name);
            let clause_companion = has_companion_cue(clause);
            let clause_arrival = has_in_progress_cue(clause);
            let clause_prep = has_discussion_or_prep_cue(clause);

            for ev in &mut events {
                if ev.status == EpisodicEventStatus::Resolved {
                    continue;
                }
                if !clause_relates_to_event(clause, ev, &actor_hits) {
                    continue;
                }

                if has_resolution_cue(clause, ev.kind) {
                    ev.status = EpisodicEventStatus::Resolved;
                    push_unique_floor(&mut ev.evidence_floors, turn.floor);
                    ev.last_updated_floor = ev.last_updated_floor.max(turn.floor);
                    ev.latest_update = Some(truncate_chars(clause, 90));
                    consumed_clauses[c_idx] = true;
                    continue;
                }

                if clause_arrival || clause_prep {
                    if clause_arrival && ev.status == EpisodicEventStatus::Pending {
                        ev.status = EpisodicEventStatus::InProgress;
                    }
                    push_unique_floor(&mut ev.evidence_floors, turn.floor);
                    ev.last_updated_floor = ev.last_updated_floor.max(turn.floor);
                    ev.latest_update = Some(truncate_chars(clause, 90));
                    consumed_clauses[c_idx] = true;
                    if ev.location.is_none() {
                        ev.location = extract_location_hint(clause, turn.scene_location.as_deref());
                    }
                    let init_key = ev.initiator.as_deref().map(normalize_key).unwrap_or_default();
                    let target_keys: BTreeSet<String> =
                        ev.targets.iter().map(|t| normalize_key(t)).collect();
                    for (_, actor) in &actor_hits {
                        let ak = normalize_key(actor);
                        if ak == init_key || target_keys.contains(&ak) {
                            continue;
                        }
                        if clause_companion || clause_arrival {
                            push_unique_actor(&mut ev.companions, actor);
                        } else {
                            push_unique_actor(&mut ev.witnesses, actor);
                        }
                    }
                    for present in &turn.present_actors {
                        let pk = normalize_key(present);
                        if pk == init_key || target_keys.contains(&pk) {
                            continue;
                        }
                        if clause_arrival {
                            push_unique_actor(&mut ev.witnesses, present);
                        }
                    }
                }
            }
        }

        // Second: detect newly introduced episodic events on this floor.
        for (c_idx, (clause, is_user_input)) in combined_clauses.iter().enumerate() {
            if consumed_clauses[c_idx] {
                continue;
            }
            let Some(kind) = classify_text_event_kind(clause) else {
                continue;
            };
            // Skip purely negated non-events (e.g. "没有邀请", "从未答应").
            if has_negated_resolution(clause) && !has_in_progress_cue(clause) {
                continue;
            }
            let actor_hits = find_actor_positions(clause, &all_actors, input.player_name);
            let trigger_pos = find_trigger_byte_pos(clause, kind).unwrap_or(0);

            // Determine initiator (actor right before trigger verb) & targets (actors after trigger verb).
            let mut initiator: Option<String> = None;
            let mut targets: Vec<String> = Vec::new();
            let mut companions: Vec<String> = Vec::new();
            let companion_clause = has_companion_cue(clause);

            for (pos, actor) in &actor_hits {
                if *pos < trigger_pos {
                    // Prefer the actor closest before the trigger verb as initiator; earlier ones
                    // when `companion_clause` is true become companions.
                    if let Some(prev_init) = initiator.replace(actor.clone()) {
                        if companion_clause {
                            push_unique_actor(&mut companions, &prev_init);
                        } else {
                            push_unique_actor(&mut targets, &prev_init);
                        }
                    }
                } else if initiator.as_deref().map(normalize_key) != Some(normalize_key(actor)) {
                    if companion_clause && !targets.is_empty() {
                        push_unique_actor(&mut companions, actor);
                    } else {
                        push_unique_actor(&mut targets, actor);
                    }
                }
            }

            if initiator.is_none() && *is_user_input && !input.player_name.trim().is_empty() {
                initiator = Some(input.player_name.trim().to_string());
            }

            // Require at least one concrete actor or explicit location to avoid noise from
            // generic prose words like "请问" / "约定俗成".
            let location = extract_location_hint(clause, turn.scene_location.as_deref());
            if initiator.is_none() && targets.is_empty() {
                continue;
            }
            // Avoid matching mere polite "请进/请坐/请问" or pure attendance follow-ups ("赴约"/"应约")
            // as brand-new invitations when an explicit invitation-creation verb is absent.
            if kind == EpisodicEventKind::Invitation
                && !["邀请", "邀约", "约好", "约了", "相约", "共进", "来做客", "晚宴", "茶会", "聚餐", "邀", "约"]
                    .iter()
                    .any(|k| clause.contains(k))
            {
                continue;
            }
            if kind == EpisodicEventKind::Invitation
                && (clause.contains("赴约") || clause.contains("应约"))
                && !["邀请", "邀约", "约好", "约了", "相约"]
                    .iter()
                    .any(|k| clause.contains(k))
                && events.iter().any(|e| {
                    e.kind == EpisodicEventKind::Invitation
                        && e.status != EpisodicEventStatus::Resolved
                })
            {
                continue;
            }

            let scheduled_time = extract_time_hint(clause, turn.scene_time.as_deref());
            let initial_status = if has_resolution_cue(clause, kind) {
                EpisodicEventStatus::Resolved
            } else if has_in_progress_cue(clause) {
                EpisodicEventStatus::InProgress
            } else {
                EpisodicEventStatus::Pending
            };

            if let Some(existing_idx) = find_matching_active_event_idx(
                &events,
                kind,
                initiator.as_deref(),
                &targets,
                &companions,
                location.as_deref(),
                scheduled_time.as_deref(),
                clause,
                turn.floor,
            ) {
                let ev = &mut events[existing_idx];
                push_unique_floor(&mut ev.evidence_floors, turn.floor);
                ev.last_updated_floor = ev.last_updated_floor.max(turn.floor);
                ev.latest_update = Some(truncate_chars(clause, 90));
                if ev.location.is_none() {
                    ev.location = location;
                }
                if ev.scheduled_time.is_none() {
                    ev.scheduled_time = scheduled_time;
                }
                for t in targets {
                    if ev.initiator.as_deref().map(normalize_key) != Some(normalize_key(&t)) {
                        push_unique_actor(&mut ev.targets, &t);
                    }
                }
                for comp in companions {
                    push_unique_actor(&mut ev.companions, &comp);
                }
                if initial_status == EpisodicEventStatus::Resolved {
                    ev.status = EpisodicEventStatus::Resolved;
                } else if initial_status == EpisodicEventStatus::InProgress
                    && ev.status == EpisodicEventStatus::Pending
                {
                    ev.status = EpisodicEventStatus::InProgress;
                }
            } else {
                let mut witnesses = Vec::new();
                let init_k = initiator.as_deref().map(normalize_key).unwrap_or_default();
                let target_ks: BTreeSet<String> = targets.iter().map(|t| normalize_key(t)).collect();
                let comp_ks: BTreeSet<String> = companions.iter().map(|c| normalize_key(c)).collect();
                for p in &turn.present_actors {
                    let pk = normalize_key(p);
                    if pk != init_k && !target_ks.contains(&pk) && !comp_ks.contains(&pk) {
                        push_unique_actor(&mut witnesses, p);
                    }
                }
                let title = match (&initiator, &location) {
                    (Some(init), Some(loc)) => {
                        truncate_chars(&format!("{init}的{loc}{}", kind.label_zh()), 44)
                    }
                    (Some(init), None) => truncate_chars(&format!("{init}发起的{}", kind.label_zh()), 44),
                    _ => truncate_chars(clause, 44),
                };
                events.push(EpisodicEvent {
                    id: format!("ep_turn_{}_{}", turn.floor, next_turn_event_seq),
                    kind,
                    status: initial_status,
                    title,
                    initiator,
                    targets,
                    companions,
                    scheduled_time,
                    location,
                    reason: Some(truncate_chars(clause, 90)),
                    latest_update: Some(truncate_chars(clause, 90)),
                    evidence_floors: vec![turn.floor],
                    witnesses,
                    last_updated_floor: turn.floor,
                });
                next_turn_event_seq += 1;
            }
        }
    }

    let mut active_events = Vec::new();
    let mut resolved_events = Vec::new();
    for ev in events {
        if ev.status == EpisodicEventStatus::Resolved {
            resolved_events.push(ev);
        } else {
            active_events.push(ev);
        }
    }

    // Sort active events: InProgress first, then Pending, then newest floor first.
    active_events.sort_by(|a, b| {
        let rank = |s: EpisodicEventStatus| match s {
            EpisodicEventStatus::InProgress => 0u8,
            EpisodicEventStatus::Pending => 1u8,
            EpisodicEventStatus::Resolved => 2u8,
        };
        rank(a.status)
            .cmp(&rank(b.status))
            .then_with(|| b.last_updated_floor.cmp(&a.last_updated_floor))
            .then_with(|| a.id.cmp(&b.id))
    });

    EpisodicExtractionResult {
        active_events,
        resolved_events,
    }
}

fn event_matches_scene_actors(ev: &EpisodicEvent, scene_keys: &BTreeSet<String>) -> bool {
    if scene_keys.is_empty() {
        return false;
    }
    if let Some(ref init) = ev.initiator {
        if scene_keys.contains(&normalize_key(init)) {
            return true;
        }
    }
    ev.targets
        .iter()
        .chain(ev.companions.iter())
        .chain(ev.witnesses.iter())
        .any(|a| scene_keys.contains(&normalize_key(a)))
}

fn format_event_line(ev: &EpisodicEvent, latest_cap_chars: usize) -> String {
    let mut segments: Vec<String> = Vec::new();
    let init = ev.initiator.as_deref().unwrap_or("未明");
    let targets = if ev.targets.is_empty() {
        "相关方".to_string()
    } else {
        ev.targets.join("、")
    };
    let mut party_str = format!("发起者：{init} → 对象：{targets}");
    if !ev.companions.is_empty() {
        party_str.push_str(&format!("（同行：{}）", ev.companions.join("、")));
    }
    segments.push(party_str);

    let mut where_when = Vec::new();
    if let Some(ref loc) = ev.location {
        where_when.push(format!("地点：{loc}"));
    }
    if let Some(ref tm) = ev.scheduled_time {
        where_when.push(format!("时间：{tm}"));
    }
    if !where_when.is_empty() {
        segments.push(where_when.join(" · "));
    }

    if let Some(ref upd) = ev.latest_update {
        segments.push(format!("进展：{}", truncate_chars(upd, latest_cap_chars)));
    }
    if !ev.evidence_floors.is_empty() {
        let floors_str = ev
            .evidence_floors
            .iter()
            .map(|f| f.to_string())
            .collect::<Vec<_>>()
            .join("/");
        segments.push(format!("证据：第{floors_str}幕"));
    }

    format!(
        "- [{}·{}] {} | {}",
        ev.kind.label_zh(),
        ev.status.label_zh(),
        ev.title,
        segments.join(" | ")
    )
}

/// Render a compact `@D1` episodic continuity cue strictly capped at `<= 800` tokens.
/// Returns `(String::new(), 0, Vec::new())` when no active events exist.
pub fn render_episodic_memory_cue(
    events: &[EpisodicEvent],
    current_scene_actors: &[String],
    max_tokens: usize,
) -> (String, usize, Vec<EpisodicEvent>) {
    let mut active: Vec<EpisodicEvent> = events
        .iter()
        .filter(|e| e.status != EpisodicEventStatus::Resolved)
        .cloned()
        .collect();
    if active.is_empty() {
        return (String::new(), 0, Vec::new());
    }

    let effective_max = if max_tokens == 0 {
        EPISODIC_CUE_DEFAULT_MAX_TOKENS
    } else {
        max_tokens.min(EPISODIC_CUE_HARD_MAX_TOKENS)
    };

    let scene_keys: BTreeSet<String> = current_scene_actors
        .iter()
        .map(|s| normalize_key(s))
        .filter(|s| !s.is_empty())
        .collect();

    active.sort_by(|a, b| {
        let a_hit = event_matches_scene_actors(a, &scene_keys);
        let b_hit = event_matches_scene_actors(b, &scene_keys);
        let rank = |s: EpisodicEventStatus| match s {
            EpisodicEventStatus::InProgress => 0u8,
            EpisodicEventStatus::Pending => 1u8,
            EpisodicEventStatus::Resolved => 2u8,
        };
        rank(a.status)
            .cmp(&rank(b.status))
            .then_with(|| b_hit.cmp(&a_hit))
            .then_with(|| b.last_updated_floor.cmp(&a.last_updated_floor))
            .then_with(|| a.id.cmp(&b.id))
    });

    const HEADER: &str = "[近期情节线索参考（自动提取自剧情摘要与未决约定，仅供连贯性参考；若与最新正文原文存在出入，一律以最新正文为准）]";
    let mut lines: Vec<String> = vec![HEADER.to_string()];
    let mut included: Vec<EpisodicEvent> = Vec::new();

    for ev in active {
        let candidate_line = format_event_line(&ev, 72);
        let mut trial = lines.join("\n");
        trial.push('\n');
        trial.push_str(&candidate_line);
        let trial_tokens = estimate_domain_tokens(&trial);
        if trial_tokens <= effective_max {
            lines.push(candidate_line);
            included.push(ev);
        } else if included.is_empty() {
            // Ensure at least the highest-priority event fits within `effective_max`.
            let compact_line = format_event_line(&ev, 28);
            let mut compact_trial = format!("{HEADER}\n{compact_line}");
            if estimate_domain_tokens(&compact_trial) > effective_max {
                let target_chars = (effective_max * 3) / 2;
                compact_trial = truncate_chars(&compact_trial, target_chars.max(48));
            }
            let toks = estimate_domain_tokens(&compact_trial);
            return (compact_trial, toks, vec![ev]);
        } else {
            break;
        }
    }

    if included.is_empty() {
        return (String::new(), 0, Vec::new());
    }
    let rendered = lines.join("\n");
    let tokens = estimate_domain_tokens(&rendered);
    (rendered, tokens, included)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::stage::resource_ledger::LedgerObligationKind;

    #[test]
    fn extract_inline_summary_tag_parses_single_and_multiple_blocks() {
        let raw = "正文段落。\n<summary>第22幕：林晚邀请沈舟今晚八点去二楼茶室详谈。</summary>\n尾声。";
        assert_eq!(
            extract_inline_summary_tag(raw).as_deref(),
            Some("第22幕：林晚邀请沈舟今晚八点去二楼茶室详谈。")
        );
        assert_eq!(extract_inline_summary_tag("无摘要标签"), None);
    }

    #[test]
    fn multi_floor_invitation_arc_tracks_initiator_companion_and_in_progress_status() {
        let known = vec!["林晚".into(), "沈舟".into(), "苏禾".into()];
        let turns = vec![
            EpisodicTurnSignal {
                node_id: "n22".into(),
                floor: 22,
                user_input: None,
                summary_text: Some("林晚主动邀请沈舟今晚八点去二楼茶室详谈合作。".into()),
                assistant_prose: String::new(),
                scene_location: Some("庭院".into()),
                scene_time: None,
                present_actors: vec!["林晚".into(), "沈舟".into()],
            },
            EpisodicTurnSignal {
                node_id: "n27".into(),
                floor: 27,
                user_input: Some("我和苏禾一起抵达二楼茶室门外赴约。".into()),
                summary_text: Some("沈舟在苏禾陪同下抵达二楼茶室门外，准备赴林晚的约。".into()),
                assistant_prose: String::new(),
                scene_location: Some("二楼茶室".into()),
                scene_time: None,
                present_actors: vec!["沈舟".into(), "苏禾".into()],
            },
            EpisodicTurnSignal {
                node_id: "n28".into(),
                floor: 28,
                user_input: None,
                summary_text: Some("林晚推门迎上来，催促沈舟快进二楼茶室入座。".into()),
                assistant_prose: String::new(),
                scene_location: Some("二楼茶室".into()),
                scene_time: None,
                present_actors: vec!["林晚".into(), "沈舟".into(), "苏禾".into()],
            },
        ];

        let res = extract_branch_episodic_events(&EpisodicExtractionInput {
            player_name: "沈舟",
            known_actors: &known,
            commitments: &[],
            obligations: &[],
            turns: &turns,
            node_floor_map: &BTreeMap::new(),
        });

        assert_eq!(res.active_events.len(), 1, "should merge into 1 invitation arc");
        let ev = &res.active_events[0];
        assert_eq!(ev.kind, EpisodicEventKind::Invitation);
        assert_eq!(ev.status, EpisodicEventStatus::InProgress);
        assert_eq!(ev.initiator.as_deref(), Some("林晚"));
        assert!(ev.targets.contains(&"沈舟".to_string()));
        assert!(ev.companions.contains(&"苏禾".to_string()));
        assert_eq!(ev.evidence_floors, vec![22, 27, 28]);

        let (cue, tokens, included) =
            render_episodic_memory_cue(&res.active_events, &["林晚".into(), "沈舟".into()], 600);
        assert!(!cue.is_empty());
        assert!(tokens > 0 && tokens <= 800);
        assert_eq!(included.len(), 1);
        assert!(cue.contains("发起者：林晚"));
        assert!(cue.contains("苏禾"));
        assert!(cue.contains("22/27/28"));
    }

    #[test]
    fn settled_obligation_and_empty_branch_emit_zero_tokens() {
        let mut floor_map = BTreeMap::new();
        floor_map.insert("n5".into(), 5);
        floor_map.insert("n9".into(), 9);
        let settled_ob = LedgerObligation {
            id: "ob_1".into(),
            title: "酒庄货款借据".into(),
            kind: LedgerObligationKind::Debt,
            creditor: "霍华德".into(),
            debtor: "沈舟".into(),
            unit: "G".into(),
            scale: 0,
            remaining: LedgerQuantityState::Known { amount: 0, scale: 0 },
            settled_total: 300_000,
            due_hint: Some("月底前".into()),
            status: LedgerObligationStatus::Fulfilled,
            extinguishes_rule_ids: Vec::new(),
            extinguishes_agenda_tags: Vec::new(),
            evidence_note: "已全额结清".into(),
            created_at_node_id: Some("n5".into()),
            updated_at_node_id: Some("n9".into()),
        };

        let res = extract_branch_episodic_events(&EpisodicExtractionInput {
            player_name: "沈舟",
            known_actors: &["霍华德".into()],
            commitments: &[],
            obligations: &[settled_ob],
            turns: &[],
            node_floor_map: &floor_map,
        });

        assert!(res.active_events.is_empty());
        assert_eq!(res.resolved_events.len(), 1);
        let (cue, tokens, included) = render_episodic_memory_cue(&res.active_events, &[], 600);
        assert!(cue.is_empty());
        assert_eq!(tokens, 0);
        assert!(included.is_empty());
    }

    #[test]
    fn p0_1_extract_inline_summary_tag_ignores_details_foldouts_and_keeps_top_level_summary() {
        let only_details = "正文段落。\n<details><summary>点击展开角色状态</summary><div>好感：60</div></details>";
        assert_eq!(
            extract_inline_summary_tag(only_details),
            None,
            "<details><summary> UI foldout must NEVER be extracted as a story summary"
        );

        let nested_and_real = "正文。\n<details open><summary>折叠状态栏</summary><details><summary>子面板</summary>内容</details></details>\n<summary>实际剧情总结：林晚在港口交出密信。</summary>";
        assert_eq!(
            extract_inline_summary_tag(nested_and_real).as_deref(),
            Some("实际剧情总结：林晚在港口交出密信。"),
            "top-level story <summary> must be extracted cleanly without mixing in foldout labels"
        );

        let nya_recap = "<details><summary>角色卡片</summary>x</details>\n<summary_nya~>第12幕：确认线索。</summary_nya~>";
        assert_eq!(
            extract_inline_summary_tag(nya_recap).as_deref(),
            Some("第12幕：确认线索。")
        );
    }

    #[test]
    fn p0_2_same_initiator_distinct_targets_locations_and_schedules_never_false_merge() {
        let known = vec!["林晚".into(), "沈舟".into(), "苏禾".into()];
        let turns = vec![
            EpisodicTurnSignal {
                node_id: "n5".into(),
                floor: 5,
                user_input: None,
                summary_text: Some("林晚邀请沈舟周一去餐厅共进晚餐。".into()),
                assistant_prose: String::new(),
                scene_location: None,
                scene_time: None,
                present_actors: vec!["林晚".into(), "沈舟".into()],
            },
            EpisodicTurnSignal {
                node_id: "n8".into(),
                floor: 8,
                user_input: None,
                summary_text: Some("林晚邀请苏禾周五去图书馆查资料。".into()),
                assistant_prose: String::new(),
                scene_location: None,
                scene_time: None,
                present_actors: vec!["林晚".into(), "苏禾".into()],
            },
        ];

        let res = extract_branch_episodic_events(&EpisodicExtractionInput {
            player_name: "沈舟",
            known_actors: &known,
            commitments: &[],
            obligations: &[],
            turns: &turns,
            node_floor_map: &BTreeMap::new(),
        });

        assert_eq!(
            res.active_events.len(),
            2,
            "same initiator with distinct targets/locations/schedules MUST stay 2 separate events, got: {:?}",
            res.active_events
        );
        let has_restaurant = res.active_events.iter().any(|e| {
            e.initiator.as_deref() == Some("林晚")
                && e.targets.contains(&"沈舟".to_string())
                && e.location.as_deref() == Some("餐厅")
                && e.scheduled_time.as_deref() == Some("周一")
        });
        let has_library = res.active_events.iter().any(|e| {
            e.initiator.as_deref() == Some("林晚")
                && e.targets.contains(&"苏禾".to_string())
                && e.location.as_deref() == Some("图书馆")
                && e.scheduled_time.as_deref() == Some("周五")
        });
        assert!(has_restaurant, "missing Monday restaurant invitation: {:?}", res.active_events);
        assert!(has_library, "missing Friday library invitation: {:?}", res.active_events);
    }
}
