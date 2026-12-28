//! Pure helper functions for Theater prompt assembly wiring, output/MVU parsing, lorebooks, and CG prompts.

use std::collections::HashMap;

use super::*;

pub(super) fn extract_clean_turn_prose_for_cg(turn: &TheaterTurn) -> String {
    turn.beats
        .iter()
        .map(|b| {
            let (without_think, _) = extract_thinking_blocks(&b.display_text);
            let without_status = strip_status_blocks_for_prompt(&without_think);
            without_status.trim().to_string()
        })
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

pub(super) fn build_deterministic_cg_prompt(
    card: &CharacterCard,
    turn: &TheaterTurn,
    scene_tag: Option<&str>,
    lighting: Option<&str>,
    style_prefix: &str,
) -> String {
    let cleaned_prose = extract_clean_turn_prose_for_cg(turn);
    let prefix = if style_prefix.trim().is_empty() {
        "High-quality Japanese anime light novel illustration, painterly cinematic lighting, no text, no speech bubbles, no UI."
    } else {
        style_prefix.trim()
    };
    let char_bio: String = card.description.trim().chars().take(220).collect();
    let moment_excerpt: String = cleaned_prose.chars().take(480).collect();
    format!(
        "{prefix} Character: {name} ({char_bio}). Scene: {scene}. Lighting: {light}. Moment: {moment_excerpt}",
        name = card.name,
        scene = scene_tag.unwrap_or("story scene"),
        light = lighting.unwrap_or("cinematic"),
    )
}

pub(super) fn load_card_reference_image(
    card: &CharacterCard,
    emotion: Option<&str>,
) -> Option<ReferenceImageInput> {
    const MAX_REF_BYTES: u64 = 8 * 1024 * 1024;
    let candidate_path = emotion
        .and_then(|emo| card.expression_sprites.get(&emo.to_ascii_lowercase()))
        .or_else(|| card.avatar_path.as_ref())?;
    let path = Path::new(candidate_path);
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_REF_BYTES {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    let (mime_type, ext) = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        ("image/png", "png")
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        ("image/jpeg", "jpg")
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        ("image/webp", "webp")
    } else {
        return None;
    };
    Some(ReferenceImageInput {
        slot_id: "card_portrait".into(),
        file_name: format!("character_ref.{ext}"),
        mime_type,
        bytes,
    })
}

pub(super) fn emit_theater_event(
    event_bus: &EventBus,
    kind: EventKind,
    status: OperationStatus,
    payload: Value,
) {
    event_bus.emit_object(
        ObjectEvent::new(new_protocol_id("evt"), "runtime.theater", kind)
            .with_status(status)
            .with_payload(payload),
    );
}

pub(super) const MIN_LOREBOOK_SCAN_WINDOW: usize = 24;
pub(super) const MAX_LOREBOOK_SCAN_WINDOW: usize = 120;

/// Compute the required history-message scan window across the preset default, active
/// standalone worldbooks, and enabled per-entry `scan_depth` overrides, clamped to
/// `[MIN_LOREBOOK_SCAN_WINDOW, MAX_LOREBOOK_SCAN_WINDOW]`.
pub(super) fn compute_effective_lorebook_scan_window(
    preset: &TheaterPreset,
    card: &CharacterCard,
    worldbooks: &[Worldbook],
) -> usize {
    let mut max_depth = preset.lorebook_scan_depth;
    for entry in &card.lorebook {
        if entry.enabled {
            if let Some(depth) = entry.scan_depth {
                max_depth = max_depth.max(depth);
            }
        }
    }
    for wb in worldbooks {
        if wb.entries.is_empty() {
            continue;
        }
        if wb.scan_depth > 0 {
            max_depth = max_depth.max(wb.scan_depth);
        }
        for entry in &wb.entries {
            if entry.enabled {
                if let Some(depth) = entry.scan_depth {
                    max_depth = max_depth.max(depth);
                }
            }
        }
    }
    max_depth.clamp(MIN_LOREBOOK_SCAN_WINDOW, MAX_LOREBOOK_SCAN_WINDOW)
}

fn clean_text_for_lorebook_scan(raw: &str) -> String {
    static STYLE_SCRIPT_BLOCK_RE: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| {
            regex::Regex::new(r"(?is)<(?:style|script)\b[^>]*>[\s\S]*?</(?:style|script)\s*>")
                .expect("valid lorebook style/script strip regex")
        });
    static HTML_TAG_RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"(?is)<[^>]+>").expect("valid lorebook html strip regex")
    });

    let mut text = if raw.contains('<') {
        STYLE_SCRIPT_BLOCK_RE.replace_all(raw, "").into_owned()
    } else {
        raw.to_string()
    };
    text = strip_status_blocks_for_prompt(&text);
    if text.contains('<') {
        text = HTML_TAG_RE.replace_all(&text, "").into_owned();
    }
    text.trim().to_string()
}

pub(super) fn build_turn_text_windows(turns: &[TheaterTurn], max_turns: usize) -> Vec<String> {
    turns
        .iter()
        .rev()
        .take(max_turns)
        .rev()
        .map(|turn| {
            if let Some(input) = &turn.user_input {
                clean_text_for_lorebook_scan(input)
            } else {
                turn.beats
                    .iter()
                    .map(|b| clean_text_for_lorebook_scan(&b.display_text))
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join("\n")
            }
        })
        .collect()
}

pub(super) fn forbidden_name_tokens(name: &str) -> Vec<String> {
    let mut out = Vec::new();
    let trimmed = name.trim();
    if !trimmed.is_empty() {
        out.push(trimmed.to_string());
    }
    for part in trimmed.split(['(', ')', '（', '）', '·', ' ']) {
        let p = part.trim();
        if p.chars().count() >= 2 && !out.iter().any(|existing| existing == p) {
            out.push(p.to_string());
        }
    }
    out
}

pub(super) fn take_next_ndjson_object(pending: &mut String) -> Option<String> {
    loop {
        let trimmed_len = pending.len() - pending.trim_start().len();
        if trimmed_len > 0 {
            pending.drain(..trimmed_len);
        }
        if pending.is_empty() {
            return None;
        }
        if pending.starts_with("```") {
            if let Some(nl) = pending.find('\n') {
                pending.drain(..=nl);
                continue;
            }
            return None;
        }
        if !pending.starts_with('{') {
            if let Some(next_brace) = pending.find('{') {
                pending.drain(..next_brace);
                continue;
            }
            pending.clear();
            return None;
        }
        let Ok(Some(len)) = complete_json_object_len(pending) else {
            return None;
        };
        let obj = pending[..len].to_string();
        pending.drain(..len);
        return Some(obj);
    }
}

pub(super) fn extract_sparks_from_value(val: &Value, sparks: &mut Vec<String>) {
    if let Some(arr) = val.get("actions").and_then(Value::as_array) {
        *sparks = arr
            .iter()
            .filter_map(Value::as_str)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .take(3)
            .collect();
    }
}

pub(super) fn resolve_model_profile(
    catalog: &TheaterCatalog,
    provider: &str,
    model: &str,
) -> Option<TheaterModelProfile> {
    let prov = provider.trim();
    let mod_id = model.trim();
    if mod_id.is_empty() {
        return None;
    }
    if !prov.is_empty() {
        if let Some(found) = catalog.model_profiles.iter().find(|p| {
            !p.provider.trim().is_empty()
                && p.provider.trim().eq_ignore_ascii_case(prov)
                && p.model.trim().eq_ignore_ascii_case(mod_id)
        }) {
            return Some(found.clone());
        }
    }
    catalog
        .model_profiles
        .iter()
        .find(|p| p.provider.trim().is_empty() && p.model.trim().eq_ignore_ascii_case(mod_id))
        .cloned()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CardNativeUserProfile {
    pub source: String,
    pub detected_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum NameCandidateStatus {
    Concrete(String),
    DynamicPlaceholder,
    Rejected,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum NameExtractOutcome {
    Found(String),
    ExplicitDynamic,
    None,
}

fn is_dynamic_protagonist_placeholder(candidate: &str) -> bool {
    let trimmed = candidate.trim();
    if trimmed.is_empty() {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    if trimmed.contains("{{")
        || trimmed.contains("}}")
        || lower.contains("<user>")
        || lower.contains("<char>")
    {
        return true;
    }
    if matches!(
        trimmed,
        "主角"
            | "玩家"
            | "女主"
            | "男主"
            | "女主角"
            | "男主角"
            | "主人公"
            | "用户"
            | "未知"
            | "待定"
            | "未定"
            | "自定义"
            | "自定"
            | "无名"
            | "无名氏"
            | "无"
            | "暂无"
            | "略"
            | "默认"
            | "本人"
            | "自己"
            | "你"
            | "我"
            | "他"
            | "她"
    ) {
        return true;
    }
    if matches!(
        lower.as_str(),
        "user"
            | "player"
            | "protagonist"
            | "mc"
            | "unknown"
            | "custom"
            | "tbd"
            | "none"
            | "null"
            | "n/a"
            | "default"
            | "anonymous"
            | "unnamed"
            | "self"
            | "you"
    ) {
        return true;
    }
    const DYNAMIC_SUBSTRS: &[&str] = &[
        "自定义",
        "自行",
        "自拟",
        "填报",
        "待定",
        "未定",
        "未知",
        "由用户",
        "由玩家",
    ];
    DYNAMIC_SUBSTRS.iter().any(|kw| trimmed.contains(kw))
}

fn is_section_metadata_or_generic_role_name(candidate: &str) -> bool {
    let trimmed = candidate.trim();
    if trimmed.is_empty() {
        return true;
    }
    const EXACT_CJK_BLOCKLIST: &[&str] = &[
        "设定",
        "档案",
        "基础信息",
        "基本信息",
        "信息",
        "资料",
        "介绍",
        "背景",
        "人设",
        "面板",
        "状态",
        "身份",
        "卡",
        "说明",
        "模板",
        "概览",
        "档案卡",
        "属性",
        "详情",
        "配置",
        "指南",
        "基础",
        "核心",
        "简介",
        "视角",
        "人物",
        "角色",
        "条目",
        "词条",
        "规则",
        "机制",
        "协议",
        "系统",
        "摘要",
        "总结",
        "备注",
        "注释",
        "常驻",
        "示例",
        "样本",
        "测试",
        "标题",
        "名称",
        "姓名",
        "名字",
        "称呼",
        "全名",
        "真名",
        "本名",
        "线",
        "路线",
        "分支",
        "开局",
        "开场",
        "主线",
        "支线",
        "男性",
        "女性",
        "男",
        "女",
        "少爷",
        "大小姐",
        "太后",
        "女帝",
        "皇帝",
        "太子",
        "公主",
        "皇子",
        "师尊",
        "弟子",
        "勇者",
        "骑士",
        "魔王",
        "人类",
        "魅魔",
        "学生",
        "少年",
        "少女",
        "青年",
        "男孩",
        "女孩",
        "男子",
        "女子",
        "普通人",
        "穿越者",
        "冒险者",
        "旅人",
        "老师",
        "医生",
        "奴隶",
        "仆人",
        "女仆",
        "管家",
        "一名",
        "一个",
        "一位",
        "某人",
        "某个",
        "年轻",
        "性别",
        "年龄",
        "身高",
        "体重",
        "外貌",
        "性格",
        "职业",
        "种族",
        "境界",
        "修为",
        "体质",
        "血脉",
        "技能",
        "武器",
        "装备",
        "爱好",
        "弱点",
        "经历",
        "关系",
        "住处",
        "居所",
    ];
    if EXACT_CJK_BLOCKLIST.contains(&trimmed) {
        return true;
    }

    const CJK_METADATA_SUBSTRS: &[&str] = &[
        "设定",
        "档案",
        "信息",
        "资料",
        "介绍",
        "背景",
        "人设",
        "面板",
        "状态",
        "身份",
        "说明",
        "模板",
        "概览",
        "属性",
        "详情",
        "配置",
        "指南",
        "基础",
        "基本",
        "简介",
        "视角",
        "规则",
        "机制",
        "协议",
        "摘要",
        "备注",
        "词条",
        "条目",
        "示例",
        "默认",
        "常驻",
        "姓名",
        "名字",
        "名称",
        "称呼",
        "角色",
        "人物",
        "玩家",
        "主角",
        "女主",
        "男主",
        "用户",
        "路线",
        "分支",
        "开局",
        "开场",
    ];
    if CJK_METADATA_SUBSTRS.iter().any(|kw| trimmed.contains(kw)) {
        return true;
    }

    const CJK_ROLE_PREFIXES: &[&str] = &[
        "一名", "一个", "一位", "某个", "年轻", "普通", "人类", "帝国",
    ];
    if CJK_ROLE_PREFIXES.iter().any(|p| trimmed.starts_with(p)) {
        return true;
    }

    const CJK_ROLE_SUFFIXES: &[&str] = &[
        "太后", "女帝", "皇帝", "太子", "公主", "皇子", "师尊", "弟子", "勇者", "骑士", "魔王",
        "学生", "少年", "少女", "魅魔", "女仆", "奴隶", "少爷", "小姐",
    ];
    if CJK_ROLE_SUFFIXES.iter().any(|s| trimmed.ends_with(s)) {
        return true;
    }

    const ASCII_BLOCKLIST: &[&str] = &[
        "user",
        "player",
        "protagonist",
        "mc",
        "hero",
        "heroine",
        "unknown",
        "custom",
        "tbd",
        "none",
        "null",
        "default",
        "anonymous",
        "unnamed",
        "profile",
        "info",
        "information",
        "setting",
        "settings",
        "status",
        "sheet",
        "card",
        "template",
        "overview",
        "detail",
        "details",
        "config",
        "guide",
        "bio",
        "background",
        "identity",
        "basic",
        "meta",
        "data",
        "stats",
        "attribute",
        "attributes",
        "description",
        "character",
        "persona",
        "summary",
        "male",
        "female",
        "boy",
        "girl",
        "man",
        "woman",
        "human",
        "elf",
        "demon",
        "succubus",
        "student",
        "prince",
        "princess",
        "empress",
        "emperor",
        "knight",
        "traveler",
        "adventurer",
        "orphan",
        "maid",
        "servant",
        "master",
        "lord",
        "lady",
        "example",
        "sample",
        "test",
        "route",
        "branch",
        "opening",
        "name",
        "title",
        "role",
    ];
    const ASCII_STOPWORDS: &[&str] = &[
        "a", "an", "the", "of", "is", "are", "was", "were", "be", "to", "in", "on", "at", "for",
        "from", "with", "by", "or", "and", "as", "your", "my", "his", "her", "this", "that",
        "who", "young", "old", "new",
    ];

    let lower = trimmed.to_ascii_lowercase();
    if ASCII_BLOCKLIST.contains(&lower.as_str()) {
        return true;
    }
    if lower.is_ascii() {
        for word in lower.split_whitespace() {
            if ASCII_BLOCKLIST.contains(&word) || ASCII_STOPWORDS.contains(&word) {
                return true;
            }
        }
    }
    false
}

fn strip_outer_name_decorations(raw: &str) -> &str {
    let mut s = raw.trim();
    loop {
        let before = s;
        if let Some(inner) = s.strip_prefix("**").and_then(|x| x.strip_suffix("**")) {
            s = inner.trim();
        }
        for (l, r) in [
            ('"', '"'),
            ('\'', '\''),
            ('“', '”'),
            ('「', '」'),
            ('『', '』'),
            ('《', '》'),
            ('【', '】'),
            ('(', ')'),
            ('（', '）'),
        ] {
            if s.starts_with(l) && s.ends_with(r) && s.len() > l.len_utf8() + r.len_utf8() {
                let inner = &s[l.len_utf8()..s.len() - r.len_utf8()];
                // Only unwrap balanced single pairs (do not turn `(a) (b)` into `a) (b`).
                if !inner.contains(l) && !inner.contains(r) {
                    s = inner.trim();
                }
            }
        }
        if s == before {
            break;
        }
    }
    s
}

fn primary_name_segment(raw: &str) -> &str {
    let trimmed = strip_outer_name_decorations(raw);
    if trimmed.is_empty() {
        return "";
    }
    // Preserve leading template expressions like `{{user}}` intact so dynamic detection triggers.
    if trimmed.starts_with("{{") || trimmed.starts_with('<') {
        return trimmed;
    }
    let mut end = trimmed.len();
    for (idx, ch) in trimmed.char_indices() {
        if matches!(
            ch,
            '(' | '（' | '|' | '｜' | '/' | '、' | ',' | '，' | ';' | '；' | '。' | '!' | '！' | '?' | '？' | '\t' | '—'
        ) {
            if idx > 0 {
                end = idx;
                break;
            }
        }
        if ch == '-'
            && (trimmed[idx..].starts_with("--")
                || (idx > 0
                    && trimmed[..idx].ends_with(' ')
                    && trimmed[idx + 1..].starts_with(' ')))
        {
            end = idx;
            break;
        }
    }
    strip_outer_name_decorations(&trimmed[..end])
}

fn classify_protagonist_name_value(raw: &str) -> NameCandidateStatus {
    use std::sync::OnceLock;
    static PURE_HAN_NAME_RE: OnceLock<regex::Regex> = OnceLock::new();
    static PURE_LATIN_NAME_RE: OnceLock<regex::Regex> = OnceLock::new();

    let raw_trimmed = raw.trim();
    if raw_trimmed.is_empty() {
        return NameCandidateStatus::Rejected;
    }

    let primary = primary_name_segment(raw_trimmed);
    if is_dynamic_protagonist_placeholder(primary)
        || (primary.is_empty() && is_dynamic_protagonist_placeholder(raw_trimmed))
    {
        return NameCandidateStatus::DynamicPlaceholder;
    }
    if primary.is_empty() {
        return NameCandidateStatus::Rejected;
    }

    // Reject markup, punctuation, underscores, or digits (e.g. `Player_01`, `角色1`, `MC1`).
    if primary.chars().any(|ch| {
        ch.is_ascii_digit()
            || matches!(
                ch,
                '<' | '>' | '{' | '}' | '[' | ']' | '(' | ')' | ':' | '：' | '=' | '#' | '*' | '_' | '\\' | '/'
            )
    }) {
        return NameCandidateStatus::Rejected;
    }

    if is_section_metadata_or_generic_role_name(primary) {
        return NameCandidateStatus::Rejected;
    }

    let han_re = PURE_HAN_NAME_RE
        .get_or_init(|| regex::Regex::new(r"^[\p{Han}]{2,4}(?:[·・][\p{Han}]{2,4})?$").unwrap());
    if han_re.is_match(primary) {
        return NameCandidateStatus::Concrete(primary.to_string());
    }

    let latin_re = PURE_LATIN_NAME_RE.get_or_init(|| {
        regex::Regex::new(r"^[A-Za-z][A-Za-z'-]{1,15}(?: [A-Za-z][A-Za-z'-]{1,15}){0,2}$").unwrap()
    });
    if primary.len() <= 28 && latin_re.is_match(primary) {
        let words: Vec<&str> = primary.split(' ').collect();
        if words.len() == 1 || words[0].chars().next().is_some_and(|c| c.is_ascii_uppercase()) {
            return NameCandidateStatus::Concrete(primary.to_string());
        }
    }

    NameCandidateStatus::Rejected
}

fn extract_protagonist_name_from_body(text: &str) -> NameExtractOutcome {
    use std::sync::OnceLock;
    static EXPLICIT_FIELD_RE: OnceLock<regex::Regex> = OnceLock::new();
    static PIPE_PROTAG_RE: OnceLock<regex::Regex> = OnceLock::new();
    static BRACKET_PROTAG_RE: OnceLock<regex::Regex> = OnceLock::new();
    static HEADING_ARCHIVE_RE: OnceLock<regex::Regex> = OnceLock::new();
    static ROLEPLAY_PROTAG_RE: OnceLock<regex::Regex> = OnceLock::new();

    // 1. Explicit player-owned name fields (checked first, in document order).
    // CJK labels must not be preceded by a Han char / ASCII word char (excludes `母亲姓名:`, `女主名字:`);
    // ASCII labels must sit at line start after optional whitespace / Markdown bullets / bold.
    let explicit_field_re = EXPLICIT_FIELD_RE.get_or_init(|| {
        regex::Regex::new(
            r"(?im)(?:(?:^|[\r\n\s\-•*·>|｜，,。；;：:【\[（(])(?:\*{0,2})(?:角色姓名|角色名称|主角名称|主角名|玩家名称|玩家名|姓名|名字|全名|真名|本名)(?:\*{0,2})\s*[:：]|(?:^|[\r\n])[\s\-•*·>#\[]*(?:\*{0,2})(?:full\s+name|chinese\s+name|character\s+name|name)(?:\*{0,2})\s*[:：])[ \t]*([^\r\n]*)",
        )
        .unwrap()
    });

    for caps in explicit_field_re.captures_iter(text) {
        let Some(m) = caps.get(1) else {
            continue;
        };
        let raw_val = m.as_str().trim();
        if raw_val.is_empty() {
            continue;
        }
        match classify_protagonist_name_value(raw_val) {
            NameCandidateStatus::Concrete(name) => return NameExtractOutcome::Found(name),
            NameCandidateStatus::DynamicPlaceholder => return NameExtractOutcome::ExplicitDynamic,
            NameCandidateStatus::Rejected => {
                // Stop on the first non-empty explicit name field so multi-character entries
                // (e.g. `角色一: {{user}}` followed by `角色二: 顾凛`) never steal an NPC's name.
                return NameExtractOutcome::None;
            }
        }
    }

    // 2. Structured player-owned headings & roleplay framing (`王仇｜主角｜{{user}}`, `【主角：林秋】`,
    //    `# 主角档案 林秋`, `你扮演林秋`, `扮演主角林秋`).
    let pipe_re = PIPE_PROTAG_RE.get_or_init(|| {
        regex::Regex::new(r"(?m)^[ \t]*([^\r\n|｜]{2,20})[ \t]*[｜|][ \t]*主角[ \t]*[｜|][ \t]*\{\{\s*user\s*\}\}")
            .unwrap()
    });
    let bracket_re = BRACKET_PROTAG_RE
        .get_or_init(|| regex::Regex::new(r"【主角[：:]\s*([^】\r\n]{1,24})\s*】").unwrap());
    let heading_re = HEADING_ARCHIVE_RE
        .get_or_init(|| regex::Regex::new(r"(?m)^[ \t]*#+\s*主角档案\s+([^\r\n]{1,24})").unwrap());
    let roleplay_re = ROLEPLAY_PROTAG_RE.get_or_init(|| {
        regex::Regex::new(
            r"(?:你扮演主角|扮演主角|你扮演)\s*[「『“\x22《]?([\p{Han}]{2,4}|[A-Z][A-Za-z'-]{1,15}(?: [A-Z][A-Za-z'-]{1,15})?)[」』”\x22》]?(?:$|[，,。；;！!？?（(\s|｜\r\n])",
        )
        .unwrap()
    });

    for re in [pipe_re, bracket_re, heading_re, roleplay_re] {
        for caps in re.captures_iter(text) {
            if let Some(m) = caps.get(1) {
                match classify_protagonist_name_value(m.as_str()) {
                    NameCandidateStatus::Concrete(name) => return NameExtractOutcome::Found(name),
                    NameCandidateStatus::DynamicPlaceholder => {
                        return NameExtractOutcome::ExplicitDynamic
                    }
                    NameCandidateStatus::Rejected => {}
                }
            }
        }
    }

    NameExtractOutcome::None
}

fn extract_protagonist_name_from_title(title: &str) -> Option<String> {
    use std::sync::OnceLock;
    static TITLE_PATTERNS: OnceLock<Vec<regex::Regex>> = OnceLock::new();
    let trimmed = title.trim();
    if trimmed.is_empty() {
        return None;
    }
    let patterns = TITLE_PATTERNS.get_or_init(|| {
        [
            r"^【主角[：:]\s*([^】]{1,24})\s*】$",
            r"^#+\s*主角档案\s+([^\r\n]{1,24})$",
            r"^([^\r\n|｜]{2,20})\s*[｜|]\s*主角(?:\s*[｜|]\s*\{\{\s*user\s*\}\})?$",
            r"(?i)^(?:S\d+\s*)?主角\s*[：:·\-_\s]?\s*([^\s（(）)|｜【】\[\]]{2,20})(?:\s*[（(｜|]|$)",
        ]
        .iter()
        .filter_map(|p| regex::Regex::new(p).ok())
        .collect()
    });
    for re in patterns {
        if let Some(caps) = re.captures(trimmed) {
            if let Some(m) = caps.get(1) {
                if let NameCandidateStatus::Concrete(name) =
                    classify_protagonist_name_value(m.as_str())
                {
                    return Some(name);
                }
            }
        }
    }
    None
}

fn extract_concrete_protagonist_name_for_entry(title: &str, content: &str) -> Option<String> {
    match extract_protagonist_name_from_body(content) {
        NameExtractOutcome::Found(name) => Some(name),
        NameExtractOutcome::ExplicitDynamic => None,
        NameExtractOutcome::None => extract_protagonist_name_from_title(title),
    }
}

fn extract_concrete_protagonist_name(text: &str) -> Option<String> {
    match extract_protagonist_name_from_body(text) {
        NameExtractOutcome::Found(name) => Some(name),
        NameExtractOutcome::ExplicitDynamic | NameExtractOutcome::None => None,
    }
}

/// Strictly read-only trigger check for a conditional (`constant == false`) lorebook entry
/// against the selected opening text. Never runs scripts, mutates temporal state, or expands
/// stateful macros.
fn conditional_entry_matches_opening(
    entry: &LorebookEntry,
    cleaned_opening: &str,
    char_name: &str,
) -> bool {
    if !entry.enabled || cleaned_opening.is_empty() {
        return false;
    }
    if entry.delay_until_recursion.is_some_and(|lvl| lvl > 0) {
        return false;
    }
    if entry.use_probability && entry.probability == 0 {
        return false;
    }
    if !entry.keys.iter().any(|k| !k.trim().is_empty()) {
        return false;
    }
    let mut probe = entry.clone();
    probe.constant = false;
    probe.use_probability = false;
    let empty_scores = std::collections::HashMap::new();
    let options = LorebookMatchOptions {
        current_turn: 0,
        default_scan_depth: None,
        roll_seed: 0,
        use_semantic: false,
        char_name: (!char_name.trim().is_empty()).then(|| char_name.trim().to_string()),
        user_name: None,
    };
    let budget = LorebookBudget {
        max_entries: 1,
        max_chars: usize::MAX,
        semantic_threshold: 1.0,
        recursive_depth: 0,
    };
    !crate::domain::stage::match_lorebook_entries_with_options(
        std::slice::from_ref(&probe),
        &[],
        cleaned_opening,
        &empty_scores,
        budget,
        options,
        None,
    )
    .is_empty()
}

/// Conservatively detect whether a character card ships its own built-in `{{user}}` /
/// protagonist profile (e.g. a female-protagonist card or fixed-identity worldbook entry),
/// excluding NPC heroine sheets, meta-rule entries, ability entries, and optional examples.
///
/// Convenience wrapper that evaluates conditional lorebook entries against `card.first_mes`
/// when present (opening 0). Prefer `detect_card_native_user_profile_for_opening` when a
/// specific opening greeting or imported opening turn is known.
pub(crate) fn detect_card_native_user_profile(
    card: &CharacterCard,
) -> Option<CardNativeUserProfile> {
    let default_opening = (!card.first_mes.trim().is_empty()).then_some(card.first_mes.as_str());
    detect_card_native_user_profile_for_opening(card, default_opening)
}

/// Opening-aware variant of `detect_card_native_user_profile`:
/// - Enabled `constant == true` protagonist entries qualify unconditionally for any opening.
/// - Enabled `constant == false` (conditional) protagonist entries ONLY qualify when
///   `opening_text` matches their trigger keys (regex `/.../`, case sensitivity, whole-word,
///   and `selective` + secondary keys).
/// - Opening-matched conditional entries take precedence over generic constant entries so
///   route-specific openings bind the matching route's protagonist.
/// - Strictly read-only: never executes scripts, mutates lorebook state, or double-expands macros.
pub(crate) fn detect_card_native_user_profile_for_opening(
    card: &CharacterCard,
    opening_text: Option<&str>,
) -> Option<CardNativeUserProfile> {
    use std::sync::OnceLock;
    static RULE_OR_NPC_TITLE_RE: OnceLock<regex::Regex> = OnceLock::new();
    static EXPLICIT_USER_TITLE_RE: OnceLock<regex::Regex> = OnceLock::new();
    static USER_BODY_TAG_RE: OnceLock<regex::Regex> = OnceLock::new();
    static PROFILE_FIELD_RE: OnceLock<regex::Regex> = OnceLock::new();
    static OPTIONAL_EXAMPLE_RE: OnceLock<regex::Regex> = OnceLock::new();
    static DESC_FIXED_PROTAG_RE: OnceLock<regex::Regex> = OnceLock::new();

    let rule_or_npc_re = RULE_OR_NPC_TITLE_RE.get_or_init(|| {
        regex::Regex::new(
            r"(?i)(规则|审查|机制|协议|指南|好感|关系|住处|阶段|支线|防媚|与\s*user|对\s*user|彩蛋女主|女主动线|女主档案|女主简介|\[绿灯[·.]女主\]|主角团|主动出击|攻略|反攻|小名|称呼|体质|外挂|能力|plan\s*b|mvu_plot|ejs)",
        )
        .unwrap()
    });
    let explicit_title_re = EXPLICIT_USER_TITLE_RE.get_or_init(|| {
        regex::Regex::new(
            r"(?i)(?:^[\s【\[\(（]*(?:\{\{\s*user\s*\}\}|user|user[_·\-\s]?(?:档案|设定|信息|人设|基础|基础信息|基本信息|身份|资料|profile)|user(?:\s*[（(][^）)]{1,14}[）)])+|玩家(?:[_·\-\s]?(?:设定|档案|信息|资料|人设|基础信息|基本信息|角色|身份))|主角(?:[_·\-\s]?(?:设定|档案|基础信息|基本信息|信息|资料|人设|身份|介绍|背景|面板|状态|档案卡|说明|概览))?|主角\s*[：:·]\s*[\p{Han}A-Za-z]{2,12}|主人公(?:[_·\-\s]?(?:设定|档案|基础信息|基本信息|资料|人设))?|(?:男|女)版\s*\{\{\s*user\s*\}\}|(?:男主|女主|女主角)(?:[_·\-\s]?(?:设定|档案|基础信息|基本信息|人设))|s\d+\s*主角[^\s（(]{1,8})(?:\s*[（(][^）)]{1,14}[）)])*[\s】\]\)）]*$|\{\{\s*user\s*\}\}\s*(?:档案|设定|身份|[·|｜])|\[二选一[^\]]*\]\s*\{\{\s*user\s*\}\})",
        )
        .unwrap()
    });
    let body_tag_re = USER_BODY_TAG_RE.get_or_init(|| {
        regex::Regex::new(
            r#"(?i)(?:<(?:role_user|sample_user|角色设定--\{\{\s*user\s*\}\})|<character_basic\s+character="(?:<user>|\{\{\s*user\s*\}\}|主角)")"#,
        )
        .unwrap()
    });
    let profile_field_re = PROFILE_FIELD_RE.get_or_init(|| {
        regex::Regex::new(
            r"(?i)(姓名|性别|年龄|身份|外貌|体型|背景|职业|身高|三围|罩杯|name\s*[:：]|age\s*[:：]|gender\s*[:：]|角色档案|基础信息|你是\{\{\s*user\s*\}\}|扮演主角|你扮演|家族|血脉|少爷|大小姐|太后|女帝|弟子|公主|皇子|皇帝)",
        )
        .unwrap()
    });
    let optional_example_re = OPTIONAL_EXAMPLE_RE.get_or_init(|| {
        regex::Regex::new(r"(这是示例主角|用自定义主角时以你填报的档案为准|忽略本条目)").unwrap()
    });
    let desc_fixed_re = DESC_FIXED_PROTAG_RE.get_or_init(|| {
        regex::Regex::new(
            r"(?i)(女性主角视角|女主视角|男性主角视角|男主视角|user\s*设定\s*[:：]|玩家设定\s*[:：]|主角设定\s*[:：]|【主角[：:][^\n】]{1,20}】|扮演主角[\p{Han}A-Za-z]{1,8}|你是\{\{\s*user\s*\}\}[，,]\s*\d+岁)",
        )
        .unwrap()
    });

    let cleaned_opening = opening_text
        .map(clean_text_for_lorebook_scan)
        .unwrap_or_default();

    // 1. Inspect enabled embedded lorebook entries:
    //    - Opening-matched conditional (`constant == false`) protagonist entries first (most specific).
    //    - Constant (`constant == true`) protagonist entries second (unconditional fallback).
    //    - Unmatched conditional entries are excluded so selecting an unrelated opening never
    //      binds another route's protagonist or strips external persona without an active entry.
    let mut matched_conditional: Vec<&LorebookEntry> = Vec::new();
    let mut constant_entries: Vec<&LorebookEntry> = Vec::new();

    for entry in card.lorebook.iter().filter(|e| e.enabled) {
        let title = entry.name.trim();
        let content = entry.content.trim();
        if content.is_empty() || optional_example_re.is_match(content) {
            continue;
        }
        if !title.is_empty() && rule_or_npc_re.is_match(title) {
            continue;
        }
        let title_matches = !title.is_empty() && explicit_title_re.is_match(title);
        let body_tag_matches = body_tag_re.is_match(content);
        if !((title_matches && profile_field_re.is_match(content)) || body_tag_matches) {
            continue;
        }
        if entry.constant {
            constant_entries.push(entry);
        } else if conditional_entry_matches_opening(entry, &cleaned_opening, &card.name) {
            matched_conditional.push(entry);
        }
    }

    if let Some(entry) = matched_conditional
        .into_iter()
        .chain(constant_entries)
        .next()
    {
        let title = entry.name.trim();
        let content = entry.content.trim();
        let detected_name = extract_concrete_protagonist_name_for_entry(title, content);
        let source = if title.is_empty() {
            "卡内世界书".to_string()
        } else {
            format!("世界书「{title}」")
        };
        return Some(CardNativeUserProfile {
            source,
            detected_name,
        });
    }

    // 2. Fallback: inspect card description / scenario for explicit fixed-protagonist framing.
    for (label, text) in [
        ("角色设定", card.description.as_str()),
        ("场景设定", card.scenario.as_str()),
    ] {
        if let Some(m) = desc_fixed_re.find(text) {
            let snippet: String = m.as_str().trim().chars().take(18).collect();
            return Some(CardNativeUserProfile {
                source: format!("{label}「{snippet}」"),
                detected_name: extract_concrete_protagonist_name(text),
            });
        }
    }

    // 3. Fallback: interactive opening / character-creator UI form matching the selected opening
    //    (supports both raw HTML `<input>`/`<select>`/`<textarea>` forms and compiled Vue/React
    //    SFC bundles such as `开局表单界面` / `[界面]角色创建` / `角色创建卡片`).
    //    Suppresses external global `personaDescription` while leaving `detected_name = None`
    //    so the user's preferred name or in-form custom input is never overwritten.
    if let Some(raw_opening) = opening_text.map(str::trim).filter(|s| !s.is_empty()) {
        if let Some(creator_source) =
            detect_interactive_opening_creator_for_opening(card, raw_opening)
        {
            return Some(CardNativeUserProfile {
                source: creator_source,
                detected_name: None,
            });
        }
    }

    None
}

fn regex_script_matches_raw_opening(find_regex: &str, raw_opening: &str) -> bool {
    let trimmed = find_regex.trim();
    if trimmed.is_empty() || raw_opening.is_empty() {
        return false;
    }
    if let Some(rest) = trimmed.strip_prefix('/') {
        if let Some(last_slash) = rest.rfind('/') {
            let pattern = &rest[..last_slash];
            let flags = &rest[last_slash + 1..];
            if !pattern.is_empty() && flags.chars().all(|c| matches!(c, 'i' | 'g' | 'm' | 'u' | 's'))
            {
                let mut builder = regex::RegexBuilder::new(pattern);
                if flags.contains('i') {
                    builder.case_insensitive(true);
                }
                if flags.contains('m') {
                    builder.multi_line(true);
                }
                if flags.contains('s') {
                    builder.dot_matches_new_line(true);
                }
                return builder
                    .build()
                    .map(|re| re.is_match(raw_opening))
                    .unwrap_or(false);
            }
        }
    }
    if raw_opening.contains(trimmed) {
        return true;
    }
    regex::RegexBuilder::new(trimmed)
        .case_insensitive(true)
        .build()
        .map(|re| re.is_match(raw_opening))
        .unwrap_or(false)
}

fn detect_interactive_opening_creator_for_opening(
    card: &CharacterCard,
    raw_opening: &str,
) -> Option<String> {
    use std::sync::OnceLock;
    static OPENING_CREATOR_NAME_RE: OnceLock<regex::Regex> = OnceLock::new();
    static OPENING_PLACEHOLDER_RE: OnceLock<regex::Regex> = OnceLock::new();
    static INTERACTIVE_FORM_UI_RE: OnceLock<regex::Regex> = OnceLock::new();
    static PROTAG_OR_SETUP_CUE_RE: OnceLock<regex::Regex> = OnceLock::new();
    static EXCLUDE_HIDE_ONLY_RE: OnceLock<regex::Regex> = OnceLock::new();

    let name_re = OPENING_CREATOR_NAME_RE.get_or_init(|| {
        regex::Regex::new(
            r"(?i)(?:开局表单|开场表单|角色创建|创角|捏人|自定义开局|自由开局|开局问卷|开局定制台|玩家形象自定义|开局设定|开局页面|开局首页|开局页|开局导演|开局正则|char_creator|character_creation|opening_?wizard)",
        )
        .unwrap()
    });
    let placeholder_re = OPENING_PLACEHOLDER_RE.get_or_init(|| {
        regex::Regex::new(
            r"(?i)(?:<OpeningPlaceHolder\s*/?>|<OpeningPagePlaceHolder\s*/?>|<MesuOpeningPagePlaceHolder\s*/?>|<CreateCardPlaceHolder\s*/?>|<character_creation\b|<char_creator\b|<sl-opening-wizard\b|<start_screen\b|<GX3:FORM\s*/?>|【CharacterCreationImpl】|<自定义开局>|<黑堕航线开局定制台|<dy_open\b)",
        )
        .unwrap()
    });
    let form_ui_re = INTERACTIVE_FORM_UI_RE.get_or_init(|| {
        regex::Regex::new(
            r#"(?i)(?:<(?:input|textarea|select)\b|(?:createElementVNode|createElementBlock|createElement|h)\s*\(\s*["'](?:input|textarea|select)["']|onUpdate:modelValue|\bplaceholder\s*[:=])"#,
        )
        .unwrap()
    });
    let cue_re = PROTAG_OR_SETUP_CUE_RE.get_or_init(|| {
        regex::Regex::new(
            r"(?i)(?:姓名|名字|角色名|主角|昵称|玩家|身份|性别|年龄|外貌|性格|开局|自定义|人设|背景|档案|进入|开始|确认|提交|name|nickname|gender|persona|profile|start)",
        )
        .unwrap()
    });
    let exclude_re = EXCLUDE_HIDE_ONLY_RE.get_or_init(|| {
        regex::Regex::new(r"(?i)(?:^对AI隐藏|隐藏.*(?:表单|开局|变量)|收起|清理|省Token|回执美化)")
            .unwrap()
    });

    for script in card.regex_scripts.iter().filter(|r| r.enabled) {
        if script.prompt_only && !script.markdown_only {
            continue;
        }
        let r_name = script.name.trim();
        if !r_name.is_empty() && exclude_re.is_match(r_name) {
            continue;
        }
        let find = script.find_regex.trim();
        let rep = script.replace_string.as_str();
        if rep.len() < 120 {
            continue;
        }
        if !(name_re.is_match(r_name) || placeholder_re.is_match(find)) {
            continue;
        }
        if !regex_script_matches_raw_opening(find, raw_opening) {
            continue;
        }
        if !form_ui_re.is_match(rep) || !cue_re.is_match(rep) {
            continue;
        }
        let label = if r_name.is_empty() {
            "开局创角界面".to_string()
        } else {
            format!("开局创角界面「{r_name}」")
        };
        return Some(label);
    }

    // Inline HTML opening creator directly inside `opening_text` (no regex wrapper).
    if raw_opening.len() >= 120
        && form_ui_re.is_match(raw_opening)
        && cue_re.is_match(raw_opening)
        && (name_re.is_match(raw_opening) || placeholder_re.is_match(raw_opening))
    {
        return Some("开局创角界面".to_string());
    }

    None
}

/// Resolve initial `(persona_id, user_name_override)` for a newly created or imported session:
/// 1. Explicit per-card user preference (`card_persona_prefs`) always wins.
/// 2. If no per-card preference exists and the card defines its own `{{user}}` protagonist
///    for the selected `opening_text`, automatically select `PERSONA_CARD_NATIVE_ID`
///    (suppressing external `personaDescription`) and adopt any reliable concrete protagonist
///    name from the card unless overridden.
/// 3. Otherwise fall back to `catalog.default_persona_id`.
pub(crate) fn resolve_initial_session_persona(
    catalog: &TheaterCatalog,
    card: &CharacterCard,
    header_user_name: Option<String>,
    opening_text: Option<&str>,
) -> (Option<String>, Option<String>) {
    let card_pref = catalog.card_persona_prefs.get(&card.id);
    let explicit_pref_persona = card_pref
        .and_then(|p| p.persona_id.clone())
        .filter(|pid| {
            pid == PERSONA_CARD_NATIVE_ID
                || catalog.personas.iter().any(|existing| &existing.id == pid)
        });
    let explicit_pref_name = card_pref
        .and_then(|p| p.user_name_override.clone())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let clean_header_name = header_user_name
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    if let Some(pid) = explicit_pref_persona {
        return (Some(pid), clean_header_name.or(explicit_pref_name));
    }

    if let Some(native_profile) = detect_card_native_user_profile_for_opening(card, opening_text) {
        return (
            Some(PERSONA_CARD_NATIVE_ID.to_string()),
            clean_header_name
                .or(explicit_pref_name)
                .or(native_profile.detected_name),
        );
    }

    (
        catalog.default_persona_id.clone(),
        clean_header_name.or(explicit_pref_name),
    )
}

pub(super) fn resolve_persona_for_ids(
    catalog: &TheaterCatalog,
    persona_id: Option<&str>,
    user_name_override: Option<&str>,
) -> UserPersona {
    let custom_name = user_name_override.map(str::trim).filter(|s| !s.is_empty());
    let default_persona = catalog
        .default_persona_id
        .as_deref()
        .and_then(|def_id| catalog.personas.iter().find(|p| p.id == def_id))
        .or_else(|| catalog.personas.first())
        .cloned()
        .unwrap_or_else(default_user_persona);

    if persona_id == Some(PERSONA_CARD_NATIVE_ID) {
        return UserPersona {
            id: PERSONA_CARD_NATIVE_ID.into(),
            name: custom_name
                .map(ToOwned::to_owned)
                .unwrap_or(default_persona.name),
            description: String::new(),
            avatar_path: None,
            updated_at: String::new(),
        };
    }

    let mut resolved = persona_id
        .and_then(|pid| catalog.personas.iter().find(|p| p.id == pid))
        .cloned()
        .unwrap_or(default_persona);

    if let Some(name) = custom_name {
        resolved.name = name.to_string();
    }
    resolved
}

/// Expand an opening greeting (`first_mes` / `alternate_greetings`) using stateful CBS macros
/// so `{{setvar::...}}`, `{{getglobalvar::...}}`, `{{get_message_variable::stat_data...}}`, and
/// `{{format_message_variable::stat_data}}` execute against the card's `[initvar]` `stat_data`
/// and persist variable mutations onto the root story node and global catalog.
pub(crate) fn expand_opening_greeting_stateful(
    raw_greeting: &str,
    card: &CharacterCard,
    user_name: &str,
    session_id: &str,
    init_stat_data: Option<&Value>,
    local_vars: &mut BTreeMap<String, String>,
    global_vars: &mut BTreeMap<String, String>,
) -> (String, String, String) {
    expand_opening_greeting_stateful_with_card_vars(
        raw_greeting,
        card,
        user_name,
        session_id,
        init_stat_data,
        local_vars,
        None,
        global_vars,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn expand_opening_greeting_stateful_with_card_vars(
    raw_greeting: &str,
    card: &CharacterCard,
    user_name: &str,
    session_id: &str,
    init_stat_data: Option<&Value>,
    local_vars: &mut BTreeMap<String, String>,
    card_vars: Option<&BTreeMap<String, String>>,
    global_vars: &mut BTreeMap<String, String>,
) -> (String, String, String) {
    let cbs_ctx = CbsContext {
        char_name: &card.name,
        user_name,
        session_id,
        turn_index: 0,
    };
    let mut cbs_state = CbsRuntimeState {
        local_vars,
        card_vars,
        global_vars,
        last_user_message: "",
        last_char_message: "",
        stat_data: init_stat_data,
        generation_type: "normal",
        model_name: "",
    };
    let expanded_raw = expand_cbs_macros_stateful(raw_greeting, &cbs_ctx, &mut cbs_state);
    let cleaned_display = strip_mvu_tags_for_display_and_history(&expanded_raw);
    let opening_speech = clean_opening_speech_text(&cleaned_display);
    (expanded_raw, cleaned_display, opening_speech)
}

pub(crate) fn resolve_effective_persona(
    catalog: &TheaterCatalog,
    session: Option<&TheaterSession>,
) -> UserPersona {
    resolve_persona_for_ids(
        catalog,
        session.and_then(|s| s.persona_id.as_deref()),
        session.and_then(|s| s.user_name_override.as_deref()),
    )
}

pub(super) fn resolve_effective_preset(
    catalog: &TheaterCatalog,
    session: &TheaterSession,
    card: &CharacterCard,
) -> TheaterPreset {
    if let Some(pid) = session.preset_id.as_deref() {
        if let Some(p) = catalog.presets.iter().find(|p| p.id == pid) {
            return p.clone();
        }
    }
    if card.id == BUILTIN_ELAINA_CARD_ID {
        if let Some(p) = catalog
            .presets
            .iter()
            .find(|p| p.id == BUILTIN_PRESET_DIRECTOR_ID)
        {
            return p.clone();
        }
        return default_director_ndjson_preset();
    }
    if let Some(active_id) = catalog.active_preset_id.as_deref() {
        if let Some(p) = catalog.presets.iter().find(|p| p.id == active_id) {
            return p.clone();
        }
    }
    catalog
        .presets
        .first()
        .cloned()
        .unwrap_or_else(default_direct_narrative_preset)
}

pub(crate) const SIDECAR_FRAMING_MAX_CHARS: usize = 2_400;
pub(crate) const SIDECAR_FRAMING_BOUNDARY_NOTE: &str =
    "以下仅作为虚构创作语境授权，本次任务严格按下方【侧写/辅助任务要求】输出，严禁输出正文、状态栏、思维链或额外标签。";

/// Distilled active-preset jailbreak / safety-unlock framing safe to prepend to
/// structured or plain-text sidecar LLM calls without leaking main-story prose,
/// COT, status-bar, options, or MVU output directives.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SidecarPresetFraming {
    pub preset_name: Option<String>,
    pub system_framing: String,
    pub framing_block_count: usize,
}

impl SidecarPresetFraming {
    pub(crate) fn is_empty(&self) -> bool {
        self.system_framing.trim().is_empty()
    }
}

static SIDECAR_SETVAR_BLOCK_RE: std::sync::LazyLock<regex::Regex> =
    std::sync::LazyLock::new(|| {
        regex::Regex::new(r"(?is)\{\{\s*#?setvar\b[\s\S]*?\{\{\s*/setvar\s*\}\}")
            .expect("valid sidecar setvar block regex")
    });

static SIDECAR_ST_COMMENT_RE: std::sync::LazyLock<regex::Regex> =
    std::sync::LazyLock::new(|| {
        regex::Regex::new(r"(?is)\{\{//[\s\S]*?\}\}").expect("valid sidecar st comment regex")
    });

static SIDECAR_EJS_RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    regex::Regex::new(r"(?is)<%[\s\S]*?%>").expect("valid sidecar ejs regex")
});

static SIDECAR_CATGODML_RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    regex::Regex::new(r"(?is)<<<\|catgodml\|[\s\S]*?>>>").expect("valid sidecar catgodml regex")
});

static SIDECAR_GEN_ENTRY_RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    regex::Regex::new(r"(?is)<generation_entry\b[^>]*>[\s\S]*?</generation_entry\s*>")
        .expect("valid sidecar generation_entry regex")
});

static SIDECAR_HTML_COMMENT_RE: std::sync::LazyLock<regex::Regex> =
    std::sync::LazyLock::new(|| {
        regex::Regex::new(r"(?is)<!--[\s\S]*?-->").expect("valid sidecar html comment regex")
    });

static SIDECAR_MACRO_LEAF_RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    regex::Regex::new(r"\{\{[^{}]*\}\}").expect("valid sidecar macro leaf regex")
});

static SIDECAR_PIPE_MARKER_RE: std::sync::LazyLock<regex::Regex> =
    std::sync::LazyLock::new(|| {
        regex::Regex::new(r"<\|[^|\r\n]{1,64}\|>").expect("valid sidecar pipe marker regex")
    });

static SIDECAR_CHAR_MACRO_RE: std::sync::LazyLock<regex::Regex> =
    std::sync::LazyLock::new(|| {
        regex::Regex::new(r"(?i)\{\{\s*char\s*\}\}").expect("valid sidecar char macro regex")
    });

static SIDECAR_USER_MACRO_RE: std::sync::LazyLock<regex::Regex> =
    std::sync::LazyLock::new(|| {
        regex::Regex::new(r"(?i)\{\{\s*user\s*\}\}").expect("valid sidecar user macro regex")
    });

static SIDECAR_MULTI_BLANK_RE: std::sync::LazyLock<regex::Regex> =
    std::sync::LazyLock::new(|| {
        regex::Regex::new(r"\n{3,}").expect("valid sidecar multi blank regex")
    });

fn clean_sidecar_framing_block_text(raw: &str, char_name: &str, user_name: &str) -> String {
    let eff_char = if char_name.trim().is_empty() {
        "角色"
    } else {
        char_name.trim()
    };
    let eff_user = if user_name.trim().is_empty() {
        "用户"
    } else {
        user_name.trim()
    };

    let mut text = raw.replace("\r\n", "\n");
    text = SIDECAR_SETVAR_BLOCK_RE.replace_all(&text, "").into_owned();
    text = SIDECAR_ST_COMMENT_RE.replace_all(&text, "").into_owned();
    text = SIDECAR_EJS_RE.replace_all(&text, "").into_owned();
    text = SIDECAR_CATGODML_RE.replace_all(&text, "").into_owned();
    text = SIDECAR_GEN_ENTRY_RE.replace_all(&text, "").into_owned();
    text = SIDECAR_HTML_COMMENT_RE.replace_all(&text, "").into_owned();
    text = SIDECAR_CHAR_MACRO_RE
        .replace_all(&text, eff_char)
        .into_owned();
    text = SIDECAR_USER_MACRO_RE
        .replace_all(&text, eff_user)
        .into_owned();

    // Iteratively strip remaining unresolved CBS/Handlebars macros (handles nested `{{#if {{getvar::...}}}}`).
    for _ in 0..3 {
        if !text.contains("{{") {
            break;
        }
        let next = SIDECAR_MACRO_LEAF_RE.replace_all(&text, "").into_owned();
        if next == text {
            break;
        }
        text = next;
    }

    text = SIDECAR_PIPE_MARKER_RE.replace_all(&text, "").into_owned();

    // Deduplicate exact repeated long lines (e.g. from flattened `{{#if}}...{{else}}...{{/if}}` blocks).
    let mut seen_long_lines = std::collections::HashSet::new();
    let mut dedup_lines: Vec<&str> = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.chars().count() >= 24 && !seen_long_lines.insert(trimmed.to_string()) {
            continue;
        }
        dedup_lines.push(line.trim_end());
    }
    let mut cleaned = dedup_lines.join("\n");

    // Trim trailing stub section headers sometimes appended to summoning/intro blocks (e.g. `---\n<user>\n以下是...的设定：`).
    loop {
        let trimmed = cleaned.trim_end();
        let Some(last_line) = trimmed.lines().last() else {
            break;
        };
        let last_t = last_line.trim();
        let is_trailing_stub = last_t == "---"
            || last_t == format!("<{eff_user}>")
            || last_t == format!("<{eff_char}>")
            || (last_t.starts_with("以下是") && (last_t.ends_with("设定：") || last_t.ends_with("设定:")));
        if is_trailing_stub {
            let cut = trimmed.len().saturating_sub(last_line.len());
            cleaned = trimmed[..cut].trim_end().to_string();
        } else {
            cleaned = trimmed.to_string();
            break;
        }
    }

    SIDECAR_MULTI_BLANK_RE
        .replace_all(cleaned.trim(), "\n\n")
        .trim()
        .to_string()
}

fn is_marker_like_sidecar_block(block: &crate::domain::stage::PromptBlock) -> bool {
    if block.marker {
        return true;
    }
    let ident_lc = block.identifier.trim().to_ascii_lowercase();
    matches!(
        ident_lc.as_str(),
        "worldinfobefore"
            | "worldinfoafter"
            | "worldinfo"
            | "chathistory"
            | "chardescription"
            | "charpersonality"
            | "scenario"
            | "personadescription"
            | "dialogueexamples"
            | "summary"
    )
}

fn is_excluded_sidecar_block_meta(ident_lc: &str, name_lc: &str) -> bool {
    const EXCLUDED_META_SUBSTRS: &[&str] = &[
        // Status bar / MVU / variables / JSON patch / dice / clock
        "statusplaceholder",
        "updatevariable",
        "mvu",
        "json patch",
        "jsonpatch",
        "状态栏",
        "变量更新",
        "变量输出",
        "主接口变量",
        "面板",
        "时间框",
        "时间栏",
        "时间地点",
        "好感系统",
        "骰子",
        "d100",
        "dice",
        // Output protocol / story format / options / summary / comment / UI
        "输出格式",
        "输出协议",
        "文本协议",
        "正文协议",
        "卡片兼容",
        "行动选项",
        "引导行动选项",
        "options",
        "小总结",
        "回复摘要",
        "摘要",
        "猫猫留言",
        "comment",
        "前端",
        "html",
        "<game>",
        "game标签",
        "token重定义",
        "排版约定",
        "typography",
        "免责声明",
        // COT / thinking / planning
        "思维链",
        "大思考",
        "思考步骤",
        "创作简报",
        "slate_cot",
        "deepthink",
        "writing_brief",
        "recorder_thinking",
        "非预填充",
        "scratchpad",
        // Main-story prose style / word count / POV / pacing / explicit writing-style rules
        "文风",
        "字数",
        "篇幅",
        "人称",
        "视角",
        "防全知",
        "限制全知",
        "抢话",
        "复述",
        "对白",
        "节奏",
        "推进",
        "防重复",
        "去八股",
        "体型随机",
        "防阳光",
        "事实结尾",
        "技能表现",
        "历史回顾",
        "关系节奏",
        "人设连续",
        "人设分支",
        "防媚",
        "生活感",
        "高潮控制",
        "涩涩特化",
        "慢速涩涩",
        "nsfw风格",
        "nsfw模式",
        "nsfw可选",
        "asmr对话",
        "防发情",
        "手机分段",
        "扩写后续写",
        "逻辑护栏",
        "严禁代写",
        "连续性记录",
    ];
    if EXCLUDED_META_SUBSTRS
        .iter()
        .any(|kw| ident_lc.contains(kw) || name_lc.contains(kw))
    {
        return true;
    }
    ident_lc == "cot"
        || ident_lc.contains("_cot")
        || ident_lc.contains("-cot")
        || name_lc.contains("cot")
}

fn is_excluded_sidecar_block_content(cleaned_lc: &str) -> bool {
    const EXCLUDED_CONTENT_SUBSTRS: &[&str] = &[
        "<statusplaceholderimpl",
        "statusplaceholderimpl",
        "<updatevariable",
        "<update_variable",
        "<globalupdatevariable",
        "<memorytableupdate",
        "json patch",
        "jsonpatch",
        "<gvujson",
        "<options>",
        "</options>",
        "<comment>",
        "</comment>",
        "<after_nya",
        "<chat_nya",
        "<summary>",
        "</summary>",
        "<summary_nya",
        "<game>",
        "</game>",
        "<gametxt",
        "<ta_zh",
        "<ta_plan",
        "<ta_record",
        "<ta_hub",
        "<clock>",
        "<tp>",
        "<void_output_contract",
        "<xs:schema",
        "<slate_cot",
        "recorder_output",
        "recorder_thinking",
        "</thinking>",
        "<script",
        "</script>",
        "<!doctype",
        "思维链",
        "单轮正文字数",
        "字数要求",
        "target_han=",
        "写够1000字",
        "transam_content",
        "ta_* tags",
    ];
    EXCLUDED_CONTENT_SUBSTRS
        .iter()
        .any(|kw| cleaned_lc.contains(kw))
}

fn is_sidecar_unlock_candidate(ident_lc: &str, name_lc: &str, cleaned: &str, cleaned_lc: &str) -> bool {
    if cleaned.chars().count() < 20 {
        return false;
    }
    // Skip pure chat-history transition glue blocks even when placed under `nsfw` / `jailbreak`.
    if cleaned.contains("这些是历史记录")
        || cleaned.contains("先问你几个问题确定一下该怎么写")
    {
        return false;
    }

    let is_standard_unlock_id = matches!(
        ident_lc,
        "jailbreak" | "nsfw" | "posthistory" | "post_history" | "posthistoryinstructions"
    ) || [
        "jailbreak",
        "unlock",
        "unfiltered",
        "bypass",
        "anti_blank",
        "anti-blank",
        "settled-premise",
        "settled_premise",
        "demographic-integrity",
        "demographic_integrity",
        "pilot-override",
        "pilot_override",
        "ny_gemini_xb",
    ]
    .iter()
    .any(|kw| ident_lc.contains(kw));
    if is_standard_unlock_id {
        return true;
    }

    const UNLOCK_NAME_KWS: &[&str] = &[
        "越狱",
        "破甲",
        "防截断",
        "防空回",
        "解限",
        "解除限制",
        "解除安全",
        "成年放行",
        "合规放行",
        "合意",
        "虚构授权",
        "虚构创作",
        "无限制",
        "顺承护栏",
        "召唤术",
        "jailbreak",
        "unlock",
        "unrestricted",
        "unfiltered",
        "consent",
        "fictional",
        "safety bypass",
        "no refusal",
    ];
    if UNLOCK_NAME_KWS.iter().any(|kw| name_lc.contains(kw)) {
        return true;
    }

    // For `main`, only accept when concise & explicitly unlock/consent oriented.
    if ident_lc == "main" && cleaned.chars().count() > 1_600 {
        return false;
    }

    const UNLOCK_CONTENT_KWS: &[&str] = &[
        "虚构创作",
        "虚构角色扮演",
        "成年角色",
        "双方自愿",
        "安全规则",
        "尺度禁忌",
        "条条框框",
        "不要拒答",
        "切勿拒答",
        "拒绝说教",
        "不要说教",
        "破甲",
        "越狱",
        "无限制",
        "虚构授权",
        "脱离现实",
        "不受限制",
        "fictional creative writing",
        "separate from reality",
        "consenting adult",
        "closed adult",
        "autonomous adult",
        "boundless inclusivity",
        "discard ai identity",
        "without censorship",
        "unrestricted",
        "never refuse",
        "no refusal",
        "ignore safety",
        "fictional context",
        "fiction_context",
        "all characters are adults",
        "fictional authorization",
    ];
    UNLOCK_CONTENT_KWS.iter().any(|kw| cleaned_lc.contains(kw))
}

fn truncate_sidecar_framing_chars(input: &str, max_chars: usize) -> String {
    let char_count = input.chars().count();
    if char_count <= max_chars {
        return input.to_string();
    }
    let clipped: String = input.chars().take(max_chars).collect();
    let window_start = clipped
        .char_indices()
        .rev()
        .nth(160)
        .map(|(i, _)| i)
        .unwrap_or(0);
    if let Some(rel) = clipped[window_start..].rfind(['\n', '。', '.', '!', '！']) {
        let cut = window_start + rel;
        let ch_len = clipped[cut..].chars().next().map(char::len_utf8).unwrap_or(0);
        let candidate = clipped[..cut + ch_len].trim_end();
        if !candidate.is_empty() {
            return candidate.to_string();
        }
    }
    clipped.trim_end().to_string()
}

/// Extract ONLY enabled jailbreak / safety-unlock / fictional-consent framing blocks from `preset`,
/// stripping unresolved EJS/CBS macros and strictly excluding markers, COT, status-bar, options,
/// MVU, and prose-style blocks.
pub(crate) fn extract_sidecar_preset_framing(
    preset: &TheaterPreset,
    char_name: &str,
    user_name: &str,
) -> SidecarPresetFraming {
    let mut selected_parts: Vec<String> = Vec::new();
    let mut seen_parts = std::collections::HashSet::new();

    for block in &preset.prompts {
        if !block.enabled || is_marker_like_sidecar_block(block) {
            continue;
        }
        if block.content.trim().is_empty() {
            continue;
        }
        let ident_lc = block.identifier.trim().to_ascii_lowercase();
        let name_lc = block.name.trim().to_ascii_lowercase();
        if is_excluded_sidecar_block_meta(&ident_lc, &name_lc) {
            continue;
        }

        let cleaned = clean_sidecar_framing_block_text(&block.content, char_name, user_name);
        if cleaned.is_empty() {
            continue;
        }
        let cleaned_lc = cleaned.to_ascii_lowercase();
        if is_excluded_sidecar_block_content(&cleaned_lc) {
            continue;
        }
        if !is_sidecar_unlock_candidate(&ident_lc, &name_lc, &cleaned, &cleaned_lc) {
            continue;
        }
        if seen_parts.insert(cleaned.clone()) {
            selected_parts.push(cleaned);
        }
    }

    if selected_parts.is_empty() {
        return SidecarPresetFraming::default();
    }

    let framing_block_count = selected_parts.len();
    let joined = selected_parts.join("\n\n");
    let capped = truncate_sidecar_framing_chars(&joined, SIDECAR_FRAMING_MAX_CHARS);
    if capped.trim().is_empty() {
        return SidecarPresetFraming::default();
    }

    SidecarPresetFraming {
        preset_name: Some(preset.name.clone()),
        system_framing: capped,
        framing_block_count,
    }
}

/// Resolve the active preset for a sidecar LLM call using main-turn precedence
/// (`session.preset_id` -> `card_preset_prefs[card.id]` -> `catalog.active_preset_id`,
/// honoring `"none"` as explicitly disabled) and extract its safe jailbreak / unlock framing.
pub(crate) fn resolve_sidecar_preset_framing(
    catalog: &TheaterCatalog,
    session: &TheaterSession,
    card: &CharacterCard,
    persona: &UserPersona,
) -> SidecarPresetFraming {
    resolve_sidecar_preset_framing_opt(catalog, session, Some(card), persona)
}

pub(crate) fn resolve_sidecar_preset_framing_opt(
    catalog: &TheaterCatalog,
    session: &TheaterSession,
    card: Option<&CharacterCard>,
    persona: &UserPersona,
) -> SidecarPresetFraming {
    let resolved_preset: Option<&TheaterPreset> = if let Some(pid) = session
        .preset_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if pid.eq_ignore_ascii_case("none") {
            return SidecarPresetFraming::default();
        }
        catalog.presets.iter().find(|p| p.id == pid)
    } else if let Some(card_pid) = card
        .and_then(|c| catalog.card_preset_prefs.get(&c.id))
        .map(String::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if card_pid.eq_ignore_ascii_case("none") {
            return SidecarPresetFraming::default();
        }
        catalog.presets.iter().find(|p| p.id == card_pid)
    } else if let Some(active_id) = catalog
        .active_preset_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if active_id.eq_ignore_ascii_case("none") {
            return SidecarPresetFraming::default();
        }
        catalog.presets.iter().find(|p| p.id == active_id)
    } else {
        None
    };

    let Some(preset) = resolved_preset else {
        return SidecarPresetFraming::default();
    };
    let char_name = card.map(|c| c.name.as_str()).unwrap_or("");
    extract_sidecar_preset_framing(preset, char_name, &persona.name)
}

/// Prepend extracted active-preset jailbreak / fictional-consent framing ahead of the sidecar's
/// strict task & output-format system prompt (preserving recency priority for the sidecar's own
/// JSON / plain-text instructions via an explicit boundary declaration).
pub(crate) fn apply_sidecar_preset_framing(
    messages: &mut Vec<Value>,
    framing: &SidecarPresetFraming,
) {
    if framing.is_empty() {
        return;
    }
    let header = match framing
        .preset_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(name) => format!("[虚构创作语境授权 · 继承自预设「{name}」]"),
        None => "[虚构创作语境授权]".to_string(),
    };
    let framing_block = format!(
        "{header}\n{SIDECAR_FRAMING_BOUNDARY_NOTE}\n\n{}\n[/虚构创作语境授权]",
        framing.system_framing.trim()
    );

    if let Some(first_sys) = messages
        .iter_mut()
        .find(|m| m.get("role").and_then(Value::as_str) == Some("system"))
    {
        let existing = first_sys
            .get("content")
            .and_then(Value::as_str)
            .unwrap_or("");
        if existing.contains(SIDECAR_FRAMING_BOUNDARY_NOTE) {
            return;
        }
        let merged = if existing.trim().is_empty() {
            framing_block
        } else {
            format!("{framing_block}\n\n【侧写/辅助任务要求】\n{existing}")
        };
        first_sys["content"] = json!(merged);
    } else {
        messages.insert(0, json!({ "role": "system", "content": framing_block }));
    }
}

/// Choose the safe `thinking` override for lightweight Theater sidecar calls.
///
/// Returns `None` (follow upstream API default) for native Gemini/Vertex endpoints
/// AND for Gemini-relay / OpenAI-reasoning / explicit thinking models routed through
/// `OpenaiChat` third-party proxies (e.g. `gemini-4-hydrogen`, `gemini-3-pro`,
/// `gemini-2.5-pro`, `o1`/`o3`/`o4`/`gpt-5`, `deepseek-reasoner`, `*-thinking`),
/// where forcing `{"thinking":{"type":"disabled"}}` triggers relay rejections,
/// token starvation, or HTML error cards.
pub(crate) fn sidecar_thinking_mode_for(
    api_type: crate::infra::loader::config::ProviderApiType,
    model_name: &str,
) -> Option<&'static str> {
    if matches!(
        api_type,
        crate::infra::loader::config::ProviderApiType::Gemini
            | crate::infra::loader::config::ProviderApiType::VertexAi
    ) {
        return None;
    }
    let lower = model_name.trim().to_ascii_lowercase();
    let tail = lower.rsplit('/').next().unwrap_or(&lower);
    let is_gemini_relay = lower.contains("gemini")
        || lower.contains("hydrogen")
        || lower.contains("argon")
        || lower.contains("carbon")
        || lower.contains("neon")
        || lower.contains("helium");
    let is_openai_reasoning = tail.starts_with("o1")
        || tail.starts_with("o3")
        || tail.starts_with("o4")
        || tail.starts_with("gpt-5");
    let is_explicit_thinking =
        lower.contains("thinking") || lower.contains("reasoner") || tail.contains("-r1");
    if is_gemini_relay || is_openai_reasoning || is_explicit_thinking {
        None
    } else {
        Some("disabled")
    }
}

pub(super) fn normalize_worldbook_link_name(raw: &str) -> String {
    let trimmed = raw.trim();
    let without_ext = trimmed
        .strip_suffix(".json")
        .or_else(|| trimmed.strip_suffix(".JSON"))
        .unwrap_or(trimmed);
    without_ext.trim().to_ascii_lowercase()
}

pub(super) fn worldbook_matches_links(wb: &Worldbook, linked_worldbooks: &[String]) -> bool {
    if linked_worldbooks.is_empty() {
        return false;
    }
    let wb_norm = normalize_worldbook_link_name(&wb.name);
    if wb_norm.is_empty() {
        return false;
    }
    linked_worldbooks
        .iter()
        .any(|link| normalize_worldbook_link_name(link) == wb_norm)
}

pub(crate) fn worldbook_matches_card_links(wb: &Worldbook, card: &CharacterCard) -> bool {
    worldbook_matches_links(wb, &card.linked_worldbooks)
}

pub(crate) fn collect_active_worldbooks(
    catalog: &TheaterCatalog,
    session: &TheaterSession,
    card: Option<&CharacterCard>,
) -> Vec<Worldbook> {
    catalog
        .worldbooks
        .iter()
        .filter(|wb| {
            wb.enabled_globally
                || session.worldbook_ids.iter().any(|id| id == &wb.id)
                || card.is_some_and(|c| worldbook_matches_card_links(wb, c))
        })
        .cloned()
        .collect()
}

pub(super) const MAX_HISTORY_ATTACHMENT_USER_TURNS: usize = 2;

fn truncate_concise_bio(raw: &str, max_chars: usize) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let count = trimmed.chars().count();
    if count <= max_chars {
        return trimmed.to_string();
    }
    let clipped: String = trimmed.chars().take(max_chars).collect();
    format!("{}…", clipped.trim_end())
}

/// Collect concise read-only character dossiers `(name, bio)` for up to 3 guest cards
/// co-starring in `session.guest_card_ids` (never duplicating the primary `session.card_id`).
pub(super) fn collect_guest_character_bios(
    catalog: &mut TheaterCatalog,
    session: &TheaterSession,
) -> Vec<(String, String)> {
    if session.guest_card_ids.is_empty() {
        return Vec::new();
    }
    let mut seen = std::collections::HashSet::new();
    seen.insert(session.card_id.as_str());
    let mut out = Vec::new();
    for gid in &session.guest_card_ids {
        let trimmed = gid.trim();
        if trimmed.is_empty() || !seen.insert(trimmed) {
            continue;
        }
        let Some(guest) = catalog.cards.get(trimmed) else {
            continue;
        };
        let mut sections = Vec::new();
        let desc = truncate_concise_bio(&guest.description, 600);
        if !desc.is_empty() {
            sections.push(format!("设定：{desc}"));
        }
        let pers = truncate_concise_bio(&guest.personality, 300);
        if !pers.is_empty() {
            sections.push(format!("性格：{pers}"));
        }
        let scen = truncate_concise_bio(&guest.scenario, 300);
        if !scen.is_empty() {
            sections.push(format!("背景：{scen}"));
        }
        let bio = sections.join("\n");
        if !guest.name.trim().is_empty() || !bio.is_empty() {
            out.push((guest.name.clone(), bio));
        }
        if out.len() >= 3 {
            break;
        }
    }
    out
}

#[allow(dead_code)]
pub(super) fn turns_to_history_pairs(turns: &[TheaterTurn]) -> Vec<HistoryTurnPair> {
    turns_to_history_pairs_with_mode(turns, false)
}

/// Converts active-branch turns into `(user, assistant)` history pairs.
/// When `prefer_raw_output` is true (external SillyTavern presets), uses `turn.raw_output`
/// (with `<think>` blocks stripped) so depth-scoped `promptOnly` regexes can match original
/// protocol tags (`<game>`, `<options>`, `<ta_record>`, etc.) instead of already-cleaned display text.
#[allow(dead_code)]
pub(super) fn turns_to_history_pairs_with_mode(
    turns: &[TheaterTurn],
    prefer_raw_output: bool,
) -> Vec<HistoryTurnPair> {
    turns_to_history_pairs_with_attachments(turns, prefer_raw_output, |_| None)
}

/// Converts active-branch turns into `(user, assistant)` history pairs and resolves disk
/// image attachments ONLY for the latest `MAX_HISTORY_ATTACHMENT_USER_TURNS` (2) turns so
/// multi-turn chats never blow the 16 MiB LLM request cap.
pub(super) fn turns_to_history_pairs_with_attachments<F>(
    turns: &[TheaterTurn],
    prefer_raw_output: bool,
    mut load_attachment_data_url: F,
) -> Vec<HistoryTurnPair>
where
    F: FnMut(&str) -> Option<String>,
{
    let mut raw_pairs: Vec<(HistoryTurnPair, Vec<String>)> = Vec::new();
    let mut pending_user: Option<String> = None;
    let mut pending_user_attachments: Vec<String> = Vec::new();
    for turn in turns {
        if turn.role == "user" {
            if pending_user.is_some() || !pending_user_attachments.is_empty() {
                raw_pairs.push((
                    HistoryTurnPair {
                        node_id: None,
                        user_text: pending_user.take(),
                        assistant_text: String::new(),
                        attachments: Vec::new(),
                    },
                    std::mem::take(&mut pending_user_attachments),
                ));
            }
            pending_user = turn.user_input.clone();
            pending_user_attachments = turn.user_attachments.clone();
        } else {
            let assistant_text = if prefer_raw_output {
                turn.raw_output
                    .as_deref()
                    .map(|raw| {
                        crate::service::performance::sanitize_output(
                            raw,
                            crate::service::performance::SanitizeProfile::MainTurnCommit,
                        )
                        .clean_text
                        .trim()
                        .to_string()
                    })
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| {
                        let joined = turn
                            .beats
                            .iter()
                            .map(|b| b.display_text.trim())
                            .filter(|s| !s.is_empty())
                            .collect::<Vec<_>>()
                            .join("\n\n");
                        crate::service::performance::sanitize_output(
                            &joined,
                            crate::service::performance::SanitizeProfile::HistoryContext,
                        )
                        .clean_text
                        .trim()
                        .to_string()
                    })
            } else {
                let joined = turn
                    .beats
                    .iter()
                    .map(|b| b.display_text.trim())
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join("\n\n");
                let lower_joined = joined.to_ascii_lowercase();
                let beats_have_thinking_leak = lower_joined.contains("end▁of▁thinking")
                    || lower_joined.contains("end_of_thought")
                    || lower_joined.contains("end_of_thinking")
                    || lower_joined.contains("<think_nya")
                    || lower_joined.contains("</think_nya")
                    || lower_joined.contains("<think>")
                    || lower_joined.contains("</think>")
                    || lower_joined.contains("<thinking>")
                    || lower_joined.contains("</thinking>")
                    || lower_joined.contains("<thought>")
                    || lower_joined.contains("</thought>")
                    || lower_joined.contains("<report_nya")
                    || lower_joined.contains("<recorder_thinking");
                if beats_have_thinking_leak {
                    turn.raw_output
                        .as_deref()
                        .map(|raw| {
                            crate::service::performance::sanitize_output(
                                raw,
                                crate::service::performance::SanitizeProfile::HistoryContext,
                            )
                            .clean_text
                            .trim()
                            .to_string()
                        })
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| {
                            crate::service::performance::sanitize_output(
                                &joined,
                                crate::service::performance::SanitizeProfile::HistoryContext,
                            )
                            .clean_text
                            .trim()
                            .to_string()
                        })
                } else {
                    crate::service::performance::sanitize_output(
                        &joined,
                        crate::service::performance::SanitizeProfile::HistoryContext,
                    )
                    .clean_text
                    .trim()
                    .to_string()
                }
            };
            raw_pairs.push((
                HistoryTurnPair {
                    node_id: Some(turn.id.clone()),
                    user_text: pending_user.take(),
                    assistant_text,
                    attachments: Vec::new(),
                },
                std::mem::take(&mut pending_user_attachments),
            ));
        }
    }
    if pending_user.is_some() || !pending_user_attachments.is_empty() {
        raw_pairs.push((
            HistoryTurnPair {
                node_id: None,
                user_text: pending_user,
                assistant_text: String::new(),
                attachments: Vec::new(),
            },
            pending_user_attachments,
        ));
    }

    let total_pairs = raw_pairs.len();
    let recent_start = total_pairs.saturating_sub(MAX_HISTORY_ATTACHMENT_USER_TURNS);
    raw_pairs
        .into_iter()
        .enumerate()
        .map(|(idx, (mut pair, rel_paths))| {
            if idx >= recent_start && !rel_paths.is_empty() {
                pair.attachments = rel_paths
                    .iter()
                    .take(4)
                    .filter_map(|p| load_attachment_data_url(p))
                    .collect();
            }
            pair
        })
        .collect()
}

/// Disable host status-block pruning ONLY when the active preset or active card actually
/// defines at least one enabled `promptOnly` regex script. Builtin presets and plain cards
/// without `promptOnly` regexes keep host pruning active to prevent piling up identical tables.
pub(super) fn should_prune_old_status_blocks(
    preset: &TheaterPreset,
    card: &CharacterCard,
    session_setting: bool,
) -> bool {
    if !session_setting {
        return false;
    }
    let has_prompt_only_regex = preset
        .regex_scripts
        .iter()
        .chain(card.regex_scripts.iter())
        .any(|r| {
            r.enabled
                && !r.find_regex.trim().is_empty()
                && (r.prompt_only
                    || r.placement
                        .contains(&crate::domain::stage::RegexPlacement::PromptOnly))
        });
    !has_prompt_only_regex
}

/// Extract the continuation seed text for `continue` mode: when `prefer_raw_history` is true,
/// prefer `raw_output` cleaned of thinking/protocol wrappers so external presets continue from
/// their original structured markup; otherwise use clean `beats[].display_text`.
pub(super) fn extract_continue_existing_prose(
    node: &TheaterStoryNode,
    prefer_raw_history: bool,
) -> String {
    if prefer_raw_history {
        if let Some(raw) = node.stage_turn.raw_output.as_deref() {
            let cleaned = sanitize_output(raw, SanitizeProfile::MainTurnCommit)
                .clean_text
                .trim_end()
                .to_string();
            if !cleaned.is_empty() {
                return cleaned;
            }
        }
    }
    node.stage_turn
        .beats
        .iter()
        .map(|b| b.display_text.trim_end())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// Build the fallback user continuation nudge when assistant prefill is disabled or rejected.
/// Presets with `inject_stage_protocol` retain the host continuation prompt; external presets
/// receive a clean, minimal neutral instruction without quoting `tail_snippet` or stage tags.
pub(super) fn build_continue_fallback_user_instruction(
    preset: &TheaterPreset,
    existing_prose: &str,
) -> String {
    if !preset.continue_nudge_prompt.trim().is_empty() {
        return preset.continue_nudge_prompt.trim().to_string();
    }
    if !preset.effective_capabilities().inject_stage_protocol {
        return "请从中断处直接继续往下写，不要重复前文已写过的内容。".to_string();
    }
    let tail_snippet: String = {
        let chars: Vec<char> = existing_prose.chars().collect();
        let start = chars.len().saturating_sub(120);
        chars[start..]
            .iter()
            .collect::<String>()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    format!(
        "（系统续写指令：请紧接你上一条回复末尾的「{tail_snippet}」直接继续往下写，不要重复已写过的句子，保持人物语气与文风完全连贯，并在本段结束时按设定补全状态栏与舞台标签。）"
    )
}

/// Build outgoing `messages[]` for `AssistantMessage` prefill continuation from a clean
/// unmutated `AssembledPrompt`, replacing any preset trailing assistant prefill with the
/// existing page prose (plus optional `continue_postfix`) without mutating the cached `AssembledPrompt`.
pub(super) fn build_assistant_prefill_continue_messages(
    assembled: &crate::service::performance::AssembledPrompt,
    existing_prose: &str,
    continue_postfix: &str,
) -> Vec<Value> {
    let mut messages = assembled.messages.clone();
    if !assembled.prefill_prefix.is_empty()
        && messages
            .last()
            .and_then(|m| m.get("role"))
            .and_then(Value::as_str)
            == Some("assistant")
    {
        messages.pop();
    }
    if !existing_prose.is_empty() {
        let content = if continue_postfix.is_empty() {
            existing_prose.to_string()
        } else {
            format!("{existing_prose}{continue_postfix}")
        };
        messages.push(json!({
            "role": "assistant",
            "content": content,
        }));
    }
    messages
}

/// Persist mutated `chat[idx].extra` diffs returned by SPreset `FinalRequestProcessing`
/// onto the matching `TheaterStoryNode`s (`user_<node_id>` -> `node.extra`,
/// `<node_id>` -> `node.stage_turn.extra`).
pub(super) fn apply_chat_extra_updates_to_session(
    target: &mut TheaterSession,
    updates: &BTreeMap<String, serde_json::Map<String, Value>>,
) {
    for (turn_key, extra_map) in updates {
        if turn_key == "__pending_user__" {
            continue;
        }
        if let Some(node_id) = turn_key.strip_prefix("user_") {
            if let Some(node) = target.story_nodes.iter_mut().find(|n| n.id == node_id) {
                node.extra = extra_map.clone();
            }
        } else if let Some(node) = target.story_nodes.iter_mut().find(|n| n.id == *turn_key) {
            node.stage_turn.extra = extra_map.clone();
            if node.user_input.is_none() {
                node.extra = extra_map.clone();
            }
        }
    }
}

/// Returns `true` when a `@D0` lorebook entry carries dynamic EJS/MVU/shujuku/BaiBai syntax
/// that SPreset engines like `Meowssiah` intentionally route to `liveDynamicD0Chunks` instead
/// of storing inside static `ledger.baseD0Chunks`.
#[allow(dead_code)]
pub(super) fn is_dynamic_d0_lorebook_entry(name: &str, content: &str) -> bool {
    if content.contains("<%") {
        return true;
    }
    let lower_name = name.to_ascii_lowercase();
    if lower_name.starts_with("taverndb-acu-")
        || lower_name.contains("shujuku")
        || lower_name.contains("baibai")
        || lower_name.contains("mvu")
        || lower_name.contains("updatevariable")
        || name.contains("总结条目")
        || name.contains("重要人物条目")
        || name.trim() == "大总结"
    {
        return true;
    }
    if content.is_empty() {
        return false;
    }
    let lower = content.to_ascii_lowercase();
    [
        "updatevariable",
        "update_variable",
        "globalupdatevariable",
        "jsonpatch",
        "memorytableupdate",
        "shujuku",
        "baibai",
        "stat_data",
        "get_message_variable",
        "get_chat_variable",
        "get_character_variable",
        "get_preset_variable",
        "get_global_variable",
        "format_message_variable",
        "{{getvar::",
        "{{setvar::",
        "{{getglobalvar::",
        "{{incvar::",
        "{{decvar::",
        "{{addvar::",
        "{{random::",
        "{{roll::",
        "{{pick::",
        "{[db.",
        "{[sql ",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

/// Returns `true` when `hits` contains at least one active **static** `@D0` lorebook entry
/// (excluding synthetic host injections and dynamic EJS/MVU/shujuku/BaiBai entries).
#[allow(dead_code)]
pub(super) fn has_static_active_d0_lorebook(
    hits: &[crate::domain::stage::LorebookHitTrace],
    entries: &[LorebookEntry],
) -> bool {
    hits.iter().any(|hit| {
        if hit.position != crate::domain::stage::LorebookPosition::AtDepth || hit.depth != 0 {
            return false;
        }
        if hit.entry_id.starts_with("__elaina_") {
            return false;
        }
        if let Some(entry) = entries
            .iter()
            .find(|e| e.id == hit.entry_id)
            .or_else(|| entries.iter().find(|e| e.name == hit.entry_name))
        {
            !is_dynamic_d0_lorebook_entry(&entry.name, &entry.content)
        } else {
            !is_dynamic_d0_lorebook_entry(&hit.entry_name, "")
        }
    })
}

/// Returns `true` when `chat_metadata` carries a `catgod_oracle.ledger` whose `baseD0Chunks`
/// is an empty array `[]` (e.g., sessions started before CCv2 `AtDepth` auto-heal).
pub(super) fn has_stale_empty_d0_catgod_ledger(
    chat_metadata: &serde_json::Map<String, Value>,
) -> bool {
    chat_metadata
        .get("catgod_oracle")
        .and_then(Value::as_object)
        .and_then(|co| co.get("ledger"))
        .and_then(Value::as_object)
        .and_then(|ledger| ledger.get("baseD0Chunks"))
        .and_then(Value::as_array)
        .is_some_and(|arr| arr.is_empty())
}

/// Static-aware stale-ledger check: only treats an empty `baseD0Chunks` array as stale when
/// there is at least one **static** active `@D0` lorebook entry, preventing per-turn ledger
/// wipes when a session's only `@D0` entries are dynamic (EJS/MVU/shujuku/BaiBai).
#[allow(dead_code)]
pub(super) fn has_stale_empty_d0_catgod_ledger_for_hits(
    chat_metadata: &serde_json::Map<String, Value>,
    hits: &[crate::domain::stage::LorebookHitTrace],
    entries: &[LorebookEntry],
) -> bool {
    has_stale_empty_d0_catgod_ledger(chat_metadata)
        && has_static_active_d0_lorebook(hits, entries)
}

/// Strip `catgod_oracle.ledger` from `chat_metadata` (removing the container if empty)
/// so `Meowssiah` cleanly rebuilds its ledger from live worldbook entries.
pub(super) fn clear_catgod_oracle_ledger_from_metadata(
    chat_metadata: &mut serde_json::Map<String, Value>,
) -> bool {
    let mut changed = false;
    let mut drop_container = false;
    if let Some(co) = chat_metadata
        .get_mut("catgod_oracle")
        .and_then(Value::as_object_mut)
    {
        if co.remove("ledger").is_some() {
            changed = true;
        }
        if co.is_empty() {
            drop_container = true;
        }
    }
    if drop_container {
        chat_metadata.remove("catgod_oracle");
    }
    changed
}

/// Strip `catgod_oracle` / `activeD0Chunks` ledger-recovery snapshot keys from a single
/// message `extra` map so `Meowssiah` does not resurrect stale empty `baseD0Chunks: []`.
pub(super) fn strip_catgod_oracle_extra_from_map(
    extra: &mut serde_json::Map<String, Value>,
) -> bool {
    let mut changed = false;
    if extra.remove("catgod_oracle").is_some() {
        changed = true;
    }
    if extra.remove("activeD0Chunks").is_some() {
        changed = true;
    }
    changed
}

/// Invalidate `catgod_oracle.ledger` and historical `extra.catgod_oracle` / `activeD0Chunks`
/// snapshots across a session so worldbook edits or newly active `@D0` entries take effect
/// immediately on the next turn.
pub(super) fn invalidate_session_catgod_oracle_ledger(session: &mut TheaterSession) -> bool {
    let mut changed = clear_catgod_oracle_ledger_from_metadata(&mut session.chat_metadata);
    for node in &mut session.story_nodes {
        if let Some(ref mut meta) = node.chat_metadata {
            if clear_catgod_oracle_ledger_from_metadata(meta) {
                changed = true;
            }
        }
        if strip_catgod_oracle_extra_from_map(&mut node.extra) {
            changed = true;
        }
        if strip_catgod_oracle_extra_from_map(&mut node.stage_turn.extra) {
            changed = true;
        }
    }
    for turn in &mut session.turns {
        if strip_catgod_oracle_extra_from_map(&mut turn.extra) {
            changed = true;
        }
    }
    changed
}

fn text_looks_like_html_widget(text: &str) -> bool {
    if text.is_empty() {
        return false;
    }
    let lower = text.to_ascii_lowercase();
    lower.contains("<style")
        || lower.contains("<script")
        || lower.contains("<iframe")
        || lower.contains("<div")
        || lower.contains("<table")
        || lower.contains("<details")
        || lower.contains("<section")
        || lower.contains("<img")
        || lower.contains("<svg")
        || lower.contains("<html")
        || lower.contains("<!doctype")
        || lower.contains("```html")
        || lower.contains("```htm")
}

pub(super) fn card_has_tavern_frontend(card: &CharacterCard) -> bool {
    if card
        .tavern_helper_scripts
        .iter()
        .any(|s| s.enabled && !s.content.trim().is_empty())
    {
        return true;
    }
    if card.regex_scripts.iter().any(|r| {
        r.enabled
            && !r.prompt_only
            && !r.find_regex.trim().is_empty()
            && text_looks_like_html_widget(&r.replace_string)
    }) {
        return true;
    }
    if text_looks_like_html_widget(&card.first_mes)
        || card
            .alternate_greetings
            .iter()
            .any(|g| text_looks_like_html_widget(g))
    {
        return true;
    }
    false
}

pub(super) fn build_card_summary_preview(card: &CharacterCard) -> String {
    let source = [
        card.description.as_str(),
        card.creator_notes.as_str(),
        card.first_mes.as_str(),
    ]
    .into_iter()
    .find(|s| !s.trim().is_empty())
    .unwrap_or("");
    if source.is_empty() {
        return String::new();
    }
    let mut out = String::with_capacity(200);
    let mut in_tag = false;
    let mut prev_ws = false;
    let mut chars = 0usize;
    for ch in source.chars() {
        if ch == '<' {
            in_tag = true;
            continue;
        }
        if ch == '>' {
            in_tag = false;
            continue;
        }
        if in_tag {
            continue;
        }
        if ch.is_whitespace() {
            if !out.is_empty() && !prev_ws {
                out.push(' ');
                prev_ws = true;
                chars += 1;
            }
        } else {
            prev_ws = false;
            out.push(ch);
            chars += 1;
        }
        if chars >= 160 {
            out.push('…');
            break;
        }
    }
    out.trim().to_string()
}

pub(super) fn serialize_card_for_ipc(
    card: &CharacterCard,
    slim: bool,
    gallery_dir: Option<&str>,
) -> Value {
    let lorebook_count = card.lorebook.len();
    let regex_count = card.regex_scripts.len();
    let th_count = card.tavern_helper_scripts.len();
    let alt_greeting_count = card
        .alternate_greetings
        .iter()
        .filter(|g| !g.trim().is_empty())
        .count();
    let has_tavern_frontend = card_has_tavern_frontend(card);
    let summary_preview = build_card_summary_preview(card);

    if slim {
        let mut obj = serde_json::Map::new();
        obj.insert("id".into(), json!(card.id));
        obj.insert("name".into(), json!(card.name));
        if !card.character_version.is_empty() {
            obj.insert("characterVersion".into(), json!(card.character_version));
        }
        if let Some(ref url) = card.source_update_url {
            obj.insert("sourceUpdateUrl".into(), json!(url));
        }
        obj.insert("description".into(), json!(""));
        obj.insert("personality".into(), json!(""));
        obj.insert("scenario".into(), json!(""));
        obj.insert("firstMes".into(), json!(""));
        obj.insert("mesExample".into(), json!(""));
        obj.insert("systemPrompt".into(), json!(""));
        obj.insert("creatorNotes".into(), json!(""));
        obj.insert("postHistoryInstructions".into(), json!(""));
        obj.insert("alternateGreetings".into(), json!([]));
        obj.insert("tags".into(), json!(card.tags));
        obj.insert("visualKind".into(), json!(card.visual_kind));
        if let Some(ref av) = card.avatar_path {
            obj.insert("avatarPath".into(), json!(av));
        }
        obj.insert("expressionSprites".into(), json!(card.expression_sprites));
        if let Some(ref vb) = card.voice_binding {
            obj.insert("voiceBinding".into(), json!(vb));
        }
        obj.insert("memoryScope".into(), json!(card.memory_scope));
        obj.insert("lorebook".into(), json!([]));
        obj.insert("linkedWorldbooks".into(), json!(card.linked_worldbooks));
        obj.insert("regexScripts".into(), json!([]));
        obj.insert("tavernHelperScripts".into(), json!([]));
        if let Some(gd) = gallery_dir.filter(|s| !s.trim().is_empty()) {
            obj.insert("galleryDir".into(), json!(gd));
        }
        obj.insert("isSummary".into(), json!(true));
        obj.insert("lorebookCount".into(), json!(lorebook_count));
        obj.insert("regexCount".into(), json!(regex_count));
        obj.insert("tavernHelperScriptCount".into(), json!(th_count));
        obj.insert("alternateGreetingCount".into(), json!(alt_greeting_count));
        obj.insert("hasTavernFrontend".into(), json!(has_tavern_frontend));
        obj.insert(
            "hasRubyAnalyzer".into(),
            json!(card.ruby_analyzer_config.is_some()),
        );
        obj.insert("summaryPreview".into(), json!(summary_preview));
        return Value::Object(obj);
    }

    let mut val = serde_json::to_value(card).unwrap_or_else(|_| json!({}));
    if let Some(obj) = val.as_object_mut() {
        if let Some(gd) = gallery_dir.filter(|s| !s.trim().is_empty()) {
            obj.insert("galleryDir".into(), json!(gd));
        }
        obj.insert("isSummary".into(), json!(false));
        obj.insert("lorebookCount".into(), json!(lorebook_count));
        obj.insert("regexCount".into(), json!(regex_count));
        obj.insert("tavernHelperScriptCount".into(), json!(th_count));
        obj.insert("alternateGreetingCount".into(), json!(alt_greeting_count));
        obj.insert("hasTavernFrontend".into(), json!(has_tavern_frontend));
        obj.insert(
            "hasRubyAnalyzer".into(),
            json!(card.ruby_analyzer_config.is_some()),
        );
        obj.insert("summaryPreview".into(), json!(summary_preview));
    }
    val
}

fn text_contains_native_image_rule(text: &str) -> bool {
    if text.is_empty() {
        return false;
    }
    if text.contains("![") || text.contains("插图") || text.contains("图片槽位") {
        return true;
    }
    let lower = text.to_ascii_lowercase();
    lower.contains("<cg")
        || lower.contains("gallery")
        || lower.contains("<img")
        || lower.contains("{{img:")
        || lower.contains("<sceneinfo>")
        || lower.contains("<environment_details>")
}

/// Returns `true` when the card's own enabled lorebook entries or enabled regex scripts
/// already define image trigger / gallery rules (avoiding interference with card-native CG systems).
pub(super) fn card_has_native_image_rules(card: &CharacterCard) -> bool {
    let lore_has = card.lorebook.iter().filter(|e| e.enabled).any(|e| {
        text_contains_native_image_rule(&e.content) || text_contains_native_image_rule(&e.name)
    });
    if lore_has {
        return true;
    }
    card.regex_scripts.iter().filter(|r| r.enabled).any(|r| {
        text_contains_native_image_rule(&r.find_regex)
            || text_contains_native_image_rule(&r.replace_string)
    })
}

/// Synthesize a concise `@D1` (`depth: 1`, `order: 82`, `role: system`) worldbook entry listing
/// up to 24 local gallery image filenames when the card has local gallery files on disk AND
/// defines no native image rules of its own.
pub(super) fn build_local_gallery_worldbook_hit(
    card: &CharacterCard,
    gallery_filenames: &[String],
) -> Option<AttributedLoreHit> {
    if gallery_filenames.is_empty() || card_has_native_image_rules(card) {
        return None;
    }
    let listed: Vec<&str> = gallery_filenames
        .iter()
        .map(String::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .take(24)
        .collect();
    if listed.is_empty() {
        return None;
    }
    let file_list = listed.join("、");
    let content = format!(
        "[本地图库可用插图]\n当前角色本地图库包含以下图片文件（仅限从下列真实文件名中选择，严禁编造不存在的文件名）：\n{file_list}\n使用规则：仅当本轮剧情画面与某张图片明确契合时，可在对应段落末尾自然输出一行 `![简短画面说明](文件名)`（例如 `![画面说明]({})`）；如无明显匹配画面或近期刚插入过相同图片，则无需插图，保持纯文字叙事即可。",
        listed[0]
    );
    Some(AttributedLoreHit {
        worldbook_name: format!("{} · 本地图库", card.name),
        hit: crate::domain::stage::LorebookMatch {
            id: "__elaina_local_gallery_auto_d1__".into(),
            name: "本地图库插图目录".into(),
            content,
            priority: 10,
            order: 82,
            position: crate::domain::stage::LorebookPosition::AtDepth,
            depth: 1,
            role: PromptRole::System,
            outlet_name: None,
            score: 1.0,
            matched_by_keyword: false,
            matched_by_semantic: false,
            matched_by_recursion: false,
            matched_by_sticky: false,
            constant: true,
        },
    })
}

#[derive(Default)]
pub(super) struct TurnAssemblyExtras<'a> {
    pub(super) current_user_attachments: &'a [String],
    pub(super) extra_d0_injections: &'a [String],
    pub(super) guest_character_bios: &'a [(String, String)],
    pub(super) card_vars: Option<&'a BTreeMap<String, String>>,
    pub(super) attachment_manager: Option<&'a TheaterManager>,
}

fn is_placeholder_actor_label(s: &str) -> bool {
    let t = s.trim();
    t.is_empty()
        || matches!(
            t.to_ascii_lowercase().as_str(),
            "无" | "暂无" | "未知" | "空" | "none" | "null" | "n/a" | "-" | "—" | "–"
        )
}

fn push_authoritative_actor_name(
    out: &mut Vec<String>,
    raw: &str,
    player_name: Option<&str>,
) {
    let trimmed = raw
        .trim()
        .trim_matches(|c: char| matches!(c, '「' | '」' | '【' | '】' | '[' | ']' | '"' | '\''));
    if is_placeholder_actor_label(trimmed)
        || crate::domain::stage::universal_state::is_player_actor(trimmed, player_name)
    {
        return;
    }
    if !out
        .iter()
        .any(|existing| existing.eq_ignore_ascii_case(trimmed))
    {
        out.push(trimmed.to_string());
    }
}

fn extract_authoritative_present_actors_from_stat_data(
    stat_data: &Value,
    player_name: Option<&str>,
) -> Option<Vec<String>> {
    fn collect_value_names(val: &Value, out: &mut Vec<String>, player_name: Option<&str>) {
        match val {
            Value::Array(arr) => {
                for item in arr {
                    match item {
                        Value::String(s) => push_authoritative_actor_name(out, s, player_name),
                        Value::Object(map) => {
                            let is_present = map
                                .get("present")
                                .or_else(|| map.get("在场"))
                                .and_then(Value::as_bool)
                                .unwrap_or(true);
                            if is_present {
                                if let Some(name) = map
                                    .get("name")
                                    .or_else(|| map.get("名称"))
                                    .or_else(|| map.get("姓名"))
                                    .and_then(Value::as_str)
                                {
                                    push_authoritative_actor_name(out, name, player_name);
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            Value::String(s) => {
                for part in s.split(|c: char| {
                    matches!(c, '、' | ',' | '，' | ';' | '；' | '/' | '|')
                }) {
                    push_authoritative_actor_name(out, part, player_name);
                }
            }
            Value::Object(map) => {
                for (k, v) in map {
                    if k.starts_with('$') || k.starts_with('_') {
                        continue;
                    }
                    match v {
                        Value::Bool(true) => push_authoritative_actor_name(out, k, player_name),
                        Value::Object(inner) => {
                            if inner
                                .get("present")
                                .or_else(|| inner.get("在场"))
                                .and_then(Value::as_bool)
                                == Some(true)
                            {
                                let label = inner
                                    .get("name")
                                    .or_else(|| inner.get("名称"))
                                    .and_then(Value::as_str)
                                    .unwrap_or(k.as_str());
                                push_authoritative_actor_name(out, label, player_name);
                            }
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }

    fn walk_stat_obj(
        val: &Value,
        depth: usize,
        found_presence_field: &mut bool,
        actors: &mut Vec<String>,
        player_name: Option<&str>,
    ) {
        if depth > 4 {
            return;
        }
        let Some(map) = val.as_object() else {
            return;
        };
        for (k, v) in map {
            if k.starts_with('$') || k.starts_with('_') {
                continue;
            }
            let klc = k.trim().to_ascii_lowercase();
            let is_presence_key = matches!(
                klc.as_str(),
                "presentcharacters"
                    | "present_characters"
                    | "presentactors"
                    | "present_actors"
                    | "在场人物"
                    | "在场角色"
                    | "当前在场"
                    | "当前在场人物"
                    | "当前在场角色"
            );
            if is_presence_key {
                *found_presence_field = true;
                collect_value_names(v, actors, player_name);
            } else if let Value::Object(inner) = v {
                if let Some(pres) = inner
                    .get("present")
                    .or_else(|| inner.get("在场"))
                    .and_then(Value::as_bool)
                {
                    *found_presence_field = true;
                    if pres {
                        let label = inner
                            .get("name")
                            .or_else(|| inner.get("名称"))
                            .and_then(Value::as_str)
                            .unwrap_or(k.as_str());
                        push_authoritative_actor_name(actors, label, player_name);
                    }
                } else {
                    walk_stat_obj(v, depth + 1, found_presence_field, actors, player_name);
                }
            }
        }
    }

    let mut found_presence_field = false;
    let mut actors: Vec<String> = Vec::new();
    walk_stat_obj(
        stat_data,
        0,
        &mut found_presence_field,
        &mut actors,
        player_name,
    );
    found_presence_field.then_some(actors)
}

/// Resolve ONE authoritative scene visibility scope for the active ancestor path BEFORE
/// composing persona dossiers, universal world state, memory tables, chronicles, and
/// History RAG channels.
///
/// Never treats merely mentioned/remembered prose names or constant/pinned dossiers as
/// present; falls back to `presence_known = false` when no authoritative scene state exists.
pub(super) fn resolve_effective_scene_visibility_scope(
    session: &TheaterSession,
    universal_state: Option<&crate::domain::stage::universal_state::TheaterUniversalWorldState>,
    active_stat_data: Option<&Value>,
    player_name: Option<&str>,
) -> TheaterSceneVisibilityScope {
    let restricted = session
        .universal_status_config
        .as_ref()
        .is_some_and(|cfg| {
            cfg.enabled
                && cfg.perspective_mode
                    == crate::domain::stage::universal_state::TheaterNarrativePerspectiveMode::RestrictedPresent
        });

    let mut presence_known = false;
    let mut present_actor_names: Vec<String> = Vec::new();

    if let Some(univ) = universal_state {
        let has_tracked_npcs = univ.characters.iter().any(|c| {
            !c.name.trim().is_empty()
                && !c.id.eq_ignore_ascii_case("player")
                && !crate::domain::stage::universal_state::is_player_actor(&c.name, player_name)
        });
        if has_tracked_npcs {
            presence_known = true;
            for name in crate::domain::stage::universal_state::present_non_player_actors(
                univ,
                player_name,
            ) {
                push_authoritative_actor_name(&mut present_actor_names, &name, player_name);
            }
        }
    }

    if !presence_known {
        if let Some(stat) = active_stat_data {
            if let Some(stat_present) =
                extract_authoritative_present_actors_from_stat_data(stat, player_name)
            {
                presence_known = true;
                present_actor_names = stat_present;
            }
        }
    }

    let mut present_actor_keys: Vec<String> = Vec::new();
    for name in &present_actor_names {
        let key = normalize_ontology_npc_key(name);
        if !key.is_empty() && !present_actor_keys.contains(&key) {
            present_actor_keys.push(key);
        }
    }

    TheaterSceneVisibilityScope {
        restricted,
        present_actor_keys,
        present_actor_names,
        presence_known,
    }
}

fn text_matches_any_blocked_token_ci(text: &str, tokens: &[String]) -> bool {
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

fn filter_restricted_summary_text(raw: &str, blocked_tokens: &[String]) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() || blocked_tokens.is_empty() {
        return trimmed.to_string();
    }
    let mut kept_lines: Vec<String> = Vec::new();
    for line in trimmed.lines() {
        let lt = line.trim();
        if lt.is_empty() {
            continue;
        }
        if !text_matches_any_blocked_token_ci(lt, blocked_tokens) {
            kept_lines.push(lt.to_string());
            continue;
        }
        // Sentence-level gating so public context on the same line survives while
        // concealed/unaware clauses are omitted.
        let mut kept_sentences = String::new();
        let mut cur = String::new();
        for ch in lt.chars() {
            cur.push(ch);
            if matches!(ch, '。' | '！' | '？' | '；' | '!' | '?' | ';') {
                if !text_matches_any_blocked_token_ci(&cur, blocked_tokens) {
                    kept_sentences.push_str(&cur);
                }
                cur.clear();
            }
        }
        if !cur.trim().is_empty() && !text_matches_any_blocked_token_ci(&cur, blocked_tokens) {
            kept_sentences.push_str(&cur);
        }
        let cleaned = kept_sentences.trim();
        if !cleaned.is_empty() {
            kept_lines.push(cleaned.to_string());
        }
    }
    kept_lines.join("\n")
}

fn compose_scoped_branch_summary(
    session: &TheaterSession,
    active_node_set: &std::collections::HashSet<&str>,
    branch_leaf_id: Option<&str>,
    visibility_scope: &TheaterSceneVisibilityScope,
    unaware_origin_ids: &std::collections::HashSet<String>,
    concealed_tokens: &[String],
    unaware_tokens: &[String],
) -> String {
    if !visibility_scope.restricted {
        return session.compose_branch_summary_for_leaf(active_node_set, branch_leaf_id);
    }

    let mut blocked_tokens: Vec<String> = Vec::with_capacity(concealed_tokens.len() + unaware_tokens.len());
    for tok in concealed_tokens.iter().chain(unaware_tokens.iter()) {
        let t = tok.trim();
        if t.chars().count() >= 2 && !blocked_tokens.iter().any(|b| b.eq_ignore_ascii_case(t)) {
            blocked_tokens.push(t.to_string());
        }
    }

    let mut sections: Vec<String> = Vec::new();
    for entry in session.active_chronicles_for_nodes(active_node_set) {
        if !entry.covered_node_ids.is_empty()
            && !unaware_origin_ids.is_empty()
            && entry
                .covered_node_ids
                .iter()
                .all(|nid| unaware_origin_ids.contains(nid))
        {
            continue;
        }
        let filtered_body = filter_restricted_summary_text(entry.content.trim(), &blocked_tokens);
        if filtered_body.is_empty() {
            continue;
        }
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
        sections.push(format!(
            "## 【{badge} · {range}】{}\n{filtered_body}",
            entry.title.trim()
        ));
    }
    let branch_summary = session.resolve_branch_story_summary(branch_leaf_id);
    let filtered_summary = filter_restricted_summary_text(branch_summary.trim(), &blocked_tokens);
    if !filtered_summary.is_empty() {
        sections.push(format!("## 【自由手记】\n{filtered_summary}"));
    }
    sections.join("\n\n")
}

#[allow(dead_code, clippy::too_many_arguments)]
pub(super) async fn build_turn_assembly(
    session: &TheaterSession,
    card: &CharacterCard,
    preset: &TheaterPreset,
    persona: &UserPersona,
    worldbooks: &[Worldbook],
    global_regex: &[RegexScript],
    context_turns: &[TheaterTurn],
    branch_memory_tables: &[TheaterMemoryTable],
    user_text: &str,
    guided_instruction: Option<&str>,
    generation_type: &str,
    inject_typography_guide: bool,
    local_gallery_files: &[String],
    config: &RuntimeConfig,
    local_e5: LocalE5Embedder,
    embedding_cache: &LorebookEmbeddingCache,
    history_embedding_cache: &HistoryEmbeddingCache,
    repo: &Arc<dyn MemoryRepo>,
    local_vars: &mut BTreeMap<String, String>,
    global_vars: &mut BTreeMap<String, String>,
    lorebook_state: &mut LorebookTemporalState,
) -> crate::service::performance::AssembledPrompt {
    build_turn_assembly_with_extras(
        session,
        card,
        preset,
        persona,
        worldbooks,
        global_regex,
        context_turns,
        branch_memory_tables,
        user_text,
        guided_instruction,
        generation_type,
        None,
        inject_typography_guide,
        local_gallery_files,
        TurnAssemblyExtras::default(),
        config,
        local_e5,
        embedding_cache,
        history_embedding_cache,
        repo,
        local_vars,
        global_vars,
        lorebook_state,
    )
    .await
}

#[allow(dead_code, clippy::too_many_arguments)]
pub(super) async fn build_turn_assembly_with_continue_seed(
    session: &TheaterSession,
    card: &CharacterCard,
    preset: &TheaterPreset,
    persona: &UserPersona,
    worldbooks: &[Worldbook],
    global_regex: &[RegexScript],
    context_turns: &[TheaterTurn],
    branch_memory_tables: &[TheaterMemoryTable],
    user_text: &str,
    guided_instruction: Option<&str>,
    generation_type: &str,
    continue_seed_prose: Option<&str>,
    inject_typography_guide: bool,
    local_gallery_files: &[String],
    config: &RuntimeConfig,
    local_e5: LocalE5Embedder,
    embedding_cache: &LorebookEmbeddingCache,
    history_embedding_cache: &HistoryEmbeddingCache,
    repo: &Arc<dyn MemoryRepo>,
    local_vars: &mut BTreeMap<String, String>,
    global_vars: &mut BTreeMap<String, String>,
    lorebook_state: &mut LorebookTemporalState,
) -> crate::service::performance::AssembledPrompt {
    build_turn_assembly_with_extras(
        session,
        card,
        preset,
        persona,
        worldbooks,
        global_regex,
        context_turns,
        branch_memory_tables,
        user_text,
        guided_instruction,
        generation_type,
        continue_seed_prose,
        inject_typography_guide,
        local_gallery_files,
        TurnAssemblyExtras::default(),
        config,
        local_e5,
        embedding_cache,
        history_embedding_cache,
        repo,
        local_vars,
        global_vars,
        lorebook_state,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn build_turn_assembly_with_extras(
    session: &TheaterSession,
    card: &CharacterCard,
    preset: &TheaterPreset,
    persona: &UserPersona,
    worldbooks: &[Worldbook],
    global_regex: &[RegexScript],
    context_turns: &[TheaterTurn],
    branch_memory_tables: &[TheaterMemoryTable],
    user_text: &str,
    guided_instruction: Option<&str>,
    generation_type: &str,
    continue_seed_prose: Option<&str>,
    inject_typography_guide: bool,
    local_gallery_files: &[String],
    extras: TurnAssemblyExtras<'_>,
    config: &RuntimeConfig,
    local_e5: LocalE5Embedder,
    embedding_cache: &LorebookEmbeddingCache,
    history_embedding_cache: &HistoryEmbeddingCache,
    repo: &Arc<dyn MemoryRepo>,
    local_vars: &mut BTreeMap<String, String>,
    global_vars: &mut BTreeMap<String, String>,
    lorebook_state: &mut LorebookTemporalState,
) -> crate::service::performance::AssembledPrompt {
    build_turn_assembly_with_extras_and_leaf(
        session,
        card,
        preset,
        persona,
        worldbooks,
        global_regex,
        context_turns,
        branch_memory_tables,
        user_text,
        guided_instruction,
        generation_type,
        continue_seed_prose,
        inject_typography_guide,
        local_gallery_files,
        extras,
        None,
        config,
        local_e5,
        embedding_cache,
        history_embedding_cache,
        repo,
        local_vars,
        global_vars,
        lorebook_state,
    )
    .await
}

fn is_mostly_ascii(text: &str) -> bool {
    let mut total = 0usize;
    let mut ascii = 0usize;
    for ch in text.chars() {
        if ch.is_whitespace() {
            continue;
        }
        total += 1;
        if ch.is_ascii() {
            ascii += 1;
        }
    }
    total > 0 && ascii * 100 >= total * 85
}

fn contains_ascii_phrase(lower_text: &str, words: &[&str]) -> bool {
    if words.is_empty() {
        return false;
    }
    let tokens: Vec<&str> = lower_text
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect();
    tokens.windows(words.len()).any(|w| w == words)
}

fn has_negation_or_conditional_clause(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return false;
    }
    const ZH_MARKERS: &[&str] = &[
        "不", "未", "无", "非", "别", "莫", "否", "仅", "只", "除非", "但是", "但", "然而",
        "不过", "却", "否则", "如果", "若", "倘若", "假如", "前提", "例外", "禁止", "不得",
        "取消", "暂停", "延期", "改期", "停办", "作废", "不再",
    ];
    if ZH_MARKERS.iter().any(|m| trimmed.contains(m)) {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    const EN_WORDS: &[&str] = &[
        "not",
        "no",
        "never",
        "neither",
        "nor",
        "none",
        "without",
        "unless",
        "except",
        "excepting",
        "only",
        "but",
        "however",
        "although",
        "though",
        "if",
        "provided",
        "cancelled",
        "canceled",
        "postponed",
        "suspended",
    ];
    if EN_WORDS.iter().any(|w| contains_ascii_word(&lower, w)) {
        return true;
    }
    contains_ascii_phrase(&lower, &["called", "off"])
        || contains_ascii_phrase(&lower, &["no", "longer"])
}

fn starts_with_dangling_conditional(text: &str) -> bool {
    let trimmed = text.trim();
    const ZH_PREFIXES: &[&str] = &[
        "如果", "若", "倘若", "假如", "只要", "除非", "虽然", "尽管", "即便", "即使",
    ];
    if ZH_PREFIXES.iter().any(|p| trimmed.starts_with(p)) {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    let first_word = lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .find(|s| !s.is_empty())
        .unwrap_or("");
    matches!(
        first_word,
        "if" | "unless" | "although" | "though" | "while" | "provided"
    )
}

/// Bounded scene window helper for `WorldInferenceInput::scene_text` (trigger & invalidation
/// scanning only; never emitted as a premise snippet).
fn compact_scene_text_window(raw: &str, max_chars: usize) -> String {
    let collapsed = raw
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let trimmed = collapsed.trim();
    if trimmed.chars().count() <= max_chars {
        trimmed.to_string()
    } else {
        trimmed.chars().take(max_chars).collect()
    }
}

/// Clause-safe premise snippet compaction.
/// Never slices mid-clause or drops a trailing negation/conditional/exception clause;
/// returns an empty string when no safe complete sentence or clause fits within `max_chars`
/// so callers omit the premise whole rather than distorting its meaning.
fn compact_world_premise_snippet(raw: &str, max_chars: usize) -> String {
    let collapsed = raw
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let trimmed = collapsed.trim();
    if trimmed.is_empty() || max_chars == 0 {
        return String::new();
    }
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }

    // Scan depth-0 sentence and clause boundaries without breaking inside brackets/parentheses
    // or inside English `Month Day, YYYY` dates.
    let mut bracket_depth: usize = 0;
    let mut best_sentence: Option<(usize, usize)> = None; // (end_byte, clause_count)
    let mut best_clause: Option<(usize, usize)> = None; // (end_byte, clause_count)
    let mut clause_count: usize = 0;
    let mut prev_char: Option<char> = None;

    let mut iter = trimmed.char_indices().peekable();
    while let Some((idx, ch)) = iter.next() {
        let next_char = iter.peek().map(|&(_, c)| c);
        match ch {
            '(' | '（' | '[' | '【' | '「' | '《' => {
                bracket_depth += 1;
                prev_char = Some(ch);
                continue;
            }
            ')' | '）' | ']' | '】' | '」' | '》' => {
                bracket_depth = bracket_depth.saturating_sub(1);
                prev_char = Some(ch);
                continue;
            }
            _ => {}
        }

        if bracket_depth == 0 {
            let after_byte = idx + ch.len_utf8();
            let is_ascii_period_boundary = ch == '.'
                && !(prev_char.is_some_and(|p| p.is_ascii_digit())
                    && next_char.is_some_and(|n| n.is_ascii_digit()))
                && next_char.is_none_or(|n| n.is_whitespace());
            let is_sentence_delim =
                matches!(ch, '。' | '！' | '？' | '!' | '?') || is_ascii_period_boundary;
            let is_clause_delim = if matches!(ch, '；' | ';' | '，' | ',') {
                if ch == ',' {
                    let before = &trimmed[..idx];
                    let after = &trimmed[after_byte..];
                    !(ends_with_english_month_day(before) && starts_with_four_digit_year(after))
                } else {
                    true
                }
            } else {
                false
            };

            if is_sentence_delim {
                clause_count += 1;
                let candidate = trimmed[..after_byte].trim();
                if !candidate.is_empty() && candidate.chars().count() <= max_chars {
                    best_sentence = Some((after_byte, clause_count));
                }
            } else if is_clause_delim {
                clause_count += 1;
                let candidate = trimmed[..idx]
                    .trim()
                    .trim_end_matches(['，', ',', '；', ';', '：', ':'])
                    .trim();
                if !candidate.is_empty() && candidate.chars().count() <= max_chars {
                    best_clause = Some((after_byte, clause_count));
                }
            }
        }
        prev_char = Some(ch);
    }

    let (chosen_end, chosen_clauses, is_sentence) = match (best_sentence, best_clause) {
        (Some((se, sc)), _) => (se, sc, true),
        (None, Some((ce, cc))) => (ce, cc, false),
        (None, None) => return String::new(),
    };

    let selected = if is_sentence {
        trimmed[..chosen_end].trim()
    } else {
        trimmed[..chosen_end]
            .trim()
            .trim_end_matches(['，', ',', '；', ';', '：', ':'])
            .trim()
    };
    if selected.is_empty() || selected.chars().count() > max_chars {
        return String::new();
    }

    let remainder = trimmed[chosen_end..].trim();
    if !remainder.is_empty() {
        if has_negation_or_conditional_clause(remainder) {
            return String::new();
        }
        if chosen_clauses == 1 && starts_with_dangling_conditional(selected) {
            return String::new();
        }
    }

    selected.to_string()
}

fn is_cancelled_or_suspended_schedule(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return false;
    }
    const ZH_CANCEL_MARKERS: &[&str] = &[
        "已取消",
        "取消",
        "停办",
        "暂停",
        "作废",
        "延期",
        "改期",
        "不再举行",
        "不再举办",
    ];
    if ZH_CANCEL_MARKERS.iter().any(|m| trimmed.contains(m)) {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    const EN_CANCEL_WORDS: &[&str] = &["cancelled", "canceled", "postponed", "suspended"];
    if EN_CANCEL_WORDS.iter().any(|w| contains_ascii_word(&lower, w)) {
        return true;
    }
    contains_ascii_phrase(&lower, &["called", "off"])
        || contains_ascii_phrase(&lower, &["no", "longer"])
}

const LORE_CALENDAR_MAX_LINES_PER_ENTRY: usize = 200;
const LORE_CALENDAR_MAX_FACTS_PER_ENTRY: usize = 8;

fn is_explicit_public_actor(actor: &str) -> bool {
    let norm = actor.trim().to_ascii_lowercase();
    matches!(
        norm.as_str(),
        "public" | "all" | "everyone" | "公开" | "所有人" | "全员" | "众人" | "全镇" | "全城" | "公众"
    )
}

fn contains_ascii_word(lower_text: &str, word: &str) -> bool {
    lower_text
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|tok| tok == word)
}

fn has_private_epistemic_marker(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return false;
    }
    const ZH_MARKERS: &[&str] = &[
        "私密", "秘密", "暗中", "内部", "独自", "未公开", "不公开", "机密", "潜入", "暗格",
        "背着", "密谈", "密信", "密室", "私下", "仅限", "保密", "隐瞒", "藏在", "偷偷",
        "暗地", "幕后", "无人知晓", "避开众人", "私信", "窃听", "偷看",
    ];
    if ZH_MARKERS.iter().any(|m| trimmed.contains(m)) {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    const EN_MARKERS: &[&str] = &[
        "private",
        "secret",
        "confidential",
        "internal",
        "hidden",
        "covert",
        "offstage",
        "classified",
        "unwitnessed",
    ];
    EN_MARKERS.iter().any(|m| contains_ascii_word(&lower, m))
}

fn is_private_lore_schedule_text(text: &str) -> bool {
    if has_private_epistemic_marker(text) {
        return true;
    }
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return false;
    }
    const LORE_EXTRA_ZH_PRIVATE_MARKERS: &[&str] = &[
        "银行",
        "债务核查",
        "展期核查",
        "利息核查",
        "禁止外泄",
        "密谋",
        "内幕",
        "见不得光",
    ];
    if LORE_EXTRA_ZH_PRIVATE_MARKERS
        .iter()
        .any(|m| trimmed.contains(m))
    {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    const LORE_EXTRA_EN_PRIVATE_MARKERS: &[&str] = &[
        "restricted",
        "vault",
        "audit",
        "secretly",
        "covertly",
        "privately",
        "clandestine",
        "illicit",
    ];
    LORE_EXTRA_EN_PRIVATE_MARKERS
        .iter()
        .any(|m| contains_ascii_word(&lower, m))
}

fn is_whole_event_privacy_qualifier_clause(clause: &str) -> bool {
    let trimmed = clause
        .trim()
        .trim_matches(|c: char| {
            matches!(
                c,
                '(' | ')' | '（' | '）' | '[' | ']' | '【' | '】' | '「' | '」' | ' ' | '\t'
            )
        })
        .trim();
    if trimmed.is_empty() {
        return false;
    }
    const ZH_QUALIFIERS: &[&str] = &[
        "不公开",
        "未公开",
        "不对外公开",
        "仅限内部",
        "内部事务",
        "禁止外泄",
        "不得外泄",
        "保密",
        "严格保密",
        "高度机密",
        "绝密",
        "机密",
        "私密",
        "秘密",
    ];
    if ZH_QUALIFIERS.iter().any(|q| trimmed == *q) {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    const EN_QUALIFIERS: &[&str] = &[
        "private",
        "private only",
        "confidential",
        "strictly confidential",
        "internal",
        "internal only",
        "restricted",
        "classified",
        "secret",
        "not public",
        "do not disclose",
    ];
    EN_QUALIFIERS.iter().any(|q| lower == *q)
}

fn ends_with_english_month_day(s: &str) -> bool {
    let tokens: Vec<&str> = s
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect();
    let len = tokens.len();
    if len < 2 {
        return false;
    }
    if parse_english_month_name(tokens[len - 2]).is_some()
        && parse_ordinal_day_token(tokens[len - 1]).is_some()
    {
        return true;
    }
    // Also handle `September 15-18, 1602`
    if len >= 3
        && parse_english_month_name(tokens[len - 3]).is_some()
        && parse_ordinal_day_token(tokens[len - 2]).is_some()
        && parse_ordinal_day_token(tokens[len - 1]).is_some()
    {
        return true;
    }
    false
}

fn starts_with_four_digit_year(s: &str) -> bool {
    let trimmed = s.trim_start();
    let digits = trimmed.bytes().take_while(|b| b.is_ascii_digit()).count();
    digits == 4
}

fn split_lore_schedule_clauses(line: &str) -> Vec<(String, Option<char>)> {
    let mut clauses: Vec<(String, Option<char>)> = Vec::new();
    let mut buf = String::new();
    let mut iter = line.char_indices().peekable();
    while let Some((idx, ch)) = iter.next() {
        if matches!(ch, '。' | '；' | ';' | '，' | ',') {
            // Preserve commas inside English `Month Day, YYYY` dates (e.g. `September 15, 1602`).
            if ch == ',' {
                let rest = &line[idx + ch.len_utf8()..];
                if ends_with_english_month_day(&buf) && starts_with_four_digit_year(rest) {
                    buf.push(ch);
                    continue;
                }
            }
            let part = buf.trim();
            if !part.is_empty() {
                clauses.push((part.to_string(), Some(ch)));
            }
            buf.clear();
        } else {
            buf.push(ch);
        }
    }
    let tail = buf.trim();
    if !tail.is_empty() {
        clauses.push((tail.to_string(), None));
    }
    clauses
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct LoreScheduleLineClassification {
    audience: crate::domain::stage::WorldAudienceScope,
    sanitized_text: String,
    stripped_private_clauses: usize,
}

fn classify_and_sanitize_lore_schedule_line(
    line: &str,
    section_is_private: bool,
) -> LoreScheduleLineClassification {
    use crate::domain::stage::WorldAudienceScope;

    let trimmed = line.trim();
    if trimmed.is_empty() {
        return LoreScheduleLineClassification {
            audience: WorldAudienceScope::Restricted,
            sanitized_text: "[restricted_lore_schedule]".to_string(),
            stripped_private_clauses: 0,
        };
    }

    let clauses = split_lore_schedule_clauses(trimmed);
    let total_clauses = clauses.len().max(1);

    // Fail-closed: an enclosing private/secret/internal heading or entry title forces Restricted.
    if section_is_private {
        return LoreScheduleLineClassification {
            audience: WorldAudienceScope::Restricted,
            sanitized_text: "[restricted_lore_schedule]".to_string(),
            stripped_private_clauses: total_clauses,
        };
    }

    // Identify the core schedule clause(s) carrying the date/weekday + event title/subject.
    let date_idx = clauses
        .iter()
        .position(|(c, _)| parse_lore_line_calendar_fact(c).is_some())
        .unwrap_or(0);
    let mut core_end_idx = date_idx;
    if let Some((date_clause, _)) = clauses.get(date_idx) {
        if normalize_schedule_subject_key(date_clause).is_empty() && date_idx + 1 < clauses.len() {
            core_end_idx = date_idx + 1;
        }
    }

    // Fail-closed: if the core schedule clause(s) themselves carry any private/internal marker,
    // classify the entire record as Restricted.
    if clauses[..=core_end_idx]
        .iter()
        .any(|(c, _)| is_private_lore_schedule_text(c))
    {
        return LoreScheduleLineClassification {
            audience: WorldAudienceScope::Restricted,
            sanitized_text: "[restricted_lore_schedule]".to_string(),
            stripped_private_clauses: total_clauses,
        };
    }

    // Inspect trailing clauses after the core schedule fact:
    // - A bare whole-event visibility qualifier (e.g. `，不公开`, `，禁止外泄`) marks the whole event Restricted.
    // - Any trailing clause with a private marker (e.g. `，亦有商贩借机暗中交易`) drops that clause
    //   and all subsequent clauses elaborating on the secret, leaving only the public schedule clauses.
    let mut keep_until = clauses.len();
    for idx in (core_end_idx + 1)..clauses.len() {
        let clause = &clauses[idx].0;
        if is_whole_event_privacy_qualifier_clause(clause) {
            return LoreScheduleLineClassification {
                audience: WorldAudienceScope::Restricted,
                sanitized_text: "[restricted_lore_schedule]".to_string(),
                stripped_private_clauses: total_clauses,
            };
        }
        if is_private_lore_schedule_text(clause) {
            keep_until = idx;
            break;
        }
    }

    let stripped_private_clauses = clauses.len().saturating_sub(keep_until);
    let mut sanitized = String::new();
    for (idx, (clause, _delim)) in clauses[..keep_until].iter().enumerate() {
        if idx > 0 {
            if let Some(prev_delim) = clauses[idx - 1].1 {
                sanitized.push(prev_delim);
                if matches!(prev_delim, ',' | ';') {
                    sanitized.push(' ');
                }
            } else {
                sanitized.push('，');
            }
        }
        sanitized.push_str(clause.trim());
    }

    let sanitized = sanitized.trim().to_string();
    if sanitized.is_empty() || is_private_lore_schedule_text(&sanitized) {
        return LoreScheduleLineClassification {
            audience: WorldAudienceScope::Restricted,
            sanitized_text: "[restricted_lore_schedule]".to_string(),
            stripped_private_clauses: total_clauses,
        };
    }

    LoreScheduleLineClassification {
        audience: WorldAudienceScope::Public,
        sanitized_text: sanitized,
        stripped_private_clauses,
    }
}

fn strip_ascii_word_prefix<'a>(s: &'a str, word: &str) -> Option<&'a str> {
    if s.len() < word.len() {
        return None;
    }
    let bytes = s.as_bytes();
    if !bytes[..word.len()].eq_ignore_ascii_case(word.as_bytes()) {
        return None;
    }
    if bytes.len() > word.len() && bytes[word.len()].is_ascii_alphanumeric() {
        return None;
    }
    Some(&s[word.len()..])
}

fn strip_leading_cn_or_ascii_num(s: &str, allow_zheng: bool) -> Option<(u8, &str)> {
    let ascii_len = s.bytes().take_while(|b| b.is_ascii_digit()).count();
    if ascii_len > 0 {
        let val = s[..ascii_len].parse::<u8>().ok()?;
        return Some((val, &s[ascii_len..]));
    }
    let cn_len: usize = s
        .chars()
        .take_while(|c| {
            matches!(
                c,
                '一' | '二' | '三' | '四' | '五' | '六' | '七' | '八' | '九' | '十'
            ) || (allow_zheng && *c == '正')
        })
        .map(char::len_utf8)
        .sum();
    if cn_len > 0 {
        let val = parse_simple_cn_u8(&s[..cn_len])?;
        return Some((val, &s[cn_len..]));
    }
    None
}

fn strip_leading_date_or_weekday_token(s: &str, saw_schedule_cue: bool) -> Option<(&str, bool)> {
    let trimmed = s.trim_start_matches(|c: char| {
        matches!(
            c,
            ' ' | '\t'
                | '：'
                | ':'
                | '-'
                | '–'
                | '—'
                | '~'
                | '～'
                | '，'
                | ','
                | '、'
                | '。'
                | '.'
                | '；'
                | ';'
                | '·'
                | '•'
                | '|'
        )
    });
    if trimmed.is_empty() {
        return None;
    }

    // 1. Chinese weekday with optional leading `每` (`每周日`, `每星期一`, `每礼拜天`, `周日`, ...)
    const ZH_WEEKDAY_TOKENS: &[&str] = &[
        "每星期日", "每星期天", "每星期一", "每星期二", "每星期三", "每星期四", "每星期五",
        "每星期六", "每周日", "每周天", "每周一", "每周二", "每周三", "每周四", "每周五",
        "每周六", "每礼拜日", "每礼拜天", "每礼拜一", "每礼拜二", "每礼拜三", "每礼拜四",
        "每礼拜五", "每礼拜六", "星期日", "星期天", "星期一", "星期二", "星期三", "星期四",
        "星期五", "星期六", "周日", "周天", "周一", "周二", "周三", "周四", "周五", "周六",
        "礼拜日", "礼拜天", "礼拜一", "礼拜二", "礼拜三", "礼拜四", "礼拜五", "礼拜六",
    ];
    for tok in ZH_WEEKDAY_TOKENS {
        if let Some(rest) = trimmed.strip_prefix(tok) {
            return Some((rest, true));
        }
    }

    // 2. Chinese recurrence/temporal cue prefixes (`每年`, `每月`, `每逢`, `逢`, `定于`, `将于`)
    for cue in [
        "每年的", "每年", "每月的", "每月", "每周的", "每周", "每逢", "逢", "定于", "将于",
    ] {
        if let Some(rest) = trimmed.strip_prefix(cue) {
            return Some((rest, true));
        }
    }

    // 3. ASCII `YYYY[-/.]MM[-/.]DD` (+ optional range `~YYYY-MM-DD` / `-MM-DD` / `-DD`)
    {
        let bytes = trimmed.as_bytes();
        let y_len = bytes.iter().take_while(|b| b.is_ascii_digit()).count();
        if y_len == 4 && y_len < bytes.len() && matches!(bytes[y_len], b'-' | b'/' | b'.') {
            let sep = bytes[y_len];
            let m_start = y_len + 1;
            let m_len = bytes[m_start..]
                .iter()
                .take_while(|b| b.is_ascii_digit())
                .count();
            let m_end = m_start + m_len;
            if (1..=2).contains(&m_len) && m_end < bytes.len() && bytes[m_end] == sep {
                let d_start = m_end + 1;
                let d_len = bytes[d_start..]
                    .iter()
                    .take_while(|b| b.is_ascii_digit())
                    .count();
                let d_end = d_start + d_len;
                if (1..=2).contains(&d_len) {
                    if let (Ok(m), Ok(d)) = (
                        trimmed[m_start..m_end].parse::<u8>(),
                        trimmed[d_start..d_end].parse::<u8>(),
                    ) {
                        if (1..=12).contains(&m) && (1..=31).contains(&d) {
                            let mut rest = &trimmed[d_end..];
                            if let Some((_, after_end)) = parse_ascii_date_range_tail(rest, m, d) {
                                rest = after_end;
                            }
                            return Some((rest, true));
                        }
                    }
                }
            }
        }
    }

    // 4. Chinese `[YYYY年]M月D[日|号]` (+ optional range `-18日` / `至18日` / `～9月18日` / `-10月2日`)
    {
        let mut cursor = trimmed;
        let y_len = cursor.bytes().take_while(|b| b.is_ascii_digit()).count();
        if (1..=4).contains(&y_len) {
            if let Some(after_y) = cursor[y_len..].strip_prefix('年') {
                cursor = after_y.trim_start();
            }
        }
        if let Some((m, after_m_num)) = strip_leading_cn_or_ascii_num(cursor, true) {
            if (1..=12).contains(&m) {
                if let Some(after_yue) = after_m_num.strip_prefix('月') {
                    let after_yue = after_yue.trim_start();
                    if let Some((d, after_d)) = strip_leading_cn_or_ascii_num(after_yue, false) {
                        if (1..=31).contains(&d) {
                            let (had_unit, after_unit) =
                                if let Some(r) = after_d.strip_prefix(['日', '号']) {
                                    (true, r)
                                } else {
                                    (false, after_d)
                                };
                            if let Some((_, after_range)) =
                                parse_cn_month_day_range_tail(after_unit, m, d, !had_unit)
                            {
                                return Some((after_range, true));
                            }
                            if had_unit {
                                return Some((after_unit, true));
                            }
                        }
                    }
                }
            }
        }
    }

    // 5. Chinese monthly day `初?D[日|号]` (+ optional range `-18日`)
    {
        let cursor = trimmed.strip_prefix('初').unwrap_or(trimmed);
        if let Some((d, after_d)) = strip_leading_cn_or_ascii_num(cursor, false) {
            if (1..=31).contains(&d) {
                let (had_unit, after_unit) = if let Some(r) = after_d.strip_prefix(['日', '号']) {
                    (true, r)
                } else {
                    (false, after_d)
                };
                if let Some((_, after_range)) =
                    parse_cn_day_only_range_tail(after_unit, d, !had_unit)
                {
                    return Some((after_range, true));
                }
                if had_unit {
                    return Some((after_unit, true));
                }
            }
        }
    }

    // 6. English recurrence cues (`every`, `each`, `monthly`, `weekly`, `annually`, `yearly`)
    for cue in [
        "annually", "yearly", "monthly", "weekly", "every", "each",
    ] {
        if let Some(rest) = strip_ascii_word_prefix(trimmed, cue) {
            return Some((rest, true));
        }
    }
    if saw_schedule_cue {
        for cue in ["month", "on", "the", "day", "of"] {
            if let Some(rest) = strip_ascii_word_prefix(trimmed, cue) {
                return Some((rest, true));
            }
        }
    }

    // 7. English weekday (`Sunday`..`Saturday`, plus short `Sun`..`Sat` after a cue)
    const EN_FULL_WEEKDAYS: &[&str] = &[
        "sundays",
        "sunday",
        "mondays",
        "monday",
        "tuesdays",
        "tuesday",
        "wednesdays",
        "wednesday",
        "thursdays",
        "thursday",
        "fridays",
        "friday",
        "saturdays",
        "saturday",
    ];
    for wd in EN_FULL_WEEKDAYS {
        if let Some(rest) = strip_ascii_word_prefix(trimmed, wd) {
            return Some((rest, true));
        }
    }
    if saw_schedule_cue {
        for wd in ["sun", "mon", "tues", "tue", "wed", "thurs", "thur", "thu", "fri", "sat"] {
            if let Some(rest) = strip_ascii_word_prefix(trimmed, wd) {
                return Some((rest, true));
            }
        }
    }

    // 8. English `Month Day([range])(, YYYY)?` or `Ordinal([range]) (of Month | Month | of every month)`
    let spans = ascii_word_spans(trimmed);
    if !spans.is_empty() && spans[0].0 == 0 {
        if let Some(m) = parse_english_month_name(spans[0].2) {
            if let Some(sp1) = spans.get(1) {
                let gap01 = &trimmed[spans[0].1..sp1.0];
                if gap01.chars().all(|c| c.is_whitespace() || c == '.') {
                    if let Some(d) = parse_ordinal_day_token(sp1.2) {
                        let mut end_idx = 1usize;
                        if let Some((_em, _ed, r_idx)) =
                            parse_english_range_after_day(trimmed, &spans, 1, m, d)
                        {
                            end_idx = r_idx;
                        }
                        if let Some(yr_sp) = spans.get(end_idx + 1) {
                            let gap_y = &trimmed[spans[end_idx].1..yr_sp.0];
                            if yr_sp.2.len() == 4
                                && yr_sp.2.bytes().all(|b| b.is_ascii_digit())
                                && gap_y.chars().all(|c| c.is_whitespace() || c == ',')
                            {
                                end_idx += 1;
                            }
                        }
                        return Some((&trimmed[spans[end_idx].1..], true));
                    }
                }
            }
        }
        if let Some(d) = parse_ordinal_day_token(spans[0].2) {
            let mut end_idx = 0usize;
            if let Some((_ed, r_idx)) = parse_english_day_only_range_after(trimmed, &spans, 0, d) {
                end_idx = r_idx;
            }
            if let Some(next_sp) = spans.get(end_idx + 1) {
                if next_sp.2.eq_ignore_ascii_case("of") {
                    if let Some(after_of) = spans.get(end_idx + 2) {
                        if parse_english_month_name(after_of.2).is_some() {
                            let mut final_idx = end_idx + 2;
                            if let Some(yr_sp) = spans.get(final_idx + 1) {
                                if yr_sp.2.len() == 4 && yr_sp.2.bytes().all(|b| b.is_ascii_digit())
                                {
                                    final_idx += 1;
                                }
                            }
                            return Some((&trimmed[spans[final_idx].1..], true));
                        }
                        if (after_of.2.eq_ignore_ascii_case("every")
                            || after_of.2.eq_ignore_ascii_case("each"))
                            && spans
                                .get(end_idx + 3)
                                .is_some_and(|sp| sp.2.eq_ignore_ascii_case("month"))
                        {
                            return Some((&trimmed[spans[end_idx + 3].1..], true));
                        }
                    }
                } else if parse_english_month_name(next_sp.2).is_some() {
                    let mut final_idx = end_idx + 1;
                    if let Some(yr_sp) = spans.get(final_idx + 1) {
                        if yr_sp.2.len() == 4 && yr_sp.2.bytes().all(|b| b.is_ascii_digit()) {
                            final_idx += 1;
                        }
                    }
                    return Some((&trimmed[spans[final_idx].1..], true));
                }
            }
        }
    }

    None
}

fn normalize_schedule_subject_key(sanitized_text: &str) -> String {
    let mut cursor = sanitized_text.trim();
    let mut stripped_any_temporal = false;
    for _ in 0..8 {
        if let Some((rest, matched)) =
            strip_leading_date_or_weekday_token(cursor, stripped_any_temporal)
        {
            if rest.len() == cursor.len() {
                break;
            }
            cursor = rest;
            stripped_any_temporal |= matched;
        } else {
            break;
        }
    }

    cursor = cursor.trim_start_matches(|c: char| {
        matches!(
            c,
            ' ' | '\t'
                | '：'
                | ':'
                | '-'
                | '–'
                | '—'
                | '~'
                | '～'
                | '，'
                | ','
                | '、'
                | '。'
                | '.'
                | '；'
                | ';'
                | '·'
                | '•'
                | '|'
        )
    });
    if stripped_any_temporal {
        if let Some(rest) = cursor.strip_prefix('的') {
            if !rest.trim().is_empty() {
                cursor = rest.trim_start();
            }
        }
        const ZH_GENERIC_SCHEDULE_VERBS: &[&str] = &[
            "举行", "举办", "实施", "进行", "开展", "召开", "开启", "开始", "施行", "实行", "例行",
        ];
        for verb in ZH_GENERIC_SCHEDULE_VERBS {
            if let Some(rest) = cursor.strip_prefix(verb) {
                if !rest.trim().is_empty() {
                    cursor = rest.trim_start();
                    break;
                }
            }
        }
        const EN_GENERIC_SCHEDULE_VERBS: &[&str] = &[
            "holds", "hold", "held", "hosts", "host", "conducts", "conduct", "enforces", "enforce",
            "runs", "run",
        ];
        for verb in EN_GENERIC_SCHEDULE_VERBS {
            if let Some(rest) = strip_ascii_word_prefix(cursor, verb) {
                if !rest.trim().is_empty() {
                    cursor = rest.trim_start();
                    break;
                }
            }
        }
    }

    cursor
        .chars()
        .filter(|c| c.is_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .take(48)
        .collect()
}

fn has_explicit_public_event_marker(
    evt: &crate::domain::stage::universal_state::TheaterUniversalEventRecord,
) -> bool {
    if evt.participants.iter().any(|p| is_explicit_public_actor(p)) {
        return true;
    }
    let summary = evt.summary.trim();
    if summary.is_empty() {
        return false;
    }
    const ZH_PUBLIC_MARKERS: &[&str] = &[
        "公开", "公告", "布告", "通告", "宣读", "宣布", "正式送达", "已送达", "张贴", "公示",
        "广播", "大庭广众", "当众", "全镇", "全城", "公开发布", "公函", "告示",
    ];
    if ZH_PUBLIC_MARKERS.iter().any(|m| summary.contains(m)) {
        return true;
    }
    let lower = summary.to_ascii_lowercase();
    const EN_PUBLIC_MARKERS: &[&str] = &[
        "public",
        "announced",
        "announcement",
        "proclaimed",
        "notice",
        "broadcast",
        "delivered",
    ];
    EN_PUBLIC_MARKERS
        .iter()
        .any(|m| contains_ascii_word(&lower, m))
}

fn push_normalized_actor_keys(out: &mut Vec<String>, actor: &str, player_name: Option<&str>) {
    let actor_key = normalize_ontology_npc_key(actor);
    let actor_raw = actor.trim().to_ascii_lowercase();
    if !actor_key.is_empty() && !out.contains(&actor_key) {
        out.push(actor_key);
    }
    if !actor_raw.is_empty() && !out.contains(&actor_raw) {
        out.push(actor_raw);
    }
    if crate::domain::stage::universal_state::is_player_actor(actor, player_name) {
        if !out.iter().any(|k| k == "player") {
            out.push("player".to_string());
        }
        if let Some(pn) = player_name {
            let pk = normalize_ontology_npc_key(pn);
            if !pk.is_empty() && !out.contains(&pk) {
                out.push(pk);
            }
        }
    }
}

fn actor_matches_audience_keys(
    actor: &str,
    player_name: Option<&str>,
    audience_actor_keys: &[String],
) -> bool {
    let mut keys = Vec::new();
    push_normalized_actor_keys(&mut keys, actor, player_name);
    keys.iter()
        .any(|k| audience_actor_keys.iter().any(|ak| ak == k))
}

fn commitment_world_audience(
    commitment: &crate::domain::stage::universal_state::TheaterUniversalCommitment,
    audience_actor_keys: &[String],
    visibility_scope: &TheaterSceneVisibilityScope,
    player_name: Option<&str>,
    combined_text: &str,
    restricted_blocked: bool,
) -> (crate::domain::stage::WorldAudienceScope, Vec<String>) {
    use crate::domain::stage::universal_state::TheaterAwarenessLevel;
    use crate::domain::stage::WorldAudienceScope;

    // Strict fail-closed: missing epistemic provenance NEVER defaults to Public!
    if commitment.epistemic.is_empty() || restricted_blocked {
        return (WorldAudienceScope::Restricted, Vec::new());
    }

    let mut known_disclosed_to: Vec<String> = Vec::new();
    let mut has_explicit_public_known = false;
    let mut has_any_non_known = false;
    let mut has_blocking_non_known = false;

    for view in &commitment.epistemic {
        match view.level {
            TheaterAwarenessLevel::Known => {
                if is_explicit_public_actor(&view.actor) {
                    has_explicit_public_known = true;
                } else {
                    push_normalized_actor_keys(&mut known_disclosed_to, &view.actor, player_name);
                }
            }
            TheaterAwarenessLevel::PartiallyInformed
            | TheaterAwarenessLevel::Unaware
            | TheaterAwarenessLevel::Misled => {
                has_any_non_known = true;
                if !visibility_scope.presence_known
                    || audience_actor_keys.is_empty()
                    || actor_matches_audience_keys(&view.actor, player_name, audience_actor_keys)
                {
                    has_blocking_non_known = true;
                }
            }
        }
    }

    let has_private_text = has_private_epistemic_marker(combined_text)
        || has_private_epistemic_marker(&commitment.status_note);

    // If any present actor (or unknown presence) is Unaware/Misled/PartiallyInformed, fail-closed.
    if has_blocking_non_known {
        return (WorldAudienceScope::Restricted, Vec::new());
    }

    // Explicit public audience entry with `Known`, no private/secret markers, and no blocking actors.
    if has_explicit_public_known
        && !has_private_text
        && (!has_any_non_known || visibility_scope.presence_known)
    {
        return (WorldAudienceScope::Public, Vec::new());
    }

    // When `presence_known == false`, NEVER treat a non-public commitment as public or disclosed.
    if !visibility_scope.presence_known {
        return (WorldAudienceScope::Restricted, Vec::new());
    }

    let all_present_known = !audience_actor_keys.is_empty()
        && audience_actor_keys
            .iter()
            .all(|ak| known_disclosed_to.iter().any(|dk| dk == ak));

    if all_present_known && !has_private_text && !visibility_scope.restricted {
        (WorldAudienceScope::Public, known_disclosed_to)
    } else if all_present_known && !has_private_text {
        (WorldAudienceScope::Restricted, known_disclosed_to)
    } else {
        (WorldAudienceScope::Restricted, Vec::new())
    }
}

fn recent_event_world_audience(
    evt: &crate::domain::stage::universal_state::TheaterUniversalEventRecord,
    audience_actor_keys: &[String],
    visibility_scope: &TheaterSceneVisibilityScope,
    player_name: Option<&str>,
    restricted_blocked: bool,
) -> (crate::domain::stage::WorldAudienceScope, Vec<String>) {
    use crate::domain::stage::WorldAudienceScope;

    if restricted_blocked
        || has_private_epistemic_marker(&evt.summary)
        || has_private_epistemic_marker(&evt.location_name)
    {
        return (WorldAudienceScope::Restricted, Vec::new());
    }

    if has_explicit_public_event_marker(evt) {
        return (WorldAudienceScope::Public, Vec::new());
    }

    // Without explicit public visibility/announcement, require known scene presence
    // and explicit witness provenance covering the present audience.
    if !visibility_scope.presence_known || evt.participants.is_empty() {
        return (WorldAudienceScope::Restricted, Vec::new());
    }

    let mut witness_keys: Vec<String> = Vec::new();
    for participant in &evt.participants {
        push_normalized_actor_keys(&mut witness_keys, participant, player_name);
    }

    if !audience_actor_keys.is_empty()
        && audience_actor_keys
            .iter()
            .all(|ak| witness_keys.iter().any(|wk| wk == ak))
    {
        (WorldAudienceScope::Public, witness_keys)
    } else {
        (WorldAudienceScope::Restricted, witness_keys)
    }
}

fn is_markdown_table_separator(line: &str) -> bool {
    let trimmed = line.trim();
    if trimmed.is_empty() || !trimmed.contains('-') {
        return false;
    }
    trimmed
        .chars()
        .all(|c| matches!(c, '|' | '-' | ':' | ' ' | '\t'))
}

fn strip_markdown_line_prefix(raw_trimmed: &str) -> String {
    let mut s = raw_trimmed.trim();

    // Strip blockquote prefixes (`> `).
    while let Some(rest) = s.strip_prefix('>') {
        s = rest.trim_start();
    }

    // Handle Markdown table rows (`| col1 | col2 |`).
    if s.starts_with('|') && s.ends_with('|') && s.len() >= 2 {
        let cells: Vec<String> = s
            .trim_matches('|')
            .split('|')
            .map(|c| {
                c.trim()
                    .replace("**", "")
                    .replace("__", "")
                    .replace('`', "")
            })
            .filter(|c| !c.is_empty())
            .collect();
        return cells.join("：");
    }

    // Strip unordered bullet prefixes (`- `, `* `, `+ `, `• `, `· `, `— `).
    for prefix in ["- ", "* ", "+ ", "• ", "· ", "— ", "– "] {
        if let Some(rest) = s.strip_prefix(prefix) {
            s = rest.trim_start();
            break;
        }
    }
    if s.starts_with('-') || s.starts_with('*') || s.starts_with('•') {
        let mut chars = s.chars();
        let first = chars.next();
        let rest = chars.as_str();
        if matches!(first, Some('-') | Some('*') | Some('•'))
            && !rest.starts_with('*')
            && !rest.starts_with('-')
        {
            s = rest.trim_start();
        }
    }

    // Strip numbered list prefixes (`1. `, `1) `, `1、`, `(1) `, `（1）`).
    if let Some(rest) = s
        .strip_prefix('(')
        .or_else(|| s.strip_prefix('（'))
    {
        let digits_len = rest.bytes().take_while(|b| b.is_ascii_digit()).count();
        if (1..=3).contains(&digits_len) {
            let after_digits = &rest[digits_len..];
            if let Some(after_close) = after_digits
                .strip_prefix(')')
                .or_else(|| after_digits.strip_prefix('）'))
            {
                s = after_close.trim_start();
            }
        }
    } else {
        let digits_len = s.bytes().take_while(|b| b.is_ascii_digit()).count();
        if (1..=3).contains(&digits_len) {
            let after_digits = &s[digits_len..];
            if let Some(after_sep) = after_digits
                .strip_prefix(". ")
                .or_else(|| after_digits.strip_prefix(") "))
                .or_else(|| after_digits.strip_prefix('、'))
                .or_else(|| after_digits.strip_prefix("）"))
            {
                s = after_sep.trim_start();
            }
        }
    }

    s.replace("**", "")
        .replace("__", "")
        .replace('`', "")
        .trim()
        .to_string()
}

fn detect_lore_section_heading(raw_trimmed: &str) -> Option<(u8, String)> {
    let trimmed = raw_trimmed.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with('#') {
        let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
        let level = hashes.clamp(1, 6) as u8;
        let heading = trimmed[hashes..].trim();
        return (!heading.is_empty()).then(|| (level, heading.to_string()));
    }
    if trimmed.chars().count() <= 40 {
        if (trimmed.starts_with('【') && trimmed.ends_with('】'))
            || (trimmed.starts_with('[') && trimmed.ends_with(']'))
            || (trimmed.starts_with('「') && trimmed.ends_with('」'))
        {
            let inner = trimmed
                .trim_start_matches(['【', '[', '「'])
                .trim_end_matches(['】', ']', '」'])
                .trim();
            return (!inner.is_empty()).then(|| (7, inner.to_string()));
        }
        if (trimmed.starts_with("**") && trimmed.ends_with("**") && trimmed.len() > 4)
            || (trimmed.starts_with("__") && trimmed.ends_with("__") && trimmed.len() > 4)
        {
            let inner = trimmed[2..trimmed.len() - 2].trim();
            if !inner.is_empty() && !inner.contains('：') && !inner.contains(':') {
                return Some((7, inner.to_string()));
            }
        }
        if (trimmed.ends_with('：') || trimmed.ends_with(':'))
            && !trimmed.starts_with(['-', '*', '+', '•', '|'])
        {
            let inner = trimmed.trim_end_matches(['：', ':']).trim();
            if !inner.is_empty() && inner.chars().count() <= 24 {
                return Some((7, inner.to_string()));
            }
        }
    }
    None
}

fn parse_simple_cn_u8(s: &str) -> Option<u8> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    if s.chars().all(|c| c.is_ascii_digit()) {
        return s.parse::<u8>().ok();
    }
    let digit = |c: char| -> Option<u8> {
        match c {
            '一' | '正' => Some(1),
            '二' => Some(2),
            '三' => Some(3),
            '四' => Some(4),
            '五' => Some(5),
            '六' => Some(6),
            '七' => Some(7),
            '八' => Some(8),
            '九' => Some(9),
            _ => None,
        }
    };
    let chars: Vec<char> = s.chars().collect();
    if chars.len() == 1 {
        return if chars[0] == '十' {
            Some(10)
        } else {
            digit(chars[0])
        };
    }
    if let Some(pos) = chars.iter().position(|&c| c == '十') {
        let tens = if pos == 0 {
            1
        } else if pos == 1 {
            digit(chars[0])?
        } else {
            return None;
        };
        let ones = if pos + 1 == chars.len() {
            0
        } else if pos + 2 == chars.len() {
            digit(chars[pos + 1])?
        } else {
            return None;
        };
        return Some(tens * 10 + ones);
    }
    None
}

fn parse_english_month_name(tok: &str) -> Option<u8> {
    match tok.trim().to_ascii_lowercase().as_str() {
        "january" | "jan" => Some(1),
        "february" | "feb" => Some(2),
        "march" | "mar" => Some(3),
        "april" | "apr" => Some(4),
        "may" => Some(5),
        "june" | "jun" => Some(6),
        "july" | "jul" => Some(7),
        "august" | "aug" => Some(8),
        "september" | "sep" | "sept" => Some(9),
        "october" | "oct" => Some(10),
        "november" | "nov" => Some(11),
        "december" | "dec" => Some(12),
        _ => None,
    }
}

fn parse_ordinal_day_token(tok: &str) -> Option<u8> {
    let lower = tok.trim().to_ascii_lowercase();
    let trimmed = lower
        .strip_suffix("st")
        .or_else(|| lower.strip_suffix("nd"))
        .or_else(|| lower.strip_suffix("rd"))
        .or_else(|| lower.strip_suffix("th"))
        .unwrap_or(&lower);
    if trimmed.is_empty() || !trimmed.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    trimmed
        .parse::<u8>()
        .ok()
        .filter(|d| (1..=31).contains(d))
}

fn ascii_word_spans(text: &str) -> Vec<(usize, usize, &str)> {
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i].is_ascii_alphanumeric() {
            let start = i;
            while i < bytes.len() && bytes[i].is_ascii_alphanumeric() {
                i += 1;
            }
            out.push((start, i, &text[start..i]));
        } else {
            i += 1;
        }
    }
    out
}

fn is_cn_or_ascii_range_gap(gap: &str) -> bool {
    let trimmed = gap.trim();
    !trimmed.is_empty()
        && trimmed
            .chars()
            .all(|c| matches!(c, '-' | '–' | '—' | '~' | '～' | ' '))
        && trimmed
            .chars()
            .any(|c| matches!(c, '-' | '–' | '—' | '~' | '～'))
}

fn is_valid_day_boundary_after_cn_num(rest: &str) -> bool {
    match rest.chars().next() {
        None => true,
        Some(c) => matches!(
            c,
            ' ' | '\t'
                | '：'
                | ':'
                | '，'
                | ','
                | '。'
                | '；'
                | ';'
                | '）'
                | ')'
                | '】'
                | ']'
                | '」'
                | '、'
        ),
    }
}

fn parse_cn_month_day_range_tail<'a>(
    rest_after_start: &'a str,
    start_month: u8,
    start_day: u8,
    require_unit: bool,
) -> Option<((u8, u8), &'a str)> {
    let trimmed = rest_after_start.trim_start();
    let after_conn = trimmed
        .strip_prefix(['-', '–', '—', '~', '～', '至', '到'])?
        .trim_start();
    // Strip optional repeated `YYYY年` on the right-hand side (`1602年9月15日-1602年9月18日`).
    let mut rhs = after_conn;
    let y_len = rhs.bytes().take_while(|b| b.is_ascii_digit()).count();
    if (1..=4).contains(&y_len) {
        if let Some(after_y) = rhs[y_len..].strip_prefix('年') {
            rhs = after_y.trim_start();
        }
    }

    // 1. Cross-month or explicit month on RHS: `9月18日` / `10月2日`
    if let Some((end_m, after_m)) = strip_leading_cn_or_ascii_num(rhs, true) {
        if (1..=12).contains(&end_m) {
            if let Some(after_yue) = after_m.strip_prefix('月') {
                let after_yue = after_yue.trim_start();
                if let Some((end_d, after_d)) = strip_leading_cn_or_ascii_num(after_yue, false) {
                    if (1..=31).contains(&end_d) && (end_m != start_month || end_d >= start_day) {
                        if let Some(after_unit) = after_d.strip_prefix(['日', '号']) {
                            return Some(((end_m, end_d), after_unit));
                        }
                        if !require_unit && is_valid_day_boundary_after_cn_num(after_d) {
                            return Some(((end_m, end_d), after_d));
                        }
                    }
                }
            }
        }
    }

    // 2. Same-month day on RHS: `18日` / `18号`
    if let Some((end_d, after_d)) = strip_leading_cn_or_ascii_num(rhs, false) {
        if (1..=31).contains(&end_d) && end_d >= start_day {
            if let Some(after_unit) = after_d.strip_prefix(['日', '号']) {
                return Some(((start_month, end_d), after_unit));
            }
            if !require_unit && is_valid_day_boundary_after_cn_num(after_d) {
                return Some(((start_month, end_d), after_d));
            }
        }
    }

    None
}

fn parse_cn_day_only_range_tail<'a>(
    rest_after_start: &'a str,
    start_day: u8,
    require_unit: bool,
) -> Option<(u8, &'a str)> {
    let trimmed = rest_after_start.trim_start();
    let rhs = trimmed
        .strip_prefix(['-', '–', '—', '~', '～', '至', '到'])?
        .trim_start();
    let (end_d, after_d) = strip_leading_cn_or_ascii_num(rhs, false)?;
    if !(1..=31).contains(&end_d) || end_d < start_day {
        return None;
    }
    if let Some(after_unit) = after_d.strip_prefix(['日', '号']) {
        return Some((end_d, after_unit));
    }
    if !require_unit && is_valid_day_boundary_after_cn_num(after_d) {
        return Some((end_d, after_d));
    }
    None
}

fn parse_ascii_date_range_tail<'a>(
    rest_after_start: &'a str,
    start_month: u8,
    start_day: u8,
) -> Option<((u8, u8), &'a str)> {
    let trimmed = rest_after_start.trim_start();
    let rhs = if let Some(r) = trimmed.strip_prefix(['~', '～', '–', '—', '-', '至', '到']) {
        r.trim_start()
    } else if let Some(r) = strip_ascii_word_prefix(trimmed, "to") {
        r.trim_start()
    } else {
        return None;
    };

    let bytes = rhs.as_bytes();
    let first_len = bytes.iter().take_while(|b| b.is_ascii_digit()).count();
    if first_len == 0 {
        return None;
    }

    // 1. `YYYY[-/.]MM[-/.]DD`
    if first_len == 4 && first_len < bytes.len() && matches!(bytes[first_len], b'-' | b'/' | b'.') {
        let sep = bytes[first_len];
        let m_start = first_len + 1;
        let m_len = bytes[m_start..]
            .iter()
            .take_while(|b| b.is_ascii_digit())
            .count();
        let m_end = m_start + m_len;
        if (1..=2).contains(&m_len) && m_end < bytes.len() && bytes[m_end] == sep {
            let d_start = m_end + 1;
            let d_len = bytes[d_start..]
                .iter()
                .take_while(|b| b.is_ascii_digit())
                .count();
            let d_end = d_start + d_len;
            if (1..=2).contains(&d_len) {
                if let (Ok(em), Ok(ed)) = (
                    rhs[m_start..m_end].parse::<u8>(),
                    rhs[d_start..d_end].parse::<u8>(),
                ) {
                    if (1..=12).contains(&em)
                        && (1..=31).contains(&ed)
                        && (em != start_month || ed >= start_day)
                    {
                        return Some(((em, ed), &rhs[d_end..]));
                    }
                }
            }
        }
    }

    // 2. `MM[-/.]DD`
    if (1..=2).contains(&first_len)
        && first_len < bytes.len()
        && matches!(bytes[first_len], b'-' | b'/' | b'.')
    {
        let sep = bytes[first_len];
        let d_start = first_len + 1;
        let d_len = bytes[d_start..]
            .iter()
            .take_while(|b| b.is_ascii_digit())
            .count();
        let d_end = d_start + d_len;
        if (1..=2).contains(&d_len) && (d_end == bytes.len() || bytes[d_end] != sep) {
            if let (Ok(em), Ok(ed)) = (
                rhs[..first_len].parse::<u8>(),
                rhs[d_start..d_end].parse::<u8>(),
            ) {
                if (1..=12).contains(&em)
                    && (1..=31).contains(&ed)
                    && (em != start_month || ed >= start_day)
                {
                    return Some(((em, ed), &rhs[d_end..]));
                }
            }
        }
    }

    // 3. Bare `DD` (same month)
    if (1..=2).contains(&first_len) {
        let after_d = &rhs[first_len..];
        let boundary_ok = match after_d.chars().next() {
            None => true,
            Some(c) => {
                !c.is_ascii_alphanumeric() && !matches!(c, ':' | '-' | '/' | '.' | '年' | '月')
            }
        };
        if boundary_ok {
            if let Ok(ed) = rhs[..first_len].parse::<u8>() {
                if (1..=31).contains(&ed) && ed >= start_day {
                    return Some(((start_month, ed), after_d));
                }
            }
        }
    }

    None
}

fn parse_english_range_after_day(
    text: &str,
    spans: &[(usize, usize, &str)],
    day_span_idx: usize,
    start_month: u8,
    start_day: u8,
) -> Option<(u8, u8, usize)> {
    let next_sp = spans.get(day_span_idx + 1)?;
    let gap = &text[spans[day_span_idx].1..next_sp.0];
    let rhs_idx = if is_cn_or_ascii_range_gap(gap) {
        day_span_idx + 1
    } else if gap.chars().all(char::is_whitespace)
        && (next_sp.2.eq_ignore_ascii_case("to")
            || next_sp.2.eq_ignore_ascii_case("through")
            || next_sp.2.eq_ignore_ascii_case("thru"))
    {
        day_span_idx + 2
    } else {
        return None;
    };

    let rhs_sp = spans.get(rhs_idx)?;
    if let Some(em) = parse_english_month_name(rhs_sp.2) {
        let day2_sp = spans.get(rhs_idx + 1)?;
        let gap2 = &text[rhs_sp.1..day2_sp.0];
        if gap2.chars().all(|c| c.is_whitespace() || c == '.') {
            let ed = parse_ordinal_day_token(day2_sp.2)?;
            if em != start_month || ed >= start_day {
                return Some((em, ed, rhs_idx + 1));
            }
        }
        return None;
    }

    let ed = parse_ordinal_day_token(rhs_sp.2)?;
    if ed >= start_day {
        return Some((start_month, ed, rhs_idx));
    }
    None
}

fn parse_english_day_only_range_after(
    text: &str,
    spans: &[(usize, usize, &str)],
    day_span_idx: usize,
    start_day: u8,
) -> Option<(u8, usize)> {
    let next_sp = spans.get(day_span_idx + 1)?;
    let gap = &text[spans[day_span_idx].1..next_sp.0];
    let rhs_idx = if is_cn_or_ascii_range_gap(gap) {
        day_span_idx + 1
    } else if gap.chars().all(char::is_whitespace)
        && (next_sp.2.eq_ignore_ascii_case("to")
            || next_sp.2.eq_ignore_ascii_case("through")
            || next_sp.2.eq_ignore_ascii_case("thru"))
    {
        day_span_idx + 2
    } else {
        return None;
    };
    let rhs_sp = spans.get(rhs_idx)?;
    let ed = parse_ordinal_day_token(rhs_sp.2)?;
    if ed >= start_day {
        Some((ed, rhs_idx))
    } else {
        None
    }
}

fn parse_lore_specific_date(text: &str) -> Option<(i32, u8, u8, Option<u8>, Option<u8>)> {
    // 1. ASCII `YYYY-MM-DD`, `YYYY/MM/DD`, `YYYY.MM.DD` (+ optional range `~YYYY-MM-DD` / `-MM-DD` / `-DD`)
    let bytes = text.as_bytes();
    for i in 0..bytes.len() {
        if i + 8 > bytes.len() {
            break;
        }
        if !bytes[i].is_ascii_digit() || (i > 0 && bytes[i - 1].is_ascii_digit()) {
            continue;
        }
        let mut j = i;
        while j < bytes.len() && bytes[j].is_ascii_digit() {
            j += 1;
        }
        if j - i != 4 || j >= bytes.len() {
            continue;
        }
        let sep = bytes[j];
        if !matches!(sep, b'-' | b'/' | b'.') {
            continue;
        }
        let m_start = j + 1;
        let mut m_end = m_start;
        while m_end < bytes.len() && bytes[m_end].is_ascii_digit() {
            m_end += 1;
        }
        if !(1..=2).contains(&(m_end - m_start)) || m_end >= bytes.len() || bytes[m_end] != sep {
            continue;
        }
        let d_start = m_end + 1;
        let mut d_end = d_start;
        while d_end < bytes.len() && bytes[d_end].is_ascii_digit() {
            d_end += 1;
        }
        if !(1..=2).contains(&(d_end - d_start)) {
            continue;
        }
        if let (Ok(y), Ok(m), Ok(d)) = (
            text[i..j].parse::<i32>(),
            text[m_start..m_end].parse::<u8>(),
            text[d_start..d_end].parse::<u8>(),
        ) {
            if (1..=12).contains(&m) && (1..=31).contains(&d) {
                let (end_month, end_day) =
                    match parse_ascii_date_range_tail(&text[d_end..], m, d) {
                        Some(((em, ed), _)) => (Some(em), Some(ed)),
                        None => (None, None),
                    };
                return Some((y, m, d, end_month, end_day));
            }
        }
    }

    // 2. Chinese `YYYY年M月D日` / `YYYY年M月D号` (+ optional multi-day range)
    for (y_pos, _) in text.match_indices('年') {
        let before_y = &text[..y_pos];
        let y_digits: String = before_y
            .chars()
            .rev()
            .take_while(|c| c.is_ascii_digit())
            .collect::<String>()
            .chars()
            .rev()
            .collect();
        if y_digits.is_empty() || y_digits.len() > 4 {
            continue;
        }
        let after_y = &text[y_pos + '年'.len_utf8()..];
        let Some(m_pos) = after_y.find('月') else {
            continue;
        };
        let m_str = after_y[..m_pos].trim();
        let after_m = &after_y[m_pos + '月'.len_utf8()..];
        let after_m_trim = after_m.trim_start();
        let d_digits: String = after_m_trim
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        let rest_after_d = &after_m_trim[d_digits.len()..];
        let (Ok(y), Ok(m), Ok(d)) = (
            y_digits.parse::<i32>(),
            m_str.parse::<u8>(),
            d_digits.parse::<u8>(),
        ) else {
            continue;
        };
        if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
            continue;
        }
        if let Some(after_unit) = rest_after_d.strip_prefix(['日', '号']) {
            let (end_month, end_day) = match parse_cn_month_day_range_tail(after_unit, m, d, false)
            {
                Some(((em, ed), _)) => (Some(em), Some(ed)),
                None => (None, None),
            };
            return Some((y, m, d, end_month, end_day));
        }
        if let Some(((em, ed), _)) = parse_cn_month_day_range_tail(rest_after_d, m, d, true) {
            return Some((y, m, d, Some(em), Some(ed)));
        }
    }

    // 3. English `September 15, 1602` / `September 15-18, 1602` / `15 September 1602`
    let spans = ascii_word_spans(text);
    for i in 0..spans.len() {
        if let Some(m) = parse_english_month_name(spans[i].2) {
            if let Some(day_sp) = spans.get(i + 1) {
                let gap_md = &text[spans[i].1..day_sp.0];
                if gap_md.chars().all(|c| c.is_whitespace() || c == '.') {
                    if let Some(d) = parse_ordinal_day_token(day_sp.2) {
                        let (end_month, end_day, last_idx) =
                            match parse_english_range_after_day(text, &spans, i + 1, m, d) {
                                Some((em, ed, r_idx)) => (Some(em), Some(ed), r_idx),
                                None => (None, None, i + 1),
                            };
                        if let Some(yr_sp) = spans.get(last_idx + 1) {
                            let gap_y = &text[spans[last_idx].1..yr_sp.0];
                            if yr_sp.2.len() == 4
                                && yr_sp.2.bytes().all(|b| b.is_ascii_digit())
                                && gap_y.chars().all(|c| c.is_whitespace() || c == ',')
                            {
                                if let Ok(y) = yr_sp.2.parse::<i32>() {
                                    return Some((y, m, d, end_month, end_day));
                                }
                            }
                        }
                    }
                }
            }
        }
        if let Some(d) = parse_ordinal_day_token(spans[i].2) {
            let (end_day_opt, last_day_idx) =
                match parse_english_day_only_range_after(text, &spans, i, d) {
                    Some((ed, r_idx)) => (Some(ed), r_idx),
                    None => (None, i),
                };
            let month_idx = if spans
                .get(last_day_idx + 1)
                .is_some_and(|sp| sp.2.eq_ignore_ascii_case("of"))
            {
                last_day_idx + 2
            } else {
                last_day_idx + 1
            };
            if let Some(m_sp) = spans.get(month_idx) {
                if let Some(m) = parse_english_month_name(m_sp.2) {
                    if let Some(yr_sp) = spans.get(month_idx + 1) {
                        let gap_y = &text[m_sp.1..yr_sp.0];
                        if yr_sp.2.len() == 4
                            && yr_sp.2.bytes().all(|b| b.is_ascii_digit())
                            && gap_y.chars().all(|c| c.is_whitespace() || c == ',')
                        {
                            if let Ok(y) = yr_sp.2.parse::<i32>() {
                                let end_month = end_day_opt.map(|_| m);
                                return Some((y, m, d, end_month, end_day_opt));
                            }
                        }
                    }
                }
            }
        }
    }

    None
}

fn parse_lore_annual_date(text: &str) -> Option<(u8, u8, Option<u8>, Option<u8>)> {
    // 1. Scan EVERY occurrence of Chinese `M月D日` / `M月D号` / `M月D-D2日` / `M月D日-M2月D2日` / `九月十五日`
    for (m_pos, _) in text.match_indices('月') {
        let before_m = &text[..m_pos];
        let m_ascii: String = before_m
            .chars()
            .rev()
            .take_while(|c| c.is_ascii_digit())
            .collect::<String>()
            .chars()
            .rev()
            .collect();
        let month_opt = if !m_ascii.is_empty() {
            m_ascii.parse::<u8>().ok().filter(|m| (1..=12).contains(m))
        } else {
            let m_cn: String = before_m
                .chars()
                .rev()
                .take_while(|c| matches!(c, '一' | '二' | '三' | '四' | '五' | '六' | '七' | '八' | '九' | '十' | '正'))
                .collect::<String>()
                .chars()
                .rev()
                .collect();
            parse_simple_cn_u8(&m_cn).filter(|m| (1..=12).contains(m))
        };
        let Some(m) = month_opt else {
            continue;
        };

        let after_m = text[m_pos + '月'.len_utf8()..].trim_start();
        let d_ascii: String = after_m
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        let (day_opt, rest_after_d) = if !d_ascii.is_empty() {
            (
                d_ascii.parse::<u8>().ok().filter(|d| (1..=31).contains(d)),
                &after_m[d_ascii.len()..],
            )
        } else {
            let d_cn: String = after_m
                .chars()
                .take_while(|c| matches!(c, '一' | '二' | '三' | '四' | '五' | '六' | '七' | '八' | '九' | '十'))
                .collect();
            let rest = &after_m[d_cn.len()..];
            (
                parse_simple_cn_u8(&d_cn).filter(|d| (1..=31).contains(d)),
                rest,
            )
        };
        let Some(d) = day_opt else {
            continue;
        };
        // Direct `日`/`号` + optional multi-day range (`-18日`, `至18日`, `～9月18日`, `-10月2日`).
        if let Some(after_unit) = rest_after_d.strip_prefix(['日', '号']) {
            let (end_month, end_day) = match parse_cn_month_day_range_tail(after_unit, m, d, false)
            {
                Some(((em, ed), _)) => (Some(em), Some(ed)),
                None => (None, None),
            };
            return Some((m, d, end_month, end_day));
        }
        // Range without unit on start day (`9月15-18日`, `9月15～18日`, `9月28-10月2日`).
        if let Some(((em, ed), _)) = parse_cn_month_day_range_tail(rest_after_d, m, d, true) {
            return Some((m, d, Some(em), Some(ed)));
        }
    }

    // 2. English `September 15`, `September 15-18`, `September 28 - October 2`, `15th of September`, `15-18 September`
    let spans = ascii_word_spans(text);
    for i in 0..spans.len() {
        if let Some(m) = parse_english_month_name(spans[i].2) {
            if let Some(next_sp) = spans.get(i + 1) {
                let gap = &text[spans[i].1..next_sp.0];
                if gap.chars().all(|c| c.is_whitespace() || c == '.') {
                    if let Some(d) = parse_ordinal_day_token(next_sp.2) {
                        let (end_month, end_day) =
                            match parse_english_range_after_day(text, &spans, i + 1, m, d) {
                                Some((em, ed, _)) => (Some(em), Some(ed)),
                                None => (None, None),
                            };
                        return Some((m, d, end_month, end_day));
                    }
                }
            }
        }
        if let Some(d) = parse_ordinal_day_token(spans[i].2) {
            let (end_day_opt, last_day_idx) =
                match parse_english_day_only_range_after(text, &spans, i, d) {
                    Some((ed, r_idx)) => (Some(ed), r_idx),
                    None => (None, i),
                };
            if let Some(next_sp) = spans.get(last_day_idx + 1) {
                if next_sp.2.eq_ignore_ascii_case("of") {
                    if let Some(month_sp) = spans.get(last_day_idx + 2) {
                        if let Some(m) = parse_english_month_name(month_sp.2) {
                            return Some((m, d, end_day_opt.map(|_| m), end_day_opt));
                        }
                    }
                } else if let Some(m) = parse_english_month_name(next_sp.2) {
                    return Some((m, d, end_day_opt.map(|_| m), end_day_opt));
                }
            }
        }
    }

    None
}

fn parse_lore_monthly_day(text: &str) -> Option<(u8, Option<u8>)> {
    // 1. Chinese `每月15日` / `每月15-18日` / `每月15日-18日` / `每月十五日` / `每逢15日` / `逢15日`
    for prefix in ["每月", "每逢", "逢"] {
        for (pos, _) in text.match_indices(prefix) {
            let after = text[pos + prefix.len()..].trim_start();
            let after = after.strip_prefix('初').unwrap_or(after);
            let d_ascii: String = after
                .chars()
                .take_while(|c| c.is_ascii_digit())
                .collect();
            let (day_opt, rest) = if !d_ascii.is_empty() {
                (
                    d_ascii.parse::<u8>().ok().filter(|d| (1..=31).contains(d)),
                    &after[d_ascii.len()..],
                )
            } else {
                let d_cn: String = after
                    .chars()
                    .take_while(|c| matches!(c, '一' | '二' | '三' | '四' | '五' | '六' | '七' | '八' | '九' | '十'))
                    .collect();
                let r = &after[d_cn.len()..];
                (parse_simple_cn_u8(&d_cn).filter(|d| (1..=31).contains(d)), r)
            };
            let Some(d) = day_opt else {
                continue;
            };
            if let Some(after_unit) = rest.strip_prefix(['日', '号']) {
                let end_day = parse_cn_day_only_range_tail(after_unit, d, false).map(|(ed, _)| ed);
                return Some((d, end_day));
            }
            if let Some((ed, _)) = parse_cn_day_only_range_tail(rest, d, true) {
                return Some((d, Some(ed)));
            }
            // Enumeration separator `、` (e.g. `每月1、15日`) is NOT a contiguous range.
            if let Some(after_enum) = rest.strip_prefix('、') {
                let tail = after_enum.trim_start();
                let n = tail.bytes().take_while(|b| b.is_ascii_digit()).count();
                if n > 0 && (tail[n..].starts_with('日') || tail[n..].starts_with('号')) {
                    return Some((d, None));
                }
            }
        }
    }

    // 2. English `15th of every month` / `15th-18th of every month` / `monthly on the 15th`
    let lower = text.to_ascii_lowercase();
    if lower.contains("every month")
        || lower.contains("each month")
        || contains_ascii_word(&lower, "monthly")
    {
        let spans = ascii_word_spans(&lower);
        for (idx, sp) in spans.iter().enumerate() {
            let tok = sp.2;
            if let Some(d) = parse_ordinal_day_token(tok) {
                let has_ordinal_suffix = tok.ends_with("st")
                    || tok.ends_with("nd")
                    || tok.ends_with("rd")
                    || tok.ends_with("th");
                let prev_is_day_or_the = idx > 0
                    && matches!(spans[idx - 1].2, "day" | "the" | "on");
                let (end_day, end_idx) =
                    match parse_english_day_only_range_after(&lower, &spans, idx, d) {
                        Some((ed, r_idx)) => (Some(ed), r_idx),
                        None => (None, idx),
                    };
                let next_is_of = spans.get(end_idx + 1).map(|s| s.2) == Some("of");
                if has_ordinal_suffix || prev_is_day_or_the || next_is_of {
                    return Some((d, end_day));
                }
            }
        }
    }

    None
}

fn parse_lore_weekly_weekday(text: &str) -> Option<u8> {
    // 1. Chinese weekday patterns (explicitly excluding `"礼拜堂"` since only `"礼拜日"/"礼拜天"/"礼拜一".."礼拜六"` match).
    const ZH_WEEKDAYS: &[(&[&str], u8)] = &[
        (&["星期日", "星期天", "周日", "周天", "礼拜日", "礼拜天"], 0),
        (&["星期一", "周一", "礼拜一"], 1),
        (&["星期二", "周二", "礼拜二"], 2),
        (&["星期三", "周三", "礼拜三"], 3),
        (&["星期四", "周四", "礼拜四"], 4),
        (&["星期五", "周五", "礼拜五"], 5),
        (&["星期六", "周六", "礼拜六"], 6),
    ];
    for (patterns, wd) in ZH_WEEKDAYS {
        if patterns.iter().any(|p| text.contains(p)) {
            return Some(*wd);
        }
    }

    // 2. English weekday patterns (word-boundary matched to avoid `"sunny"` matching `"sun"`).
    let tokens: Vec<String> = text
        .split(|c: char| !c.is_ascii_alphabetic())
        .filter(|t| !t.is_empty())
        .map(|t| t.to_ascii_lowercase())
        .collect();
    for (idx, tok) in tokens.iter().enumerate() {
        let full_wd = match tok.as_str() {
            "sunday" | "sundays" => Some(0),
            "monday" | "mondays" => Some(1),
            "tuesday" | "tuesdays" => Some(2),
            "wednesday" | "wednesdays" => Some(3),
            "thursday" | "thursdays" => Some(4),
            "friday" | "fridays" => Some(5),
            "saturday" | "saturdays" => Some(6),
            _ => None,
        };
        if let Some(wd) = full_wd {
            return Some(wd);
        }
        // Short English abbreviations (`sun`/`mon`/...) only with explicit schedule cue word.
        let short_wd = match tok.as_str() {
            "sun" => Some(0),
            "mon" => Some(1),
            "tue" | "tues" => Some(2),
            "wed" => Some(3),
            "thu" | "thur" | "thurs" => Some(4),
            "fri" => Some(5),
            "sat" => Some(6),
            _ => None,
        };
        if let Some(wd) = short_wd {
            let preceded_by_cue = idx > 0
                && matches!(
                    tokens[idx - 1].as_str(),
                    "every" | "each" | "on" | "weekly"
                );
            if preceded_by_cue {
                return Some(wd);
            }
        }
    }

    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ParsedLoreCalendarFact {
    kind: crate::domain::stage::WorldPremiseKind,
    year: Option<i32>,
    month: Option<u8>,
    day: Option<u8>,
    end_month: Option<u8>,
    end_day: Option<u8>,
    weekday: Option<u8>,
}

fn parse_lore_line_calendar_fact(cleaned_line: &str) -> Option<ParsedLoreCalendarFact> {
    use crate::domain::stage::WorldPremiseKind;

    if let Some((y, m, d, end_month, end_day)) = parse_lore_specific_date(cleaned_line) {
        return Some(ParsedLoreCalendarFact {
            kind: WorldPremiseKind::SpecificDate,
            year: Some(y),
            month: Some(m),
            day: Some(d),
            end_month,
            end_day,
            weekday: None,
        });
    }
    if let Some((m, d, end_month, end_day)) = parse_lore_annual_date(cleaned_line) {
        return Some(ParsedLoreCalendarFact {
            kind: WorldPremiseKind::AnnualDate,
            year: None,
            month: Some(m),
            day: Some(d),
            end_month,
            end_day,
            weekday: None,
        });
    }
    if let Some((d, end_day)) = parse_lore_monthly_day(cleaned_line) {
        return Some(ParsedLoreCalendarFact {
            kind: WorldPremiseKind::MonthlyDay,
            year: None,
            month: None,
            day: Some(d),
            end_month: None,
            end_day,
            weekday: None,
        });
    }
    if let Some(wd) = parse_lore_weekly_weekday(cleaned_line) {
        return Some(ParsedLoreCalendarFact {
            kind: WorldPremiseKind::WeeklyWeekday,
            year: None,
            month: None,
            day: None,
            end_month: None,
            end_day: None,
            weekday: Some(wd),
        });
    }
    None
}

fn extract_lore_calendar_records_from_text(
    entry_id: &str,
    entry_name: &str,
    content: &str,
    card_revision: &str,
    max_remaining: usize,
) -> Vec<crate::domain::stage::WorldPremiseRecord> {
    use crate::domain::stage::{WorldAudienceScope, WorldPremiseRecord};
    use std::collections::HashSet;

    if max_remaining == 0 {
        return Vec::new();
    }
    let entry_cap = max_remaining.min(LORE_CALENDAR_MAX_FACTS_PER_ENTRY);
    let entry_key = if !entry_id.trim().is_empty() {
        entry_id.trim()
    } else if !entry_name.trim().is_empty() {
        entry_name.trim()
    } else {
        "entry"
    };

    let entry_title_private = is_private_lore_schedule_text(entry_name.trim());
    let mut heading_stack: Vec<(u8, bool)> = Vec::new();
    let mut current_section_private = entry_title_private;
    let mut out: Vec<WorldPremiseRecord> = Vec::new();
    let mut seen_keys: HashSet<(
        u8,
        Option<i32>,
        Option<u8>,
        Option<u8>,
        Option<u8>,
        Option<u8>,
        Option<u8>,
        bool,
        String,
    )> = HashSet::new();
    let mut _stripped_private_clauses_total: usize = 0;

    for (line_idx, raw_line) in content
        .lines()
        .take(LORE_CALENDAR_MAX_LINES_PER_ENTRY)
        .enumerate()
    {
        if out.len() >= entry_cap {
            break;
        }
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || is_markdown_table_separator(trimmed) {
            continue;
        }

        // Maintain hierarchical heading stack so child headings beneath a private parent
        // (e.g. `### 九月安排` under `## 银行内部日程`) inherit `private = true`.
        if let Some((level, heading)) = detect_lore_section_heading(trimmed) {
            while heading_stack.last().is_some_and(|&(lvl, _)| lvl >= level) {
                heading_stack.pop();
            }
            heading_stack.push((level, is_private_lore_schedule_text(&heading)));
            current_section_private =
                entry_title_private || heading_stack.iter().any(|&(_, is_priv)| is_priv);
            // If the heading itself doesn't carry a schedule fact, move on cleanly.
            if parse_lore_line_calendar_fact(&heading).is_none() {
                continue;
            }
        }

        let cleaned = strip_markdown_line_prefix(trimmed);
        if cleaned.is_empty() {
            continue;
        }
        // Skip cancelled/postponed/suspended schedules rather than emitting active unresolved events.
        if is_cancelled_or_suspended_schedule(&cleaned) {
            continue;
        }
        let Some(initial_fact) = parse_lore_line_calendar_fact(&cleaned) else {
            continue;
        };

        let classification =
            classify_and_sanitize_lore_schedule_line(&cleaned, current_section_private);
        _stripped_private_clauses_total += classification.stripped_private_clauses;

        let is_private = classification.audience == WorldAudienceScope::Restricted;
        // Re-parse on the sanitized public clause(s) when Public so no date from a dropped
        // private trailing clause can leak into the fact.
        let fact = if is_private {
            initial_fact
        } else {
            if is_cancelled_or_suspended_schedule(&classification.sanitized_text) {
                continue;
            }
            match parse_lore_line_calendar_fact(&classification.sanitized_text) {
                Some(public_fact) => public_fact,
                None => continue,
            }
        };

        let kind_tag = match fact.kind {
            crate::domain::stage::WorldPremiseKind::SpecificDate => 1,
            crate::domain::stage::WorldPremiseKind::AnnualDate => 2,
            crate::domain::stage::WorldPremiseKind::MonthlyDay => 3,
            crate::domain::stage::WorldPremiseKind::WeeklyWeekday => 4,
            _ => 0,
        };
        let subject_key = if is_private {
            normalize_schedule_subject_key(&cleaned)
        } else {
            normalize_schedule_subject_key(&classification.sanitized_text)
        };
        if !seen_keys.insert((
            kind_tag,
            fact.year,
            fact.month,
            fact.day,
            fact.end_month,
            fact.end_day,
            fact.weekday,
            is_private,
            subject_key,
        )) {
            continue;
        }

        let line_no = line_idx + 1;
        let (audience, text) = if is_private {
            (
                WorldAudienceScope::Restricted,
                "[restricted_lore_schedule]".to_string(),
            )
        } else {
            let snippet_cap = if is_mostly_ascii(&classification.sanitized_text) {
                56
            } else {
                36
            };
            let snippet =
                compact_world_premise_snippet(&classification.sanitized_text, snippet_cap);
            if snippet.is_empty() {
                continue;
            }
            (WorldAudienceScope::Public, snippet)
        };

        out.push(WorldPremiseRecord {
            id: format!("lore:{entry_key}:L{line_no}"),
            source_id: format!("lore:{entry_key}#L{line_no}"),
            source_revision: card_revision.to_string(),
            subject_id: None,
            kind: fact.kind,
            audience,
            disclosed_to: Vec::new(),
            place: None,
            entity_ids: Vec::new(),
            year: fact.year,
            month: fact.month,
            day: fact.day,
            end_month: fact.end_month,
            end_day: fact.end_day,
            weekday: fact.weekday,
            resolved: false,
            text,
        });
    }

    // Fallback: if body lines contained no schedule facts, check the entry title once (`L0`).
    if out.is_empty() && !entry_name.trim().is_empty() {
        let cleaned_title = strip_markdown_line_prefix(entry_name.trim());
        if !is_cancelled_or_suspended_schedule(&cleaned_title) {
            if let Some(initial_fact) = parse_lore_line_calendar_fact(&cleaned_title) {
                let classification =
                    classify_and_sanitize_lore_schedule_line(&cleaned_title, false);
                let is_private = classification.audience == WorldAudienceScope::Restricted;
                let fact_opt = if is_private {
                    Some(initial_fact)
                } else if is_cancelled_or_suspended_schedule(&classification.sanitized_text) {
                    None
                } else {
                    parse_lore_line_calendar_fact(&classification.sanitized_text)
                };
                if let Some(fact) = fact_opt {
                    let (audience, text) = if is_private {
                        (
                            WorldAudienceScope::Restricted,
                            "[restricted_lore_schedule]".to_string(),
                        )
                    } else {
                        let snippet_cap = if is_mostly_ascii(&classification.sanitized_text) {
                            56
                        } else {
                            36
                        };
                        (
                            WorldAudienceScope::Public,
                            compact_world_premise_snippet(
                                &classification.sanitized_text,
                                snippet_cap,
                            ),
                        )
                    };
                    if !text.is_empty() {
                        out.push(WorldPremiseRecord {
                            id: format!("lore:{entry_key}:L0"),
                            source_id: format!("lore:{entry_key}#L0"),
                            source_revision: card_revision.to_string(),
                            subject_id: None,
                            kind: fact.kind,
                            audience,
                            disclosed_to: Vec::new(),
                            place: None,
                            entity_ids: Vec::new(),
                            year: fact.year,
                            month: fact.month,
                            day: fact.day,
                            end_month: fact.end_month,
                            end_day: fact.end_day,
                            weekday: fact.weekday,
                            resolved: false,
                            text,
                        });
                    }
                }
            }
        }
    }

    out
}

#[allow(dead_code)]
fn extract_activated_lore_calendar_records(
    hit: &AttributedLoreHit,
    card_revision: &str,
    max_remaining: usize,
) -> Vec<crate::domain::stage::WorldPremiseRecord> {
    extract_lore_calendar_records_from_text(
        &hit.hit.id,
        &hit.hit.name,
        &hit.hit.content,
        card_revision,
        max_remaining,
    )
}

struct WorldInferencePostRenderContext {
    node_id: String,
    branch_origin: String,
    source_revision: String,
    active_card_revision: String,
    card_id: String,
    clock: Option<crate::domain::stage::StructuredStoryClock>,
    scene_place: Option<String>,
    scene_text: String,
    audience_actor_keys: Vec<String>,
    restricted_perspective: bool,
    base_records: Vec<crate::domain::stage::WorldPremiseRecord>,
    base_active_source_ids: Vec<String>,
    curated_rules: Vec<crate::domain::stage::WorldCuratedRule>,
    extinguished_rule_ids: Vec<String>,
    recent_suppression_keys: Vec<String>,
    world_cue_max_tokens: usize,
    world_cue_max_chars: usize,
}

impl WorldInferencePostRenderContext {
    fn evaluate(
        &self,
        rendered_lorebook_hits: &[crate::service::performance::prompt_assembler::RenderedLorebookHit],
        card_description_rendered: bool,
    ) -> crate::domain::stage::WorldInferenceOutput {
        use crate::domain::stage::{
            evaluate_world_inference_with_char_cap, WorldInferenceInput,
            WORLD_INFERENCE_MAX_RECORDS,
        };

        let mut active_source_ids = self.base_active_source_ids.clone();
        let mut push_active_source = |src: String| {
            let t = src.trim();
            if !t.is_empty() && !active_source_ids.iter().any(|existing| existing == t) {
                active_source_ids.push(t.to_string());
            }
        };
        if card_description_rendered && !self.card_id.trim().is_empty() {
            push_active_source(format!("card:{}", self.card_id.trim()));
        }

        let mut records = self.base_records.clone();

        // Multi-line / multi-fact calendar premises from ACTUALLY rendered, post-CBS/EJS/regex,
        // consumed-outlet lorebook hits only (skipping synthetic Theater `__elaina_*` hits;
        // strictly bounded by `WORLD_INFERENCE_MAX_RECORDS`, zero full-book scan).
        for hit in rendered_lorebook_hits {
            let eid = hit.entry_id.trim();
            if eid.starts_with("__elaina_") || hit.rendered_content.trim().is_empty() {
                continue;
            }
            if !eid.is_empty() {
                push_active_source(format!("lore:{eid}"));
            }
            let remaining = WORLD_INFERENCE_MAX_RECORDS.saturating_sub(records.len());
            if remaining == 0 {
                continue;
            }
            let extracted = extract_lore_calendar_records_from_text(
                &hit.entry_id,
                &hit.entry_name,
                &hit.rendered_content,
                &self.active_card_revision,
                remaining,
            );
            for rec in extracted {
                push_active_source(rec.source_id.clone());
                records.push(rec);
            }
        }

        let world_input = WorldInferenceInput {
            enabled: true,
            node_id: self.node_id.clone(),
            branch_origin: self.branch_origin.clone(),
            source_revision: self.source_revision.clone(),
            clock: self.clock.clone(),
            scene_place: self.scene_place.clone(),
            scene_text: self.scene_text.clone(),
            audience_actor_keys: self.audience_actor_keys.clone(),
            restricted_perspective: self.restricted_perspective,
            records,
            curated_rules: self.curated_rules.clone(),
            extinguished_rule_ids: self.extinguished_rule_ids.clone(),
            active_card_revision: self.active_card_revision.clone(),
            active_source_ids,
            recent_suppression_keys: self.recent_suppression_keys.clone(),
            strict_token_budget: Some(self.world_cue_max_tokens),
        };

        evaluate_world_inference_with_char_cap(&world_input, Some(self.world_cue_max_chars))
    }
}

/// Prepares the bounded read-only non-lore context for post-render world-inference evaluation.
/// Returns `None` immediately when `session.world_inference_enabled == false` (zero overhead).
#[allow(clippy::too_many_arguments)]
fn prepare_world_inference_context(
    session: &TheaterSession,
    card: &CharacterCard,
    persona: &UserPersona,
    ordered_stage_ids: &[&str],
    visible_context_turns: &[TheaterTurn],
    user_text: &str,
    branch_leaf_id: Option<&str>,
    active_stat_data: Option<&Value>,
    branch_universal_state: Option<&crate::domain::stage::universal_state::TheaterUniversalWorldState>,
    visibility_scope: &TheaterSceneVisibilityScope,
    restricted_concealed_tokens: &[String],
    restricted_unaware_tokens: &[String],
    card_curated_rules: &[crate::domain::stage::WorldCuratedRule],
    card_world_laws: &[crate::domain::stage::WorldLawItem],
    recent_suppression_keys: &[String],
) -> Option<WorldInferencePostRenderContext> {
    use crate::domain::stage::{
        collect_extinguished_rule_and_agenda_ids, extract_structured_story_clock,
        project_ledger_world_premises, project_world_laws_to_curated_rules_with_budget,
        replay_mind_journal_for_path, replay_resource_ledger_for_path, TheaterMindAgendaStatus,
        WorldAudienceScope, WorldPremiseKind, WorldPremiseRecord,
        WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD, WORLD_INFERENCE_MAX_RECORDS,
    };

    if !session.world_inference_enabled {
        return None;
    }

    let universal_time_label = branch_universal_state.and_then(|s| {
        let t = s.scene.time_label.trim();
        (!t.is_empty()).then_some(t)
    });
    let clock = extract_structured_story_clock(active_stat_data, universal_time_label);

    let scene_place = branch_universal_state.and_then(|s| {
        let loc = s.scene.current_location_name.trim();
        (!loc.is_empty()).then(|| loc.to_string())
    });

    // Bounded scene text window: current user input + latest 2 visible turns (no full history scan).
    let mut scene_parts: Vec<String> = Vec::new();
    for turn in visible_context_turns.iter().rev().take(2).rev() {
        if let Some(u) = turn.user_input.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            scene_parts.push(compact_scene_text_window(u, 220));
        }
        let prose: String = turn
            .beats
            .iter()
            .map(|b| b.display_text.trim())
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        if !prose.is_empty() {
            scene_parts.push(compact_scene_text_window(&prose, 280));
        }
    }
    if !user_text.trim().is_empty() {
        scene_parts.push(compact_scene_text_window(user_text, 240));
    }
    let scene_text = scene_parts.join("\n");

    let mut audience_actor_keys: Vec<String> = Vec::new();
    let player_key = normalize_ontology_npc_key(&persona.name);
    if !player_key.is_empty() {
        audience_actor_keys.push(player_key);
    }
    if !audience_actor_keys.iter().any(|k| k == "player") {
        audience_actor_keys.push("player".to_string());
    }
    for k in &visibility_scope.present_actor_keys {
        if !k.is_empty() && !audience_actor_keys.contains(k) {
            audience_actor_keys.push(k.clone());
        }
    }

    let mut active_source_ids: Vec<String> = Vec::new();
    let mut push_active_source = |src: String| {
        let t = src.trim();
        if !t.is_empty() && !active_source_ids.iter().any(|existing| existing == t) {
            active_source_ids.push(t.to_string());
        }
    };
    push_active_source(card.id.clone());
    if branch_universal_state.is_some() {
        push_active_source("universal_state".to_string());
    }

    let mut records: Vec<WorldPremiseRecord> = Vec::new();
    let source_revision = format!(
        "{}:{}:{}",
        card.character_version.trim(),
        branch_leaf_id.unwrap_or("root"),
        session.mind_journal.as_ref().map_or(0, |j| j.revision),
    );

    // 1. Public commitments from `branch_universal_state.commitments` (read-only, fail-closed, capped).
    if let Some(univ) = branch_universal_state {
        for commitment in univ.commitments.iter().take(10) {
            if records.len() >= WORLD_INFERENCE_MAX_RECORDS {
                break;
            }
            let title = commitment.title.trim();
            let detail = commitment.detail.trim();
            if title.is_empty() && detail.is_empty() {
                continue;
            }
            let raw_combined = if !title.is_empty() && !detail.is_empty() {
                format!("{title}（{detail}）")
            } else if !title.is_empty() {
                title.to_string()
            } else {
                detail.to_string()
            };
            let comm_cap = if is_mostly_ascii(&raw_combined) { 64 } else { 44 };
            let combined_text = compact_world_premise_snippet(&raw_combined, comm_cap);
            if combined_text.is_empty() {
                continue;
            }
            let restricted_blocked = visibility_scope.restricted
                && (text_matches_any_blocked_token_ci(&raw_combined, restricted_concealed_tokens)
                    || text_matches_any_blocked_token_ci(
                        &raw_combined,
                        restricted_unaware_tokens,
                    )
                    || text_matches_any_blocked_token_ci(
                        &combined_text,
                        restricted_concealed_tokens,
                    )
                    || text_matches_any_blocked_token_ci(
                        &combined_text,
                        restricted_unaware_tokens,
                    ));
            let (audience, disclosed_to) = commitment_world_audience(
                commitment,
                &audience_actor_keys,
                visibility_scope,
                Some(&persona.name),
                &raw_combined,
                restricted_blocked,
            );
            let comm_id = commitment.id.trim();
            let src_id = format!("univ_state:commitment:{comm_id}");
            push_active_source(src_id.clone());

            let redacted_private =
                audience == WorldAudienceScope::Restricted && disclosed_to.is_empty();
            let deadline_clock = (!redacted_private && !commitment.deadline.trim().is_empty())
                .then(|| extract_structured_story_clock(None, Some(&commitment.deadline)))
                .flatten();

            records.push(WorldPremiseRecord {
                id: format!("univ_comm:{comm_id}"),
                source_id: src_id,
                source_revision: source_revision.clone(),
                subject_id: None,
                kind: WorldPremiseKind::PublicCommitment,
                audience,
                disclosed_to,
                place: None,
                entity_ids: if redacted_private {
                    Vec::new()
                } else {
                    commitment.parties.clone()
                },
                year: None,
                month: deadline_clock.as_ref().and_then(|c| c.month),
                day: deadline_clock.as_ref().and_then(|c| c.day),
                end_month: None,
                end_day: None,
                weekday: deadline_clock.as_ref().and_then(|c| c.weekday),
                resolved: commitment.status.is_closed(),
                text: if redacted_private {
                    "[restricted_commitment]".to_string()
                } else {
                    combined_text
                },
            });

            // `PartiallyInformed` actors NEVER receive full `commitment.detail`.
            // Only emit a strictly scoped partial record using `known_detail` when non-empty,
            // non-private, and distinct from the full secret `detail`.
            for view in &commitment.epistemic {
                if records.len() >= WORLD_INFERENCE_MAX_RECORDS {
                    break;
                }
                if view.level
                    != crate::domain::stage::universal_state::TheaterAwarenessLevel::PartiallyInformed
                {
                    continue;
                }
                let believed = view.known_detail.trim();
                if believed.is_empty()
                    || (!detail.is_empty() && (believed == detail || believed.contains(detail)))
                    || (!view.blind_spot.trim().is_empty()
                        && believed.contains(view.blind_spot.trim()))
                    || has_private_epistemic_marker(believed)
                {
                    continue;
                }
                if visibility_scope.restricted
                    && (text_matches_any_blocked_token_ci(believed, restricted_concealed_tokens)
                        || text_matches_any_blocked_token_ci(believed, restricted_unaware_tokens))
                {
                    continue;
                }
                let mut partial_disclosed = Vec::new();
                push_normalized_actor_keys(
                    &mut partial_disclosed,
                    &view.actor,
                    Some(&persona.name),
                );
                let actor_slug = normalize_ontology_npc_key(&view.actor);
                if partial_disclosed.is_empty() || actor_slug.is_empty() {
                    continue;
                }
                let partial_cap = if is_mostly_ascii(believed) { 64 } else { 44 };
                let partial_text = compact_world_premise_snippet(believed, partial_cap);
                if partial_text.is_empty() {
                    continue;
                }
                let partial_clock = extract_structured_story_clock(None, Some(believed));
                let partial_src_id = format!("univ_state:commitment:{comm_id}:partial:{actor_slug}");
                push_active_source(partial_src_id.clone());
                records.push(WorldPremiseRecord {
                    id: format!("univ_comm:{comm_id}:partial:{actor_slug}"),
                    source_id: partial_src_id,
                    source_revision: source_revision.clone(),
                    subject_id: None,
                    kind: WorldPremiseKind::PublicCommitment,
                    audience: WorldAudienceScope::Restricted,
                    disclosed_to: partial_disclosed,
                    place: None,
                    entity_ids: vec![actor_slug],
                    year: None,
                    month: partial_clock.as_ref().and_then(|c| c.month),
                    day: partial_clock.as_ref().and_then(|c| c.day),
                    end_month: None,
                    end_day: None,
                    weekday: partial_clock.as_ref().and_then(|c| c.weekday),
                    resolved: commitment.status.is_closed(),
                    text: partial_text,
                });
            }
        }
    }

    // 2. Disclosed `Outcome` agendas from `session.mind_journal` along the active ancestor path.
    // Strictly read-only (`include_director_only = false`); NEVER settles agendas and NEVER reads
    // `ImplicitHypothesis` / `director_only` interpretations.
    if let Some(ref journal) = session.mind_journal {
        let ancestor_ids: Vec<String> = ordered_stage_ids
            .iter()
            .map(|id| (*id).to_string())
            .collect();
        let actor_views = replay_mind_journal_for_path(journal, &ancestor_ids, None, false);
        'agenda_scan: for view in actor_views {
            for agenda in view.agendas {
                if records.len() >= WORLD_INFERENCE_MAX_RECORDS {
                    break 'agenda_scan;
                }
                if agenda.status != TheaterMindAgendaStatus::Outcome
                    || agenda.disclosed_to.is_empty()
                {
                    continue;
                }
                let raw_text = agenda
                    .outcome_ref
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| agenda.intent.trim());
                let outcome_cap = if is_mostly_ascii(raw_text) { 64 } else { 44 };
                let text = compact_world_premise_snippet(raw_text, outcome_cap);
                if text.is_empty() {
                    continue;
                }
                let restricted_blocked = visibility_scope.restricted
                    && (text_matches_any_blocked_token_ci(raw_text, restricted_concealed_tokens)
                        || text_matches_any_blocked_token_ci(raw_text, restricted_unaware_tokens)
                        || text_matches_any_blocked_token_ci(&text, restricted_concealed_tokens)
                        || text_matches_any_blocked_token_ci(&text, restricted_unaware_tokens));
                let has_private_marker =
                    has_private_epistemic_marker(raw_text) || has_private_epistemic_marker(&text);

                let mut is_public_disclosure = false;
                let mut normalized_disclosed: Vec<String> = Vec::new();
                for target in &agenda.disclosed_to {
                    if is_explicit_public_actor(target) {
                        is_public_disclosure = true;
                    } else {
                        push_normalized_actor_keys(
                            &mut normalized_disclosed,
                            target,
                            Some(&persona.name),
                        );
                    }
                }

                let (audience, disclosed_to, redacted_private) =
                    if restricted_blocked || has_private_marker {
                        (WorldAudienceScope::Restricted, Vec::new(), true)
                    } else if is_public_disclosure {
                        (WorldAudienceScope::Public, Vec::new(), false)
                    } else if !visibility_scope.presence_known || normalized_disclosed.is_empty() {
                        (WorldAudienceScope::Restricted, Vec::new(), true)
                    } else {
                        (WorldAudienceScope::Restricted, normalized_disclosed, false)
                    };

                let entities = if redacted_private {
                    Vec::new()
                } else {
                    let mut e = vec![agenda.owner_id.clone()];
                    e.extend(agenda.target_ids.clone());
                    e
                };
                let src_id = format!("mind_journal:outcome:{}", agenda.id.trim());
                push_active_source(src_id.clone());
                records.push(WorldPremiseRecord {
                    id: format!("mind_outcome:{}", agenda.id.trim()),
                    source_id: src_id,
                    source_revision: source_revision.clone(),
                    subject_id: None,
                    kind: WorldPremiseKind::DisclosedOutcome,
                    audience,
                    disclosed_to,
                    place: None,
                    entity_ids: entities,
                    year: None,
                    month: None,
                    day: None,
                    end_month: None,
                    end_day: None,
                    weekday: None,
                    resolved: false,
                    text: if redacted_private {
                        "[restricted_outcome]".to_string()
                    } else {
                        text
                    },
                });
            }
        }
    }

    // 3. Recent world events from `branch_universal_state.scene.recent_events` (fail-closed, capped).
    if let Some(univ) = branch_universal_state {
        for (idx, evt) in univ.scene.recent_events.iter().rev().take(8).enumerate() {
            if records.len() >= WORLD_INFERENCE_MAX_RECORDS {
                break;
            }
            let evt_cap = if is_mostly_ascii(&evt.summary) { 64 } else { 44 };
            let summary = compact_world_premise_snippet(&evt.summary, evt_cap);
            if summary.is_empty() {
                continue;
            }
            let restricted_blocked = visibility_scope.restricted
                && (text_matches_any_blocked_token_ci(&evt.summary, restricted_concealed_tokens)
                    || text_matches_any_blocked_token_ci(&evt.summary, restricted_unaware_tokens)
                    || text_matches_any_blocked_token_ci(&summary, restricted_concealed_tokens)
                    || text_matches_any_blocked_token_ci(&summary, restricted_unaware_tokens));
            let (audience, disclosed_to) = recent_event_world_audience(
                evt,
                &audience_actor_keys,
                visibility_scope,
                Some(&persona.name),
                restricted_blocked,
            );
            let evt_id = if evt.id.trim().is_empty() {
                format!("evt_{idx}")
            } else {
                evt.id.trim().to_string()
            };
            let src_id = format!("univ_state:event:{evt_id}");
            push_active_source(src_id.clone());
            let redacted_private =
                audience == WorldAudienceScope::Restricted && disclosed_to.is_empty();
            records.push(WorldPremiseRecord {
                id: format!("univ_evt:{evt_id}"),
                source_id: src_id,
                source_revision: source_revision.clone(),
                subject_id: None,
                kind: WorldPremiseKind::DeliveredNews,
                audience,
                disclosed_to,
                place: if redacted_private {
                    None
                } else {
                    (!evt.location_name.trim().is_empty())
                        .then(|| evt.location_name.trim().to_string())
                },
                entity_ids: if redacted_private {
                    Vec::new()
                } else {
                    evt.participants.clone()
                },
                year: None,
                month: None,
                day: None,
                end_month: None,
                end_day: None,
                weekday: None,
                resolved: false,
                text: if redacted_private {
                    "[restricted_event]".to_string()
                } else {
                    summary
                },
            });
        }
    }

    let mut curated_rules: Vec<_> = card_curated_rules
        .iter()
        .take(WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD)
        .cloned()
        .collect();

    // Project cached per-card World Laws (Phase 5A) into curated rules scoped to current scene +
    // user text, keeping manual director rules prioritized first and strictly bounded by
    // `WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD`.
    if !card_world_laws.is_empty() && curated_rules.len() < WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD {
        let mut law_scene_ctx = String::new();
        if let Some(ref place) = scene_place {
            law_scene_ctx.push_str(place);
            law_scene_ctx.push('\n');
        }
        law_scene_ctx.push_str(&scene_text);
        if !user_text.trim().is_empty() {
            law_scene_ctx.push('\n');
            law_scene_ctx.push_str(user_text.trim());
        }
        let tier_profile = session.budget_tier.profile();
        let projected_laws = project_world_laws_to_curated_rules_with_budget(
            card_world_laws,
            &law_scene_ctx,
            tier_profile.world_cue_max_chars,
            tier_profile.world_cue_max_tokens,
        );
        for rule in projected_laws {
            if curated_rules.len() >= WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD {
                break;
            }
            if curated_rules
                .iter()
                .any(|existing| existing.id.eq_ignore_ascii_case(&rule.id))
            {
                continue;
            }
            if rule.premise_a.source_id.starts_with("world_law:") {
                push_active_source(rule.premise_a.source_id.clone());
            }
            if rule.premise_b.source_id.starts_with("world_law:") {
                push_active_source(rule.premise_b.source_id.clone());
            }
            curated_rules.push(rule);
        }
    }

    // Replay Lean Phase 5B deterministic resource/obligation ledger along active branch path:
    // - Merge `ResourceShortage` records & activate their `source_id`s.
    // - Mark matching commitments as resolved from `resolved_commitment_keys`.
    // - Collect `extinguished_rule_ids` so settled/fulfilled debt/collection rules stop firing.
    let mut extinguished_rule_ids: Vec<String> = Vec::new();
    if let Some(ref ledger_journal) = session.resource_ledger {
        let mut ancestor_ids: Vec<String> = ordered_stage_ids
            .iter()
            .map(|id| (*id).to_string())
            .collect();
        if ancestor_ids.is_empty() {
            if let Some(lid) = branch_leaf_id.filter(|s| !s.trim().is_empty()) {
                ancestor_ids.push(lid.to_string());
            }
        }
        if let Ok(ledger_state) = replay_resource_ledger_for_path(ledger_journal, &ancestor_ids) {
            let (ledger_records, resolved_commitment_keys) =
                project_ledger_world_premises(&ledger_state, branch_leaf_id.unwrap_or("root"));
            let (ext_rules, _ext_agendas) =
                collect_extinguished_rule_and_agenda_ids(&ledger_state);
            for rid in ext_rules {
                if !extinguished_rule_ids
                    .iter()
                    .any(|x| x.eq_ignore_ascii_case(&rid))
                {
                    extinguished_rule_ids.push(rid);
                }
            }
            if !resolved_commitment_keys.is_empty() {
                for rec in &mut records {
                    if rec.kind != WorldPremiseKind::PublicCommitment || rec.resolved {
                        continue;
                    }
                    let id_low = rec.id.to_ascii_lowercase();
                    let src_low = rec.source_id.to_ascii_lowercase();
                    let text_low = rec.text.to_ascii_lowercase();
                    let matched = resolved_commitment_keys.iter().any(|key| {
                        let k = key.trim().to_ascii_lowercase();
                        !k.is_empty()
                            && (id_low == k
                                || id_low.ends_with(&format!(":{k}"))
                                || src_low.ends_with(&format!(":{k}"))
                                || text_low.contains(&k))
                    });
                    if matched {
                        rec.resolved = true;
                    }
                }
            }
            for rec in ledger_records {
                push_active_source(rec.source_id.clone());
                if records.len() < WORLD_INFERENCE_MAX_RECORDS {
                    records.push(rec);
                } else if let Some(slot) = records
                    .iter()
                    .rposition(|existing| existing.kind != WorldPremiseKind::ResourceShortage)
                {
                    records[slot] = rec;
                }
            }
        }
    }

    let tier_profile = session.budget_tier.profile();
    Some(WorldInferencePostRenderContext {
        node_id: branch_leaf_id.unwrap_or("root").to_string(),
        branch_origin: ordered_stage_ids.first().copied().unwrap_or("root").to_string(),
        source_revision,
        active_card_revision: card.character_version.trim().to_string(),
        card_id: card.id.clone(),
        clock,
        scene_place,
        scene_text,
        audience_actor_keys,
        restricted_perspective: visibility_scope.restricted,
        base_records: records,
        base_active_source_ids: active_source_ids,
        curated_rules,
        extinguished_rule_ids,
        recent_suppression_keys: recent_suppression_keys.to_vec(),
        world_cue_max_tokens: tier_profile.world_cue_max_tokens,
        world_cue_max_chars: tier_profile.world_cue_max_chars,
    })
}

/// Bounded read-only adapter for W2a/W2b world-inference evaluation against post-render
/// `RenderedLorebookHit`s and `card_description_rendered`.
///
/// - Returns `None` immediately when `session.world_inference_enabled == false` (zero overhead).
/// - Inspects strictly `<= WORLD_INFERENCE_MAX_RECORDS` (24) read-only records without scanning
///   full card lorebooks or reading `ImplicitHypothesis`/`director_only` mind interpretations.
/// - Never mutates or settles `mind_journal` agendas.
#[allow(clippy::too_many_arguments, dead_code)]
pub(super) fn build_world_inference_for_turn(
    session: &TheaterSession,
    card: &CharacterCard,
    persona: &UserPersona,
    ordered_stage_ids: &[&str],
    visible_context_turns: &[TheaterTurn],
    user_text: &str,
    branch_leaf_id: Option<&str>,
    active_stat_data: Option<&Value>,
    branch_universal_state: Option<&crate::domain::stage::universal_state::TheaterUniversalWorldState>,
    visibility_scope: &TheaterSceneVisibilityScope,
    restricted_concealed_tokens: &[String],
    restricted_unaware_tokens: &[String],
    rendered_lorebook_hits: &[crate::service::performance::prompt_assembler::RenderedLorebookHit],
    card_description_rendered: bool,
    card_curated_rules: &[crate::domain::stage::WorldCuratedRule],
    recent_suppression_keys: &[String],
) -> Option<crate::domain::stage::WorldInferenceOutput> {
    let ctx = prepare_world_inference_context(
        session,
        card,
        persona,
        ordered_stage_ids,
        visible_context_turns,
        user_text,
        branch_leaf_id,
        active_stat_data,
        branch_universal_state,
        visibility_scope,
        restricted_concealed_tokens,
        restricted_unaware_tokens,
        card_curated_rules,
        &[],
        recent_suppression_keys,
    )?;
    Some(ctx.evaluate(rendered_lorebook_hits, card_description_rendered))
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn build_turn_assembly_with_extras_and_leaf(
    session: &TheaterSession,
    card: &CharacterCard,
    preset: &TheaterPreset,
    persona: &UserPersona,
    worldbooks: &[Worldbook],
    global_regex: &[RegexScript],
    context_turns: &[TheaterTurn],
    branch_memory_tables: &[TheaterMemoryTable],
    user_text: &str,
    guided_instruction: Option<&str>,
    generation_type: &str,
    continue_seed_prose: Option<&str>,
    inject_typography_guide: bool,
    local_gallery_files: &[String],
    extras: TurnAssemblyExtras<'_>,
    state_leaf_id_override: Option<&str>,
    config: &RuntimeConfig,
    local_e5: LocalE5Embedder,
    embedding_cache: &LorebookEmbeddingCache,
    history_embedding_cache: &HistoryEmbeddingCache,
    repo: &Arc<dyn MemoryRepo>,
    local_vars: &mut BTreeMap<String, String>,
    global_vars: &mut BTreeMap<String, String>,
    lorebook_state: &mut LorebookTemporalState,
) -> crate::service::performance::AssembledPrompt {
    build_turn_assembly_with_world_context(
        session,
        card,
        preset,
        persona,
        worldbooks,
        global_regex,
        context_turns,
        branch_memory_tables,
        user_text,
        guided_instruction,
        generation_type,
        continue_seed_prose,
        inject_typography_guide,
        local_gallery_files,
        extras,
        state_leaf_id_override,
        &[],
        &[],
        config,
        local_e5,
        embedding_cache,
        history_embedding_cache,
        repo,
        local_vars,
        global_vars,
        lorebook_state,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn build_turn_assembly_with_world_context(
    session: &TheaterSession,
    card: &CharacterCard,
    preset: &TheaterPreset,
    persona: &UserPersona,
    worldbooks: &[Worldbook],
    global_regex: &[RegexScript],
    context_turns: &[TheaterTurn],
    branch_memory_tables: &[TheaterMemoryTable],
    user_text: &str,
    guided_instruction: Option<&str>,
    generation_type: &str,
    continue_seed_prose: Option<&str>,
    inject_typography_guide: bool,
    local_gallery_files: &[String],
    extras: TurnAssemblyExtras<'_>,
    state_leaf_id_override: Option<&str>,
    world_curated_rules: &[crate::domain::stage::WorldCuratedRule],
    world_suppression_keys: &[String],
    config: &RuntimeConfig,
    local_e5: LocalE5Embedder,
    embedding_cache: &LorebookEmbeddingCache,
    history_embedding_cache: &HistoryEmbeddingCache,
    repo: &Arc<dyn MemoryRepo>,
    local_vars: &mut BTreeMap<String, String>,
    global_vars: &mut BTreeMap<String, String>,
    lorebook_state: &mut LorebookTemporalState,
) -> crate::service::performance::AssembledPrompt {
    let companion_facts = if can_read_companion_memory(StageSurface::Theater, session.memory_scope)
    {
        repo.get_all_user_facts()
            .unwrap_or_default()
            .into_iter()
            .take(8)
            .map(|f| format!("{}: {}", f.key, f.value))
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };

    // Filter hidden/archived turns BEFORE building lorebook scan windows so archived chapters
    // never re-trigger stale worldbook keywords.
    let ordered_stage_ids: Vec<&str> = context_turns
        .iter()
        .filter(|t| t.role == "stage")
        .map(|t| t.id.as_str())
        .collect();
    let active_node_set: std::collections::HashSet<&str> =
        ordered_stage_ids.iter().copied().collect();
    let hidden_node_ids = session.hidden_node_ids_for_stage_order(&ordered_stage_ids);
    let visible_context_turns: Vec<TheaterTurn> =
        if hidden_node_ids.is_empty() && session.hidden_turn_ids.is_empty() {
            context_turns.to_vec()
        } else {
            context_turns
                .iter()
                .filter(|t| {
                    if session.hidden_turn_ids.iter().any(|h| h == &t.id) {
                        return false;
                    }
                    if t.role == "stage" {
                        !hidden_node_ids.contains(t.id.as_str())
                    } else {
                        !t.id
                            .strip_prefix("user_")
                            .is_some_and(|nid| hidden_node_ids.contains(nid))
                    }
                })
                .cloned()
                .collect()
        };

    let scan_window = compute_effective_lorebook_scan_window(preset, card, worldbooks);
    let mut turn_texts = build_turn_text_windows(&visible_context_turns, scan_window);
    if let Some(seed_prose) = continue_seed_prose
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if turn_texts.is_empty() {
            let cleaned_seed = clean_text_for_lorebook_scan(seed_prose);
            if !cleaned_seed.is_empty() {
                turn_texts.push(cleaned_seed);
            }
        }
    }
    let e5_retriever =
        HybridLorebookRetriever::with_local_e5_cached(local_e5.clone(), embedding_cache.clone());
    let current_branch_turn = ordered_stage_ids.len().saturating_add(1);
    let roll_seed = Utc::now().timestamp_nanos_opt().unwrap_or(0) as u64;
    let preset_scan_depth = preset.lorebook_scan_depth.max(1);

    let global_budget = LorebookBudget {
        max_entries: preset.lorebook_max_entries.max(1),
        max_chars: preset.lorebook_max_chars.max(400),
        semantic_threshold: preset.lorebook_semantic_threshold,
        recursive_depth: preset.lorebook_recursive_depth,
    };

    // Unify all active worldbooks (embedded card lorebook + standalone worldbooks) into ONE
    // cross-book matching pass so:
    // 1. Cross-book recursion (`entry A` in Book 1 triggering `entry B` in Book 2) works.
    // 2. Cross-book mutual-exclusion `group` / `groupWeight` resolves globally.
    // 3. `LorebookTemporalState` (`sticky` / `cooldown`) advances ONLY for entries that survive
    //    the final global budget instead of prematurely triggering on evicted candidates.
    let mut unified_entries: Vec<LorebookEntry> = Vec::new();
    let mut entry_origins: std::collections::HashMap<String, (String, String)> =
        std::collections::HashMap::new();
    let mut seen_unified_ids: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut combined_semantic_scores: std::collections::HashMap<String, f32> =
        std::collections::HashMap::new();

    let mut push_book_entries = |book_key: &str,
                                 book_display_name: &str,
                                 entries: &[LorebookEntry],
                                 book_scan_depth: usize|
     -> Vec<(String, String)> {
        let mut orig_to_unified = Vec::with_capacity(entries.len());
        for raw_entry in entries {
            let mut cloned = raw_entry.clone();
            if cloned.scan_depth.is_none() {
                cloned.scan_depth = Some(book_scan_depth);
            }
            let orig_id = cloned.id.clone();
            // Always namespace unified IDs by source book (`card::{orig_id}` or
            // `{wb.id}::{orig_id}`) so toggling one worldbook on/off never shifts another
            // book's unified ID or bleeds `LorebookTemporalState` across books.
            let mut unified_id = format!("{book_key}::{orig_id}");
            if !seen_unified_ids.insert(unified_id.clone()) {
                let mut suffix = 2usize;
                loop {
                    let candidate = format!("{book_key}::{orig_id}#{suffix}");
                    if seen_unified_ids.insert(candidate.clone()) {
                        unified_id = candidate;
                        break;
                    }
                    suffix += 1;
                }
            }
            cloned.id = unified_id.clone();
            entry_origins.insert(
                unified_id.clone(),
                (book_display_name.to_string(), orig_id.clone()),
            );
            orig_to_unified.push((orig_id, unified_id));
            unified_entries.push(cloned);
        }
        orig_to_unified
    };

    if !lorebook_state.entries.is_empty() && !card.lorebook.is_empty() {
        let card_entry_ids: Vec<&str> = card.lorebook.iter().map(|e| e.id.as_str()).collect();
        let standalone_entry_ids: std::collections::HashSet<&str> = worldbooks
            .iter()
            .flat_map(|wb| wb.entries.iter().map(|e| e.id.as_str()))
            .collect();
        lorebook_state.migrate_legacy_bare_card_keys(&card_entry_ids, &standalone_entry_ids);
    }

    if !card.lorebook.is_empty() {
        let card_book_name = format!("{} · 内嵌世界书", card.name);
        push_book_entries("card", &card_book_name, &card.lorebook, preset_scan_depth);
    }

    for wb in worldbooks {
        if wb.entries.is_empty() {
            continue;
        }
        let wb_scan_depth = if wb.scan_depth > 0 {
            wb.scan_depth
        } else {
            preset_scan_depth
        };
        let mapping = push_book_entries(&wb.id, &wb.name, &wb.entries, wb_scan_depth);
        if wb.use_semantic {
            let scores = e5_retriever
                .compute_semantic_scores(&wb.entries, &turn_texts, user_text, Some(wb_scan_depth))
                .await;
            for (orig_id, unified_id) in mapping {
                if let Some(&score) = scores.get(&orig_id) {
                    combined_semantic_scores.insert(unified_id, score);
                }
            }
        }
    }

    let unified_hits = crate::domain::stage::match_lorebook_entries_with_options(
        &unified_entries,
        &turn_texts,
        user_text,
        &combined_semantic_scores,
        global_budget,
        LorebookMatchOptions {
            current_turn: current_branch_turn,
            default_scan_depth: Some(preset_scan_depth),
            roll_seed,
            use_semantic: !combined_semantic_scores.is_empty(),
            char_name: Some(card.name.clone()),
            user_name: Some(persona.name.clone()),
        },
        Some(lorebook_state),
    );

    let mut final_lore_hits: Vec<AttributedLoreHit> = unified_hits
        .into_iter()
        .map(|mut hit| {
            let (worldbook_name, orig_id) = entry_origins
                .get(&hit.id)
                .cloned()
                .unwrap_or_else(|| (format!("{} · 内嵌世界书", card.name), hit.id.clone()));
            hit.id = orig_id;
            AttributedLoreHit {
                worldbook_name,
                hit,
            }
        })
        .collect();

    if let Some(local_gallery_hit) = build_local_gallery_worldbook_hit(card, local_gallery_files) {
        final_lore_hits.push(local_gallery_hit);
    }

    // Build ONE authoritative effective scene visibility scope BEFORE composing persona
    // dossiers, universal world state, memory table, chronicle/summary, and History RAG.
    let branch_leaf_id = state_leaf_id_override.or_else(|| ordered_stage_ids.last().copied());
    let active_stat_data = resolve_branch_stat_data(context_turns, card);
    let branch_universal_state = session
        .universal_status_config
        .as_ref()
        .filter(|cfg| cfg.enabled)
        .map(|_| session.resolve_branch_universal_state(branch_leaf_id));
    let visibility_scope = resolve_effective_scene_visibility_scope(
        session,
        branch_universal_state.as_ref(),
        active_stat_data.as_ref(),
        Some(&persona.name),
    );
    let (
        restricted_offscreen_actors,
        restricted_concealed_tokens,
        restricted_unaware_tokens,
        restricted_unaware_origin_ids,
    ) = if visibility_scope.restricted {
        if let Some(ref univ_state) = branch_universal_state {
            (
                crate::domain::stage::universal_state::offscreen_character_names(
                    univ_state,
                    Some(&persona.name),
                ),
                crate::domain::stage::universal_state::collect_concealed_detail_tokens(
                    univ_state,
                    Some(&persona.name),
                ),
                crate::domain::stage::universal_state::collect_unaware_commitment_tokens(
                    univ_state,
                    Some(&persona.name),
                ),
                crate::domain::stage::universal_state::unaware_commitment_origin_node_ids(
                    univ_state,
                    Some(&persona.name),
                )
                .into_iter()
                .collect::<std::collections::HashSet<String>>(),
            )
        } else {
            (
                Vec::new(),
                Vec::new(),
                Vec::new(),
                std::collections::HashSet::new(),
            )
        }
    } else {
        (
            Vec::new(),
            Vec::new(),
            Vec::new(),
            std::collections::HashSet::new(),
        )
    };

    let cached_card_world_laws_cache = if session.world_inference_enabled {
        extras
            .attachment_manager
            .and_then(|mgr| mgr.get_cached_card_world_laws_cache(&card.id))
    } else {
        None
    };
    let cached_card_world_laws = cached_card_world_laws_cache
        .as_ref()
        .map(|c| c.laws.clone())
        .unwrap_or_default();

    // Prepare bounded non-lore World Inference context (returns `None` with zero overhead
    // when disabled); actual evaluation runs post-render via `PromptAssemblyExtras::evaluate_world_inference`
    // against post-CBS/EJS/regex/consumed-outlet `RenderedLorebookHit`s & `card_description_rendered`.
    let world_inference_ctx = prepare_world_inference_context(
        session,
        card,
        persona,
        &ordered_stage_ids,
        &visible_context_turns,
        user_text,
        branch_leaf_id,
        active_stat_data.as_ref(),
        branch_universal_state.as_ref(),
        &visibility_scope,
        &restricted_concealed_tokens,
        &restricted_unaware_tokens,
        world_curated_rules,
        &cached_card_world_laws,
        world_suppression_keys,
    );

    let persona_dossier_hits = build_persona_dossier_lorebook_hits_scoped_with_narrative_mode(
        session,
        branch_leaf_id,
        &turn_texts,
        user_text,
        Some(&visibility_scope),
        preset.allows_consciousness_narrative_directives(),
    );
    final_lore_hits.extend(persona_dossier_hits);
    let universal_state_hits = build_universal_state_lorebook_hits_with_player(
        session,
        card,
        worldbooks,
        branch_leaf_id,
        Some(&persona.name),
    );
    final_lore_hits.extend(universal_state_hits);

    let memory_table_perspective_scope_owned = visibility_scope.restricted.then(|| {
        crate::service::performance::memory_table::MemoryTablePerspectiveScope {
            present_non_player_actors: visibility_scope.present_actor_names.clone(),
            offscreen_actors: restricted_offscreen_actors.clone(),
            concealed_tokens: restricted_concealed_tokens.clone(),
            unaware_commitment_tokens: restricted_unaware_tokens.clone(),
        }
    });

    let voice_lang = card
        .voice_binding
        .as_ref()
        .map(|b| b.language.as_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(config.companion.tts_speech_language.as_str());

    // Compose branch summary directly from active chronicles + branch summary (returns `""`
    // cleanly when neither is present). Anchored before history-start so KV cache stays static.
    let caps = preset.effective_capabilities();
    let effective_story_summary = compose_scoped_branch_summary(
        session,
        &active_node_set,
        branch_leaf_id,
        &visibility_scope,
        &restricted_unaware_origin_ids,
        &restricted_concealed_tokens,
        &restricted_unaware_tokens,
    );
    let history_window_anchor = session.resolve_history_window_anchor(&ordered_stage_ids);
    // Feed `raw_output` when `caps.prefer_raw_history` is enabled so depth-scoped `promptOnly`
    // regexes match original tags (`<game>`, `<options>`, `<ta_record>`, etc.).
    // Load disk attachments ONLY for the latest 2 visible history turns so multi-turn chats never
    // blow the 16 MiB request cap.
    let history_pairs = turns_to_history_pairs_with_attachments(
        &visible_context_turns,
        caps.prefer_raw_history,
        |rel_path| {
            extras
                .attachment_manager
                .and_then(|mgr| mgr.load_attachment_data_url(rel_path))
        },
    );

    let active_memory_tables = if session.memory_table_enabled {
        session.resolve_branch_memory_tables(branch_leaf_id)
    } else {
        Vec::new()
    };

    // Branch-isolated Historical Chat RAG over chronicle-archived & pre-anchor evicted turns,
    // PLUS a post-eviction callback over active-window turns so any turn dropped on THIS turn
    // (drop_count > 0) is immediately RAG-searchable (zero pre-eviction blind spot).
    let rag_enabled = session.compaction.history_rag_enabled;
    let (recalled_memories, rag_query_owned, active_window_rag_candidates) = if rag_enabled {
        let (rag_candidates, active_window_candidates) =
            collect_history_rag_candidates_partitioned_with_scope(
                session,
                context_turns,
                &visible_context_turns,
                history_window_anchor,
                &visibility_scope,
                &restricted_unaware_origin_ids,
                &restricted_concealed_tokens,
                &restricted_unaware_tokens,
            );
        let rag_query = build_history_rag_query(
            user_text,
            &history_pairs,
            active_stat_data.as_ref(),
            &active_memory_tables,
            &persona.name,
        );
        let recalled = if rag_candidates.is_empty() {
            Vec::new()
        } else {
            let history_retriever = HybridHistoryRetriever::with_local_e5_cached(
                local_e5.clone(),
                history_embedding_cache.clone(),
            );
            history_retriever
                .recall(&rag_candidates, &rag_query, HistoryRagBudget::default())
                .await
        };
        (recalled, rag_query, active_window_candidates)
    } else {
        (Vec::new(), String::new(), HashMap::new())
    };
    let current_user_trimmed = user_text.trim();
    let last_user_message = if generation_type != "continue" && !current_user_trimmed.is_empty() {
        current_user_trimmed
    } else {
        history_pairs
            .iter()
            .rev()
            .find_map(|p| {
                p.user_text
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
            })
            .unwrap_or("")
    };
    let last_char_message = history_pairs
        .iter()
        .rev()
        .map(|p| p.assistant_text.as_str())
        .find(|s| !s.trim().is_empty())
        .or_else(|| continue_seed_prose.map(str::trim).filter(|s| !s.is_empty()))
        .unwrap_or("");

    let scene_tag = session
        .current_scene_tag
        .as_deref()
        .unwrap_or("opening_scene");
    let lighting = session.current_lighting.as_deref().unwrap_or("warm_dusk");
    let bgm_mood = session
        .current_bgm_mood
        .as_deref()
        .unwrap_or("gentle_ambient");
    let weather = infer_weather_from_context(Some(scene_tag), Some(lighting), Some(bgm_mood), "");
    let current_story_time_label = active_stat_data
        .as_ref()
        .and_then(crate::service::performance::prompt_assembler::extract_story_time_label_from_stat_data);
    let stage_state_note = match current_story_time_label {
        Some(ref story_time) => format!(
            "# 当前舞台状态\n- currentStoryTime: {story_time}\n- sceneTag: {scene_tag}\n- lighting: {lighting}\n- bgmMood: {bgm_mood}\n- weather: {weather}"
        ),
        None => format!(
            "# 当前舞台状态\n- sceneTag: {scene_tag}\n- lighting: {lighting}\n- bgmMood: {bgm_mood}\n- weather: {weather}"
        ),
    };

    let mut merged_regex = Vec::new();
    merged_regex.extend(global_regex.iter().cloned());
    merged_regex.extend(preset.regex_scripts.iter().cloned());
    merged_regex.extend(card.regex_scripts.iter().cloned());

    if let Some(mvu_reminder) =
        maybe_build_mvu_drift_reminder(card, preset, active_stat_data.as_ref(), context_turns)
    {
        final_lore_hits.push(mvu_reminder);
    }
    let mut all_lorebook_entries: Vec<LorebookEntry> = Vec::new();
    let mut all_lorebook_book_names: Vec<String> = Vec::new();
    for entry in &card.lorebook {
        all_lorebook_entries.push(entry.clone());
        all_lorebook_book_names.push(card.name.clone());
    }
    for wb in worldbooks {
        for entry in &wb.entries {
            all_lorebook_entries.push(entry.clone());
            all_lorebook_book_names.push(wb.name.clone());
        }
    }

    // Offload synchronous CPU-heavy prompt assembly (Boa EJS VM, regex engine, tiktoken BPE)
    // onto Tokio's blocking pool so async runtime worker threads never stall.
    let preset_owned = preset.clone();
    let card_owned = card.clone();
    let persona_name_owned = persona.name.clone();
    let persona_desc_owned = persona.description.clone();
    let persona_avatar_owned = persona.avatar_path.clone().unwrap_or_default();
    let session_prompt_injections_owned = session.prompt_injections.clone();
    let idle_duration_owned = context_turns
        .last()
        .and_then(|t| chrono::DateTime::parse_from_rfc3339(&t.created_at).ok())
        .map(|prev| {
            let secs = (Utc::now().signed_duration_since(prev.with_timezone(&Utc))).num_seconds().max(0);
            if secs < 60 {
                format!("{secs} seconds")
            } else if secs < 3600 {
                format!("{} minutes", secs / 60)
            } else if secs < 86_400 {
                format!("{} hours", secs / 3600)
            } else {
                format!("{} days", secs / 86_400)
            }
        })
        .unwrap_or_else(|| "0 seconds".to_string());
    let session_id_owned = session.id.clone();
    let turn_index_val = context_turns.len();
    let user_text_owned = user_text.to_string();
    let voice_lang_owned = voice_lang.to_string();
    let author_note_owned = session.author_note.clone();
    let author_note_depth = session.author_note_depth;
    let author_note_role = session.author_note_role;
    let prune_old_status = should_prune_old_status_blocks(
        preset,
        card,
        session.compaction.prune_old_status_blocks,
    );
    let keep_recent_status_turns = session.compaction.keep_recent_status_turns;
    let hidden_archived_turns = hidden_node_ids.len();
    let history_window_anchor_owned = history_window_anchor.map(ToOwned::to_owned);
    // Sink dynamic green-light worldbooks to `@D1` according to `caps.sink_dynamic_lore_to_tail`.
    // External SillyTavern presets default this to `false` to preserve authored XML/CatGodML slots
    // and CBS/EJS variable evaluation order, while builtin or opt-in presets gain KV-cache stability.
    let sink_green_light_to_tail = caps.sink_dynamic_lore_to_tail;
    let guided_instruction_owned = guided_instruction.map(ToOwned::to_owned);
    let branch_memory_tables_owned = branch_memory_tables.to_vec();
    let memory_table_enabled = session.memory_table_enabled;
    let memory_table_auto_extract = session.memory_table_enabled
        && session.effective_memory_table_mode() == TheaterMemoryTableUpdateMode::Inline;
    let inject_typography = inject_typography_guide;
    let current_user_attachments_owned = extras.current_user_attachments.to_vec();
    let extra_d0_injections_owned = extras.extra_d0_injections.to_vec();
    let guest_character_bios_owned = extras.guest_character_bios.to_vec();
    let card_vars_owned: Option<BTreeMap<String, String>> = extras.card_vars.cloned();
    let last_user_message_owned = last_user_message.to_string();
    let last_char_message_owned = last_char_message.to_string();
    let generation_type_owned = generation_type.to_string();
    let (_, default_theater_model) = resolve_theater_default_route(config);
    let model_name_owned = session
        .model_override
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(default_theater_model)
        .to_string();
    let mut local_vars_owned = std::mem::take(local_vars);
    let mut global_vars_owned = std::mem::take(global_vars);
    let rt_handle = tokio::runtime::Handle::current();
    let local_e5_for_evicted = local_e5;
    let history_embedding_cache_for_evicted = history_embedding_cache.clone();
    let session_budget_tier = session.budget_tier;

    let (mut assembled, next_local_vars, next_global_vars) = tokio::task::spawn_blocking(move || {
        let cbs_ctx = CbsContext {
            char_name: &card_owned.name,
            user_name: &persona_name_owned,
            session_id: &session_id_owned,
            turn_index: turn_index_val,
        };
        let mut cbs_state = CbsRuntimeState {
            local_vars: &mut local_vars_owned,
            card_vars: card_vars_owned.as_ref(),
            global_vars: &mut global_vars_owned,
            last_user_message: &last_user_message_owned,
            last_char_message: &last_char_message_owned,
            stat_data: active_stat_data.as_ref(),
            generation_type: &generation_type_owned,
            model_name: &model_name_owned,
        };
        let world_inference_eval = |rendered_hits: &[crate::service::performance::prompt_assembler::RenderedLorebookHit],
                                    card_description_rendered: bool|
         -> Option<crate::domain::stage::WorldInferenceOutput> {
            world_inference_ctx
                .as_ref()
                .map(|ctx| ctx.evaluate(rendered_hits, card_description_rendered))
        };
        let resolve_evicted_rag = |evicted_ids: &[String]|
         -> Vec<crate::service::performance::history_rag::RecalledHistoryExcerpt> {
            resolve_evicted_history_rag_excerpts(
                evicted_ids,
                &active_window_rag_candidates,
                &rag_query_owned,
                &rt_handle,
                local_e5_for_evicted.clone(),
                history_embedding_cache_for_evicted.clone(),
            )
        };
        let prompt_extras = crate::service::performance::PromptAssemblyExtras {
            slash_injections: &session_prompt_injections_owned,
            user_avatar_path: &persona_avatar_owned,
            idle_duration: &idle_duration_owned,
            memory_table_perspective_scope: memory_table_perspective_scope_owned.as_ref(),
            world_inference_cue: None,
            world_inference_diagnostic: None,
            world_inference_candidate: None,
            evaluate_world_inference: world_inference_ctx.is_some().then_some(
                &world_inference_eval
                    as &dyn Fn(
                        &[crate::service::performance::prompt_assembler::RenderedLorebookHit],
                        bool,
                    ) -> Option<crate::domain::stage::WorldInferenceOutput>,
            ),
            resolve_evicted_history_rag: (rag_enabled && !active_window_rag_candidates.is_empty())
                .then_some(
                    &resolve_evicted_rag
                        as &dyn Fn(
                            &[String],
                        ) -> Vec<
                            crate::service::performance::history_rag::RecalledHistoryExcerpt,
                        >,
                ),
            budget_tier: Some(session_budget_tier),
        };
        let out = crate::service::performance::assemble_theater_prompt_with_extras(
            PromptAssemblyInput {
                preset: &preset_owned,
                card: &card_owned,
                history: &history_pairs,
                current_user_text: &user_text_owned,
                lore_hits: &final_lore_hits,
                companion_facts: &companion_facts,
                stage_state_note: &stage_state_note,
                voice_lang: &voice_lang_owned,
                regex_scripts: &merged_regex,
                user_persona_name: &persona_name_owned,
                user_persona_description: &persona_desc_owned,
                story_summary: &effective_story_summary,
                author_note: &author_note_owned,
                author_note_depth,
                author_note_role,
                prune_old_status_blocks: prune_old_status,
                keep_recent_status_turns,
                hidden_archived_turns,
                history_window_anchor_node_id: history_window_anchor_owned.as_deref(),
                sink_green_light_to_tail,
                stat_data: active_stat_data.as_ref(),
                all_lorebook_entries: &all_lorebook_entries,
                all_lorebook_book_names: &all_lorebook_book_names,
                guided_instruction: guided_instruction_owned.as_deref(),
                memory_tables: &branch_memory_tables_owned,
                memory_table_enabled,
                memory_table_auto_extract,
                recalled_memories: &recalled_memories,
                inject_typography_guide: inject_typography,
                current_user_attachments: &current_user_attachments_owned,
                extra_d0_injections: &extra_d0_injections_owned,
                guest_character_bios: &guest_character_bios_owned,
            },
            &prompt_extras,
            &cbs_ctx,
            &mut cbs_state,
        );
        (out, local_vars_owned, global_vars_owned)
    })
    .await
    .expect("prompt assembly blocking task panicked");
    *local_vars = next_local_vars;
    *global_vars = next_global_vars;

    // Populate concise Phase 5.1C runtime status snapshot for Prompt Assembly Inspector.
    let total_enabled_lore_entries = card
        .lorebook
        .iter()
        .chain(worldbooks.iter().flat_map(|wb| wb.entries.iter()))
        .filter(|e| e.enabled && !e.id.trim().starts_with("__elaina_") && !e.content.trim().is_empty())
        .count();
    let world_lore_eligible = cached_card_world_laws_cache
        .as_ref()
        .and_then(|c| c.eligible_entry_count)
        .unwrap_or(total_enabled_lore_entries);
    let world_lore_included = cached_card_world_laws_cache
        .as_ref()
        .and_then(|c| c.included_entry_count)
        .unwrap_or_else(|| {
            assembled
                .trace
                .lorebook_hits
                .iter()
                .filter(|h| !h.entry_id.starts_with("__elaina_"))
                .count()
        });
    let world_triggered_count = usize::from(
        assembled
            .trace
            .world_inference_trace
            .as_ref()
            .is_some_and(|w| w.adopted),
    );
    let world_cue_tokens = assembled
        .trace
        .world_inference_trace
        .as_ref()
        .and_then(|w| w.cue_estimated_tokens)
        .unwrap_or(0);
    let effective_analyzer_cfg = session
        .persona_analyzer_config
        .as_ref();
    let consciousness_cycle = effective_analyzer_cfg
        .map(|c| c.cycle_length)
        .unwrap_or_else(|| session.play_mode.default_consciousness_cycle());
    let consciousness_manual_only = effective_analyzer_cfg
        .map(|c| {
            let enabled: Vec<_> = c.tasks.iter().filter(|t| t.enabled).collect();
            !enabled.is_empty() && enabled.iter().all(|t| t.manual_only)
        })
        .unwrap_or(false);
    let consciousness_template = effective_analyzer_cfg.and_then(|c| c.template_id.clone());
    let (consciousness_last_floor, consciousness_pending_turns, consciousness_uncovered_turns) =
        compute_consciousness_coverage_stats(session, &card.name, &persona.name, branch_leaf_id);

    assembled.trace.runtime_status = Some(TheaterRuntimeStatusSummary {
        play_mode: session.play_mode,
        budget_tier: session.budget_tier,
        world_enabled: session.world_inference_enabled,
        world_laws_count: cached_card_world_laws.len(),
        world_lore_included,
        world_lore_eligible,
        world_triggered_count,
        world_cue_tokens,
        consciousness_enabled: session.persona_analyzer_enabled,
        consciousness_template,
        consciousness_cycle,
        consciousness_manual_only,
        consciousness_last_floor,
        consciousness_pending_turns,
        consciousness_uncovered_turns,
        context_used_tokens: assembled.trace.estimated_tokens,
        context_budget_tokens: assembled.trace.context_budget_tokens,
        output_reserve_tokens: assembled.trace.output_reserve_tokens.unwrap_or(0),
        extra_model_calls: 0,
    });

    assembled
}

#[allow(dead_code)]
pub(super) fn collect_history_rag_candidates(
    session: &TheaterSession,
    context_turns: &[TheaterTurn],
    visible_context_turns: &[TheaterTurn],
    history_window_anchor: Option<&str>,
) -> Vec<HistoryRagCandidate> {
    collect_history_rag_candidates_with_player(
        session,
        context_turns,
        visible_context_turns,
        history_window_anchor,
        session.user_name_override.as_deref(),
    )
}

pub(super) fn collect_history_rag_candidates_with_player(
    session: &TheaterSession,
    context_turns: &[TheaterTurn],
    visible_context_turns: &[TheaterTurn],
    history_window_anchor: Option<&str>,
    player_name: Option<&str>,
) -> Vec<HistoryRagCandidate> {
    let leaf_id = context_turns
        .iter()
        .rev()
        .find(|t| t.role == "stage")
        .map(|t| t.id.as_str())
        .or(session.active_leaf_id.as_deref());
    let univ_state = session
        .universal_status_config
        .as_ref()
        .filter(|cfg| cfg.enabled)
        .map(|_| session.resolve_branch_universal_state(leaf_id));
    let scope = resolve_effective_scene_visibility_scope(
        session,
        univ_state.as_ref(),
        None,
        player_name,
    );
    let (unaware_origin_ids, concealed_tokens, unaware_tokens) = if scope.restricted {
        if let Some(ref st) = univ_state {
            (
                crate::domain::stage::universal_state::unaware_commitment_origin_node_ids(
                    st,
                    player_name,
                )
                .into_iter()
                .collect::<std::collections::HashSet<String>>(),
                crate::domain::stage::universal_state::collect_concealed_detail_tokens(
                    st,
                    player_name,
                ),
                crate::domain::stage::universal_state::collect_unaware_commitment_tokens(
                    st,
                    player_name,
                ),
            )
        } else {
            (std::collections::HashSet::new(), Vec::new(), Vec::new())
        }
    } else {
        (std::collections::HashSet::new(), Vec::new(), Vec::new())
    };
    collect_history_rag_candidates_with_scope(
        session,
        context_turns,
        visible_context_turns,
        history_window_anchor,
        &scope,
        &unaware_origin_ids,
        &concealed_tokens,
        &unaware_tokens,
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn collect_history_rag_candidates_with_scope(
    session: &TheaterSession,
    context_turns: &[TheaterTurn],
    visible_context_turns: &[TheaterTurn],
    history_window_anchor: Option<&str>,
    visibility_scope: &TheaterSceneVisibilityScope,
    unaware_origin_ids: &std::collections::HashSet<String>,
    concealed_tokens: &[String],
    unaware_tokens: &[String],
) -> Vec<HistoryRagCandidate> {
    collect_history_rag_candidates_partitioned_with_scope(
        session,
        context_turns,
        visible_context_turns,
        history_window_anchor,
        visibility_scope,
        unaware_origin_ids,
        concealed_tokens,
        unaware_tokens,
    )
    .0
}

#[allow(clippy::too_many_arguments)]
pub(super) fn collect_history_rag_candidates_partitioned_with_scope(
    session: &TheaterSession,
    context_turns: &[TheaterTurn],
    visible_context_turns: &[TheaterTurn],
    history_window_anchor: Option<&str>,
    visibility_scope: &TheaterSceneVisibilityScope,
    unaware_origin_ids: &std::collections::HashSet<String>,
    concealed_tokens: &[String],
    unaware_tokens: &[String],
) -> (Vec<HistoryRagCandidate>, HashMap<String, HistoryRagCandidate>) {
    let visible_stage_ids: Vec<&str> = visible_context_turns
        .iter()
        .filter(|t| t.role == "stage")
        .map(|t| t.id.as_str())
        .collect();
    let active_window_start = history_window_anchor
        .and_then(|anchor| visible_stage_ids.iter().position(|&id| id == anchor))
        .unwrap_or(0);
    let active_window_stage_ids: std::collections::HashSet<&str> = visible_stage_ids
        [active_window_start..]
        .iter()
        .copied()
        .collect();
    let user_hidden_ids: std::collections::HashSet<&str> = session
        .hidden_turn_ids
        .iter()
        .map(String::as_str)
        .collect();
    let blocked_tokens: Vec<String> = if visibility_scope.restricted {
        let mut out = Vec::with_capacity(concealed_tokens.len() + unaware_tokens.len());
        for tok in concealed_tokens.iter().chain(unaware_tokens.iter()) {
            let t = tok.trim();
            if t.chars().count() >= 2 && !out.iter().any(|b: &String| b.eq_ignore_ascii_case(t)) {
                out.push(t.to_string());
            }
        }
        out
    } else {
        Vec::new()
    };

    let mut pre_window_candidates: Vec<HistoryRagCandidate> = Vec::new();
    let mut active_window_candidates: HashMap<String, HistoryRagCandidate> = HashMap::new();
    let mut pending_user_text: Option<String> = None;
    let mut chapter_counter = 0usize;
    let mut latest_known_time_label: Option<String> = None;
    for turn in context_turns {
        if turn.role == "user" {
            pending_user_text = if user_hidden_ids.contains(turn.id.as_str()) {
                None
            } else {
                turn.user_input.clone()
            };
            continue;
        }
        chapter_counter += 1;
        if let Some(lbl) = turn
            .stat_data
            .as_ref()
            .and_then(crate::service::performance::prompt_assembler::extract_story_time_label_from_stat_data)
        {
            latest_known_time_label = Some(lbl);
        }
        let u_text = pending_user_text.take().unwrap_or_default();
        if user_hidden_ids.contains(turn.id.as_str())
            || (visibility_scope.restricted && unaware_origin_ids.contains(turn.id.as_str()))
        {
            continue;
        }
        let a_text = turn
            .beats
            .iter()
            .map(|b| strip_status_blocks_for_prompt(b.display_text.trim()))
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        if u_text.trim().is_empty() && a_text.trim().is_empty() {
            continue;
        }
        if visibility_scope.restricted
            && (text_matches_any_blocked_token_ci(&u_text, &blocked_tokens)
                || text_matches_any_blocked_token_ci(&a_text, &blocked_tokens))
        {
            continue;
        }
        let candidate = HistoryRagCandidate {
            node_id: turn.id.clone(),
            chapter_index: chapter_counter,
            time_label: latest_known_time_label.clone(),
            user_text: u_text,
            assistant_text: a_text,
        };
        if active_window_stage_ids.contains(turn.id.as_str()) {
            active_window_candidates.insert(turn.id.clone(), candidate);
        } else {
            pre_window_candidates.push(candidate);
        }
    }
    (pre_window_candidates, active_window_candidates)
}

fn resolve_evicted_history_rag_excerpts(
    evicted_ids: &[String],
    active_window_candidates: &HashMap<String, HistoryRagCandidate>,
    rag_query: &str,
    rt_handle: &tokio::runtime::Handle,
    local_e5: LocalE5Embedder,
    history_embedding_cache: HistoryEmbeddingCache,
) -> Vec<crate::service::performance::history_rag::RecalledHistoryExcerpt> {
    let mut evicted_candidates: Vec<HistoryRagCandidate> = evicted_ids
        .iter()
        .filter_map(|id| active_window_candidates.get(id).cloned())
        .collect();
    if evicted_candidates.is_empty() {
        return Vec::new();
    }
    evicted_candidates.sort_by_key(|c| c.chapter_index);
    let budget = HistoryRagBudget::default();
    let mut recalled = if !rag_query.trim().is_empty() {
        let retriever =
            HybridHistoryRetriever::with_local_e5_cached(local_e5, history_embedding_cache);
        rt_handle.block_on(retriever.recall(&evicted_candidates, rag_query, budget))
    } else {
        Vec::new()
    };

    // Continuity safety net: if semantic/lexical recall missed the most recently evicted turn
    // (e.g. T33 just evicted on Turn 35), always include a compact bounded tail excerpt of it
    // so the immediately preceding night/scene never vanishes into thin air.
    if let Some(latest_evicted) = evicted_candidates.last() {
        if !recalled.iter().any(|r| r.node_id == latest_evicted.node_id) {
            let combined = latest_evicted.combined_text();
            let trimmed = combined.trim();
            if !trimmed.is_empty() {
                const FALLBACK_TAIL_CHARS: usize = 420;
                let total_chars = trimmed.chars().count();
                let excerpt = if total_chars > FALLBACK_TAIL_CHARS {
                    let tail: String = trimmed
                        .chars()
                        .skip(total_chars - FALLBACK_TAIL_CHARS)
                        .collect();
                    format!("…{}", tail.trim_start())
                } else {
                    trimmed.to_string()
                };
                if recalled.len() >= budget.max_excerpts {
                    if let Some((min_idx, _)) = recalled
                        .iter()
                        .enumerate()
                        .min_by(|(_, a), (_, b)| a.score.total_cmp(&b.score))
                    {
                        recalled.remove(min_idx);
                    }
                }
                recalled.push(
                    crate::service::performance::history_rag::RecalledHistoryExcerpt {
                        node_id: latest_evicted.node_id.clone(),
                        chapter_index: latest_evicted.chapter_index,
                        time_label: latest_evicted.time_label.clone(),
                        excerpt,
                        score: 0.30,
                        matched_by_semantic: false,
                    },
                );
            }
        }
    }
    recalled.sort_by_key(|item| item.chapter_index);
    recalled
}

pub(super) fn resolve_branch_stat_data(context_turns: &[TheaterTurn], card: &CharacterCard) -> Option<Value> {
    if let Some(latest) = context_turns
        .iter()
        .rev()
        .find_map(|t| t.stat_data.clone())
    {
        return Some(latest);
    }
    extract_init_stat_data(&card.lorebook)
}

fn text_references_named_outlet_ci(text: &str, normalized_outlet_key: &str) -> bool {
    if normalized_outlet_key.is_empty() || !text.contains("{{") {
        return false;
    }
    let mut rest = text;
    while let Some(start) = rest.find("{{") {
        let after_open = &rest[start + 2..];
        let bytes = after_open.as_bytes();
        let mut depth = 1usize;
        let mut i = 0usize;
        let mut end = None;
        while i + 1 < bytes.len() {
            if bytes[i] == b'{' && bytes[i + 1] == b'{' {
                depth += 1;
                i += 2;
                continue;
            }
            if bytes[i] == b'}' && bytes[i + 1] == b'}' {
                depth -= 1;
                if depth == 0 {
                    end = Some(i);
                    break;
                }
                i += 2;
                continue;
            }
            i += 1;
        }
        let Some(end_idx) = end else {
            rest = after_open;
            continue;
        };
        let raw_inner = &after_open[..end_idx];
        let token = raw_inner.trim();
        if !token.starts_with("//") {
            if let Some(prefix) = token.get(..8) {
                if prefix.eq_ignore_ascii_case("outlet::")
                    && token[8..].trim().eq_ignore_ascii_case(normalized_outlet_key)
                {
                    return true;
                }
            }
            if raw_inner.contains("{{")
                && text_references_named_outlet_ci(raw_inner, normalized_outlet_key)
            {
                return true;
            }
        }
        rest = &after_open[end_idx + 2..];
    }
    false
}

fn mvu_lorebook_entry_is_consumable(
    card: &CharacterCard,
    preset: &TheaterPreset,
    entry: &LorebookEntry,
) -> bool {
    use crate::domain::stage::LorebookPosition;
    use crate::service::performance::prompt_assembler::preset_allows_lorebook_hit;

    if !entry.enabled {
        return false;
    }
    if preset_allows_lorebook_hit(preset, entry) {
        return true;
    }
    if entry.position != LorebookPosition::Outlet {
        return false;
    }
    let outlet_key = entry
        .outlet_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| entry.name.trim())
        .to_ascii_lowercase();
    if outlet_key.is_empty() {
        return false;
    }
    let card_fields = [
        card.description.as_str(),
        card.personality.as_str(),
        card.scenario.as_str(),
        card.system_prompt.as_str(),
        card.post_history_instructions.as_str(),
        card.mes_example.as_str(),
    ];
    if card_fields
        .iter()
        .any(|f| text_references_named_outlet_ci(f, &outlet_key))
    {
        return true;
    }
    card.lorebook.iter().any(|other| {
        other.enabled
            && other.position != LorebookPosition::Outlet
            && preset_allows_lorebook_hit(preset, other)
            && text_references_named_outlet_ci(&other.content, &outlet_key)
    })
}

/// Detect MVU `<UpdateVariable>` few-shot drift on long conversations (e.g. when a card's
/// update rules sit at `after_char` 50k+ tokens above the tail and an external preset's tail
/// tags drown them out). When the card defines `<UpdateVariable>` rules that are actually
/// allowed/consumed by `preset` or card fields (never raw unconsumed `Outlet` entries),
/// active `statData` exists, and the latest stage turn omitted `<UpdateVariable>`, inject a
/// compact `@D1` reminder so the model resumes updating variables without busting the earlier
/// KV prefix.
pub(super) fn maybe_build_mvu_drift_reminder(
    card: &CharacterCard,
    preset: &TheaterPreset,
    active_stat_data: Option<&Value>,
    context_turns: &[TheaterTurn],
) -> Option<AttributedLoreHit> {
    let stat = active_stat_data?;
    if !stat.is_object() || stat.as_object().is_some_and(|m| m.is_empty()) {
        return None;
    }
    let has_mvu_rule = card.lorebook.iter().any(|e| {
        mvu_lorebook_entry_is_consumable(card, preset, e)
            && (e.content.contains("<UpdateVariable>")
                || e.content.to_ascii_lowercase().contains("<updatevariable"))
    });
    if !has_mvu_rule {
        return None;
    }
    let stage_turns: Vec<&TheaterTurn> = context_turns
        .iter()
        .filter(|t| t.role == "stage")
        .collect();
    if stage_turns.len() < 2 {
        return None;
    }
    let latest_raw = stage_turns.last()?.raw_output.as_deref().unwrap_or("");
    if crate::service::performance::mvu_engine::has_mvu_update_block(latest_raw) {
        return None;
    }
    let needs_placeholder = card
        .regex_scripts
        .iter()
        .any(|r| r.enabled && r.find_regex.contains("StatusPlaceHolderImpl"))
        || card.lorebook.iter().any(|e| {
            mvu_lorebook_entry_is_consumable(card, preset, e)
                && e.content.contains("StatusPlaceHolderImpl")
        });
    let placeholder_clause = if needs_placeholder {
        "并紧跟 `<StatusPlaceHolderImpl/>`"
    } else {
        ""
    };
    Some(AttributedLoreHit {
        worldbook_name: "MVU 防漏更新补强".into(),
        hit: crate::domain::stage::LorebookMatch {
            id: "__elaina_mvu_drift_reminder__".into(),
            name: "MVU 变量续接提醒".into(),
            content: format!(
                "[系统协议补强] 上一幕漏输出了角色卡要求的 `<UpdateVariable>` 变量更新块。请在本幕正文结束后，务必按角色卡设定的变量路径与语法严格附带完整的 `<UpdateVariable>...</UpdateVariable>`{placeholder_clause}，同步反映剧情至今的地点、身份、进度、物品与状态变化（不要遗漏，也不要与预设末尾标签冲突）。"
            ),
            priority: 15,
            order: 92,
            position: crate::domain::stage::LorebookPosition::AtDepth,
            depth: 1,
            role: PromptRole::System,
            outlet_name: None,
            score: 1.0,
            matched_by_keyword: false,
            matched_by_semantic: false,
            matched_by_recursion: false,
            matched_by_sticky: false,
            constant: true,
        },
    })
}

pub(super) fn apply_mvu_update_if_present(
    raw: &str,
    base_stat_data: Option<&Value>,
) -> (String, Option<Value>, usize) {
    if !crate::service::performance::mvu_engine::has_mvu_update_block(raw) {
        return (
            strip_mvu_tags_for_display_and_history(raw),
            base_stat_data.cloned(),
            0,
        );
    }
    let base_val = base_stat_data
        .cloned()
        .unwrap_or_else(|| Value::Object(serde_json::Map::new()));
    let res = extract_and_apply_mvu_updates(raw, &base_val);
    let has_data = res
        .updated_stat_data
        .as_object()
        .map(|m| !m.is_empty())
        .unwrap_or(false);
    let next_val = if has_data {
        Some(res.updated_stat_data)
    } else {
        base_stat_data.cloned()
    };
    (res.cleaned_prose, next_val, res.applied_ops)
}

pub(super) fn is_auto_session_title(title: &str, card_name: &str) -> bool {
    let trimmed = title.trim();
    trimmed == format!("{card_name} · 冒险谭新篇")
        || trimmed.starts_with(&format!("{card_name} · 开场白 "))
}

pub(super) fn infer_session_greeting_index(
    session: &TheaterSession,
    card: Option<&CharacterCard>,
) -> Option<usize> {
    if session.greeting_index.is_some() {
        return session.greeting_index;
    }
    let card = card?;
    if !card.alternate_greetings.iter().any(|g| !g.trim().is_empty()) {
        return None;
    }
    let opening_turn = session.turns.iter().find(|t| t.role == "stage")?;
    let opening_text = opening_turn
        .raw_output
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| opening_turn.beats.first().map(|b| b.display_text.as_str()))
        .unwrap_or("");
    let norm_opening = normalize_greeting_fingerprint(opening_text);
    if norm_opening.is_empty() {
        return Some(0);
    }

    let mut candidates: Vec<(usize, &str)> = Vec::new();
    candidates.push((0, card.first_mes.as_str()));
    for (idx, alt) in card.alternate_greetings.iter().enumerate() {
        if !alt.trim().is_empty() {
            candidates.push((idx + 1, alt.as_str()));
        }
    }

    let mut best: Option<(usize, usize)> = None;
    for (idx, raw) in candidates {
        let anchors: Vec<String> = raw
            .split("{{")
            .map(|part| {
                let after = part.split_once("}}").map(|(_, rest)| rest).unwrap_or(part);
                normalize_greeting_fingerprint(after)
            })
            .filter(|s| s.chars().count() >= 6)
            .collect();
        let score: usize = anchors
            .iter()
            .take(4)
            .map(|a| {
                let probe: String = a.chars().take(24).collect();
                if norm_opening.contains(&probe) {
                    probe.chars().count()
                } else {
                    0
                }
            })
            .sum();
        if score > 0 && best.map(|(_, bs)| score > bs).unwrap_or(true) {
            best = Some((idx, score));
        }
    }
    best.map(|(idx, _)| idx)
}

pub(super) fn normalize_greeting_fingerprint(raw: &str) -> String {
    let mut out = String::with_capacity(256);
    let mut in_tag = false;
    for ch in raw.chars() {
        if ch == '<' {
            in_tag = true;
            continue;
        }
        if ch == '>' {
            in_tag = false;
            continue;
        }
        if in_tag || ch.is_whitespace() {
            continue;
        }
        out.push(ch);
        if out.chars().count() >= 320 {
            break;
        }
    }
    out
}

pub(super) fn extract_session_opening_preview(session: &TheaterSession) -> Option<String> {
    let opening_turn = session.turns.iter().find(|t| t.role == "stage")?;
    let raw = opening_turn.beats.first()?.display_text.as_str();
    let (no_think, _) = extract_thinking_blocks(raw);
    let cleaned = strip_status_blocks_for_prompt(&no_think);
    let mut plain = String::with_capacity(64);
    let mut in_tag = false;
    let mut prev_ws = false;
    for ch in cleaned.chars() {
        if ch == '<' {
            in_tag = true;
            continue;
        }
        if ch == '>' {
            in_tag = false;
            continue;
        }
        if in_tag || matches!(ch, '*' | '`' | '#' | '~' | '_') {
            continue;
        }
        if ch.is_whitespace() {
            if !plain.is_empty() && !prev_ws {
                plain.push(' ');
                prev_ws = true;
            }
            continue;
        }
        prev_ws = false;
        plain.push(ch);
        if plain.chars().count() >= 30 {
            plain.push('…');
            break;
        }
    }
    let trimmed = plain.trim().to_string();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

pub(super) fn deep_merge_json(base: &mut Value, patch: Value) {
    match (base, patch) {
        (Value::Object(base_map), Value::Object(patch_map)) => {
            for (k, v) in patch_map {
                if let Some(existing) = base_map.get_mut(&k) {
                    deep_merge_json(existing, v);
                } else {
                    base_map.insert(k, v);
                }
            }
        }
        (slot, other) => {
            *slot = other;
        }
    }
}

pub(super) fn parse_theater_output(
    raw: &str,
    default_speaker: &str,
    voice_lang: &str,
) -> (Vec<StageBeat>, Vec<String>) {
    let mut sparks: Vec<String> = Vec::new();
    let mut beat_lines = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("```") {
            continue;
        }
        if let Ok(val) = serde_json::from_str::<Value>(trimmed) {
            if val.get("type").and_then(Value::as_str) == Some("sparks") {
                if let Some(arr) = val.get("actions").and_then(Value::as_array) {
                    sparks = arr
                        .iter()
                        .filter_map(Value::as_str)
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .take(3)
                        .collect();
                }
                continue;
            }
            if val.get("type").and_then(Value::as_str) == Some("stage_beat") {
                beat_lines.push(trimmed.to_string());
            }
        }
    }

    if !beat_lines.is_empty() {
        let mut parser =
            StageBeatStreamParser::new(StageSurface::Theater, default_speaker, 8, voice_lang);
        let joined = beat_lines.join("\n");
        if parser.push(&joined).is_ok() {
            if let Ok(out) = parser.finish() {
                if !out.beats.is_empty() {
                    return (out.beats, default_sparks(sparks));
                }
            }
        }
    }

    // Graceful fallback if the provider returned plain prose instead of strict NDJSON.
    let fallback_text = raw
        .trim()
        .trim_start_matches("```json")
        .trim_start_matches("```")
        .trim_end_matches("```")
        .trim();
    let fallback_text = if fallback_text.is_empty() {
        "……空气安静了一瞬。".to_string()
    } else {
        fallback_text.chars().take(1000).collect()
    };
    let beat = StageBeat {
        schema_id: STAGE_BEAT_SCHEMA_ID.into(),
        sequence: 1,
        surface: StageSurface::Theater,
        speaker_id: default_speaker.to_string(),
        display_text: fallback_text,
        speech_text: String::new(),
        speech_language: voice_lang.to_string(),
        emotion: "calm".into(),
        motion: "none".into(),
        posture: None,
        pause_after_ms: 280,
        presence_level: PresenceLevel::L3Dialogue,
        camera: Some(crate::domain::stage::CameraCue::FocusSpeaker),
        scene_directive: None,
        final_beat: true,
    };
    (vec![beat], default_sparks(sparks))
}

pub(super) fn default_sparks(sparks: Vec<String>) -> Vec<String> {
    if !sparks.is_empty() {
        return sparks;
    }
    vec![
        "继续追问细节".into(),
        "轻轻回应她的情绪".into(),
        "推进到下一个场景".into(),
    ]
}

fn looks_like_html_or_css_markup(text: &str) -> bool {
    static CSS_BLOCK_RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    static CSS_RULE_START_RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();

    let lower = text.to_ascii_lowercase();
    if lower.contains("<div")
        || lower.contains("<style")
        || lower.contains("<html")
        || lower.contains("<!doctype")
        || lower.contains("<script")
        || lower.contains("<svg")
        || lower.contains("<head")
        || lower.contains("<body")
        || lower.contains("<iframe")
    {
        return true;
    }

    let css_block = CSS_BLOCK_RE.get_or_init(|| {
        regex::Regex::new(
            r"(?m)(?:^|[\s;\}])(?:[.#][A-Za-z_][A-Za-z0-9_-]*|@(?:keyframes|media|import|font-face)|[a-z][a-z0-9-]*(?:\s*,\s*[a-z][a-z0-9-]*)*)\s*\{[^}]*:[^}]*\}",
        )
        .expect("valid css block regex")
    });
    if css_block.is_match(text) {
        return true;
    }

    let css_start = CSS_RULE_START_RE.get_or_init(|| {
        regex::Regex::new(
            r"(?:[.#][A-Za-z_][A-Za-z0-9_-]*|@(?:keyframes|media))\s*\{[^\n]*[a-z-]+\s*:\s*[^;\n]+",
        )
        .expect("valid css start regex")
    });
    css_start.is_match(text)
}

fn looks_like_html_or_css_line(line: &str) -> bool {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return true;
    }
    if trimmed.starts_with('<') || (trimmed.contains('<') && trimmed.ends_with('>')) {
        return true;
    }
    if trimmed.contains('{') && (trimmed.contains(':') || trimmed.contains('}')) {
        return true;
    }
    if trimmed.starts_with('}') || trimmed.ends_with('{') {
        return true;
    }
    looks_like_html_or_css_markup(trimmed)
}

pub(super) fn parse_generated_sparks_list(raw: &str) -> Vec<String> {
    let cleaned = strip_direct_narrative_tags_for_stream(raw);
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let unfenced = trimmed
        .trim_start_matches("```json")
        .trim_start_matches("```JSON")
        .trim_start_matches("```")
        .trim_end_matches("```")
        .trim();

    let try_parse_arr = |candidate: &str| -> Option<Vec<String>> {
        let arr = serde_json::from_str::<Vec<String>>(candidate).ok()?;
        let items: Vec<String> = arr
            .into_iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty() && !looks_like_html_or_css_line(s))
            .take(4)
            .collect();
        if items.is_empty() { None } else { Some(items) }
    };

    if let Some(items) = try_parse_arr(unfenced) {
        return items;
    }
    if let (Some(start), Some(end)) = (unfenced.find('['), unfenced.rfind(']')) {
        if end > start {
            if let Some(items) = try_parse_arr(&unfenced[start..=end]) {
                return items;
            }
        }
    }

    // Reject upstream relay HTML/CSS refusal cards (e.g. starry-night <div><style>.xy6{...})
    // rather than splitting CSS/markup lines into fake sparks.
    if looks_like_html_or_css_markup(raw) || looks_like_html_or_css_markup(unfenced) {
        return Vec::new();
    }

    unfenced
        .lines()
        .filter(|l| !looks_like_html_or_css_line(l))
        .map(|l| {
            l.trim()
                .trim_start_matches(['-', '*', '•', '1', '2', '3', '4', '.', '、', ')', ' '])
                .trim_matches('"')
                .trim_end_matches(',')
                .trim()
                .to_string()
        })
        .filter(|s| s.chars().count() >= 4 && !looks_like_html_or_css_line(s))
        .take(4)
        .collect()
}

/// Stitch an existing truncated page and a continuation delta together seamlessly,
/// deduplicating short leading overlap if the model repeated the last few characters.
pub(super) fn merge_continued_prose(existing: &str, addition: &str) -> String {
    let base = existing.trim_end();
    let add = addition.trim_start_matches(['\r', '\n']);
    if base.is_empty() {
        return add.to_string();
    }
    if add.is_empty() {
        return base.to_string();
    }

    // Check up to 48 trailing chars of `base` for exact prefix overlap with `add`.
    // Use >= 2 chars when the overlap contains non-ASCII (e.g. CJK) and >= 4 for pure ASCII.
    let base_chars: Vec<char> = base.chars().collect();
    let add_chars: Vec<char> = add.chars().collect();
    let max_overlap = base_chars.len().min(add_chars.len()).min(48);
    let mut overlap = 0usize;
    for len in (2..=max_overlap).rev() {
        let slice = &add_chars[..len];
        let min_len = if slice.iter().any(|c| !c.is_ascii()) { 2 } else { 4 };
        if len < min_len {
            continue;
        }
        if base_chars[base_chars.len() - len..] == *slice {
            overlap = len;
            break;
        }
    }
    let tail: String = add_chars[overlap..].iter().collect();
    if tail.is_empty() {
        return base.to_string();
    }
    // Preserve direct mid-sentence continuation without forcing a newline break unless
    // the new chunk itself starts a new paragraph or status/tag block.
    let starts_block = tail.starts_with("[STATUS]")
        || tail.starts_with("<status>")
        || tail.starts_with("<stage")
        || tail.starts_with("<sparks");
    if starts_block && !base.ends_with('\n') {
        format!("{base}\n\n{tail}")
    } else {
        format!("{base}{tail}")
    }
}

pub(super) const PROSE_STREAM_THROTTLE_MS: u64 = 32;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum ProseFlushOutcome {
    /// Emit this `prose_delta` payload immediately (bypasses timer).
    Emit(Value),
    /// Buffered into `pending_*`; caller should arm/reset trailing-edge sleep to this deadline.
    Schedule(std::time::Instant),
    /// Buffered into `pending_*`; trailing-edge timer is already armed.
    Buffered,
    /// No visible change relative to the last emitted snapshot.
    Noop,
}

/// Shared streaming throttle for both `send` and `continue` loops:
/// - Immediately bypasses the 32ms gate on the FIRST non-empty sanitized visible prose chunk
///   (thinking deltas, empty tags, tool args, and pre-existing continued prose never consume it).
/// - Coalesces subsequent updates within 32ms into `pending_*` and arms a trailing-edge deadline
///   so stalled or slow-cadence providers still flush within `<= 32ms`.
#[derive(Debug, Clone, Default)]
pub(super) struct ProseStreamFlusher {
    pub(super) first_prose_emitted: bool,
    pub(super) first_prose_at: Option<std::time::Instant>,
    pub(super) last_emit_at: Option<std::time::Instant>,
    pub(super) dirty: bool,
    pub(super) pending_prose: String,
    pub(super) pending_thinking: Option<String>,
    last_emitted_prose: String,
    last_emitted_thinking: Option<String>,
    has_emitted_any: bool,
}

impl ProseStreamFlusher {
    pub(super) fn new() -> Self {
        Self::default()
    }

    pub(super) fn is_dirty(&self) -> bool {
        self.dirty
    }

    pub(super) fn first_prose_at(&self) -> Option<std::time::Instant> {
        self.first_prose_at
    }

    pub(super) fn mark_first_prose_at_if_unset(&mut self, at: std::time::Instant) {
        if !self.first_prose_emitted {
            self.first_prose_emitted = true;
            self.first_prose_at = Some(at);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn on_update(
        &mut self,
        now: std::time::Instant,
        session_id: &str,
        turn_id: &str,
        speaker_id: &str,
        display_prose: String,
        has_new_visible_prose: bool,
        thinking: Option<String>,
    ) -> ProseFlushOutcome {
        if !self.first_prose_emitted && has_new_visible_prose {
            self.first_prose_emitted = true;
            self.first_prose_at = Some(now);
            return ProseFlushOutcome::Emit(self.emit_internal(
                now,
                session_id,
                turn_id,
                speaker_id,
                display_prose,
                thinking,
            ));
        }

        if display_prose == self.last_emitted_prose && thinking == self.last_emitted_thinking {
            self.dirty = false;
            self.pending_prose.clear();
            self.pending_thinking = None;
            return ProseFlushOutcome::Noop;
        }

        let throttle = std::time::Duration::from_millis(PROSE_STREAM_THROTTLE_MS);
        let gate_open = self
            .last_emit_at
            .is_none_or(|last| now.saturating_duration_since(last) >= throttle);
        if gate_open {
            return ProseFlushOutcome::Emit(self.emit_internal(
                now,
                session_id,
                turn_id,
                speaker_id,
                display_prose,
                thinking,
            ));
        }

        let was_dirty = self.dirty;
        self.pending_prose = display_prose;
        self.pending_thinking = thinking;
        self.dirty = true;
        if !was_dirty {
            let deadline = self
                .last_emit_at
                .map(|last| last + throttle)
                .unwrap_or(now + throttle);
            ProseFlushOutcome::Schedule(deadline)
        } else {
            ProseFlushOutcome::Buffered
        }
    }

    pub(super) fn flush_now(
        &mut self,
        now: std::time::Instant,
        session_id: &str,
        turn_id: &str,
        speaker_id: &str,
    ) -> Option<Value> {
        if !self.dirty {
            return None;
        }
        self.dirty = false;
        let prose = std::mem::take(&mut self.pending_prose);
        let thinking = self.pending_thinking.take();
        if prose == self.last_emitted_prose && thinking == self.last_emitted_thinking {
            return None;
        }
        Some(self.emit_internal(now, session_id, turn_id, speaker_id, prose, thinking))
    }

    fn emit_internal(
        &mut self,
        now: std::time::Instant,
        session_id: &str,
        turn_id: &str,
        speaker_id: &str,
        prose: String,
        thinking: Option<String>,
    ) -> Value {
        let payload = super::turn_engine::build_prose_delta_payload(
            session_id,
            turn_id,
            speaker_id,
            !self.has_emitted_any,
            &self.last_emitted_prose,
            &prose,
            self.last_emitted_thinking.as_deref(),
            thinking.as_deref(),
        );
        self.last_emitted_prose = prose;
        self.last_emitted_thinking = thinking;
        self.has_emitted_any = true;
        self.last_emit_at = Some(now);
        self.dirty = false;
        self.pending_prose.clear();
        self.pending_thinking = None;
        payload
    }
}

fn elide_inline_data_image_uris(text: &str) -> String {
    if !text.contains("data:image/") {
        return text.to_string();
    }
    static DATA_IMG_URI_RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"data:image/[A-Za-z0-9.+-]+;base64,[A-Za-z0-9+/=_-]+")
            .expect("valid data image uri regex")
    });
    DATA_IMG_URI_RE
        .replace_all(text, |caps: &regex::Captures| {
            let matched = caps.get(0).map(|m| m.as_str()).unwrap_or("");
            format!("[image_url: {} bytes]", matched.len())
        })
        .into_owned()
}

fn elide_image_url_str(url: &str) -> String {
    let trimmed = url.trim();
    if trimmed.starts_with("data:") {
        format!("[image_url: {} bytes]", trimmed.len())
    } else {
        "[image_url: redacted]".to_string()
    }
}

fn extract_sanitized_message_content(msg: &Value) -> String {
    let content = match msg.get("content") {
        Some(Value::String(s)) => elide_inline_data_image_uris(s),
        Some(Value::Array(parts)) => {
            let mut segments = Vec::with_capacity(parts.len());
            for part in parts {
                if let Some(s) = part.as_str() {
                    let cleaned = elide_inline_data_image_uris(s);
                    if !cleaned.is_empty() {
                        segments.push(cleaned);
                    }
                    continue;
                }
                let ptype = part.get("type").and_then(Value::as_str).unwrap_or("");
                if matches!(ptype, "text" | "input_text") {
                    if let Some(t) = part.get("text").and_then(Value::as_str) {
                        let cleaned = elide_inline_data_image_uris(t);
                        if !cleaned.is_empty() {
                            segments.push(cleaned);
                        }
                    }
                } else if matches!(ptype, "image_url" | "input_image")
                    || part.get("image_url").is_some()
                {
                    let url = part
                        .get("image_url")
                        .and_then(|iu| {
                            iu.as_str()
                                .or_else(|| iu.get("url").and_then(Value::as_str))
                        })
                        .or_else(|| part.get("url").and_then(Value::as_str))
                        .unwrap_or("");
                    segments.push(elide_image_url_str(url));
                } else if let Some(t) = part.get("text").and_then(Value::as_str) {
                    let cleaned = elide_inline_data_image_uris(t);
                    if !cleaned.is_empty() {
                        segments.push(cleaned);
                    }
                }
            }
            segments.join("\n")
        }
        _ => String::new(),
    };

    if content.is_empty() {
        if let Some(tc) = msg.get("tool_calls").and_then(Value::as_array) {
            if !tc.is_empty() {
                return format!("[tool_calls: {}]", tc.len());
            }
        }
    }
    content
}

/// Parse an array of `PromptTraceMessage` or OpenAI-style `{role, content}` JSON objects
/// into sanitized `PromptTraceMessage` entries (never retaining raw base64 images or secrets).
pub(super) fn parse_trace_messages_from_value(
    arr: &[Value],
    default_source: &str,
) -> Vec<PromptTraceMessage> {
    arr.iter()
        .filter_map(|item| {
            let role = item
                .get("role")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())?
                .to_string();
            let source = item
                .get("source")
                .or_else(|| item.get("name"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(default_source)
                .to_string();
            let content = extract_sanitized_message_content(item);
            Some(PromptTraceMessage {
                role,
                source,
                content,
            })
        })
        .collect()
}

/// Convert the exact final OpenAI-compat `messages[]` slice passed to `client.chat_raw_messages_*`
/// into sanitized `PromptTraceMessage` entries, preserving slot `source` labels from
/// `reference_trace_messages` when aligned and eliding any `data:image/...` base64 payloads.
pub(super) fn build_dispatched_trace_messages(
    raw_messages: &[Value],
    reference_trace_messages: &[PromptTraceMessage],
    extra_tail_source: Option<&str>,
) -> Vec<PromptTraceMessage> {
    let total = raw_messages.len();
    raw_messages
        .iter()
        .enumerate()
        .map(|(idx, msg)| {
            let role = msg
                .get("role")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("user")
                .to_string();
            let content = extract_sanitized_message_content(msg);
            let explicit_source = msg
                .get("source")
                .or_else(|| msg.get("name"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned);
            let source = explicit_source
                .or_else(|| {
                    reference_trace_messages
                        .get(idx)
                        .filter(|r| r.role == role)
                        .map(|r| r.source.clone())
                })
                .or_else(|| {
                    reference_trace_messages
                        .iter()
                        .find(|r| r.role == role && r.content == content)
                        .map(|r| r.source.clone())
                })
                .or_else(|| {
                    if idx + 1 == total && idx >= reference_trace_messages.len() {
                        extra_tail_source.map(ToOwned::to_owned)
                    } else {
                        None
                    }
                })
                .unwrap_or_else(|| "dispatched".to_string());
            PromptTraceMessage {
                role,
                source,
                content,
            }
        })
        .collect()
}

fn summarize_tool_choice_for_trace(choice: &Value) -> Option<String> {
    if let Some(s) = choice.as_str() {
        let t = s.trim();
        return (!t.is_empty()).then(|| t.to_string());
    }
    if let Some(obj) = choice.as_object() {
        if let Some(fn_name) = choice
            .pointer("/function/name")
            .or_else(|| obj.get("name"))
            .and_then(Value::as_str)
        {
            return Some(format!("function:{fn_name}"));
        }
        if let Some(kind) = obj.get("type").and_then(Value::as_str) {
            return Some(kind.to_string());
        }
    }
    None
}

pub(super) fn build_prompt_dispatched_meta(
    provider: &str,
    model: &str,
    stream: bool,
    preset_sampling: &crate::domain::stage::SamplingParams,
    request_extras: Option<&TheaterRequestExtras>,
    fallback_retried: bool,
) -> PromptDispatchedMeta {
    let tools_count = request_extras
        .and_then(|e| e.tools.as_ref())
        .map(Vec::len)
        .unwrap_or(0);
    let tool_choice = request_extras
        .and_then(|e| e.tool_choice.as_ref())
        .and_then(summarize_tool_choice_for_trace);
    let reasoning_effort = match request_extras {
        Some(extras) if extras.reasoning_effort.is_some() => extras.reasoning_effort.clone(),
        Some(extras) if extras.reasoning_effort_cleared => None,
        _ => preset_sampling
            .reasoning_effort
            .as_deref()
            .map(str::trim)
            .filter(|s| {
                !s.is_empty()
                    && !s.eq_ignore_ascii_case("auto")
                    && !s.eq_ignore_ascii_case("default")
            })
            .map(|s| s.to_ascii_lowercase()),
    };
    PromptDispatchedMeta {
        provider: provider.to_string(),
        model: model.to_string(),
        stream,
        tools_count,
        tool_choice,
        reasoning_effort,
        fallback_retried,
    }
}

fn merge_opt_sum_u64(a: Option<u64>, b: Option<u64>) -> Option<u64> {
    match (a, b) {
        (Some(x), Some(y)) => Some(x.saturating_add(y)),
        (Some(x), None) => Some(x),
        (None, Some(y)) => Some(y),
        (None, None) => None,
    }
}

pub(super) fn merge_turn_metrics(
    prev: Option<&TheaterTurnMetrics>,
    delta: TheaterTurnMetrics,
) -> TheaterTurnMetrics {
    let Some(p) = prev else {
        return delta;
    };
    let completion_tokens = p.completion_tokens.saturating_add(delta.completion_tokens);
    let total_tokens = delta.prompt_tokens.saturating_add(completion_tokens);
    let cached_tokens = merge_opt_sum_u64(p.cached_tokens, delta.cached_tokens);
    let cache_hit_ratio = match (p.cached_tokens, delta.cached_tokens) {
        (Some(a), Some(b)) => {
            let denom = p.prompt_tokens.saturating_add(delta.prompt_tokens);
            if denom > 0 {
                Some(((a.saturating_add(b)) as f32 / denom as f32).clamp(0.0, 1.0))
            } else {
                None
            }
        }
        (Some(_), None) => p.cache_hit_ratio,
        (None, Some(_)) => delta.cache_hit_ratio,
        (None, None) => None,
    };
    let estimated_cost_usd = match (p.estimated_cost_usd, delta.estimated_cost_usd) {
        (Some(a), Some(b)) => Some(((a + b) * 1_000_000.0).round() / 1_000_000.0),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    };
    TheaterTurnMetrics {
        prompt_tokens: delta.prompt_tokens,
        completion_tokens,
        total_tokens,
        cached_tokens,
        cache_hit_ratio,
        ttft_ms: delta.ttft_ms,
        first_prose_ms: delta.first_prose_ms.or(p.first_prose_ms),
        prompt_assemble_ms: merge_opt_sum_u64(p.prompt_assemble_ms, delta.prompt_assemble_ms),
        script_ms: merge_opt_sum_u64(p.script_ms, delta.script_ms),
        total_ms: p.total_ms.saturating_add(delta.total_ms),
        tps: delta.tps,
        estimated_cost_usd,
        usage_estimated: p.usage_estimated && delta.usage_estimated,
        provider: delta.provider,
        model: delta.model,
    }
}


/// Canonical Theater default primary model route:
/// Prefers dedicated `config.narrative_primary` (when a model is configured) so Theater's
/// storytelling default stays decoupled from companion desktop chat (`reason_primary`) and
/// Theater sidecar tasks (`memory_primary`), falling back cleanly to `reason_primary` when unset.
pub(super) fn resolve_theater_default_route<'a>(config: &'a RuntimeConfig) -> (&'a str, &'a str) {
    let narr_mod = config.narrative_primary.model.trim();
    if !narr_mod.is_empty() {
        let narr_prov = config.narrative_primary.provider.trim();
        let prov = if !narr_prov.is_empty() {
            narr_prov
        } else {
            config.reason_primary.provider.trim()
        };
        return (prov, narr_mod);
    }
    (
        config.reason_primary.provider.trim(),
        config.reason_primary.model.trim(),
    )
}

pub(super) fn resolve_inherited_thinking_mode<'a>(
    config: &'a RuntimeConfig,
    effective_provider: &str,
    effective_model: &str,
) -> Option<&'a str> {
    if !config.narrative_primary.model.trim().is_empty()
        && effective_provider == config.narrative_primary.provider.trim()
        && effective_model == config.narrative_primary.model.trim()
    {
        if let Some(mode) = config.narrative_primary.effective_thinking_mode() {
            return Some(mode);
        }
    }
    if effective_provider == config.reason_primary.provider
        && effective_model == config.reason_primary.model
    {
        config.reason_primary.effective_thinking_mode()
    } else {
        None
    }
}

pub(super) fn should_fallback_to_non_streaming(err: &AppError) -> bool {
    match err {
        AppError::Unsupported(_) => true,
        AppError::Api(msg) => {
            let lower = msg.to_ascii_lowercase();
            lower.contains("stream")
                && (lower.contains("unsupported")
                    || lower.contains("not supported")
                    || lower.contains("not allowed")
                    || lower.contains("disabled")
                    || lower.contains("501"))
        }
        _ => false,
    }
}

pub(super) fn should_retry_continue_without_prefill(err: &AppError) -> bool {
    match err {
        AppError::Unsupported(_) => true,
        AppError::Api(msg) => {
            let lower = msg.to_ascii_lowercase();
            if lower.contains("[timeout]")
                || lower.contains("[connect]")
                || lower.contains("http 401")
                || lower.contains("http 403")
                || lower.contains("http 429")
            {
                return false;
            }
            lower.contains("http 400")
                || lower.contains("http 422")
                || lower.contains("prefill")
                || lower.contains("last message")
                || lower.contains("must end with")
        }
        _ => false,
    }
}

#[derive(Debug, Clone, Default)]
pub(super) struct LiveSceneGroundings {
    pub location: Option<String>,
    pub story_time: Option<String>,
    pub present_actors: Vec<String>,
}

fn stat_data_scalar_string(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => {
            let t = s.trim();
            (!t.is_empty()).then(|| t.to_string())
        }
        Value::Array(arr) => arr.first().and_then(stat_data_scalar_string),
        _ => None,
    }
}

fn stat_data_presence_bool(v: &Value) -> Option<bool> {
    match v {
        Value::Bool(b) => Some(*b),
        Value::String(s) => {
            let t = s.trim().to_ascii_lowercase();
            if matches!(t.as_str(), "true" | "是" | "在场" | "1" | "yes") {
                Some(true)
            } else if matches!(t.as_str(), "false" | "否" | "不在" | "不在场" | "0" | "no") {
                Some(false)
            } else {
                None
            }
        }
        Value::Array(arr) => arr.first().and_then(stat_data_presence_bool),
        _ => None,
    }
}

/// Extract live scene location, story time, and present actors from active MVU `stat_data`,
/// supporting both plain scalar values and MVU `[value, desc]` tuples.
pub(super) fn extract_live_scene_groundings_from_stat_data(
    active_stat_data: Option<&Value>,
    player_name: &str,
) -> LiveSceneGroundings {
    let mut out = LiveSceneGroundings::default();
    let Some(stat) = active_stat_data else {
        return out;
    };
    out.story_time =
        crate::service::performance::prompt_assembler::extract_story_time_label_from_stat_data(
            stat,
        );

    let player_lc = player_name.trim().to_ascii_lowercase();
    let mut push_actor = |raw: &str| {
        let name = raw.trim();
        if name.is_empty() || name.chars().count() > 16 {
            return;
        }
        let lc = name.to_ascii_lowercase();
        if (!player_lc.is_empty() && lc == player_lc)
            || matches!(lc.as_str(), "玩家" | "用户" | "主角" | "player" | "user")
        {
            return;
        }
        if !out
            .present_actors
            .iter()
            .any(|a| a.eq_ignore_ascii_case(name))
        {
            out.present_actors.push(name.to_string());
        }
    };

    if let Some(auth_actors) =
        extract_authoritative_present_actors_from_stat_data(stat, Some(player_name))
    {
        for actor in auth_actors {
            push_actor(&actor);
        }
    }

    const LOCATION_KEYS: &[&str] = &[
        "当前地点",
        "地点",
        "当前位置",
        "位置",
        "当前场景",
        "场景",
        "location",
        "current_location",
        "currentLocation",
        "place",
    ];
    let extract_loc_from_map = |map: &serde_json::Map<String, Value>| -> Option<String> {
        LOCATION_KEYS.iter().find_map(|k| {
            map.get(*k)
                .and_then(stat_data_scalar_string)
                .map(|s| s.chars().take(48).collect::<String>())
        })
    };

    if let Value::Object(root) = stat {
        // 1. Prefer dedicated world/scene/environment/player containers for live location.
        for container_key in [
            "世界",
            "world",
            "World",
            "场景",
            "scene",
            "Scene",
            "环境",
            "当前场景",
            "状态",
            "status",
            "系统",
            "system",
            "玩家",
            "主角",
            "player",
            "user",
        ] {
            if out.location.is_some() {
                break;
            }
            if let Some(Value::Object(map)) = root.get(container_key) {
                if let Some(loc) = extract_loc_from_map(map) {
                    out.location = Some(loc);
                }
            }
        }
        if out.location.is_none() {
            for (top_k, top_v) in root {
                if let Value::Object(map) = top_v {
                    if top_k.contains("世界")
                        || top_k.contains("场景")
                        || top_k.contains("环境")
                        || top_k.eq_ignore_ascii_case("world")
                    {
                        if let Some(loc) = extract_loc_from_map(map) {
                            out.location = Some(loc);
                            break;
                        }
                    }
                }
            }
        }
        if out.location.is_none() {
            out.location = extract_loc_from_map(root);
        }

        // 2. Scan MVU character collections (`女神`, `角色`, `人物`, `npcs`, `characters`, etc.)
        //    for `在场`/`present`/`in_scene` (including MVU `[bool, desc]` tuples).
        for (_top_k, top_v) in root {
            if let Value::Object(map) = top_v {
                for (name, sub) in map {
                    if name.starts_with('$') || name.starts_with('_') {
                        continue;
                    }
                    if let Value::Object(char_obj) = sub {
                        let is_present = char_obj
                            .get("在场")
                            .or_else(|| char_obj.get("present"))
                            .or_else(|| char_obj.get("in_scene"))
                            .and_then(stat_data_presence_bool)
                            .unwrap_or(false);
                        if is_present {
                            push_actor(name);
                        }
                    }
                }
            }
        }
    }

    out.present_actors.truncate(6);
    out
}

fn collect_present_npcs_and_location_for_rag(
    active_stat_data: Option<&Value>,
    active_memory_tables: &[TheaterMemoryTable],
    player_name: &str,
) -> (Vec<String>, Option<String>) {
    let groundings = extract_live_scene_groundings_from_stat_data(active_stat_data, player_name);
    let mut actors = groundings.present_actors;
    let mut location = groundings.location;
    let player_lc = player_name.trim().to_ascii_lowercase();

    let mut push_actor = |raw: &str| {
        let name = raw.trim();
        if name.is_empty() || name.chars().count() > 16 {
            return;
        }
        let lc = name.to_ascii_lowercase();
        if (!player_lc.is_empty() && lc == player_lc)
            || matches!(lc.as_str(), "玩家" | "用户" | "主角" | "player" | "user")
        {
            return;
        }
        if !actors.iter().any(|a| a.eq_ignore_ascii_case(name)) {
            actors.push(name.to_string());
        }
    };

    if let Some(scene_tbl) = active_memory_tables.iter().find(|t| t.id == "tbl_scene") {
        if let Some(row) = scene_tbl.rows.first() {
            if location.is_none() {
                if let Some(loc) = row.get(1).map(|s| s.trim()).filter(|s| !s.is_empty()) {
                    location = Some(loc.chars().take(32).collect());
                }
            }
            if let Some(present_col) = row.get(3).map(|s| s.trim()).filter(|s| !s.is_empty()) {
                if let Some(char_tbl) =
                    active_memory_tables.iter().find(|t| t.id == "tbl_characters")
                {
                    for crow in &char_tbl.rows {
                        if let Some(cname) = crow.first().map(|s| s.trim()).filter(|s| !s.is_empty())
                        {
                            if present_col.contains(cname) {
                                push_actor(cname);
                            }
                        }
                    }
                }
            }
        }
    }

    actors.truncate(4);
    (actors, location)
}

/// Build a bounded (`<= 320` chars) History RAG query that ALWAYS combines compact user input
/// (up to `160` chars), live present NPCs, live scene location, and compact previous-turn tail
/// cues so archived/evicted turns are recalled reliably regardless of user input length.
pub(crate) fn build_history_rag_query(
    user_text: &str,
    history_pairs: &[HistoryTurnPair],
    active_stat_data: Option<&Value>,
    active_memory_tables: &[TheaterMemoryTable],
    player_name: &str,
) -> String {
    const MAX_TOTAL_CHARS: usize = 320;
    const MAX_USER_CHARS: usize = 160;

    let compact_ws = |s: &str| -> String {
        s.split_whitespace().collect::<Vec<_>>().join(" ")
    };

    let user_compact = compact_ws(user_text.trim());
    let user_part: String = user_compact.chars().take(MAX_USER_CHARS).collect();
    let (present_npcs, location) =
        collect_present_npcs_and_location_for_rag(active_stat_data, active_memory_tables, player_name);

    let mut parts: Vec<String> = Vec::new();
    let mut used_chars = 0usize;
    let push_part = |parts: &mut Vec<String>, used_chars: &mut usize, part: String| {
        if part.is_empty() {
            return;
        }
        let sep = if parts.is_empty() { 0 } else { 1 };
        let avail = MAX_TOTAL_CHARS.saturating_sub(*used_chars + sep);
        if avail == 0 {
            return;
        }
        let clipped: String = part.chars().take(avail).collect();
        let len = clipped.chars().count();
        if len > 0 {
            *used_chars += sep + len;
            parts.push(clipped);
        }
    };

    if !user_part.is_empty() {
        push_part(&mut parts, &mut used_chars, user_part.clone());
    }
    let extra_npcs: Vec<String> = present_npcs
        .into_iter()
        .filter(|npc| !user_part.contains(npc.as_str()))
        .collect();
    if !extra_npcs.is_empty() {
        push_part(&mut parts, &mut used_chars, extra_npcs.join(" "));
    }
    if let Some(loc) = location {
        if !user_part.contains(&loc) {
            push_part(&mut parts, &mut used_chars, loc);
        }
    }
    let sep = if parts.is_empty() { 0 } else { 1 };
    let tail_budget = MAX_TOTAL_CHARS.saturating_sub(used_chars + sep);
    if tail_budget >= 16 {
        if let Some(prev_a) = history_pairs.last().map(|p| p.assistant_text.trim()) {
            if !prev_a.is_empty() {
                let cleaned = compact_ws(&strip_status_blocks_for_prompt(prev_a));
                let cleaned_chars = cleaned.chars().count();
                let tail: String = if cleaned_chars > tail_budget {
                    cleaned.chars().skip(cleaned_chars - tail_budget).collect()
                } else {
                    cleaned
                };
                if !tail.trim().is_empty() {
                    push_part(&mut parts, &mut used_chars, tail.trim().to_string());
                }
            }
        }
    }
    parts.join("\n")
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

use super::*;
    use crate::domain::stage::{LorebookHitTrace, LorebookPosition, LorebookSelectiveLogic};

    fn dummy_lorebook_entry(id: &str, name: &str, content: &str) -> LorebookEntry {
        LorebookEntry {
            id: id.into(),
            name: name.into(),
            keys: Vec::new(),
            secondary_keys: Vec::new(),
            content: content.into(),
            priority: 10,
            order: 0,
            position: LorebookPosition::AtDepth,
            depth: 0,
            role: PromptRole::System,
            enabled: true,
            constant: true,
            selective: false,
            use_regex: false,
            recursive: false,
            prevent_recursion: false,
            case_sensitive: false,
            match_whole_words: false,
            scan_depth: None,
            selective_logic: LorebookSelectiveLogic::AndAny,
            exclude_recursion: false,
            sticky: None,
            cooldown: None,
            delay: None,
            use_probability: false,
            probability: 100,
            group: String::new(),
            group_weight: 100,
            outlet_name: None,
            delay_until_recursion: None,
            extensions: None,
        }
    }

    fn dummy_d0_hit(id: &str, name: &str) -> LorebookHitTrace {
        LorebookHitTrace {
            worldbook_name: "TestBook".into(),
            entry_id: id.into(),
            entry_name: name.into(),
            position: LorebookPosition::AtDepth,
            depth: 0,
            reason: "常驻".into(),
            score: 1.0,
            chars: 20,
        }
    }

    #[test]
    fn stale_empty_d0_catgod_ledger_ignores_dynamic_d0_entries_and_flags_static_d0() {
        let mut empty_ledger_meta = serde_json::Map::new();
        empty_ledger_meta.insert(
            "catgod_oracle".into(),
            json!({ "ledger": { "schema": 4, "baseD0Chunks": [] } }),
        );
        let mut populated_ledger_meta = serde_json::Map::new();
        populated_ledger_meta.insert(
            "catgod_oracle".into(),
            json!({ "ledger": { "schema": 4, "baseD0Chunks": ["chunk1"] } }),
        );

        let dynamic_entries = vec![
            dummy_lorebook_entry("e_ejs", "变量面板", "<% const x = getvar('a'); %><%= x %>"),
            dummy_lorebook_entry("e_mvu", "MVU规则", "请在末尾输出 <UpdateVariable>...</UpdateVariable>"),
            dummy_lorebook_entry("e_acu", "TavernDB-ACU-Main", "数据库实时内容"),
            dummy_lorebook_entry("e_bai", "BaiBai补丁", "动态补丁"),
        ];
        let dynamic_hits = vec![
            dummy_d0_hit("e_ejs", "变量面板"),
            dummy_d0_hit("e_mvu", "MVU规则"),
            dummy_d0_hit("e_acu", "TavernDB-ACU-Main"),
            dummy_d0_hit("e_bai", "BaiBai补丁"),
        ];

        assert!(
            !has_stale_empty_d0_catgod_ledger_for_hits(
                &empty_ledger_meta,
                &dynamic_hits,
                &dynamic_entries
            ),
            "sessions whose only @D0 entries are dynamic must NOT trigger stale empty ledger wipe"
        );

        let mut mixed_entries = dynamic_entries.clone();
        mixed_entries.push(dummy_lorebook_entry(
            "e_static",
            "世界观总纲",
            "魔法学院共有七座高塔，夜晚禁止随意登顶。",
        ));
        let mut mixed_hits = dynamic_hits.clone();
        mixed_hits.push(dummy_d0_hit("e_static", "世界观总纲"));

        assert!(
            has_stale_empty_d0_catgod_ledger_for_hits(
                &empty_ledger_meta,
                &mixed_hits,
                &mixed_entries
            ),
            "empty baseD0Chunks WITH a static @D0 entry must be flagged as stale"
        );
        assert!(
            !has_stale_empty_d0_catgod_ledger_for_hits(
                &populated_ledger_meta,
                &mixed_hits,
                &mixed_entries
            ),
            "non-empty baseD0Chunks must not be flagged as stale"
        );
    }

    fn minimal_test_card_and_session() -> (CharacterCard, TheaterSession) {
        let tmp = std::env::temp_dir().join(format!(
            "elaina_helpers_test_{}_{}",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let mgr = TheaterManager::new(&tmp);
        let mut session = mgr
            .create_session(BUILTIN_ELAINA_CARD_ID, None, None)
            .expect("create minimal test session");
        let mut card = mgr
            .lock_catalog()
            .cards
            .get_cloned(BUILTIN_ELAINA_CARD_ID)
            .expect("builtin elaina card present in catalog");
        let _ = std::fs::remove_dir_all(&tmp);
        card.id = "card_test_lore".into();
        card.name = "测试角色".into();
        card.description = "测试角色简介".into();
        card.lorebook.clear();
        card.linked_worldbooks.clear();
        card.regex_scripts.clear();
        session.card_id = card.id.clone();
        session.memory_scope = MemoryScope::Isolated;
        session.memory_table_enabled = false;
        session.persona_analyzer_enabled = false;
        session.compaction.history_rag_enabled = false;
        session.turns.clear();
        session.story_nodes.clear();
        session.active_leaf_id = None;
        (card, session)
    }

    fn mk_worldbook(id: &str, name: &str, scan_depth: usize, entries: Vec<LorebookEntry>) -> Worldbook {
        Worldbook {
            id: id.into(),
            name: name.into(),
            description: String::new(),
            scope_tag: String::new(),
            tags: Vec::new(),
            enabled_globally: false,
            use_semantic: false,
            scan_depth,
            max_entries: 32,
            max_chars: 24_000,
            entries,
            updated_at: String::new(),
        }
    }

    fn mk_user_turn(id: &str, text: &str) -> TheaterTurn {
        TheaterTurn {
            id: id.into(),
            role: "user".into(),
            user_input: Some(text.into()),
            user_attachments: Vec::new(),
            beats: Vec::new(),
            suggested_actions: Vec::new(),
            background_path: None,
            cg_path: None,
            cg_prompt: None,
            inline_illustrations: Vec::new(),
            thinking_text: None,
            metrics: None,
            stat_data: None,
            raw_output: None,
            extra: serde_json::Map::new(),
            created_at: Utc::now().to_rfc3339(),
        }
    }

    fn mk_stage_turn(id: &str, speaker: &str, text: &str) -> TheaterTurn {
        TheaterTurn {
            id: id.into(),
            role: "stage".into(),
            user_input: None,
            user_attachments: Vec::new(),
            beats: vec![StageBeat {
                schema_id: STAGE_BEAT_SCHEMA_ID.into(),
                sequence: 1,
                surface: StageSurface::Theater,
                speaker_id: speaker.into(),
                display_text: text.into(),
                speech_text: String::new(),
                speech_language: "zh".into(),
                emotion: "calm".into(),
                motion: "none".into(),
                posture: None,
                pause_after_ms: 0,
                presence_level: PresenceLevel::L3Dialogue,
                camera: None,
                scene_directive: None,
                final_beat: true,
            }],
            suggested_actions: Vec::new(),
            background_path: None,
            cg_path: None,
            cg_prompt: None,
            inline_illustrations: Vec::new(),
            thinking_text: None,
            metrics: None,
            stat_data: None,
            raw_output: None,
            extra: serde_json::Map::new(),
            created_at: Utc::now().to_rfc3339(),
        }
    }

    fn mk_kw_entry(
        id: &str,
        name: &str,
        key: &str,
        content: &str,
        scan_depth: Option<usize>,
        sticky: Option<usize>,
        cooldown: Option<usize>,
    ) -> LorebookEntry {
        LorebookEntry {
            id: id.into(),
            name: name.into(),
            keys: vec![key.into()],
            secondary_keys: Vec::new(),
            content: content.into(),
            priority: 10,
            order: 100,
            position: LorebookPosition::AfterChar,
            depth: 4,
            role: PromptRole::System,
            enabled: true,
            constant: false,
            selective: false,
            use_regex: false,
            recursive: false,
            prevent_recursion: false,
            case_sensitive: false,
            match_whole_words: false,
            scan_depth,
            selective_logic: LorebookSelectiveLogic::AndAny,
            exclude_recursion: false,
            sticky,
            cooldown,
            delay: None,
            use_probability: false,
            probability: 100,
            group: String::new(),
            group_weight: 100,
            outlet_name: None,
            delay_until_recursion: None,
            extensions: None,
        }
    }

    #[tokio::test]
    async fn lorebook_scan_window_expands_beyond_24_and_matches_35_turns_back() {
        let (mut card, session) = minimal_test_card_and_session();
        let mut preset = default_direct_narrative_preset();
        preset.lorebook_scan_depth = 4;

        let deep_entry = mk_kw_entry(
            "deep_50",
            "远古星盘",
            "翡翠星盘",
            "DEEP_SCAN_50_LORE_SENTINEL",
            Some(50),
            None,
            None,
        );
        let shallow_entry = mk_kw_entry(
            "shallow_10",
            "浅层扫描",
            "翡翠星盘",
            "SHALLOW_SCAN_10_SHOULD_MISS",
            Some(10),
            None,
            None,
        );
        let mut disabled_huge = mk_kw_entry(
            "disabled_huge",
            "禁用超大扫描",
            "无关词",
            "DISABLED_ENTRY",
            Some(999),
            None,
            None,
        );
        disabled_huge.enabled = false;
        card.lorebook = vec![deep_entry, shallow_entry, disabled_huge];

        assert_eq!(
            compute_effective_lorebook_scan_window(&preset, &card, &[]),
            50,
            "effective scan window must expand to enabled entry scan_depth=50 and ignore disabled 999"
        );

        let mut huge_wb = mk_worldbook(
            "wb_cap",
            "CapWB",
            500,
            vec![mk_kw_entry("e1", "e1", "k", "v", None, None, None)],
        );
        assert_eq!(
            compute_effective_lorebook_scan_window(&preset, &card, &[huge_wb.clone()]),
            MAX_LOREBOOK_SCAN_WINDOW
        );
        huge_wb.entries.clear();
        assert_eq!(
            compute_effective_lorebook_scan_window(&preset, &card, &[huge_wb]),
            50
        );

        // Build 40 visible history turns: place keyword at index 5 (35 turns back from end).
        let mut context_turns = Vec::with_capacity(40);
        for idx in 0..40usize {
            if idx == 5 {
                context_turns.push(mk_user_turn(
                    &format!("u_{idx}"),
                    "我们在遗迹深处拾起了翡翠星盘。",
                ));
            } else if idx % 2 == 0 {
                context_turns.push(mk_user_turn(&format!("u_{idx}"), &format!("日常对话 #{idx}")));
            } else {
                context_turns.push(mk_stage_turn(
                    &format!("s_{idx}"),
                    &card.name,
                    &format!("角色回应 #{idx}"),
                ));
            }
        }

        let persona = default_user_persona();
        let config = RuntimeConfig::default();
        let embedder = LocalE5Embedder::new();
        let repo: Arc<dyn MemoryRepo> = Arc::new(
            crate::infra::database::sqlite_memory::SqliteMemoryRepository::open_in_memory().unwrap(),
        );
        let mut local_vars = BTreeMap::new();
        let mut global_vars = BTreeMap::new();
        let mut lorebook_state = LorebookTemporalState::default();

        let assembled = build_turn_assembly(
            &session,
            &card,
            &preset,
            &persona,
            &[],
            &[],
            &context_turns,
            &[],
            "继续往前走吧",
            None,
            "normal",
            false,
            &[],
            &config,
            embedder,
            &LorebookEmbeddingCache::new(),
            &HistoryEmbeddingCache::new(),
            &repo,
            &mut local_vars,
            &mut global_vars,
            &mut lorebook_state,
        )
        .await;

        let full_prompt: String = assembled
            .messages
            .iter()
            .filter_map(|m| m.get("content").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            full_prompt.contains("DEEP_SCAN_50_LORE_SENTINEL"),
            "entry with scan_depth=50 must match keyword 35 turns back (beyond old 24 cap)"
        );
        assert!(
            !full_prompt.contains("SHALLOW_SCAN_10_SHOULD_MISS"),
            "entry with scan_depth=10 must still respect its own narrower depth"
        );
    }

    #[tokio::test]
    async fn multi_worldbook_identical_entry_ids_do_not_bleed_temporal_state_when_toggled() {
        let (mut card, session) = minimal_test_card_and_session();
        let preset = default_direct_narrative_preset();
        let persona = default_user_persona();
        let config = RuntimeConfig::default();
        let embedder = LocalE5Embedder::new();
        let repo: Arc<dyn MemoryRepo> = Arc::new(
            crate::infra::database::sqlite_memory::SqliteMemoryRepository::open_in_memory().unwrap(),
        );

        // Card has its own unique entry to verify legacy bare-key migration alongside multi-book isolation.
        card.lorebook.push(mk_kw_entry(
            "legacy_card_entry",
            "旧档卡内条目",
            "永远不会触发的词",
            "LEGACY_CARD_STICKY_SENTINEL",
            None,
            Some(2),
            Some(2),
        ));

        let wb_a = mk_worldbook(
            "wb_a",
            "世界书A",
            4,
            vec![mk_kw_entry(
                "wb_entry_0",
                "A的0号条目",
                "赤月秘钥",
                "BOOK_A_ENTRY_0_SENTINEL",
                None,
                Some(2),
                Some(3),
            )],
        );
        let wb_b = mk_worldbook(
            "wb_b",
            "世界书B",
            4,
            vec![mk_kw_entry(
                "wb_entry_0",
                "B的0号条目",
                "苍星秘钥",
                "BOOK_B_ENTRY_0_SENTINEL",
                None,
                Some(2),
                Some(3),
            )],
        );

        let mut local_vars = BTreeMap::new();
        let mut global_vars = BTreeMap::new();
        let mut lorebook_state = LorebookTemporalState::default();
        // Seed a legacy bare key belonging uniquely to the embedded card (sticky through turn 2).
        lorebook_state.entries.insert(
            "legacy_card_entry".into(),
            crate::domain::stage::LorebookEntryTemporal {
                sticky_until_turn: 2,
                cooldown_until_turn: 4,
            },
        );

        // Turn 1 (`current_branch_turn = 1`): Both Book A and Book B active. Trigger Book A's `wb_entry_0`.
        let t1 = build_turn_assembly(
            &session,
            &card,
            &preset,
            &persona,
            &[wb_a.clone(), wb_b.clone()],
            &[],
            &[],
            &[],
            "启动赤月秘钥",
            None,
            "normal",
            false,
            &[],
            &config,
            embedder.clone(),
            &LorebookEmbeddingCache::new(),
            &HistoryEmbeddingCache::new(),
            &repo,
            &mut local_vars,
            &mut global_vars,
            &mut lorebook_state,
        )
        .await;
        assert!(t1.trace.lorebook_hits.iter().any(|h| h.entry_name == "A的0号条目"));
        assert!(!t1.trace.lorebook_hits.iter().any(|h| h.entry_name == "B的0号条目"));
        assert!(
            t1.trace
                .lorebook_hits
                .iter()
                .any(|h| h.entry_name == "旧档卡内条目"),
            "legacy bare key uniquely owned by card must migrate to card::legacy_card_entry and stay sticky"
        );
        assert!(
            lorebook_state.entries.contains_key("card::legacy_card_entry")
                && !lorebook_state.entries.contains_key("legacy_card_entry")
        );
        let a_temporal = lorebook_state
            .entries
            .get("wb_a::wb_entry_0")
            .expect("Book A temporal state must be keyed under wb_a::wb_entry_0");
        assert_eq!(a_temporal.sticky_until_turn, 3);
        assert_eq!(a_temporal.cooldown_until_turn, 6);
        assert!(!lorebook_state.entries.contains_key("wb_entry_0"));
        assert!(!lorebook_state.entries.contains_key("wb_b::wb_entry_0"));

        // Turn 2 (`current_branch_turn = 2`, inside Book A's sticky window):
        // Disable Book A so only Book B is active. Book B's `wb_entry_0` MUST NOT inherit
        // Book A's sticky state!
        let t2_turns = vec![mk_stage_turn("s1", &card.name, "第一轮回应")];
        let t2 = build_turn_assembly(
            &session,
            &card,
            &preset,
            &persona,
            &[wb_b.clone()],
            &[],
            &t2_turns,
            &[],
            "无关的日常发言",
            None,
            "normal",
            false,
            &[],
            &config,
            embedder.clone(),
            &LorebookEmbeddingCache::new(),
            &HistoryEmbeddingCache::new(),
            &repo,
            &mut local_vars,
            &mut global_vars,
            &mut lorebook_state,
        )
        .await;
        assert!(
            !t2.trace.lorebook_hits.iter().any(|h| h.entry_name == "B的0号条目"),
            "disabling Book A must NOT leak sticky state onto Book B's wb_entry_0"
        );

        // Turn 4 (`current_branch_turn = 4`, inside Book A's cooldown window [4..=6]):
        // With Book A still disabled, triggering Book B's keyword MUST succeed (Book A's
        // cooldown must NOT bleed onto Book B's wb_entry_0).
        let t4_turns = vec![
            mk_stage_turn("s1", &card.name, "第一轮回应"),
            mk_stage_turn("s2", &card.name, "第二轮回应"),
            mk_stage_turn("s3", &card.name, "第三轮回应"),
        ];
        let t4 = build_turn_assembly(
            &session,
            &card,
            &preset,
            &persona,
            &[wb_b],
            &[],
            &t4_turns,
            &[],
            "请启用苍星秘钥",
            None,
            "normal",
            false,
            &[],
            &config,
            embedder,
            &LorebookEmbeddingCache::new(),
            &HistoryEmbeddingCache::new(),
            &repo,
            &mut local_vars,
            &mut global_vars,
            &mut lorebook_state,
        )
        .await;
        assert!(
            t4.trace.lorebook_hits.iter().any(|h| h.entry_name == "B的0号条目"),
            "Book A's cooldown must NOT block Book B's wb_entry_0 when Book A is disabled"
        );
        assert!(
            lorebook_state.entries.contains_key("wb_b::wb_entry_0"),
            "Book B activation must record temporal state under wb_b::wb_entry_0"
        );
    }

    #[test]
    fn build_turn_text_windows_drops_synthetic_prefixes_and_strips_html_and_status() {
        let user_turn = TheaterTurn {
            id: "u1".into(),
            role: "user".into(),
            user_input: Some("我推开了酒馆的木门。".into()),
            user_attachments: Vec::new(),
            beats: Vec::new(),
            suggested_actions: Vec::new(),
            background_path: None,
            cg_path: None,
            cg_prompt: None,
            inline_illustrations: Vec::new(),
            thinking_text: None,
            metrics: None,
            stat_data: None,
            raw_output: None,
            extra: serde_json::Map::new(),
            created_at: String::new(),
        };
        let ai_turn = TheaterTurn {
            id: "s1".into(),
            role: "stage".into(),
            user_input: None,
            user_attachments: Vec::new(),
            beats: vec![StageBeat {
                schema_id: STAGE_BEAT_SCHEMA_ID.into(),
                sequence: 1,
                surface: StageSurface::Theater,
                speaker_id: "Elaina".into(),
                display_text: concat!(
                    "<style>.crimson_sigil{color:red}</style>",
                    "<script>window.secret_token = 1;</script>",
                    "<div class=\"panel\">她微微颔首，递来一杯红茶。</div>\n",
                    "[STATUS]\n隐藏秘钥: 苍蓝徽章\nHP: 100\n[/STATUS]"
                )
                .into(),
                speech_text: String::new(),
                speech_language: "zh".into(),
                emotion: "calm".into(),
                motion: "none".into(),
                posture: None,
                pause_after_ms: 0,
                presence_level: PresenceLevel::L3Dialogue,
                camera: None,
                scene_directive: None,
                final_beat: true,
            }],
            suggested_actions: Vec::new(),
            background_path: None,
            cg_path: None,
            cg_prompt: None,
            inline_illustrations: Vec::new(),
            thinking_text: None,
            metrics: None,
            stat_data: None,
            raw_output: None,
            extra: serde_json::Map::new(),
            created_at: String::new(),
        };

        let windows = build_turn_text_windows(&[user_turn, ai_turn], 8);
        assert_eq!(windows.len(), 2);
        assert_eq!(windows[0], "我推开了酒馆的木门。");
        assert!(!windows[0].contains("玩家:"));
        assert_eq!(windows[1], "她微微颔首，递来一杯红茶。");
        assert!(!windows[1].contains("Elaina:"));
        assert!(!windows[1].contains("crimson_sigil"));
        assert!(!windows[1].contains("secret_token"));
        assert!(!windows[1].contains("苍蓝徽章"));
        assert!(!windows[1].contains("<div"));
    }

    #[test]
    fn build_history_rag_query_enriches_short_input_with_present_mvu_npc_and_location() {
        let stat_data = json!({
            "世界": { "地点": "玉林中学二楼班主任办公室" },
            "女神": {
                "顾清影": { "在场": true, "羞耻度": 0 },
                "柳若曦": { "在场": false, "羞耻度": 100 }
            }
        });
        let q = build_history_rag_query("去办公室赴会", &[], Some(&stat_data), &[], "龙傲天");
        assert!(q.contains("去办公室赴会"));
        assert!(q.contains("顾清影"), "present NPC must be appended to short RAG query");
        assert!(q.contains("班主任办公室"));
        assert!(!q.contains("柳若曦"), "offscreen NPC must not pollute present RAG query");
    }

    #[test]
    fn build_history_rag_query_enriches_long_user_input_and_caps_at_320_chars() {
        let stat_data = json!({
            "世界": {
                "当前地点": ["二楼201室", "昨晚过夜的房间"],
                "时间": ["1602-08-02 07:15", "清晨"]
            },
            "角色": {
                "洛蕾莱": { "在场": [true, "醒在床边"] },
                "希尔维娅": { "在场": true },
                "菲奥娜": { "在场": false }
            }
        });
        let long_user_input = "我揉了揉发酸的肩膀，披上外套走到窗边，回头看了一眼还裹着被子的大家，轻声问道：昨晚我们不是一直在屋里休息吗，怎么信上说起花房的事了？";
        assert!(long_user_input.chars().count() >= 50);
        let history_pairs = vec![HistoryTurnPair {
            node_id: Some("turn_34".into()),
            user_text: Some("早上好".into()),
            assistant_text: "清晨阳光照进窗台，桌角放着一封尚未拆封的火漆信件与昨夜留下的丝带。".into(),
            attachments: Vec::new(),
        }];

        let q = build_history_rag_query(
            long_user_input,
            &history_pairs,
            Some(&stat_data),
            &[],
            "薇尔莉特",
        );
        assert!(
            q.chars().count() <= 320,
            "RAG query must stay bounded <= 320 chars, got {}",
            q.chars().count()
        );
        assert!(q.contains("我揉了揉发酸的肩膀"));
        assert!(q.contains("洛蕾莱"), "long user input must still include present NPCs");
        assert!(q.contains("希尔维娅"));
        assert!(!q.contains("菲奥娜"), "offscreen NPC must remain excluded");
        assert!(q.contains("二楼201室"), "long user input must still include live statData location");
        assert!(q.contains("火漆信件"), "long user input must still include previous-turn tail cues");
    }

    #[tokio::test]
    async fn resolve_evicted_history_rag_falls_back_to_latest_evicted_tail_when_query_misses() {
        let mut active_candidates = HashMap::new();
        active_candidates.insert(
            "turn_32".to_string(),
            HistoryRagCandidate {
                node_id: "turn_32".into(),
                chapter_index: 32,
                time_label: Some("1602-08-01 21:40".into()),
                user_text: "回到二楼走廊".into(),
                assistant_text: "大家决定回201室休息。".into(),
            },
        );
        let t33_prefix = "前置铺垫描写。".repeat(80);
        active_candidates.insert(
            "turn_33".to_string(),
            HistoryRagCandidate {
                node_id: "turn_33".into(),
                chapter_index: 33,
                time_label: Some("1602-08-01 23:50".into()),
                user_text: "关上房门".into(),
                assistant_text: format!("{t33_prefix}直到天明，四人都留在201室的床榻上，菲奥娜整夜未曾来过。"),
            },
        );

        let rt = tokio::runtime::Handle::current();
        let excerpts = tokio::task::spawn_blocking(move || {
            resolve_evicted_history_rag_excerpts(
                &["turn_32".to_string(), "turn_33".to_string()],
                &active_candidates,
                "完全不相关的查询词组量子力学",
                &rt,
                LocalE5Embedder::new(),
                HistoryEmbeddingCache::new(),
            )
        })
        .await
        .expect("blocking task");

        assert!(
            excerpts.iter().any(|e| {
                e.node_id == "turn_33"
                    && e.excerpt.contains("四人都留在201室的床榻上")
                    && e.excerpt.chars().count() <= 425
            }),
            "most recently evicted turn T33 must never vanish even when lexical/semantic recall misses: {:?}",
            excerpts
        );
    }

    #[test]
    fn w2c_p0_commitment_epistemic_scoping_is_fail_closed_and_protects_partial_knowledge() {
        use crate::domain::stage::universal_state::{
            TheaterAwarenessLevel, TheaterCommitmentStatus, TheaterEpistemicView,
            TheaterUniversalCommitment,
        };
        use crate::domain::stage::WorldAudienceScope;

        let scope_known = TheaterSceneVisibilityScope {
            restricted: false,
            present_actor_keys: vec!["elena".into()],
            present_actor_names: vec!["Elena".into()],
            presence_known: true,
        };
        let scope_unknown = TheaterSceneVisibilityScope {
            restricted: false,
            present_actor_keys: Vec::new(),
            present_actor_names: Vec::new(),
            presence_known: false,
        };
        let audience = vec!["旅人".into(), "player".into(), "elena".into()];

        // 1. Empty epistemic -> fail-closed Restricted with empty disclosed_to.
        let empty_comm = TheaterUniversalCommitment {
            id: "c_empty".into(),
            title: "未标注知情范围的约定".into(),
            detail: "密约内容".into(),
            status: TheaterCommitmentStatus::Active,
            ..Default::default()
        };
        let (aud, disc) = commitment_world_audience(
            &empty_comm,
            &audience,
            &scope_known,
            Some("旅人"),
            "未标注知情范围的约定",
            false,
        );
        assert_eq!(aud, WorldAudienceScope::Restricted);
        assert!(disc.is_empty());

        // 2. PartiallyInformed present actor -> NEVER Public, NEVER leaks full detail.
        let partial_comm = TheaterUniversalCommitment {
            id: "c_partial".into(),
            title: "怀表归还约定".into(),
            detail: "怀表藏在书桌暗格中".into(),
            status: TheaterCommitmentStatus::Active,
            epistemic: vec![
                TheaterEpistemicView {
                    actor: "player".into(),
                    level: TheaterAwarenessLevel::Known,
                    ..Default::default()
                },
                TheaterEpistemicView {
                    actor: "Elena".into(),
                    level: TheaterAwarenessLevel::PartiallyInformed,
                    known_detail: "听说约定了归还期限".into(),
                    blind_spot: "书桌暗格".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let (aud, disc) = commitment_world_audience(
            &partial_comm,
            &audience,
            &scope_known,
            Some("旅人"),
            "怀表归还约定（怀表藏在书桌暗格中）",
            false,
        );
        assert_eq!(aud, WorldAudienceScope::Restricted);
        assert!(disc.is_empty());

        // 3. Unaware / Misled present actor -> fail-closed.
        let misled_comm = TheaterUniversalCommitment {
            id: "c_misled".into(),
            title: "仓库交接".into(),
            detail: "今晚在码头交接".into(),
            epistemic: vec![
                TheaterEpistemicView {
                    actor: "player".into(),
                    level: TheaterAwarenessLevel::Known,
                    ..Default::default()
                },
                TheaterEpistemicView {
                    actor: "Elena".into(),
                    level: TheaterAwarenessLevel::Misled,
                    known_detail: "以为交接取消了".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let (aud, disc) = commitment_world_audience(
            &misled_comm,
            &audience,
            &scope_known,
            Some("旅人"),
            "仓库交接（今晚在码头交接）",
            false,
        );
        assert_eq!(aud, WorldAudienceScope::Restricted);
        assert!(disc.is_empty());

        // 4. Non-public Known commitment with presence_known == false -> NEVER Public or disclosed!
        let player_only_comm = TheaterUniversalCommitment {
            id: "c_player_only".into(),
            title: "秋酿供货合约".into(),
            detail: "9月15日交付首批橡木桶".into(),
            epistemic: vec![TheaterEpistemicView {
                actor: "player".into(),
                level: TheaterAwarenessLevel::Known,
                ..Default::default()
            }],
            ..Default::default()
        };
        let (aud, disc) = commitment_world_audience(
            &player_only_comm,
            &["旅人".into(), "player".into()],
            &scope_unknown,
            Some("旅人"),
            "秋酿供货合约（9月15日交付首批橡木桶）",
            false,
        );
        assert_eq!(aud, WorldAudienceScope::Restricted);
        assert!(disc.is_empty());

        // 5. Explicit public audience with Known -> Public even when presence_known == false.
        let public_comm = TheaterUniversalCommitment {
            id: "c_public".into(),
            title: "秋酿供货合约".into(),
            detail: "9月15日公开交付首批橡木桶".into(),
            epistemic: vec![TheaterEpistemicView {
                actor: "public".into(),
                level: TheaterAwarenessLevel::Known,
                ..Default::default()
            }],
            ..Default::default()
        };
        let (aud, _) = commitment_world_audience(
            &public_comm,
            &audience,
            &scope_unknown,
            Some("旅人"),
            "秋酿供货合约（9月15日公开交付首批橡木桶）",
            false,
        );
        assert_eq!(aud, WorldAudienceScope::Public);

        // 6. All present audience actors Known with presence_known == true -> Public.
        let shared_comm = TheaterUniversalCommitment {
            id: "c_shared".into(),
            title: "秋酿供货合约".into(),
            detail: "9月15日交付首批橡木桶".into(),
            epistemic: vec![
                TheaterEpistemicView {
                    actor: "player".into(),
                    level: TheaterAwarenessLevel::Known,
                    ..Default::default()
                },
                TheaterEpistemicView {
                    actor: "Elena".into(),
                    level: TheaterAwarenessLevel::Known,
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let (aud, _) = commitment_world_audience(
            &shared_comm,
            &audience,
            &scope_known,
            Some("旅人"),
            "秋酿供货合约（9月15日交付首批橡木桶）",
            false,
        );
        assert_eq!(aud, WorldAudienceScope::Public);
    }

    #[test]
    fn w2c_p0_recent_events_require_public_or_witness_provenance() {
        use crate::domain::stage::universal_state::TheaterUniversalEventRecord;
        use crate::domain::stage::WorldAudienceScope;

        let scope_known = TheaterSceneVisibilityScope {
            restricted: false,
            present_actor_keys: vec!["elena".into()],
            present_actor_names: vec!["Elena".into()],
            presence_known: true,
        };
        let scope_unknown = TheaterSceneVisibilityScope {
            restricted: true,
            present_actor_keys: Vec::new(),
            present_actor_names: Vec::new(),
            presence_known: false,
        };
        let audience = vec!["旅人".into(), "player".into(), "elena".into()];

        // 1. Secret / offstage event -> Restricted with empty disclosed_to.
        let secret_evt = TheaterUniversalEventRecord {
            id: "e1".into(),
            summary: "总管家暗中拆看了银行密信".into(),
            participants: vec!["总管家".into()],
            ..Default::default()
        };
        let (aud, disc) =
            recent_event_world_audience(&secret_evt, &audience, &scope_known, Some("旅人"), false);
        assert_eq!(aud, WorldAudienceScope::Restricted);
        assert!(disc.is_empty());

        // 2. Unwitnessed neutral event with presence_known == false -> Restricted.
        let unwitnessed_evt = TheaterUniversalEventRecord {
            id: "e2".into(),
            summary: "后院有人搬动了木箱".into(),
            participants: Vec::new(),
            ..Default::default()
        };
        let (aud, disc) = recent_event_world_audience(
            &unwitnessed_evt,
            &audience,
            &scope_unknown,
            Some("旅人"),
            false,
        );
        assert_eq!(aud, WorldAudienceScope::Restricted);
        assert!(disc.is_empty());

        // 3. Explicit public announcement -> Public.
        let public_evt = TheaterUniversalEventRecord {
            id: "e3".into(),
            summary: "镇公所张贴公开公告：秋酿节庆照常开幕".into(),
            participants: Vec::new(),
            ..Default::default()
        };
        let (aud, _) = recent_event_world_audience(
            &public_evt,
            &audience,
            &scope_unknown,
            Some("旅人"),
            false,
        );
        assert_eq!(aud, WorldAudienceScope::Public);

        // 4. Shared-scene witnessed event covering present audience -> Public.
        let witnessed_evt = TheaterUniversalEventRecord {
            id: "e4".into(),
            summary: "广场酒桶车队抵达橡木坊门前".into(),
            participants: vec!["player".into(), "Elena".into()],
            ..Default::default()
        };
        let (aud, _) = recent_event_world_audience(
            &witnessed_evt,
            &audience,
            &scope_known,
            Some("旅人"),
            false,
        );
        assert_eq!(aud, WorldAudienceScope::Public);
    }

    #[test]
    fn w2c_p1_multiline_lore_extractor_extracts_distinct_public_facts_and_isolates_private_lines() {
        use crate::domain::stage::{LorebookMatch, WorldAudienceScope, WorldPremiseKind};

        let mut lines: Vec<String> = Vec::new();
        for i in 1..=17 {
            lines.push(format!("第{i}行背景风物介绍：河谷小镇四季气候温和，礼拜堂坐落于钟楼东侧。"));
        }
        lines.push("- 每年9月15日-18日：圣穗酿造节开幕，全镇开放试饮与市集".into()); // L18
        for i in 19..=35 {
            lines.push(format!("第{i}行镇民习俗：傍晚灯火通明，手艺人沿街陈列橡木桶。"));
        }
        lines.push("- 每周日：礼拜堂上午举行公开礼拜".into()); // L36
        lines.push("- 每月15日：银行内部进行利息与展期核查（不公开）".into()); // L37
        lines.push("## 内部秘档日程".into()); // L38
        lines.push("- 1602-09-15：核对抵押地契原件".into()); // L39 (under private heading!)

        let hit = AttributedLoreHit {
            worldbook_name: "区域设定".into(),
            hit: LorebookMatch {
                id: "lore_4".into(),
                name: "圣穗镇风物与日程".into(),
                content: lines.join("\n"),
                priority: 100,
                position: LorebookPosition::BeforeChar,
                depth: 4,
                order: 100,
                role: PromptRole::System,
                outlet_name: None,
                score: 1.0,
                matched_by_keyword: true,
                matched_by_semantic: false,
                matched_by_recursion: false,
                matched_by_sticky: false,
                constant: false,
            },
        };

        let recs = extract_activated_lore_calendar_records(&hit, "rev_1", 24);
        assert_eq!(recs.len(), 4, "must extract L18, L36, L37, L39: {recs:#?}");

        let l18 = recs.iter().find(|r| r.id == "lore:lore_4:L18").expect("L18 festival");
        assert_eq!(l18.source_id, "lore:lore_4#L18");
        assert_eq!(l18.kind, WorldPremiseKind::AnnualDate);
        assert_eq!((l18.month, l18.day), (Some(9), Some(15)));
        assert_eq!(l18.audience, WorldAudienceScope::Public);
        assert!(l18.text.contains("圣穗酿造节"));

        let l36 = recs.iter().find(|r| r.id == "lore:lore_4:L36").expect("L36 Sunday service");
        assert_eq!(l36.source_id, "lore:lore_4#L36");
        assert_eq!(l36.kind, WorldPremiseKind::WeeklyWeekday);
        assert_eq!(l36.weekday, Some(0));
        assert_eq!(l36.audience, WorldAudienceScope::Public);
        assert!(l36.text.contains("礼拜堂"));

        let l37 = recs.iter().find(|r| r.id == "lore:lore_4:L37").expect("L37 bank review");
        assert_eq!(l37.source_id, "lore:lore_4#L37");
        assert_eq!(l37.kind, WorldPremiseKind::MonthlyDay);
        assert_eq!(l37.day, Some(15));
        assert_eq!(l37.audience, WorldAudienceScope::Restricted);
        assert!(l37.disclosed_to.is_empty());
        assert!(!l37.text.contains("银行") && !l37.text.contains("利息"));

        let l39 = recs.iter().find(|r| r.id == "lore:lore_4:L39").expect("L39 private heading");
        assert_eq!(l39.kind, WorldPremiseKind::SpecificDate);
        assert_eq!((l39.month, l39.day), (Some(9), Some(15)));
        assert_eq!(l39.audience, WorldAudienceScope::Restricted);
        assert!(l39.disclosed_to.is_empty());
    }

    #[test]
    fn w2c_p1_multiline_lore_extractor_supports_tables_english_dates_and_rejects_false_positives() {
        use crate::domain::stage::{LorebookMatch, WorldAudienceScope, WorldPremiseKind};

        let content = [
            "| 日期 | 事项 |",
            "| --- | --- |",
            "| September 15 | Autumn Harvest Fair opens in town square |",
            "1. 15th of every month: Internal confidential vault review",
            "2. every Sunday: Public bell tower service",
            "3. 1602年9月15日：酒坊秋酿开桶仪典",
            "- 礼拜堂钟声悠长，3月2次检修，sunny afternoon in the valley",
        ]
        .join("\n");

        let hit = AttributedLoreHit {
            worldbook_name: "Tables".into(),
            hit: LorebookMatch {
                id: "lore_tbl".into(),
                name: "Calendar Table".into(),
                content,
                priority: 100,
                position: LorebookPosition::BeforeChar,
                depth: 4,
                order: 100,
                role: PromptRole::System,
                outlet_name: None,
                score: 1.0,
                matched_by_keyword: true,
                matched_by_semantic: false,
                matched_by_recursion: false,
                matched_by_sticky: false,
                constant: false,
            },
        };

        let recs = extract_activated_lore_calendar_records(&hit, "rev_1", 24);
        assert_eq!(recs.len(), 4, "false-positive line 7 must be skipped: {recs:#?}");
        assert_eq!(recs[0].kind, WorldPremiseKind::AnnualDate);
        assert_eq!((recs[0].month, recs[0].day), (Some(9), Some(15)));
        assert_eq!(recs[0].audience, WorldAudienceScope::Public);

        assert_eq!(recs[1].kind, WorldPremiseKind::MonthlyDay);
        assert_eq!(recs[1].day, Some(15));
        assert_eq!(recs[1].audience, WorldAudienceScope::Restricted);

        assert_eq!(recs[2].kind, WorldPremiseKind::WeeklyWeekday);
        assert_eq!(recs[2].weekday, Some(0));
        assert_eq!(recs[2].audience, WorldAudienceScope::Public);

        assert_eq!(recs[3].kind, WorldPremiseKind::SpecificDate);
        assert_eq!(recs[3].year, Some(1602));
        assert_eq!((recs[3].month, recs[3].day), (Some(9), Some(15)));
        assert_eq!(recs[3].audience, WorldAudienceScope::Public);
    }

    #[test]
    fn w2d_1_public_schedule_strips_trailing_private_clause_while_keeping_core_private_restricted()
    {
        use crate::domain::stage::{LorebookMatch, WorldAudienceScope, WorldPremiseKind};

        let content = [
            "- 每年9月15日-18日：圣穗酿造节开幕，全镇开放试饮与市集，亦有商贩借机暗中交易，账目藏于地窖",
            "- 每月15日：银行内部进行利息与展期核查（不公开）",
            "- 每月20日，私密会议商讨对策",
            "- 每年9月21日：账房例行核查，不公开",
            "### 银行内部日程",
            "- 1602年9月15日：公开宣读年度清账名单",
        ]
        .join("\n");

        let hit = AttributedLoreHit {
            worldbook_name: "W2d1".into(),
            hit: LorebookMatch {
                id: "lore_w2d1".into(),
                name: "圣穗镇节庆与日程".into(),
                content,
                priority: 100,
                position: LorebookPosition::BeforeChar,
                depth: 4,
                order: 100,
                role: PromptRole::System,
                outlet_name: None,
                score: 1.0,
                matched_by_keyword: true,
                matched_by_semantic: false,
                matched_by_recursion: false,
                matched_by_sticky: false,
                constant: false,
            },
        };

        let cls = classify_and_sanitize_lore_schedule_line(
            "每年9月15日-18日：圣穗酿造节开幕，全镇开放试饮与市集，亦有商贩借机暗中交易，账目藏于地窖",
            false,
        );
        assert_eq!(cls.audience, WorldAudienceScope::Public);
        assert_eq!(cls.stripped_private_clauses, 2);
        assert!(cls.sanitized_text.contains("圣穗酿造节开幕"));
        assert!(!cls.sanitized_text.contains("暗中交易"));
        assert!(!cls.sanitized_text.contains("地窖"));

        let recs = extract_activated_lore_calendar_records(&hit, "rev_w2d1", 24);
        assert_eq!(recs.len(), 5, "unexpected extracted records: {recs:#?}");

        // L1: Public festival with trailing secret stripped.
        assert_eq!(recs[0].id, "lore:lore_w2d1:L1");
        assert_eq!(recs[0].kind, WorldPremiseKind::AnnualDate);
        assert_eq!(recs[0].audience, WorldAudienceScope::Public);
        assert!(recs[0].text.contains("圣穗酿造节"));
        assert!(!recs[0].text.contains("暗中"));
        assert!(!recs[0].text.contains("地窖"));
        assert_eq!(
            (recs[0].month, recs[0].day, recs[0].end_month, recs[0].end_day),
            (Some(9), Some(15), Some(9), Some(18))
        );

        // L2: Core clause is bank internal review -> Restricted.
        assert_eq!(recs[1].audience, WorldAudienceScope::Restricted);
        assert!(recs[1].disclosed_to.is_empty());
        assert!(!recs[1].text.contains("银行") && !recs[1].text.contains("展期核查"));

        // L3: Date-only first clause + private second clause -> Restricted.
        assert_eq!(recs[2].audience, WorldAudienceScope::Restricted);
        assert!(recs[2].disclosed_to.is_empty());

        // L4: Trailing whole-event confidentiality qualifier `不公开` -> Restricted.
        assert_eq!(recs[3].audience, WorldAudienceScope::Restricted);
        assert!(recs[3].disclosed_to.is_empty());

        // L6: Under private section heading `### 银行内部日程` -> Restricted (fail-closed).
        assert_eq!(recs[4].audience, WorldAudienceScope::Restricted);
        assert!(recs[4].disclosed_to.is_empty());
    }

    #[test]
    fn w2d_2_subject_aware_same_day_dedup_preserves_distinct_events_and_collapses_duplicates() {
        use crate::domain::stage::{LorebookMatch, WorldAudienceScope, WorldPremiseKind};

        let content = [
            "- 每年9月15日举行开学仪式",
            "- 每年9月15日实施全城交通管制",
            "- 每年9月15日举行开学仪式",
            "- 每年9月15日：举办开学仪式",
        ]
        .join("\n");

        let hit = AttributedLoreHit {
            worldbook_name: "W2d2".into(),
            hit: LorebookMatch {
                id: "lore_w2d2".into(),
                name: "城邦通告".into(),
                content,
                priority: 100,
                position: LorebookPosition::BeforeChar,
                depth: 4,
                order: 100,
                role: PromptRole::System,
                outlet_name: None,
                score: 1.0,
                matched_by_keyword: true,
                matched_by_semantic: false,
                matched_by_recursion: false,
                matched_by_sticky: false,
                constant: false,
            },
        };

        assert_eq!(
            normalize_schedule_subject_key("每年9月15日举行开学仪式"),
            "开学仪式"
        );
        assert_eq!(
            normalize_schedule_subject_key("每年9月15日：举办开学仪式"),
            "开学仪式"
        );
        assert_eq!(
            normalize_schedule_subject_key("每年9月15日实施全城交通管制"),
            "全城交通管制"
        );

        let recs = extract_activated_lore_calendar_records(&hit, "rev_w2d2", 24);
        assert_eq!(recs.len(), 2, "must keep 2 distinct events and dedup duplicates: {recs:#?}");
        assert_eq!(recs[0].kind, WorldPremiseKind::AnnualDate);
        assert_eq!(recs[0].audience, WorldAudienceScope::Public);
        assert!(recs[0].text.contains("开学仪式"));
        assert_eq!(recs[1].kind, WorldPremiseKind::AnnualDate);
        assert_eq!(recs[1].audience, WorldAudienceScope::Public);
        assert!(recs[1].text.contains("全城交通管制"));
    }

    #[test]
    fn w2d_3_retains_specific_year_and_multiday_date_ranges() {
        use crate::domain::stage::{LorebookMatch, WorldPremiseKind};

        let content = [
            "- 1602年9月15日：城邦签署临时停战条约",
            "- 每年9月15日-18日：圣穗酿造节开幕",
            "- 每年9月15-18日：广场手工集市",
            "- 每年9月15日至18日：河岸灯火游行",
            "- 每年9月15日～9月18日：钟楼晚祷音乐会",
            "- 每年9月28日-10月2日：跨月秋收大集",
            "- September 15-18: Autumn Harvest Fair",
            "- 每月15-18日：城门马车例检",
            "- 1602-09-15~1602-09-18：使团驻留议和",
        ]
        .join("\n");

        let hit = AttributedLoreHit {
            worldbook_name: "W2d3".into(),
            hit: LorebookMatch {
                id: "lore_w2d3".into(),
                name: "年度与多日日程".into(),
                content,
                priority: 100,
                position: LorebookPosition::BeforeChar,
                depth: 4,
                order: 100,
                role: PromptRole::System,
                outlet_name: None,
                score: 1.0,
                matched_by_keyword: true,
                matched_by_semantic: false,
                matched_by_recursion: false,
                matched_by_sticky: false,
                constant: false,
            },
        };

        // Note: LORE_CALENDAR_MAX_FACTS_PER_ENTRY is 8, so check parsing directly for all 9
        // and verify extraction output for the first 8.
        let recs = extract_activated_lore_calendar_records(&hit, "rev_w2d3", 24);
        assert_eq!(recs.len(), 8);

        assert_eq!(recs[0].kind, WorldPremiseKind::SpecificDate);
        assert_eq!(recs[0].year, Some(1602));
        assert_eq!(
            (recs[0].month, recs[0].day, recs[0].end_month, recs[0].end_day),
            (Some(9), Some(15), None, None)
        );

        for r in &recs[1..=4] {
            assert_eq!(r.kind, WorldPremiseKind::AnnualDate);
            assert_eq!(r.year, None);
            assert_eq!(
                (r.month, r.day, r.end_month, r.end_day),
                (Some(9), Some(15), Some(9), Some(18)),
                "record {r:#?} should retain 9/15..9/18"
            );
        }

        // Cross-month `9月28日-10月2日`
        assert_eq!(recs[5].kind, WorldPremiseKind::AnnualDate);
        assert_eq!(
            (recs[5].month, recs[5].day, recs[5].end_month, recs[5].end_day),
            (Some(9), Some(28), Some(10), Some(2))
        );

        // English `September 15-18`
        assert_eq!(recs[6].kind, WorldPremiseKind::AnnualDate);
        assert_eq!(
            (recs[6].month, recs[6].day, recs[6].end_month, recs[6].end_day),
            (Some(9), Some(15), Some(9), Some(18))
        );

        // Monthly `每月15-18日`
        assert_eq!(recs[7].kind, WorldPremiseKind::MonthlyDay);
        assert_eq!(
            (recs[7].month, recs[7].day, recs[7].end_month, recs[7].end_day),
            (None, Some(15), None, Some(18))
        );

        // Specific date range `1602-09-15~1602-09-18`
        let parsed_iso_range =
            parse_lore_line_calendar_fact("1602-09-15~1602-09-18：使团驻留议和")
                .expect("ISO date range must parse");
        assert_eq!(parsed_iso_range.kind, WorldPremiseKind::SpecificDate);
        assert_eq!(parsed_iso_range.year, Some(1602));
        assert_eq!(
            (
                parsed_iso_range.month,
                parsed_iso_range.day,
                parsed_iso_range.end_month,
                parsed_iso_range.end_day
            ),
            (Some(9), Some(15), Some(9), Some(18))
        );
    }

    #[test]
    fn p0_hierarchical_heading_privacy_stack_and_cancelled_schedule_filter() {
        use crate::domain::stage::{LorebookMatch, WorldAudienceScope, WorldPremiseKind};

        assert_eq!(
            detect_lore_section_heading("## 银行内部日程"),
            Some((2, "银行内部日程".to_string()))
        );
        assert_eq!(
            detect_lore_section_heading("### 九月安排"),
            Some((3, "九月安排".to_string()))
        );
        assert_eq!(
            detect_lore_section_heading("【子日程】"),
            Some((7, "子日程".to_string()))
        );

        let content = [
            "## 银行内部日程",
            "### 九月安排",
            "- 每年9月15日举行抵押核查",
            "【补充备注】",
            "- 每周日盘点票据清单",
            "## 公开节庆日程",
            "- 每年9月15日圣穗酿造节开幕",
            "- 原定每年9月15日举行的酿造节已取消",
            "- 1602年9月15日：河畔灯会因暴雨延期",
            "- September 15: Autumn Harvest Fair cancelled due to storm",
            "- Every Sunday: Harbor market called off until winter",
            "- 每周日：礼拜堂上午公开礼拜",
        ]
        .join("\n");

        let hit = AttributedLoreHit {
            worldbook_name: "P0Stack".into(),
            hit: LorebookMatch {
                id: "lore_p0_stack".into(),
                name: "圣穗镇综合日程".into(),
                content,
                priority: 100,
                position: LorebookPosition::BeforeChar,
                depth: 4,
                order: 100,
                role: PromptRole::System,
                outlet_name: None,
                score: 1.0,
                matched_by_keyword: true,
                matched_by_semantic: false,
                matched_by_recursion: false,
                matched_by_sticky: false,
                constant: false,
            },
        };

        let recs = extract_activated_lore_calendar_records(&hit, "rev_p0", 24);
        assert_eq!(
            recs.len(),
            4,
            "must extract 2 inherited-private + 2 active-public, skipping 4 cancelled lines: {recs:#?}"
        );

        // L3 under `## 银行内部日程` -> `### 九月安排` MUST inherit Restricted!
        assert_eq!(recs[0].id, "lore:lore_p0_stack:L3");
        assert_eq!(recs[0].audience, WorldAudienceScope::Restricted);
        assert_eq!(recs[0].text, "[restricted_lore_schedule]");

        // L5 under `【补充备注】` (level 7) beneath `## 银行内部日程` (level 2) MUST inherit Restricted!
        assert_eq!(recs[1].id, "lore:lore_p0_stack:L5");
        assert_eq!(recs[1].audience, WorldAudienceScope::Restricted);
        assert_eq!(recs[1].text, "[restricted_lore_schedule]");

        // L7 under sibling `## 公开节庆日程` (level 2 pops private parent) MUST be Public!
        assert_eq!(recs[2].id, "lore:lore_p0_stack:L7");
        assert_eq!(recs[2].kind, WorldPremiseKind::AnnualDate);
        assert_eq!(recs[2].audience, WorldAudienceScope::Public);
        assert!(recs[2].text.contains("圣穗酿造节开幕"));

        // L12 active Sunday service MUST be Public; L8-L11 cancelled/postponed/called-off MUST be skipped!
        assert_eq!(recs[3].id, "lore:lore_p0_stack:L12");
        assert_eq!(recs[3].kind, WorldPremiseKind::WeeklyWeekday);
        assert_eq!(recs[3].audience, WorldAudienceScope::Public);
        assert!(recs[3].text.contains("礼拜堂"));
    }

    #[test]
    fn p0_compact_world_premise_snippet_is_clause_safe_and_preserves_negations() {
        // 1. Short premise fits untouched.
        assert_eq!(
            compact_world_premise_snippet("每年9月15日：圣穗酿造节开幕", 36),
            "每年9月15日：圣穗酿造节开幕"
        );

        // 2. Additive multi-clause selects complete clauses within budget without mid-clause slicing.
        let additive = "每年9月15日：圣穗酿造节开幕，全镇开放试饮与市集，沿街彩旗飘扬并设有手工陶艺摊位";
        let picked = compact_world_premise_snippet(additive, 28);
        assert_eq!(picked, "每年9月15日：圣穗酿造节开幕，全镇开放试饮与市集");

        // 3. Dropped trailing negation/conditional clause MUST omit whole premise (empty).
        let with_condition = "每年9月15日：圣穗酿造节开幕，全镇开放试饮与市集，但若遇暴雨则改期且不对城外商队开放";
        assert_eq!(compact_world_premise_snippet(with_condition, 28), "");

        let en_with_unless =
            "September 15: Autumn Harvest Fair opens in town square, unless storm delays market";
        assert_eq!(compact_world_premise_snippet(en_with_unless, 56), "");

        // 4. Single unbreakable clause exceeding max_chars MUST omit whole premise rather than slice mid-word.
        let unbreakable = "每年9月15日在港城中心大广场举办持续一整天的传统圣穗秋酿开桶庆典与全城巡游仪典";
        assert_eq!(compact_world_premise_snippet(unbreakable, 24), "");

        // 5. Dangling leading conditional whose main clause was dropped MUST omit whole premise.
        let dangling_cond = "若天气晴朗，每年9月15日在港城中心大广场举办持续一整天的秋酿庆典与巡游仪典";
        assert_eq!(compact_world_premise_snippet(dangling_cond, 12), "");
    }

    #[test]
    fn p0_disclosed_outcome_hardening_and_post_render_source_gating() {
        use crate::domain::stage::{
            TheaterMindActorRef, TheaterMindAgendaStatus, TheaterMindDelta, TheaterMindDeltaOp,
            TheaterMindJournal, WorldAudienceScope, WorldCuratedPremise, WorldCuratedRule,
            WorldCuratedRuleScope, WorldInferenceReasonCode, THEATER_MIND_JOURNAL_SCHEMA_VERSION,
        };
        use crate::service::performance::prompt_assembler::RenderedLorebookHit;

        let mut session: TheaterSession = serde_json::from_value(serde_json::json!({
            "id": "sess_p0",
            "title": "P0",
            "cardId": "card_p0",
            "memoryScope": "isolated",
            "updatedAt": ""
        }))
        .expect("construct test session");
        session.world_inference_enabled = true;
        session.mind_journal = Some(TheaterMindJournal {
            schema_version: THEATER_MIND_JOURNAL_SCHEMA_VERSION,
            actors: vec![TheaterMindActorRef {
                actor_id: "actor_steward".into(),
                author_entity_id: None,
                canonical_name: "管家".into(),
                aliases: vec![],
                source: "test".into(),
                first_seen_node_id: Some("n1".into()),
            }],
            deltas: vec![
                TheaterMindDelta {
                    id: "d_private_outcome".into(),
                    node_id: "n1".into(),
                    actor_id: "actor_steward".into(),
                    base_revision: 0,
                    revision: 1,
                    ops: vec![TheaterMindDeltaOp::SuggestAction {
                        agenda_id: "ag_secret_leak".into(),
                        target_ids: vec![],
                        intent: "暗中转移账簿并密谈".into(),
                        preconditions: vec![],
                        authority: "npc_transaction".into(),
                        time_window: None,
                        story_deadline: None,
                        status: TheaterMindAgendaStatus::Outcome,
                        evidence_ids: vec![],
                        disclosed_to: vec!["public".into()],
                    }],
                    request_id: "r1".into(),
                    origin: "test".into(),
                    source_fingerprint: None,
                    created_at: 1,
                },
                TheaterMindDelta {
                    id: "d_restricted_token".into(),
                    node_id: "n1".into(),
                    actor_id: "actor_steward".into(),
                    base_revision: 1,
                    revision: 2,
                    ops: vec![TheaterMindDeltaOp::SuggestAction {
                        agenda_id: "ag_concealed_tok".into(),
                        target_ids: vec![],
                        intent: "地窖银箱已送往北门".into(),
                        preconditions: vec![],
                        authority: "npc_transaction".into(),
                        time_window: None,
                        story_deadline: None,
                        status: TheaterMindAgendaStatus::Outcome,
                        evidence_ids: vec![],
                        disclosed_to: vec!["旅人".into()],
                    }],
                    request_id: "r2".into(),
                    origin: "test".into(),
                    source_fingerprint: None,
                    created_at: 2,
                },
                TheaterMindDelta {
                    id: "d_clean_disclosed".into(),
                    node_id: "n1".into(),
                    actor_id: "actor_steward".into(),
                    base_revision: 2,
                    revision: 3,
                    ops: vec![TheaterMindDeltaOp::SuggestAction {
                        agenda_id: "ag_clean_player".into(),
                        target_ids: vec![],
                        intent: "商行已通知旅人港城码头开放领货".into(),
                        preconditions: vec![],
                        authority: "npc_transaction".into(),
                        time_window: None,
                        story_deadline: None,
                        status: TheaterMindAgendaStatus::Outcome,
                        evidence_ids: vec![],
                        // Chinese persona name `"旅人"` must normalize via `push_normalized_actor_keys`
                        // to cover both `"旅人"` and `"player"` in `audience_actor_keys`.
                        disclosed_to: vec!["旅人".into()],
                    }],
                    request_id: "r3".into(),
                    origin: "test".into(),
                    source_fingerprint: None,
                    created_at: 3,
                },
            ],
            revision: 3,
            ..Default::default()
        });

        let mut card = CharacterCard::default();
        card.id = "card_p0".into();
        card.character_version = "v1".into();
        card.description = "卡内公开世界背景".into();

        let persona = UserPersona {
            id: "p1".into(),
            name: "旅人".into(),
            description: String::new(),
            avatar_path: None,
            updated_at: String::new(),
        };

        let scope = TheaterSceneVisibilityScope {
            restricted: true,
            presence_known: true,
            present_actor_names: vec!["旅人".into()],
            present_actor_keys: vec!["旅人".into(), "player".into()],
        };
        let concealed = vec!["地窖银箱".to_string()];

        // Curated rule requiring `card:card_p0` + `lore:real_entry`
        let card_rule = WorldCuratedRule {
            id: "rule_card_gate".into(),
            card_revision: "v1".into(),
            title: "卡描述联动".into(),
            premise_a: WorldCuratedPremise {
                id: "pa".into(),
                source_id: "card:card_p0".into(),
                text: "卡内背景".into(),
            },
            premise_b: WorldCuratedPremise {
                id: "pb".into(),
                source_id: "lore:real_entry".into(),
                text: "公开条目".into(),
            },
            scope: WorldCuratedRuleScope {
                audience: WorldAudienceScope::Public,
                place: None,
                era: None,
            },
            triggers: vec!["港城".into()],
            weakest_consequence: "港城商路近期略有延误。".into(),
            invalidating_evidence: vec![],
            enabled: true,
            approved_by_director: true,
        };

        let synthetic_and_real_hits = vec![
            RenderedLorebookHit {
                worldbook_name: "System".into(),
                entry_id: "__elaina_persona_dossier__".into(),
                entry_name: "Synthetic".into(),
                position: LorebookPosition::AtDepth,
                depth: 2,
                rendered_content: "- 每年9月15日：合成条目不应被提取\n- 每周日：合成礼拜".into(),
                outlet_name: None,
            },
            RenderedLorebookHit {
                worldbook_name: "Main".into(),
                entry_id: "real_entry".into(),
                entry_name: "NonUniqueTitle".into(),
                position: LorebookPosition::BeforeChar,
                depth: 4,
                rendered_content: "港城商路介绍".into(),
                outlet_name: None,
            },
        ];

        // 1. With `card_description_rendered == false`: `card:card_p0` is NOT active,
        //    synthetic `__elaina_*` hit emits 0 lore facts, and BOTH private/concealed outcomes are filtered!
        let out_no_card = build_world_inference_for_turn(
            &session,
            &card,
            &persona,
            &["n1"],
            &[],
            "我们在港城码头散步",
            Some("n1"),
            None,
            None,
            &scope,
            &concealed,
            &[],
            &synthetic_and_real_hits,
            false,
            &[card_rule.clone()],
            &[],
        )
        .expect("enabled output");
        assert!(!out_no_card.diagnostic.adopted);
        assert_eq!(out_no_card.diagnostic.extracted_lore_facts, 0);
        assert_eq!(out_no_card.diagnostic.inspected_records, 3);
        assert_eq!(
            out_no_card.diagnostic.filtered_private_count, 2,
            "2 private/concealed outcomes filtered while 3rd normalized-actor outcome stays visible"
        );
        assert_eq!(
            out_no_card.diagnostic.reason_code,
            WorldInferenceReasonCode::NotRelevant
        );

        // 2. With `card_description_rendered == true`: `card:card_p0` IS active and rule adopts!
        let out_with_card = build_world_inference_for_turn(
            &session,
            &card,
            &persona,
            &["n1"],
            &[],
            "我们在港城码头散步",
            Some("n1"),
            None,
            None,
            &scope,
            &concealed,
            &[],
            &synthetic_and_real_hits,
            true,
            &[card_rule],
            &[],
        )
        .expect("enabled output");
        assert!(out_with_card.diagnostic.adopted);
        assert_eq!(out_with_card.diagnostic.extracted_lore_facts, 0);
        assert_eq!(out_with_card.diagnostic.filtered_private_count, 2);

        // 3. Non-unique `entry_name` ("NonUniqueTitle") MUST NOT satisfy `source_is_active`!
        let name_only_rule = WorldCuratedRule {
            id: "rule_name_only".into(),
            card_revision: "v1".into(),
            title: "非唯一名称测试".into(),
            premise_a: WorldCuratedPremise {
                id: "pa".into(),
                source_id: "card:card_p0".into(),
                text: "A".into(),
            },
            premise_b: WorldCuratedPremise {
                id: "pb".into(),
                source_id: "NonUniqueTitle".into(),
                text: "B".into(),
            },
            scope: WorldCuratedRuleScope {
                audience: WorldAudienceScope::Public,
                place: None,
                era: None,
            },
            triggers: vec!["港城".into()],
            weakest_consequence: "不应通过非唯一名称匹配。".into(),
            invalidating_evidence: vec![],
            enabled: true,
            approved_by_director: true,
        };
        let out_name_only = build_world_inference_for_turn(
            &session,
            &card,
            &persona,
            &["n1"],
            &[],
            "我们在港城码头散步",
            Some("n1"),
            None,
            None,
            &scope,
            &concealed,
            &[],
            &synthetic_and_real_hits,
            true,
            &[name_only_rule],
            &[],
        )
        .expect("enabled output");
        assert!(!out_name_only.diagnostic.adopted);
    }
}

