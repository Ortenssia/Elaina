//! Pure domain contracts, incremental non-destructive state patcher, theme inference,
//! and KV-cache-safe `@D2` projection formatter for the Theater Universal Fallback
//! Status Bar & Persistent World/Location/Character Engine.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

const MAX_RECENT_EVENTS: usize = 16;

fn default_true() -> bool {
    true
}

fn default_location_kind() -> String {
    "room".into()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TheaterUniversalTheme {
    #[default]
    Auto,
    Modern,
    Xianxia,
    Fantasy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TheaterUniversalStatusUpdateMode {
    #[default]
    Sidecar,
    Manual,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TheaterNarrativePerspectiveMode {
    #[default]
    Omniscient,
    RestrictedPresent,
}

fn is_default_perspective_mode(mode: &TheaterNarrativePerspectiveMode) -> bool {
    *mode == TheaterNarrativePerspectiveMode::Omniscient
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TheaterCommitmentStatus {
    #[default]
    Active,
    Fulfilled,
    Postponed,
    Broken,
    Cancelled,
}

impl TheaterCommitmentStatus {
    pub fn is_closed(self) -> bool {
        matches!(self, Self::Fulfilled | Self::Broken | Self::Cancelled)
    }

    pub fn tag_zh(self) -> &'static str {
        match self {
            Self::Active => "进行中",
            Self::Fulfilled => "已履约",
            Self::Postponed => "已延期",
            Self::Broken => "已违约",
            Self::Cancelled => "已取消",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TheaterAwarenessLevel {
    #[default]
    Known,
    PartiallyInformed,
    Unaware,
    Misled,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterEpistemicView {
    #[serde(default)]
    pub actor: String,
    #[serde(default)]
    pub level: TheaterAwarenessLevel,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub known_detail: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub blind_spot: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_node_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterUniversalCommitment {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub detail: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub deadline: String,
    #[serde(default)]
    pub status: TheaterCommitmentStatus,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub status_note: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parties: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin_node_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_node_id: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub epistemic: Vec<TheaterEpistemicView>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterUniversalStatusConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub theme: TheaterUniversalTheme,
    #[serde(default)]
    pub update_mode: TheaterUniversalStatusUpdateMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_override: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_override: Option<String>,
    #[serde(default = "default_true")]
    pub inject_d2_projection: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_map_image_path: Option<String>,
    #[serde(default, skip_serializing_if = "is_default_perspective_mode")]
    pub perspective_mode: TheaterNarrativePerspectiveMode,
}

impl Default for TheaterUniversalStatusConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            theme: TheaterUniversalTheme::Auto,
            update_mode: TheaterUniversalStatusUpdateMode::Sidecar,
            provider_override: None,
            model_override: None,
            inject_d2_projection: true,
            custom_map_image_path: None,
            perspective_mode: TheaterNarrativePerspectiveMode::Omniscient,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterUniversalEventRecord {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub time_label: String,
    #[serde(default)]
    pub location_name: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub participants: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterUniversalSceneState {
    #[serde(default)]
    pub time_label: String,
    #[serde(default)]
    pub weather_label: String,
    #[serde(default)]
    pub atmosphere: String,
    #[serde(default)]
    pub current_location_id: String,
    #[serde(default)]
    pub current_location_name: String,
    #[serde(default)]
    pub recent_events: Vec<TheaterUniversalEventRecord>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterUniversalCharacterState {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default = "default_true")]
    pub present: bool,
    #[serde(default)]
    pub location_id: String,
    #[serde(default)]
    pub location_name: String,
    #[serde(default)]
    pub mood: String,
    #[serde(default)]
    pub outfit_outer: String,
    #[serde(default)]
    pub outfit_inner: String,
    #[serde(default)]
    pub outfit_accessories: String,
    #[serde(default)]
    pub outfit_condition: String,
    #[serde(default)]
    pub body_posture: String,
    #[serde(default)]
    pub body_condition: String,
    #[serde(default)]
    pub inventory: Vec<String>,
    #[serde(default)]
    pub theme_stats: BTreeMap<String, String>,
}

impl Default for TheaterUniversalCharacterState {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            present: true,
            location_id: String::new(),
            location_name: String::new(),
            mood: String::new(),
            outfit_outer: String::new(),
            outfit_inner: String::new(),
            outfit_accessories: String::new(),
            outfit_condition: String::new(),
            body_posture: String::new(),
            body_condition: String::new(),
            inventory: Vec::new(),
            theme_stats: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterUniversalRelationship {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub source_name: String,
    #[serde(default)]
    pub target_name: String,
    #[serde(default)]
    pub role_label: String,
    #[serde(default)]
    pub address_term: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub affinity: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trust: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tension: Option<i32>,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub promises: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterUniversalLocationNode {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
    /// `"region"` | `"building"` | `"room"` | `"landmark"`
    #[serde(default = "default_location_kind")]
    pub kind: String,
    #[serde(default)]
    pub connected_to: Vec<String>,
    #[serde(default)]
    pub persistent_desc: String,
    #[serde(default)]
    pub persistent_details: Vec<String>,
    #[serde(default = "default_true")]
    pub visited: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_visited_at: Option<u64>,
}

impl Default for TheaterUniversalLocationNode {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            parent_id: None,
            kind: default_location_kind(),
            connected_to: Vec::new(),
            persistent_desc: String::new(),
            persistent_details: Vec::new(),
            visited: true,
            last_visited_at: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterUniversalWorldState {
    #[serde(default)]
    pub scene: TheaterUniversalSceneState,
    #[serde(default)]
    pub characters: Vec<TheaterUniversalCharacterState>,
    #[serde(default)]
    pub relationships: Vec<TheaterUniversalRelationship>,
    #[serde(default)]
    pub locations: Vec<TheaterUniversalLocationNode>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub commitments: Vec<TheaterUniversalCommitment>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_updated_at: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_analyzed_node_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
}

impl TheaterUniversalWorldState {
    pub fn is_empty_world(&self) -> bool {
        self.scene.time_label.trim().is_empty()
            && self.scene.weather_label.trim().is_empty()
            && self.scene.atmosphere.trim().is_empty()
            && self.scene.current_location_id.trim().is_empty()
            && self.scene.current_location_name.trim().is_empty()
            && self.scene.recent_events.is_empty()
            && self.characters.is_empty()
            && self.relationships.is_empty()
            && self.locations.is_empty()
            && self.commitments.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterUniversalEventPatch {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default, alias = "time_label")]
    pub time_label: Option<String>,
    #[serde(default, alias = "location_name")]
    pub location_name: Option<String>,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub participants: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterUniversalScenePatch {
    #[serde(default, alias = "time_label")]
    pub time_label: Option<String>,
    #[serde(default, alias = "weather_label")]
    pub weather_label: Option<String>,
    #[serde(default)]
    pub atmosphere: Option<String>,
    #[serde(default, alias = "current_location_id")]
    pub current_location_id: Option<String>,
    #[serde(default, alias = "current_location_name")]
    pub current_location_name: Option<String>,
    #[serde(default, alias = "add_events", alias = "events")]
    pub add_events: Vec<TheaterUniversalEventPatch>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterUniversalCharacterPatch {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub present: Option<bool>,
    #[serde(default, alias = "location_id")]
    pub location_id: Option<String>,
    #[serde(default, alias = "location_name")]
    pub location_name: Option<String>,
    #[serde(default)]
    pub mood: Option<String>,
    #[serde(default, alias = "outfit_outer")]
    pub outfit_outer: Option<String>,
    #[serde(default, alias = "outfit_inner")]
    pub outfit_inner: Option<String>,
    #[serde(default, alias = "outfit_accessories")]
    pub outfit_accessories: Option<String>,
    #[serde(default, alias = "outfit_condition")]
    pub outfit_condition: Option<String>,
    #[serde(default, alias = "body_posture")]
    pub body_posture: Option<String>,
    #[serde(default, alias = "body_condition")]
    pub body_condition: Option<String>,
    #[serde(default, alias = "add_inventory")]
    pub add_inventory: Vec<String>,
    #[serde(default, alias = "remove_inventory")]
    pub remove_inventory: Vec<String>,
    #[serde(default, alias = "theme_stats")]
    pub theme_stats: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterUniversalRelationshipPatch {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default, alias = "source_name")]
    pub source_name: Option<String>,
    #[serde(default, alias = "target_name")]
    pub target_name: Option<String>,
    #[serde(default, alias = "role_label")]
    pub role_label: Option<String>,
    #[serde(default, alias = "address_term")]
    pub address_term: Option<String>,
    #[serde(default)]
    pub affinity: Option<i32>,
    #[serde(default)]
    pub trust: Option<i32>,
    #[serde(default)]
    pub tension: Option<i32>,
    #[serde(default)]
    pub summary: Option<String>,
    #[serde(default, alias = "add_promises")]
    pub add_promises: Vec<String>,
    #[serde(default, alias = "remove_promises")]
    pub remove_promises: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterUniversalLocationPatch {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default, alias = "parent_id")]
    pub parent_id: Option<String>,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default, alias = "connect_to", alias = "connectedTo", alias = "connected_to")]
    pub connect_to: Vec<String>,
    #[serde(default, alias = "persistent_desc")]
    pub persistent_desc: Option<String>,
    #[serde(
        default,
        alias = "append_details",
        alias = "addDetails",
        alias = "add_details",
        alias = "persistentDetails"
    )]
    pub append_details: Vec<String>,
    #[serde(default, alias = "remove_details")]
    pub remove_details: Vec<String>,
    #[serde(default)]
    pub visited: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterEpistemicViewPatch {
    #[serde(default)]
    pub actor: String,
    #[serde(default)]
    pub level: Option<TheaterAwarenessLevel>,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default, alias = "known_detail")]
    pub known_detail: Option<String>,
    #[serde(default, alias = "blind_spot")]
    pub blind_spot: Option<String>,
    #[serde(default, alias = "clear_blind_spot")]
    pub clear_blind_spot: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterUniversalCommitmentPatch {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub detail: Option<String>,
    #[serde(default)]
    pub deadline: Option<String>,
    #[serde(default)]
    pub status: Option<TheaterCommitmentStatus>,
    #[serde(default, alias = "status_note")]
    pub status_note: Option<String>,
    #[serde(default)]
    pub parties: Vec<String>,
    #[serde(default, alias = "epistemic_upsert", alias = "epistemic")]
    pub epistemic_upsert: Vec<TheaterEpistemicViewPatch>,
    #[serde(default)]
    pub remove: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterUniversalStatePatch {
    #[serde(default)]
    pub scene: Option<TheaterUniversalScenePatch>,
    #[serde(default)]
    pub characters: Vec<TheaterUniversalCharacterPatch>,
    #[serde(default)]
    pub relationships: Vec<TheaterUniversalRelationshipPatch>,
    #[serde(default)]
    pub locations: Vec<TheaterUniversalLocationPatch>,
    #[serde(default, alias = "add_events")]
    pub add_events: Vec<TheaterUniversalEventPatch>,
    #[serde(default)]
    pub commitments: Vec<TheaterUniversalCommitmentPatch>,
}

/// Infer a concrete visual/domain theme (`Xianxia`, `Fantasy`, or `Modern`; never `Auto`)
/// from character card metadata and worldbook hints.
pub fn infer_universal_theme(
    card_name: &str,
    tags: &[String],
    desc: &str,
    worldbook_hints: &[String],
) -> TheaterUniversalTheme {
    const XIANXIA_KW: &[&str] = &[
        "修仙", "仙侠", "武侠", "古风", "古代", "宗门", "灵气", "灵力", "筑基", "金丹", "元婴",
        "化神", "渡劫", "飞升", "丹药", "灵石", "法宝", "剑修", "道友", "仙子", "师尊", "师兄",
        "师姐", "魔尊", "江湖", "门派", "朝堂", "宫廷", "皇宫", "王府", "陛下", "娘娘", "客栈",
        "书院", "仙途", "仙门", "道侣", "xianxia", "wuxia", "cultivation",
    ];
    const FANTASY_KW: &[&str] = &[
        "西幻", "奇幻", "魔法", "魔力", "魔导", "精灵", "矮人", "魔王", "勇者", "骑士", "圣殿",
        "教会", "圣女", "龙族", "龙裔", "巨龙", "地下城", "迷宫", "冒险者", "公会", "炼金",
        "巫师", "魔女", "法师", "吟游诗人", "剑与魔法", "异世界", "王国", "帝国", "公爵",
        "伯爵", "魔物", "魔兽", "法杖", "魔药", "fantasy", "magic", "mage", "wizard", "witch",
        "elf", "dragon", "dungeon", "guild", "knight", "isekai",
    ];
    const MODERN_KW: &[&str] = &[
        "现代", "都市", "校园", "大学", "高中", "职场", "公司", "总裁", "手机", "微信", "地铁",
        "公寓", "咖啡厅", "咖啡馆", "医院", "警察", "侦探", "赛博", "科幻", "机甲", "星际",
        "娱乐圈", "偶像", "直播", "酒吧", "便利店", "写字楼", "日常", "modern", "urban", "campus",
        "office", "cyberpunk", "sci-fi", "contemporary", "slice of life",
    ];

    let name_lc = card_name.to_ascii_lowercase();
    let tags_lc: Vec<String> = tags.iter().map(|t| t.to_ascii_lowercase()).collect();
    let desc_lc: String = desc.chars().take(4000).collect::<String>().to_ascii_lowercase();
    let hints_lc: String = worldbook_hints
        .iter()
        .take(24)
        .map(|h| h.chars().take(320).collect::<String>())
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase();

    let score = |keywords: &[&str]| -> i32 {
        let mut pts = 0i32;
        for &kw in keywords {
            if name_lc.contains(kw) {
                pts += 2;
            }
            for tag in &tags_lc {
                if tag.contains(kw) {
                    pts += 3;
                }
            }
            if desc_lc.contains(kw) {
                pts += 1;
            }
            if hints_lc.contains(kw) {
                pts += 1;
            }
        }
        pts
    };

    let xianxia_score = score(XIANXIA_KW);
    let fantasy_score = score(FANTASY_KW);
    let modern_score = score(MODERN_KW);

    if xianxia_score > fantasy_score && xianxia_score > modern_score && xianxia_score > 0 {
        TheaterUniversalTheme::Xianxia
    } else if fantasy_score > xianxia_score && fantasy_score > modern_score && fantasy_score > 0 {
        TheaterUniversalTheme::Fantasy
    } else if xianxia_score == fantasy_score && xianxia_score > modern_score && xianxia_score > 0 {
        TheaterUniversalTheme::Xianxia
    } else {
        TheaterUniversalTheme::Modern
    }
}

fn strip_think_tags_simple(raw: &str) -> String {
    let mut text = raw.to_string();
    for (open, close) in [
        ("<think>", "</think>"),
        ("<thinking>", "</thinking>"),
        ("<thought>", "</thought>"),
    ] {
        loop {
            let lower = text.to_ascii_lowercase();
            let Some(start) = lower.find(open) else {
                break;
            };
            if let Some(rel_end) = lower[start..].find(close) {
                let end = start + rel_end + close.len();
                text.replace_range(start..end, "");
            } else {
                text.truncate(start);
                break;
            }
        }
    }
    text
}

fn extract_balanced_json_objects(raw: &str) -> Vec<&str> {
    let bytes = raw.as_bytes();
    let mut results = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] != b'{' {
            i += 1;
            continue;
        }
        let start = i;
        let mut depth = 0usize;
        let mut in_str = false;
        let mut escaped = false;
        let mut found_end = None;
        while i < bytes.len() {
            let b = bytes[i];
            if in_str {
                if escaped {
                    escaped = false;
                } else if b == b'\\' {
                    escaped = true;
                } else if b == b'"' {
                    in_str = false;
                }
            } else {
                match b {
                    b'"' => in_str = true,
                    b'{' => depth += 1,
                    b'}' => {
                        depth = depth.saturating_sub(1);
                        if depth == 0 {
                            found_end = Some(i);
                            break;
                        }
                    }
                    _ => {}
                }
            }
            i += 1;
        }
        if let Some(end) = found_end {
            results.push(&raw[start..=end]);
            i = end + 1;
        } else {
            break;
        }
    }
    results
}

/// Robustly extract and deserialize a `TheaterUniversalStatePatch` from LLM output,
/// tolerating `<think>` blocks, markdown code fences, and surrounding prose.
pub fn parse_universal_state_patch(raw: &str) -> Result<TheaterUniversalStatePatch, String> {
    let cleaned = strip_think_tags_simple(raw);
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        return Err("Empty universal state patch response".into());
    }

    // 1. Direct parse after stripping optional outer code fence.
    let unfenced = if trimmed.starts_with("```") {
        let after_header = trimmed
            .find('\n')
            .map(|idx| &trimmed[idx + 1..])
            .unwrap_or(trimmed);
        after_header
            .rfind("```")
            .map(|idx| after_header[..idx].trim())
            .unwrap_or(after_header.trim())
    } else {
        trimmed
    };

    if let Ok(patch) = serde_json::from_str::<TheaterUniversalStatePatch>(unfenced) {
        return Ok(patch);
    }

    // 2. Extract balanced top-level `{...}` blocks (tolerating prose around JSON or code fences).
    let mut last_err = String::new();
    for candidate in extract_balanced_json_objects(trimmed) {
        match serde_json::from_str::<TheaterUniversalStatePatch>(candidate) {
            Ok(patch) => return Ok(patch),
            Err(err) => last_err = err.to_string(),
        }
    }

    if last_err.is_empty() {
        Err("No valid JSON object found in universal state patch response".into())
    } else {
        Err(format!("Failed to parse universal state patch JSON: {last_err}"))
    }
}

pub(crate) fn non_empty_trimmed(opt: Option<&str>) -> Option<&str> {
    opt.map(str::trim).filter(|s| !s.is_empty())
}

fn overwrite_if_non_empty(slot: &mut String, incoming: Option<&str>) -> bool {
    let Some(val) = non_empty_trimmed(incoming) else {
        return false;
    };
    if slot == val {
        return false;
    }
    *slot = val.to_string();
    true
}

pub(crate) fn normalize_location_kind(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "region" | "area" | "zone" | "world" | "city" | "district" => "region".into(),
        "building" | "house" | "manor" | "shop" | "inn" | "tower" | "sect" => "building".into(),
        "landmark" | "plaza" | "bridge" | "street" | "park" => "landmark".into(),
        _ => "room".into(),
    }
}

pub(crate) fn deterministic_slug_id(prefix: &str, seed: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in seed.trim().to_ascii_lowercase().as_bytes() {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    let ascii: String = seed
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .take(20)
        .collect::<String>()
        .to_ascii_lowercase();
    if ascii.is_empty() {
        format!("{prefix}_{:08x}", hash & 0xffff_ffff)
    } else {
        format!("{prefix}_{ascii}_{:04x}", hash & 0xffff)
    }
}

pub(crate) fn push_unique_ci(vec: &mut Vec<String>, item: &str) -> bool {
    let trimmed = item.trim();
    if trimmed.is_empty() {
        return false;
    }
    if vec.iter().any(|existing| existing.eq_ignore_ascii_case(trimmed)) {
        return false;
    }
    vec.push(trimmed.to_string());
    true
}

pub(crate) fn remove_ci(vec: &mut Vec<String>, item: &str) -> bool {
    let trimmed = item.trim();
    if trimmed.is_empty() {
        return false;
    }
    let before = vec.len();
    vec.retain(|existing| !existing.eq_ignore_ascii_case(trimmed));
    vec.len() < before
}

pub(crate) fn find_location_index(
    locations: &[TheaterUniversalLocationNode],
    id: Option<&str>,
    name: Option<&str>,
) -> Option<usize> {
    if let Some(lid) = non_empty_trimmed(id) {
        if let Some(idx) = locations
            .iter()
            .position(|l| l.id.eq_ignore_ascii_case(lid))
        {
            return Some(idx);
        }
    }
    if let Some(lname) = non_empty_trimmed(name) {
        if let Some(idx) = locations
            .iter()
            .position(|l| l.name.eq_ignore_ascii_case(lname))
        {
            return Some(idx);
        }
    }
    None
}

pub(crate) fn find_character_index(
    characters: &[TheaterUniversalCharacterState],
    id: Option<&str>,
    name: Option<&str>,
) -> Option<usize> {
    if let Some(cid) = non_empty_trimmed(id) {
        if let Some(idx) = characters
            .iter()
            .position(|c| c.id.eq_ignore_ascii_case(cid))
        {
            return Some(idx);
        }
    }
    if let Some(cname) = non_empty_trimmed(name) {
        if let Some(idx) = characters
            .iter()
            .position(|c| c.name.eq_ignore_ascii_case(cname))
        {
            return Some(idx);
        }
    }
    None
}

pub(crate) fn find_relationship_index(
    relationships: &[TheaterUniversalRelationship],
    id: Option<&str>,
    source_name: Option<&str>,
    target_name: Option<&str>,
) -> Option<usize> {
    if let Some(rid) = non_empty_trimmed(id) {
        if let Some(idx) = relationships
            .iter()
            .position(|r| r.id.eq_ignore_ascii_case(rid))
        {
            return Some(idx);
        }
    }
    if let (Some(src), Some(tgt)) = (
        non_empty_trimmed(source_name),
        non_empty_trimmed(target_name),
    ) {
        if let Some(idx) = relationships.iter().position(|r| {
            r.source_name.eq_ignore_ascii_case(src) && r.target_name.eq_ignore_ascii_case(tgt)
        }) {
            return Some(idx);
        }
        if let Some(idx) = relationships.iter().position(|r| {
            r.source_name.eq_ignore_ascii_case(tgt) && r.target_name.eq_ignore_ascii_case(src)
        }) {
            return Some(idx);
        }
    }
    None
}

pub(crate) fn find_commitment_index(
    commitments: &[TheaterUniversalCommitment],
    id: Option<&str>,
    title: Option<&str>,
) -> Option<usize> {
    if let Some(cid) = non_empty_trimmed(id) {
        if let Some(idx) = commitments
            .iter()
            .position(|c| c.id.eq_ignore_ascii_case(cid))
        {
            return Some(idx);
        }
    }
    if let Some(ctitle) = non_empty_trimmed(title) {
        if let Some(idx) = commitments
            .iter()
            .position(|c| c.title.eq_ignore_ascii_case(ctitle))
        {
            return Some(idx);
        }
    }
    None
}

fn normalize_match_text(raw: &str) -> String {
    raw.chars()
        .filter(|c| {
            !c.is_whitespace()
                && !matches!(
                    c,
                    '，' | '。' | '、' | '：' | '；' | '！' | '？' | '（' | '）' | '(' | ')'
                        | '「' | '」' | '『' | '』' | '《' | '》' | '"' | '\'' | '“' | '”'
                        | '‘' | '’' | '·' | '-' | '_' | ',' | '.' | ':' | ';' | '!' | '?'
                )
        })
        .flat_map(|c| c.to_lowercase())
        .collect()
}

fn has_shared_core_substring(a: &str, b: &str, min_chars: usize) -> bool {
    let a_chars: Vec<char> = a.chars().collect();
    if a_chars.len() < min_chars || b.chars().count() < min_chars {
        return false;
    }
    for win in a_chars.windows(min_chars) {
        let sub: String = win.iter().collect();
        if b.contains(&sub) {
            return true;
        }
    }
    false
}

/// Automatically prune legacy `relationships[].promises` strings that match a commitment
/// transitioning to `Fulfilled | Broken | Cancelled` so `@D2` never emits a zombie promise
/// alongside `[已履约]` / `[已违约]` / `[已取消]`.
pub(crate) fn reconcile_closed_commitment_legacy_promises(
    relationships: &mut [TheaterUniversalRelationship],
    commitment: &TheaterUniversalCommitment,
) -> usize {
    if !commitment.status.is_closed() {
        return 0;
    }
    let norm_title = normalize_match_text(&commitment.title);
    if norm_title.chars().count() < 2 {
        return 0;
    }
    let mut removed = 0usize;
    for rel in relationships.iter_mut() {
        let party_matches = commitment.parties.is_empty()
            || commitment.parties.iter().any(|p| {
                rel.source_name.eq_ignore_ascii_case(p)
                    || rel.target_name.eq_ignore_ascii_case(p)
            });
        if !party_matches {
            continue;
        }
        let before = rel.promises.len();
        rel.promises.retain(|promise| {
            let norm_p = normalize_match_text(promise);
            if norm_p.chars().count() < 2 {
                return true;
            }
            let direct_hit = norm_p.contains(&norm_title) || norm_title.contains(&norm_p);
            let core_hit = has_shared_core_substring(&norm_title, &norm_p, 3);
            !(direct_hit || core_hit)
        });
        removed += before.saturating_sub(rel.promises.len());
    }
    removed
}

/// Non-destructively merge an incremental `TheaterUniversalStatePatch` into `state`.
///
/// Only non-empty / `Some(...)` fields overwrite existing values; untouched outfit slots,
/// body details, location descriptions/details, promises, and off-screen rooms/characters
/// are always preserved. Returns the number of applied field/record mutations.
pub fn apply_universal_state_patch(
    state: &mut TheaterUniversalWorldState,
    patch: &TheaterUniversalStatePatch,
    now_ts: u64,
) -> usize {
    apply_universal_state_patch_with_node(state, patch, now_ts, None)
}

/// Variant of `apply_universal_state_patch` that also stamps deterministic Rust provenance
/// (`origin_node_id` on insert — immutable thereafter — and `updated_node_id` on every
/// commitment/epistemic mutation) from `source_node_id`.
pub fn apply_universal_state_patch_with_node(
    state: &mut TheaterUniversalWorldState,
    patch: &TheaterUniversalStatePatch,
    now_ts: u64,
    source_node_id: Option<&str>,
) -> usize {
    let source_node = non_empty_trimmed(source_node_id).map(ToOwned::to_owned);
    let mut changes = 0usize;

    // 1. Locations (nodes first, then bidirectional links once all nodes exist).
    let mut pending_connections: Vec<(String, Vec<String>)> = Vec::new();
    for loc_patch in &patch.locations {
        let patch_id = non_empty_trimmed(loc_patch.id.as_deref());
        let patch_name = non_empty_trimmed(loc_patch.name.as_deref());
        if patch_id.is_none() && patch_name.is_none() {
            continue;
        }
        let idx = if let Some(existing_idx) =
            find_location_index(&state.locations, patch_id, patch_name)
        {
            existing_idx
        } else {
            let new_name = patch_name
                .or(patch_id)
                .unwrap_or("未命名地点")
                .to_string();
            let new_id = patch_id
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| deterministic_slug_id("loc", &new_name));
            let visited = loc_patch.visited.unwrap_or(true);
            state.locations.push(TheaterUniversalLocationNode {
                id: new_id,
                name: new_name,
                parent_id: None,
                kind: loc_patch
                    .kind
                    .as_deref()
                    .map(normalize_location_kind)
                    .unwrap_or_else(default_location_kind),
                connected_to: Vec::new(),
                persistent_desc: String::new(),
                persistent_details: Vec::new(),
                visited,
                last_visited_at: if visited { Some(now_ts) } else { None },
            });
            changes += 1;
            state.locations.len() - 1
        };

        let node_id = state.locations[idx].id.clone();
        {
            let node = &mut state.locations[idx];
            if overwrite_if_non_empty(&mut node.name, patch_name) {
                changes += 1;
            }
            if let Some(pid) = non_empty_trimmed(loc_patch.parent_id.as_deref()) {
                if !pid.eq_ignore_ascii_case(&node.id)
                    && node.parent_id.as_deref() != Some(pid)
                {
                    node.parent_id = Some(pid.to_string());
                    changes += 1;
                }
            }
            if let Some(raw_kind) = non_empty_trimmed(loc_patch.kind.as_deref()) {
                let norm = normalize_location_kind(raw_kind);
                if node.kind != norm {
                    node.kind = norm;
                    changes += 1;
                }
            }
            if overwrite_if_non_empty(&mut node.persistent_desc, loc_patch.persistent_desc.as_deref()) {
                changes += 1;
            }
            for detail in &loc_patch.append_details {
                if push_unique_ci(&mut node.persistent_details, detail) {
                    changes += 1;
                }
            }
            for detail in &loc_patch.remove_details {
                if remove_ci(&mut node.persistent_details, detail) {
                    changes += 1;
                }
            }
            if let Some(v) = loc_patch.visited {
                if node.visited != v {
                    node.visited = v;
                    changes += 1;
                }
                if v {
                    node.last_visited_at = Some(now_ts);
                }
            }
        }
        if !loc_patch.connect_to.is_empty() {
            pending_connections.push((node_id, loc_patch.connect_to.clone()));
        }
    }

    // Resolve `parent_id` if it referred to a parent location's `name` instead of `id`.
    let loc_id_name_pairs: Vec<(String, String)> = state
        .locations
        .iter()
        .map(|l| (l.id.clone(), l.name.clone()))
        .collect();
    for node in &mut state.locations {
        if let Some(ref pid) = node.parent_id {
            let matches_id = loc_id_name_pairs
                .iter()
                .any(|(id, _)| id.eq_ignore_ascii_case(pid));
            if !matches_id {
                if let Some((resolved_id, _)) = loc_id_name_pairs
                    .iter()
                    .find(|(_, name)| name.eq_ignore_ascii_case(pid))
                {
                    if !resolved_id.eq_ignore_ascii_case(&node.id) {
                        node.parent_id = Some(resolved_id.clone());
                    }
                }
            }
        }
    }

    // Apply bidirectional connections for locations.
    for (src_id, targets) in pending_connections {
        for raw_target in targets {
            let target_trim = raw_target.trim();
            if target_trim.is_empty() {
                continue;
            }
            let target_idx = find_location_index(
                &state.locations,
                Some(target_trim),
                Some(target_trim),
            );
            let canonical_target_id = target_idx
                .map(|i| state.locations[i].id.clone())
                .unwrap_or_else(|| target_trim.to_string());
            if canonical_target_id.eq_ignore_ascii_case(&src_id) {
                continue;
            }
            if let Some(src_idx) =
                find_location_index(&state.locations, Some(&src_id), None)
            {
                if push_unique_ci(&mut state.locations[src_idx].connected_to, &canonical_target_id) {
                    changes += 1;
                }
            }
            if let Some(t_idx) = target_idx {
                if push_unique_ci(&mut state.locations[t_idx].connected_to, &src_id) {
                    changes += 1;
                }
            }
        }
    }

    // 2. Scene state & auto-stub location guarantee.
    let mut events_to_add: Vec<TheaterUniversalEventPatch> = Vec::new();
    let mut patch_loc_id: Option<String> = None;
    let mut patch_loc_name: Option<String> = None;
    if let Some(scene_patch) = &patch.scene {
        if overwrite_if_non_empty(&mut state.scene.time_label, scene_patch.time_label.as_deref()) {
            changes += 1;
        }
        if overwrite_if_non_empty(
            &mut state.scene.weather_label,
            scene_patch.weather_label.as_deref(),
        ) {
            changes += 1;
        }
        if overwrite_if_non_empty(&mut state.scene.atmosphere, scene_patch.atmosphere.as_deref()) {
            changes += 1;
        }
        patch_loc_id = non_empty_trimmed(scene_patch.current_location_id.as_deref())
            .map(ToOwned::to_owned);
        patch_loc_name = non_empty_trimmed(scene_patch.current_location_name.as_deref())
            .map(ToOwned::to_owned);
        if overwrite_if_non_empty(&mut state.scene.current_location_id, patch_loc_id.as_deref()) {
            changes += 1;
        }
        if overwrite_if_non_empty(
            &mut state.scene.current_location_name,
            patch_loc_name.as_deref(),
        ) {
            changes += 1;
        }
        events_to_add.extend(scene_patch.add_events.iter().cloned());
    }
    events_to_add.extend(patch.add_events.iter().cloned());

    // Reconcile current location with `state.locations` and auto-create a stub if absent.
    // When a patch changes ONLY `currentLocationName` (without specifying `currentLocationId`),
    // resolve strictly by the new name so a stale previous `current_location_id` does not mask
    // moving into a different or brand-new room.
    let (lookup_id, lookup_name) = match (patch_loc_id.as_deref(), patch_loc_name.as_deref()) {
        (None, Some(new_name)) => (None, Some(new_name.to_string())),
        (Some(new_id), None) => (Some(new_id.to_string()), None),
        (Some(new_id), Some(new_name)) => (Some(new_id.to_string()), Some(new_name.to_string())),
        (None, None) => (
            non_empty_trimmed(Some(state.scene.current_location_id.as_str()))
                .map(ToOwned::to_owned),
            non_empty_trimmed(Some(state.scene.current_location_name.as_str()))
                .map(ToOwned::to_owned),
        ),
    };
    if lookup_id.is_some() || lookup_name.is_some() {
        if let Some(existing_idx) = find_location_index(
            &state.locations,
            lookup_id.as_deref(),
            lookup_name.as_deref(),
        ) {
            let loc = &mut state.locations[existing_idx];
            loc.visited = true;
            loc.last_visited_at = Some(now_ts);
            state.scene.current_location_id = loc.id.clone();
            if patch_loc_name.is_none() || state.scene.current_location_name.trim().is_empty() {
                state.scene.current_location_name = loc.name.clone();
            }
        } else {
            let stub_name = lookup_name
                .clone()
                .or_else(|| lookup_id.clone())
                .unwrap_or_else(|| "当前地点".into());
            let stub_id = lookup_id
                .clone()
                .unwrap_or_else(|| deterministic_slug_id("loc", &stub_name));
            state.scene.current_location_id = stub_id.clone();
            state.scene.current_location_name = stub_name.clone();
            state.locations.push(TheaterUniversalLocationNode {
                id: stub_id,
                name: stub_name,
                parent_id: None,
                kind: default_location_kind(),
                connected_to: Vec::new(),
                persistent_desc: String::new(),
                persistent_details: Vec::new(),
                visited: true,
                last_visited_at: Some(now_ts),
            });
            changes += 1;
        }
    }

    // 3. Characters (non-destructive partial merge).
    for ch_patch in &patch.characters {
        let patch_id = non_empty_trimmed(ch_patch.id.as_deref());
        let patch_name = non_empty_trimmed(ch_patch.name.as_deref());
        if patch_id.is_none() && patch_name.is_none() {
            continue;
        }
        let idx = if let Some(existing_idx) =
            find_character_index(&state.characters, patch_id, patch_name)
        {
            existing_idx
        } else {
            let new_name = patch_name
                .or(patch_id)
                .unwrap_or("未命名角色")
                .to_string();
            let new_id = patch_id
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| deterministic_slug_id("char", &new_name));
            state.characters.push(TheaterUniversalCharacterState {
                id: new_id,
                name: new_name,
                present: ch_patch.present.unwrap_or(true),
                ..Default::default()
            });
            changes += 1;
            state.characters.len() - 1
        };

        let ch = &mut state.characters[idx];
        if overwrite_if_non_empty(&mut ch.name, patch_name) {
            changes += 1;
        }
        if let Some(pres) = ch_patch.present {
            if ch.present != pres {
                ch.present = pres;
                changes += 1;
            }
        }
        if overwrite_if_non_empty(&mut ch.location_id, ch_patch.location_id.as_deref()) {
            changes += 1;
        }
        if overwrite_if_non_empty(&mut ch.location_name, ch_patch.location_name.as_deref()) {
            changes += 1;
        }
        if overwrite_if_non_empty(&mut ch.mood, ch_patch.mood.as_deref()) {
            changes += 1;
        }
        if overwrite_if_non_empty(&mut ch.outfit_outer, ch_patch.outfit_outer.as_deref()) {
            changes += 1;
        }
        if overwrite_if_non_empty(&mut ch.outfit_inner, ch_patch.outfit_inner.as_deref()) {
            changes += 1;
        }
        if overwrite_if_non_empty(
            &mut ch.outfit_accessories,
            ch_patch.outfit_accessories.as_deref(),
        ) {
            changes += 1;
        }
        if overwrite_if_non_empty(
            &mut ch.outfit_condition,
            ch_patch.outfit_condition.as_deref(),
        ) {
            changes += 1;
        }
        if overwrite_if_non_empty(&mut ch.body_posture, ch_patch.body_posture.as_deref()) {
            changes += 1;
        }
        if overwrite_if_non_empty(&mut ch.body_condition, ch_patch.body_condition.as_deref()) {
            changes += 1;
        }
        for item in &ch_patch.add_inventory {
            if push_unique_ci(&mut ch.inventory, item) {
                changes += 1;
            }
        }
        for item in &ch_patch.remove_inventory {
            if remove_ci(&mut ch.inventory, item) {
                changes += 1;
            }
        }
        for (stat_k, stat_v) in &ch_patch.theme_stats {
            let k = stat_k.trim();
            let v = stat_v.trim();
            if k.is_empty() || v.is_empty() {
                continue;
            }
            if ch.theme_stats.get(k).map(String::as_str) != Some(v) {
                ch.theme_stats.insert(k.to_string(), v.to_string());
                changes += 1;
            }
        }

        // Anchor present characters without an explicit location onto the current scene location,
        // or resolve `location_id` <-> `location_name` against known locations.
        if ch.present && ch.location_id.trim().is_empty() && ch.location_name.trim().is_empty() {
            if !state.scene.current_location_id.trim().is_empty() {
                ch.location_id = state.scene.current_location_id.clone();
            }
            if !state.scene.current_location_name.trim().is_empty() {
                ch.location_name = state.scene.current_location_name.clone();
            }
        } else if let Some(loc_idx) = find_location_index(
            &state.locations,
            non_empty_trimmed(Some(ch.location_id.as_str())),
            non_empty_trimmed(Some(ch.location_name.as_str())),
        ) {
            if ch.location_id.trim().is_empty() {
                ch.location_id = state.locations[loc_idx].id.clone();
            }
            if ch.location_name.trim().is_empty() {
                ch.location_name = state.locations[loc_idx].name.clone();
            }
        }
    }

    // 4. Relationships (non-destructive merge by id or participant pair).
    for rel_patch in &patch.relationships {
        let patch_id = non_empty_trimmed(rel_patch.id.as_deref());
        let src = non_empty_trimmed(rel_patch.source_name.as_deref());
        let tgt = non_empty_trimmed(rel_patch.target_name.as_deref());
        if patch_id.is_none() && (src.is_none() || tgt.is_none()) {
            continue;
        }
        let idx = if let Some(existing_idx) =
            find_relationship_index(&state.relationships, patch_id, src, tgt)
        {
            existing_idx
        } else {
            let s_name = src.unwrap_or("未知").to_string();
            let t_name = tgt.unwrap_or("未知").to_string();
            let new_id = patch_id
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| deterministic_slug_id("rel", &format!("{s_name}_{t_name}")));
            state.relationships.push(TheaterUniversalRelationship {
                id: new_id,
                source_name: s_name,
                target_name: t_name,
                ..Default::default()
            });
            changes += 1;
            state.relationships.len() - 1
        };

        let rel = &mut state.relationships[idx];
        if overwrite_if_non_empty(&mut rel.role_label, rel_patch.role_label.as_deref()) {
            changes += 1;
        }
        if overwrite_if_non_empty(&mut rel.address_term, rel_patch.address_term.as_deref()) {
            changes += 1;
        }
        if let Some(v) = rel_patch.affinity {
            if rel.affinity != Some(v) {
                rel.affinity = Some(v);
                changes += 1;
            }
        }
        if let Some(v) = rel_patch.trust {
            if rel.trust != Some(v) {
                rel.trust = Some(v);
                changes += 1;
            }
        }
        if let Some(v) = rel_patch.tension {
            if rel.tension != Some(v) {
                rel.tension = Some(v);
                changes += 1;
            }
        }
        if overwrite_if_non_empty(&mut rel.summary, rel_patch.summary.as_deref()) {
            changes += 1;
        }
        for p in &rel_patch.add_promises {
            if push_unique_ci(&mut rel.promises, p) {
                changes += 1;
            }
        }
        for p in &rel_patch.remove_promises {
            if remove_ci(&mut rel.promises, p) {
                changes += 1;
            }
        }
    }

    // 5. Recent events (deduped by summary, capped to 16 newest).
    for (idx, ev) in events_to_add.into_iter().enumerate() {
        let summary = ev.summary.trim().to_string();
        if summary.is_empty() {
            continue;
        }
        if state
            .scene
            .recent_events
            .iter()
            .any(|existing| existing.summary.trim().eq_ignore_ascii_case(&summary))
        {
            continue;
        }
        let id = non_empty_trimmed(ev.id.as_deref())
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| format!("evt_{now_ts}_{idx}"));
        let time_label = non_empty_trimmed(ev.time_label.as_deref())
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| state.scene.time_label.clone());
        let location_name = non_empty_trimmed(ev.location_name.as_deref())
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| state.scene.current_location_name.clone());
        let mut participants = Vec::new();
        for p in ev.participants {
            push_unique_ci(&mut participants, &p);
        }
        state.scene.recent_events.push(TheaterUniversalEventRecord {
            id,
            time_label,
            location_name,
            summary,
            participants,
        });
        changes += 1;
    }
    if state.scene.recent_events.len() > MAX_RECENT_EVENTS {
        let excess = state.scene.recent_events.len() - MAX_RECENT_EVENTS;
        state.scene.recent_events.drain(..excess);
    }

    // 6. Structured Commitments & Epistemic Views (with deterministic provenance + legacy promise pruning).
    let mut closed_commitments_to_reconcile: Vec<TheaterUniversalCommitment> = Vec::new();
    for cmt_patch in &patch.commitments {
        let patch_id = non_empty_trimmed(cmt_patch.id.as_deref());
        let patch_title = non_empty_trimmed(cmt_patch.title.as_deref());
        if patch_id.is_none() && patch_title.is_none() {
            continue;
        }
        let existing_idx = find_commitment_index(&state.commitments, patch_id, patch_title);
        if cmt_patch.remove {
            if let Some(idx) = existing_idx {
                state.commitments.remove(idx);
                changes += 1;
            }
            continue;
        }

        let (idx, newly_created) = if let Some(i) = existing_idx {
            (i, false)
        } else {
            let new_title = patch_title
                .or(patch_id)
                .unwrap_or("未命名约定")
                .to_string();
            let new_id = patch_id
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| deterministic_slug_id("cmt", &new_title));
            state.commitments.push(TheaterUniversalCommitment {
                id: new_id,
                title: new_title,
                detail: String::new(),
                deadline: String::new(),
                status: cmt_patch.status.unwrap_or_default(),
                status_note: String::new(),
                parties: Vec::new(),
                origin_node_id: source_node.clone(),
                updated_node_id: source_node.clone(),
                epistemic: Vec::new(),
            });
            changes += 1;
            (state.commitments.len() - 1, true)
        };

        let cmt = &mut state.commitments[idx];
        let mut cmt_mutated = newly_created;
        if overwrite_if_non_empty(&mut cmt.title, patch_title) {
            changes += 1;
            cmt_mutated = true;
        }
        if overwrite_if_non_empty(&mut cmt.detail, cmt_patch.detail.as_deref()) {
            changes += 1;
            cmt_mutated = true;
        }
        if overwrite_if_non_empty(&mut cmt.deadline, cmt_patch.deadline.as_deref()) {
            changes += 1;
            cmt_mutated = true;
        }
        if let Some(st) = cmt_patch.status {
            if cmt.status != st {
                cmt.status = st;
                changes += 1;
                cmt_mutated = true;
            }
        }
        if overwrite_if_non_empty(&mut cmt.status_note, cmt_patch.status_note.as_deref()) {
            changes += 1;
            cmt_mutated = true;
        }
        for party in &cmt_patch.parties {
            if push_unique_ci(&mut cmt.parties, party) {
                changes += 1;
                cmt_mutated = true;
            }
        }
        for ep_patch in &cmt_patch.epistemic_upsert {
            let actor = ep_patch.actor.trim();
            if actor.is_empty() {
                continue;
            }
            if let Some(ep) = cmt
                .epistemic
                .iter_mut()
                .find(|e| e.actor.eq_ignore_ascii_case(actor))
            {
                let mut ep_mutated = false;
                if let Some(lvl) = ep_patch.level {
                    if ep.level != lvl {
                        ep.level = lvl;
                        ep_mutated = true;
                    }
                }
                if overwrite_if_non_empty(&mut ep.source, ep_patch.source.as_deref()) {
                    ep_mutated = true;
                }
                if overwrite_if_non_empty(&mut ep.known_detail, ep_patch.known_detail.as_deref()) {
                    ep_mutated = true;
                }
                if ep_patch.clear_blind_spot {
                    if !ep.blind_spot.is_empty() {
                        ep.blind_spot.clear();
                        ep_mutated = true;
                    }
                } else if overwrite_if_non_empty(&mut ep.blind_spot, ep_patch.blind_spot.as_deref())
                {
                    ep_mutated = true;
                }
                if ep_mutated {
                    if let Some(ref sn) = source_node {
                        ep.updated_node_id = Some(sn.clone());
                    }
                    changes += 1;
                    cmt_mutated = true;
                }
            } else {
                let blind_spot = if ep_patch.clear_blind_spot {
                    String::new()
                } else {
                    non_empty_trimmed(ep_patch.blind_spot.as_deref())
                        .unwrap_or("")
                        .to_string()
                };
                cmt.epistemic.push(TheaterEpistemicView {
                    actor: actor.to_string(),
                    level: ep_patch.level.unwrap_or_default(),
                    source: non_empty_trimmed(ep_patch.source.as_deref())
                        .unwrap_or("")
                        .to_string(),
                    known_detail: non_empty_trimmed(ep_patch.known_detail.as_deref())
                        .unwrap_or("")
                        .to_string(),
                    blind_spot,
                    updated_node_id: source_node.clone(),
                });
                changes += 1;
                cmt_mutated = true;
            }
        }
        if cmt_mutated {
            if let Some(ref sn) = source_node {
                cmt.updated_node_id = Some(sn.clone());
            }
        }
        if cmt.status.is_closed() {
            closed_commitments_to_reconcile.push(cmt.clone());
        }
    }
    for closed in &closed_commitments_to_reconcile {
        changes += reconcile_closed_commitment_legacy_promises(&mut state.relationships, closed);
    }

    if changes > 0 {
        state.last_updated_at = Some(now_ts);
    }
    changes
}

const MAX_D2_ACTIVE_COMMITMENTS: usize = 6;
const MAX_D2_CLOSED_COMMITMENTS: usize = 2;

pub fn is_player_actor(name: &str, player_name: Option<&str>) -> bool {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return false;
    }
    if let Some(pn) = non_empty_trimmed(player_name) {
        if trimmed.eq_ignore_ascii_case(pn) {
            return true;
        }
    }
    matches!(
        trimmed.to_ascii_lowercase().as_str(),
        "玩家" | "用户" | "你" | "旅人" | "主角" | "player" | "user" | "protagonist"
    )
}

pub fn present_non_player_actors(
    state: &TheaterUniversalWorldState,
    player_name: Option<&str>,
) -> Vec<String> {
    state
        .characters
        .iter()
        .filter(|c| {
            c.present
                && !c.name.trim().is_empty()
                && !c.id.eq_ignore_ascii_case("player")
                && !is_player_actor(&c.name, player_name)
        })
        .map(|c| c.name.trim().to_string())
        .collect()
}

pub fn offscreen_character_names(
    state: &TheaterUniversalWorldState,
    player_name: Option<&str>,
) -> Vec<String> {
    state
        .characters
        .iter()
        .filter(|c| {
            !c.present
                && !c.name.trim().is_empty()
                && !c.id.eq_ignore_ascii_case("player")
                && !is_player_actor(&c.name, player_name)
        })
        .map(|c| c.name.trim().to_string())
        .collect()
}

pub fn actor_epistemic_view<'a>(
    commitment: &'a TheaterUniversalCommitment,
    actor: &str,
) -> Option<&'a TheaterEpistemicView> {
    let trimmed = actor.trim();
    if trimmed.is_empty() {
        return None;
    }
    commitment
        .epistemic
        .iter()
        .find(|e| e.actor.trim().eq_ignore_ascii_case(trimmed))
}

pub fn actor_epistemic_level(
    commitment: &TheaterUniversalCommitment,
    actor: &str,
) -> TheaterAwarenessLevel {
    if let Some(view) = actor_epistemic_view(commitment, actor) {
        return view.level;
    }
    if commitment
        .parties
        .iter()
        .any(|p| p.trim().eq_ignore_ascii_case(actor.trim()))
    {
        return TheaterAwarenessLevel::Known;
    }
    if !commitment.epistemic.is_empty() || !commitment.parties.is_empty() {
        TheaterAwarenessLevel::Unaware
    } else {
        TheaterAwarenessLevel::Known
    }
}

pub fn is_commitment_detail_concealed(
    commitment: &TheaterUniversalCommitment,
    present_npcs: &[String],
) -> bool {
    if present_npcs.is_empty() {
        return false;
    }
    !present_npcs
        .iter()
        .any(|npc| actor_epistemic_level(commitment, npc) == TheaterAwarenessLevel::Known)
}

pub fn is_commitment_completely_unaware(
    commitment: &TheaterUniversalCommitment,
    present_npcs: &[String],
) -> bool {
    if present_npcs.is_empty() {
        return false;
    }
    present_npcs
        .iter()
        .all(|npc| actor_epistemic_level(commitment, npc) == TheaterAwarenessLevel::Unaware)
}

fn is_generic_concealment_stopword(tok: &str) -> bool {
    matches!(
        tok.trim(),
        "天亮前"
            | "天亮"
            | "今晚"
            | "今夜"
            | "明日"
            | "明天"
            | "昨日"
            | "昨天"
            | "黄昏"
            | "深夜"
            | "午夜"
            | "位置"
            | "地点"
            | "细节"
            | "秘密"
            | "隐秘"
            | "约定"
            | "承诺"
            | "完全"
            | "不知"
            | "未知"
            | "藏匿"
            | "隐藏"
            | "玩家"
            | "旅人"
            | "用户"
            | "角色"
            | "时间"
            | "期限"
            | "相关"
    )
}

fn push_concealment_token(out: &mut Vec<String>, raw: &str) {
    let trimmed = raw.trim();
    if trimmed.chars().count() < 2 {
        return;
    }
    let mut push_filtered = |cand: &str| {
        let c = cand.trim();
        if c.chars().count() >= 2 && !is_generic_concealment_stopword(c) {
            push_unique_ci(out, c);
        }
    };
    push_filtered(trimmed);

    const PREFIXES: &[&str] = &[
        "隐藏于", "隐藏在", "藏匿于", "藏匿在", "藏于", "藏在", "放在", "置于", "位于", "收在",
        "埋在", "归还", "交还", "保管", "秘密", "隐秘",
    ];
    const SUFFIXES: &[&str] = &[
        "藏匿点", "藏匿处", "隐藏点", "的位置", "位置", "秘密", "的约定", "约定", "期限",
    ];
    const CLAUSE_SPLITTERS: &[&str] = &[
        "隐藏于", "隐藏在", "藏匿于", "藏匿在", "不知晓", "不知道", "藏于", "藏在", "放在",
        "置于", "位于", "收在", "埋在", "归还", "交还", "保管", "托付", "交付", "关于", "有关",
        "藏匿", "隐藏",
    ];

    let mut segments: Vec<String> = Vec::new();
    for seg in trimmed.split(|c: char| {
        c.is_whitespace()
            || matches!(
                c,
                '，' | '。' | '、' | '；' | '：' | '！' | '？' | '（' | '）' | '(' | ')' | '「'
                    | '」' | '的' | '与' | '和' | '及' | ',' | '.' | ';' | ':'
            )
    }) {
        let s = seg.trim();
        if s.chars().count() >= 2 {
            segments.push(s.to_string());
        }
    }

    // Split on common Chinese verb/locative delimiters so titles like "天亮前归还银怀表"
    // reliably yield object tokens like "银怀表".
    let mut expanded: Vec<String> = segments.clone();
    for seg in &segments {
        for &splitter in CLAUSE_SPLITTERS {
            if seg.contains(splitter) {
                for part in seg.split(splitter) {
                    let p = part.trim();
                    if p.chars().count() >= 2 {
                        expanded.push(p.to_string());
                    }
                }
            }
        }
    }

    for seg in expanded {
        let mut core = seg.as_str();
        push_filtered(core);
        for p in PREFIXES {
            if let Some(rest) = core.strip_prefix(p) {
                let r = rest.trim();
                push_filtered(r);
                core = r;
            }
        }
        for s in SUFFIXES {
            if let Some(rest) = core.strip_suffix(s) {
                let r = rest.trim();
                push_filtered(r);
                core = r;
            }
        }
    }
}

/// Extract sensitive detail/blind-spot tokens for commitments concealed from all currently
/// present non-player actors (used to filter `persistent_details`, player `inventory`, and
/// `@D1` `memory_tables` in `RestrictedPresent` mode).
pub fn collect_concealed_detail_tokens(
    state: &TheaterUniversalWorldState,
    player_name: Option<&str>,
) -> Vec<String> {
    let present_npcs = present_non_player_actors(state, player_name);
    if present_npcs.is_empty() {
        return Vec::new();
    }
    let mut tokens = Vec::new();
    for cmt in &state.commitments {
        if is_commitment_detail_concealed(cmt, &present_npcs) {
            push_concealment_token(&mut tokens, &cmt.detail);
            for npc in &present_npcs {
                if let Some(view) = actor_epistemic_view(cmt, npc) {
                    push_concealment_token(&mut tokens, &view.blind_spot);
                }
            }
        }
    }
    tokens
}

/// Extract title/topic tokens for commitments where ALL currently present non-player actors
/// are `Unaware`.
pub fn collect_unaware_commitment_tokens(
    state: &TheaterUniversalWorldState,
    player_name: Option<&str>,
) -> Vec<String> {
    let present_npcs = present_non_player_actors(state, player_name);
    if present_npcs.is_empty() {
        return Vec::new();
    }
    let mut tokens = Vec::new();
    for cmt in &state.commitments {
        if is_commitment_completely_unaware(cmt, &present_npcs) {
            push_concealment_token(&mut tokens, &cmt.title);
            push_concealment_token(&mut tokens, &cmt.detail);
        }
    }
    tokens
}

/// Return `origin_node_id`s of commitments where ALL currently present non-player actors
/// are `Unaware` (used by `collect_history_rag_candidates` in `RestrictedPresent` mode).
pub fn unaware_commitment_origin_node_ids(
    state: &TheaterUniversalWorldState,
    player_name: Option<&str>,
) -> Vec<String> {
    let present_npcs = present_non_player_actors(state, player_name);
    if present_npcs.is_empty() {
        return Vec::new();
    }
    let mut ids = Vec::new();
    for cmt in &state.commitments {
        if is_commitment_completely_unaware(cmt, &present_npcs) {
            if let Some(ref oid) = cmt.origin_node_id {
                push_unique_ci(&mut ids, oid);
            }
        }
    }
    ids
}

fn text_matches_any_token(text: &str, tokens: &[String]) -> bool {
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

fn sanitize_blind_spot_against_detail(blind_spot: &str, cmt_detail: &str) -> String {
    let bs = blind_spot.trim();
    if bs.is_empty() {
        return String::new();
    }
    let mut detail_tokens = Vec::new();
    push_concealment_token(&mut detail_tokens, cmt_detail);
    if detail_tokens.is_empty() {
        return bs.to_string();
    }
    // Sort longest first so longer substrings get replaced before shorter sub-tokens.
    detail_tokens.sort_by(|a, b| b.chars().count().cmp(&a.chars().count()));
    let mut sanitized = bs.to_string();
    for tok in &detail_tokens {
        if tok.chars().count() >= 2 && sanitized.contains(tok.as_str()) {
            sanitized = sanitized.replace(tok.as_str(), "隐秘位置/细节");
        }
    }
    sanitized
}

/// Format a bounded (`<= max_chars` chars) read-only summary of structured commitments and
/// epistemic views for cross-system handoff into `persona_analyzer` sidecars (0 extra LLM calls).
pub fn format_commitments_readonly_summary(
    state: &TheaterUniversalWorldState,
    max_chars: usize,
) -> String {
    if state.commitments.is_empty() || max_chars == 0 {
        return String::new();
    }
    let mut active: Vec<&TheaterUniversalCommitment> = state
        .commitments
        .iter()
        .filter(|c| !c.status.is_closed())
        .collect();
    if active.len() > MAX_D2_ACTIVE_COMMITMENTS {
        active = active[active.len() - MAX_D2_ACTIVE_COMMITMENTS..].to_vec();
    }
    let closed_all: Vec<&TheaterUniversalCommitment> = state
        .commitments
        .iter()
        .filter(|c| c.status.is_closed())
        .collect();
    let closed = if closed_all.len() > MAX_D2_CLOSED_COMMITMENTS {
        &closed_all[closed_all.len() - MAX_D2_CLOSED_COMMITMENTS..]
    } else {
        &closed_all[..]
    };

    let mut lines = Vec::new();
    for cmt in active.into_iter().chain(closed.iter().copied()) {
        let mut line = format!("- [{}] {}", cmt.status.tag_zh(), cmt.title.trim());
        if !cmt.deadline.trim().is_empty() {
            line.push_str(&format!("（期限：{}）", cmt.deadline.trim()));
        }
        if !cmt.epistemic.is_empty() {
            let eps: Vec<String> = cmt
                .epistemic
                .iter()
                .map(|ep| {
                    let lvl = match ep.level {
                        TheaterAwarenessLevel::Known => "已知",
                        TheaterAwarenessLevel::PartiallyInformed => "部分知情",
                        TheaterAwarenessLevel::Unaware => "未知",
                        TheaterAwarenessLevel::Misled => "误判",
                    };
                    format!("{}={lvl}", ep.actor.trim())
                })
                .collect();
            line.push_str(&format!("｜认知：{}", eps.join("、")));
        }
        lines.push(line);
    }

    let joined = lines.join("\n");
    if joined.chars().count() <= max_chars {
        joined
    } else {
        let keep = max_chars.saturating_sub(1);
        let clipped: String = joined.chars().take(keep).collect();
        format!("{}…", clipped.trim_end())
    }
}

/// Format a compact `@D2` system projection of the persistent world state (`Omniscient` mode).
///
/// Returns `None` when `state` has no meaningful world content.
pub fn format_universal_state_d2_projection(
    state: &TheaterUniversalWorldState,
    theme: TheaterUniversalTheme,
) -> Option<String> {
    format_universal_state_d2_projection_with_perspective(
        state,
        theme,
        TheaterNarrativePerspectiveMode::Omniscient,
        None,
    )
}

/// Perspective-aware `@D2` system projection of the persistent world state:
/// 1. Current time/weather/atmosphere + current location (and parent zone if `parent_id` set)
///    with `persistent_desc` and `persistent_details`;
/// 2. Present characters (`present == true`) full outfit/body/mood/inventory/theme_stats
///    plus matching relationships & promises;
/// 3. Structured commitments (up to 6 active + 2 recently closed with `[已履约]`/`[已延期]` tags)
///    and, under `RestrictedPresent`, `[当前在场角色认知边界]` + strict leak redaction;
/// 4. Off-screen characters (`present == false`) as 1-line location anchors only;
/// 5. Last 3 recent events (participant-filtered under `RestrictedPresent`).
pub fn format_universal_state_d2_projection_with_perspective(
    state: &TheaterUniversalWorldState,
    theme: TheaterUniversalTheme,
    perspective_mode: TheaterNarrativePerspectiveMode,
    player_name: Option<&str>,
) -> Option<String> {
    if state.is_empty_world() {
        return None;
    }

    let theme_label = match theme {
        TheaterUniversalTheme::Modern => "近现代",
        TheaterUniversalTheme::Xianxia => "古代修仙",
        TheaterUniversalTheme::Fantasy => "西幻奇幻",
        TheaterUniversalTheme::Auto => "通用",
    };

    let restricted = perspective_mode == TheaterNarrativePerspectiveMode::RestrictedPresent;
    let present_npcs = present_non_player_actors(state, player_name);
    let concealed_detail_tokens = if restricted {
        collect_concealed_detail_tokens(state, player_name)
    } else {
        Vec::new()
    };
    let unaware_tokens = if restricted {
        collect_unaware_commitment_tokens(state, player_name)
    } else {
        Vec::new()
    };
    let mut all_concealed_tokens = concealed_detail_tokens.clone();
    for tok in &unaware_tokens {
        push_unique_ci(&mut all_concealed_tokens, tok);
    }

    let mut sections: Vec<String> = Vec::new();
    let header_note = if restricted {
        format!(
            "[当前世界状态档案 · {theme_label} · 限制在场视角｜严禁让在场角色提及、暗示或猜中认知盲区中的场外秘密]"
        )
    } else {
        format!(
            "[当前世界状态档案 · {theme_label}｜请自然保持衣着、身体状态、房间陈设与人物位置前后连贯]"
        )
    };
    sections.push(header_note);

    // 1. Current scene + current location & parent zone persistent details.
    let mut scene_lines: Vec<String> = Vec::new();
    let mut env_parts: Vec<String> = Vec::new();
    if !state.scene.time_label.trim().is_empty() {
        env_parts.push(format!("时间：{}", state.scene.time_label.trim()));
    }
    if !state.scene.weather_label.trim().is_empty() {
        env_parts.push(format!("天气：{}", state.scene.weather_label.trim()));
    }
    if !state.scene.atmosphere.trim().is_empty() {
        env_parts.push(format!("氛围：{}", state.scene.atmosphere.trim()));
    }
    if !env_parts.is_empty() {
        scene_lines.push(env_parts.join("｜"));
    }

    let current_loc = find_location_index(
        &state.locations,
        non_empty_trimmed(Some(state.scene.current_location_id.as_str())),
        non_empty_trimmed(Some(state.scene.current_location_name.as_str())),
    )
    .map(|i| &state.locations[i]);

    let parent_loc = current_loc
        .and_then(|loc| non_empty_trimmed(loc.parent_id.as_deref()))
        .and_then(|pid| find_location_index(&state.locations, Some(pid), Some(pid)))
        .map(|i| &state.locations[i]);

    if let Some(loc) = current_loc {
        let loc_header = if let Some(parent) = parent_loc {
            format!("当前地点：{} > {}", parent.name, loc.name)
        } else {
            format!("当前地点：{}", loc.name)
        };
        scene_lines.push(loc_header);
        if !loc.persistent_desc.trim().is_empty()
            && !(restricted && text_matches_any_token(&loc.persistent_desc, &concealed_detail_tokens))
        {
            scene_lines.push(format!("环境陈设：{}", loc.persistent_desc.trim()));
        }
        let visible_details: Vec<&str> = loc
            .persistent_details
            .iter()
            .map(String::as_str)
            .filter(|d| !restricted || !text_matches_any_token(d, &all_concealed_tokens))
            .collect();
        if !visible_details.is_empty() {
            scene_lines.push(format!("留存细节：{}", visible_details.join("；")));
        }
        if let Some(parent) = parent_loc {
            if !parent.persistent_desc.trim().is_empty()
                && !(restricted
                    && text_matches_any_token(&parent.persistent_desc, &concealed_detail_tokens))
            {
                scene_lines.push(format!(
                    "所属区域（{}）：{}",
                    parent.name,
                    parent.persistent_desc.trim()
                ));
            }
            let visible_parent_details: Vec<&str> = parent
                .persistent_details
                .iter()
                .map(String::as_str)
                .filter(|d| !restricted || !text_matches_any_token(d, &all_concealed_tokens))
                .collect();
            if !visible_parent_details.is_empty() {
                scene_lines.push(format!(
                    "区域特征（{}）：{}",
                    parent.name,
                    visible_parent_details.join("；")
                ));
            }
        }
        if !loc.connected_to.is_empty() {
            let adj: Vec<&str> = loc
                .connected_to
                .iter()
                .map(|cid| {
                    find_location_index(&state.locations, Some(cid), None)
                        .map(|i| state.locations[i].name.as_str())
                        .unwrap_or(cid.as_str())
                })
                .collect();
            scene_lines.push(format!("相连去处：{}", adj.join("、")));
        }
    } else if !state.scene.current_location_name.trim().is_empty() {
        scene_lines.push(format!(
            "当前地点：{}",
            state.scene.current_location_name.trim()
        ));
    }
    if !scene_lines.is_empty() {
        sections.push(format!("## 场景与环境\n{}", scene_lines.join("\n")));
    }

    // 2. Present characters (full details) + matching relationships.
    let present_chars: Vec<&TheaterUniversalCharacterState> =
        state.characters.iter().filter(|c| c.present).collect();
    if !present_chars.is_empty() {
        let mut char_lines = Vec::new();
        for ch in &present_chars {
            let mut header = format!("- {}", ch.name);
            if !ch.mood.trim().is_empty() {
                header.push_str(&format!("（心境：{}）", ch.mood.trim()));
            }
            if !ch.location_name.trim().is_empty()
                && !ch
                    .location_name
                    .eq_ignore_ascii_case(state.scene.current_location_name.trim())
            {
                header.push_str(&format!(" @ {}", ch.location_name.trim()));
            }
            char_lines.push(header);

            let mut outfit_parts = Vec::new();
            if !ch.outfit_outer.trim().is_empty() {
                outfit_parts.push(format!("外装：{}", ch.outfit_outer.trim()));
            }
            if !ch.outfit_inner.trim().is_empty() {
                outfit_parts.push(format!("内着：{}", ch.outfit_inner.trim()));
            }
            if !ch.outfit_accessories.trim().is_empty() {
                outfit_parts.push(format!("配饰：{}", ch.outfit_accessories.trim()));
            }
            if !ch.outfit_condition.trim().is_empty() {
                outfit_parts.push(format!("状态：{}", ch.outfit_condition.trim()));
            }
            if !outfit_parts.is_empty() {
                char_lines.push(format!("  衣物：{}", outfit_parts.join("；")));
            }

            let mut body_parts = Vec::new();
            if !ch.body_posture.trim().is_empty() {
                body_parts.push(format!("体态：{}", ch.body_posture.trim()));
            }
            if !ch.body_condition.trim().is_empty() {
                body_parts.push(format!("体征：{}", ch.body_condition.trim()));
            }
            if !body_parts.is_empty() {
                char_lines.push(format!("  身体：{}", body_parts.join("；")));
            }

            let visible_inventory: Vec<&str> = ch
                .inventory
                .iter()
                .map(String::as_str)
                .filter(|item| {
                    if !restricted {
                        return true;
                    }
                    let is_player = ch.id.eq_ignore_ascii_case("player")
                        || is_player_actor(&ch.name, player_name);
                    if is_player {
                        !text_matches_any_token(item, &all_concealed_tokens)
                    } else {
                        !text_matches_any_token(item, &concealed_detail_tokens)
                    }
                })
                .collect();
            if !visible_inventory.is_empty() {
                char_lines.push(format!("  随身：{}", visible_inventory.join("、")));
            }
            if !ch.theme_stats.is_empty() {
                let stats: Vec<String> = ch
                    .theme_stats
                    .iter()
                    .map(|(k, v)| format!("{k}={v}"))
                    .collect();
                char_lines.push(format!("  属性：{}", stats.join("｜")));
            }
        }
        sections.push(format!("## 在场人物\n{}", char_lines.join("\n")));
    }

    let present_names: Vec<&str> = present_chars.iter().map(|c| c.name.as_str()).collect();
    let matching_rels: Vec<&TheaterUniversalRelationship> = state
        .relationships
        .iter()
        .filter(|rel| {
            if restricted && !present_npcs.is_empty() {
                present_npcs.iter().any(|npc| {
                    rel.source_name.eq_ignore_ascii_case(npc)
                        || rel.target_name.eq_ignore_ascii_case(npc)
                })
            } else {
                present_names.is_empty()
                    || present_names.iter().any(|pn| {
                        rel.source_name.eq_ignore_ascii_case(pn)
                            || rel.target_name.eq_ignore_ascii_case(pn)
                    })
            }
        })
        .collect();
    if !matching_rels.is_empty() {
        let mut rel_lines = Vec::new();
        for rel in matching_rels {
            let mut line = format!("- {} ↔ {}", rel.source_name, rel.target_name);
            if !rel.role_label.trim().is_empty() {
                line.push_str(&format!(" [{}]", rel.role_label.trim()));
            }
            if !rel.address_term.trim().is_empty() {
                line.push_str(&format!(" 称呼：{}", rel.address_term.trim()));
            }
            let mut metrics = Vec::new();
            if let Some(a) = rel.affinity {
                metrics.push(format!("好感{a}"));
            }
            if let Some(t) = rel.trust {
                metrics.push(format!("信任{t}"));
            }
            if let Some(te) = rel.tension {
                metrics.push(format!("张力{te}"));
            }
            if !metrics.is_empty() {
                line.push_str(&format!("（{}）", metrics.join("/")));
            }
            if !rel.summary.trim().is_empty() {
                line.push_str(&format!("：{}", rel.summary.trim()));
            }
            let visible_promises: Vec<&str> = rel
                .promises
                .iter()
                .map(String::as_str)
                .filter(|p| !restricted || !text_matches_any_token(p, &all_concealed_tokens))
                .collect();
            if !visible_promises.is_empty() {
                line.push_str(&format!("；约定：{}", visible_promises.join("、")));
            }
            rel_lines.push(line);
        }
        sections.push(format!("## 关键关系\n{}", rel_lines.join("\n")));
    }

    // 3. Structured Commitments (up to 6 active + 2 recently closed) & RestrictedPresent epistemic boundaries.
    if !state.commitments.is_empty() {
        let active_all: Vec<&TheaterUniversalCommitment> = state
            .commitments
            .iter()
            .filter(|c| !c.status.is_closed())
            .collect();
        let active_slice = if active_all.len() > MAX_D2_ACTIVE_COMMITMENTS {
            &active_all[active_all.len() - MAX_D2_ACTIVE_COMMITMENTS..]
        } else {
            &active_all[..]
        };
        let closed_all: Vec<&TheaterUniversalCommitment> = state
            .commitments
            .iter()
            .filter(|c| c.status.is_closed())
            .collect();
        let closed_slice = if closed_all.len() > MAX_D2_CLOSED_COMMITMENTS {
            &closed_all[closed_all.len() - MAX_D2_CLOSED_COMMITMENTS..]
        } else {
            &closed_all[..]
        };

        let mut cmt_lines = Vec::new();
        for cmt in active_slice.iter().chain(closed_slice.iter()) {
            let completely_unaware =
                restricted && is_commitment_completely_unaware(cmt, &present_npcs);
            if completely_unaware {
                // Under RestrictedPresent, omit unaware commitments from the general list;
                // the explicit blind-spot guard below enforces non-leakage without exposing details.
                continue;
            }
            let detail_concealed = restricted && is_commitment_detail_concealed(cmt, &present_npcs);
            let mut line = format!("- [{}] {}", cmt.status.tag_zh(), cmt.title.trim());
            if !cmt.deadline.trim().is_empty() {
                line.push_str(&format!("（期限：{}）", cmt.deadline.trim()));
            }
            if !cmt.parties.is_empty() {
                line.push_str(&format!("｜相关：{}", cmt.parties.join("、")));
            }
            if !cmt.status_note.trim().is_empty() {
                line.push_str(&format!("｜备注：{}", cmt.status_note.trim()));
            }
            if !cmt.detail.trim().is_empty() {
                if detail_concealed {
                    line.push_str("｜细节：[在场视角已隐藏]");
                } else {
                    line.push_str(&format!("｜细节：{}", cmt.detail.trim()));
                }
            }
            cmt_lines.push(line);
        }
        if !cmt_lines.is_empty() {
            sections.push(format!(
                "## 约定与承诺（以此状态为准，覆盖早期历史）\n{}",
                cmt_lines.join("\n")
            ));
        }

        if restricted && !present_npcs.is_empty() {
            let mut epistemic_lines = Vec::new();
            for npc in &present_npcs {
                let mut actor_clauses = Vec::new();
                for cmt in active_slice.iter().chain(closed_slice.iter()) {
                    let view = actor_epistemic_view(cmt, npc);
                    let level = actor_epistemic_level(cmt, npc);
                    match level {
                        TheaterAwarenessLevel::Known => {
                            let mut clause = format!("已知「{}」", cmt.title.trim());
                            if let Some(v) = view {
                                if !v.source.trim().is_empty() {
                                    clause.push_str(&format!("（来源：{}）", v.source.trim()));
                                }
                                if !v.known_detail.trim().is_empty() {
                                    clause.push_str(&format!("：{}", v.known_detail.trim()));
                                }
                            }
                            actor_clauses.push(clause);
                        }
                        TheaterAwarenessLevel::PartiallyInformed => {
                            let mut parts = Vec::new();
                            if let Some(v) = view {
                                let mut known_str = if !v.known_detail.trim().is_empty() {
                                    format!("已知：{}", v.known_detail.trim())
                                } else {
                                    format!("已知「{}」的部分信息", cmt.title.trim())
                                };
                                if !v.source.trim().is_empty() {
                                    known_str.push_str(&format!("（来源：{}）", v.source.trim()));
                                }
                                parts.push(known_str);
                                let safe_bs =
                                    sanitize_blind_spot_against_detail(&v.blind_spot, &cmt.detail);
                                if !safe_bs.is_empty() {
                                    parts.push(format!("认知盲区·严禁提及或猜中：{safe_bs}"));
                                } else {
                                    parts.push("认知盲区·严禁提及或猜中未获告知的隐秘细节".into());
                                }
                            } else {
                                parts.push(format!("已知「{}」的部分信息", cmt.title.trim()));
                                parts.push("认知盲区·严禁提及或猜中未获告知的隐秘细节".into());
                            }
                            actor_clauses.push(parts.join("；"));
                        }
                        TheaterAwarenessLevel::Unaware => {
                            let safe_bs = view
                                .map(|v| {
                                    sanitize_blind_spot_against_detail(&v.blind_spot, &cmt.detail)
                                })
                                .unwrap_or_default();
                            if !safe_bs.is_empty() {
                                actor_clauses.push(format!(
                                    "认知盲区·严禁提及或猜中（对场外事项「{}」完全不知情；盲区：{}）",
                                    cmt.id, safe_bs
                                ));
                            } else {
                                actor_clauses.push(format!(
                                    "认知盲区·严禁提及或猜中（对场外隐秘约定「{}」完全不知情）",
                                    cmt.id
                                ));
                            }
                        }
                        TheaterAwarenessLevel::Misled => {
                            let mut parts = Vec::new();
                            if let Some(v) = view {
                                if !v.known_detail.trim().is_empty() {
                                    parts.push(format!("主观误判：{}", v.known_detail.trim()));
                                } else {
                                    parts.push(format!("对「{}」存在主观误判", cmt.title.trim()));
                                }
                                let safe_bs =
                                    sanitize_blind_spot_against_detail(&v.blind_spot, &cmt.detail);
                                if !safe_bs.is_empty() {
                                    parts.push(format!("认知盲区·严禁提及或猜中：{safe_bs}"));
                                }
                            } else {
                                parts.push(format!("对「{}」存在主观误判", cmt.title.trim()));
                            }
                            actor_clauses.push(parts.join("；"));
                        }
                    }
                }
                if !actor_clauses.is_empty() {
                    epistemic_lines.push(format!("- {npc}：{}", actor_clauses.join(" | ")));
                }
            }
            if !epistemic_lines.is_empty() {
                sections.push(format!(
                    "## [当前在场角色认知边界]\n{}",
                    epistemic_lines.join("\n")
                ));
            }
        }
    }

    // 4. Off-screen characters: 1-line location anchor only.
    let offscreen_chars: Vec<&TheaterUniversalCharacterState> =
        state.characters.iter().filter(|c| !c.present).collect();
    if !offscreen_chars.is_empty() {
        let lines: Vec<String> = offscreen_chars
            .iter()
            .map(|ch| {
                let loc = if !ch.location_name.trim().is_empty() {
                    ch.location_name.trim()
                } else {
                    "未知地点"
                };
                format!("- {}：位于 {loc}", ch.name)
            })
            .collect();
        sections.push(format!("## 未在场人物位置\n{}", lines.join("\n")));
    }

    // 5. Last 3 recent events (filtered by present non-player participants when RestrictedPresent).
    if !state.scene.recent_events.is_empty() {
        let filtered_events: Vec<&TheaterUniversalEventRecord> = state
            .scene
            .recent_events
            .iter()
            .filter(|ev| {
                if !restricted || present_npcs.is_empty() {
                    return true;
                }
                if text_matches_any_token(&ev.summary, &concealed_detail_tokens) {
                    return false;
                }
                if ev.participants.is_empty() {
                    return !text_matches_any_token(&ev.summary, &unaware_tokens);
                }
                ev.participants.iter().any(|p| {
                    present_npcs
                        .iter()
                        .any(|npc| p.trim().eq_ignore_ascii_case(npc))
                })
            })
            .collect();
        if !filtered_events.is_empty() {
            let ev_lines: Vec<String> = filtered_events
                .iter()
                .rev()
                .take(3)
                .rev()
                .map(|ev| {
                    let mut prefix = Vec::new();
                    if !ev.time_label.trim().is_empty() {
                        prefix.push(ev.time_label.trim());
                    }
                    if !ev.location_name.trim().is_empty() {
                        prefix.push(ev.location_name.trim());
                    }
                    if prefix.is_empty() {
                        format!("- {}", ev.summary.trim())
                    } else {
                        format!("- [{}] {}", prefix.join(" · "), ev.summary.trim())
                    }
                })
                .collect();
            sections.push(format!("## 近期事件\n{}", ev_lines.join("\n")));
        }
    }

    if sections.len() <= 1 {
        None
    } else {
        Some(sections.join("\n\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn infer_universal_theme_classifies_xianxia_fantasy_and_modern() {
        assert_eq!(
            infer_universal_theme(
                "青云剑仙",
                &["修仙".into(), "古风".into()],
                "宗门大比前夜，灵气涌动，金丹期师姐在丹房炼制丹药。",
                &["太虚仙门".into()]
            ),
            TheaterUniversalTheme::Xianxia
        );

        assert_eq!(
            infer_universal_theme(
                "灰之魔女",
                &["西幻".into(), "魔法".into()],
                "在魔法学院与冒险者公会之间游历的魔女，手持法杖与魔导书。",
                &["精灵王国与龙族盟约".into()]
            ),
            TheaterUniversalTheme::Fantasy
        );

        assert_eq!(
            infer_universal_theme(
                "林晚晴",
                &["现代".into(), "都市".into()],
                "下班后的地铁站旁，她拿着手机在街角咖啡厅等你。",
                &["大学校园与写字楼日常".into()]
            ),
            TheaterUniversalTheme::Modern
        );

        // Fallback on neutral/empty card never returns Auto.
        assert_eq!(
            infer_universal_theme("无名旅人", &[], "一段平静的对话。", &[]),
            TheaterUniversalTheme::Modern
        );
    }

    #[test]
    fn apply_universal_state_patch_is_non_destructive_and_maintains_map_and_event_cap() {
        let mut state = TheaterUniversalWorldState::default();

        // Turn 1: establish location, outfit, innerwear, body, inventory, relationship, promises.
        let p1 = parse_universal_state_patch(
            r#"{
                "scene": {
                    "timeLabel": "周三 21:10",
                    "weatherLabel": "细雨",
                    "atmosphere": "安静柔和",
                    "currentLocationId": "room_study",
                    "currentLocationName": "二楼书房"
                },
                "locations": [
                    {
                        "id": "house_villa",
                        "name": "老洋房",
                        "kind": "building",
                        "persistentDesc": "红砖双层洋房，院墙爬满常春藤。",
                        "appendDetails": ["玄关立着铜伞架"]
                    },
                    {
                        "id": "room_study",
                        "name": "二楼书房",
                        "parentId": "house_villa",
                        "kind": "room",
                        "connectTo": ["room_balcony"],
                        "persistentDesc": "胡桃木书桌临窗摆放，壁炉尚有余温。",
                        "appendDetails": ["桌上摊开一本手抄笔记本"]
                    },
                    {
                        "id": "room_balcony",
                        "name": "露台",
                        "parentId": "house_villa",
                        "kind": "room",
                        "persistentDesc": "铁艺栏杆外是被雨雾笼罩的花园。"
                    }
                ],
                "characters": [
                    {
                        "id": "char_elaina",
                        "name": "伊蕾娜",
                        "present": true,
                        "mood": "从容",
                        "outfitOuter": "黑色旅行斗篷与白衬衫",
                        "outfitInner": "浅米色蕾丝衬裙",
                        "outfitAccessories": "三角魔女帽与胸针",
                        "outfitCondition": "肩头微湿",
                        "bodyPosture": "倚在书桌边缘",
                        "bodyCondition": "呼吸平稳，指尖微凉",
                        "addInventory": ["旧羽毛笔", "银怀表"],
                        "themeStats": { "魔力": "充沛", "警觉": "中" }
                    }
                ],
                "relationships": [
                    {
                        "sourceName": "伊蕾娜",
                        "targetName": "旅人",
                        "roleLabel": "同行旅伴",
                        "addressTerm": "你",
                        "affinity": 68,
                        "trust": 74,
                        "summary": "互相试探但愿意同行",
                        "addPromises": ["天亮前交换各自的情报"]
                    }
                ]
            }"#,
        )
        .expect("patch 1 parses");

        let c1 = apply_universal_state_patch(&mut state, &p1, 1000);
        assert!(c1 > 0);

        // Verify symmetric bidirectional link `room_study <-> room_balcony`.
        let study = state.locations.iter().find(|l| l.id == "room_study").unwrap();
        let balcony = state.locations.iter().find(|l| l.id == "room_balcony").unwrap();
        assert!(study.connected_to.contains(&"room_balcony".to_string()));
        assert!(balcony.connected_to.contains(&"room_study".to_string()));

        // Turn 2: change ONLY outer outfit, append room detail, update 1 theme_stat, move to a brand-new unstubbed room.
        let p2 = parse_universal_state_patch(
            r#"{
                "scene": {
                    "timeLabel": "周三 21:25",
                    "currentLocationName": "地下酒窖"
                },
                "locations": [
                    {
                        "id": "room_study",
                        "appendDetails": ["壁炉旁多了一盏点亮的黄铜油灯", "桌上摊开一本手抄笔记本"]
                    }
                ],
                "characters": [
                    {
                        "name": "伊蕾娜",
                        "outfitOuter": "脱下斗篷，仅着白衬衫",
                        "outfitCondition": "干燥整洁",
                        "addInventory": ["铜钥匙"],
                        "removeInventory": ["旧羽毛笔"],
                        "themeStats": { "警觉": "高" }
                    }
                ],
                "relationships": [
                    {
                        "sourceName": "旅人",
                        "targetName": "伊蕾娜",
                        "affinity": 75,
                        "addPromises": ["一起查清酒窖密门"]
                    }
                ]
            }"#,
        )
        .expect("patch 2 parses");

        let c2 = apply_universal_state_patch(&mut state, &p2, 2000);
        assert!(c2 > 0);

        // Untouched innerwear, accessories, body posture/condition, and other theme_stats MUST remain intact!
        let ch = state.characters.iter().find(|c| c.name == "伊蕾娜").unwrap();
        assert_eq!(ch.outfit_outer, "脱下斗篷，仅着白衬衫");
        assert_eq!(ch.outfit_inner, "浅米色蕾丝衬裙");
        assert_eq!(ch.outfit_accessories, "三角魔女帽与胸针");
        assert_eq!(ch.body_posture, "倚在书桌边缘");
        assert_eq!(ch.body_condition, "呼吸平稳，指尖微凉");
        assert_eq!(ch.inventory, vec!["银怀表".to_string(), "铜钥匙".to_string()]);
        assert_eq!(ch.theme_stats.get("魔力").map(String::as_str), Some("充沛"));
        assert_eq!(ch.theme_stats.get("警觉").map(String::as_str), Some("高"));

        // Prior room details preserved and deduped.
        let study_after = state.locations.iter().find(|l| l.id == "room_study").unwrap();
        assert_eq!(
            study_after.persistent_desc,
            "胡桃木书桌临窗摆放，壁炉尚有余温。"
        );
        assert_eq!(
            study_after.persistent_details,
            vec![
                "桌上摊开一本手抄笔记本".to_string(),
                "壁炉旁多了一盏点亮的黄铜油灯".to_string()
            ]
        );

        // Unlisted current location auto-created a stub node in `locations`.
        assert!(state.locations.iter().any(|l| l.name == "地下酒窖"));
        assert!(!state.scene.current_location_id.is_empty());

        // Relationship matched in reversed participant order without duplicating, preserving earlier promises & trust.
        assert_eq!(state.relationships.len(), 1);
        assert_eq!(state.relationships[0].affinity, Some(75));
        assert_eq!(state.relationships[0].trust, Some(74));
        assert_eq!(state.relationships[0].promises.len(), 2);

        // Event cap at 16 newest entries.
        let mut ev_patch = TheaterUniversalStatePatch::default();
        for i in 1..=20 {
            ev_patch.add_events.push(TheaterUniversalEventPatch {
                id: None,
                time_label: Some(format!("T{i}")),
                location_name: None,
                summary: format!("事件记录 #{i}"),
                participants: vec!["伊蕾娜".into()],
            });
        }
        apply_universal_state_patch(&mut state, &ev_patch, 3000);
        assert_eq!(state.scene.recent_events.len(), 16);
        assert_eq!(state.scene.recent_events[0].summary, "事件记录 #5");
        assert_eq!(state.scene.recent_events[15].summary, "事件记录 #20");
    }

    #[test]
    fn format_universal_state_d2_projection_projects_room_parent_present_and_offscreen() {
        let empty = TheaterUniversalWorldState::default();
        assert!(format_universal_state_d2_projection(&empty, TheaterUniversalTheme::Modern).is_none());

        let mut state = TheaterUniversalWorldState::default();
        let patch = parse_universal_state_patch(
            r#"{
                "scene": {
                    "timeLabel": "深夜 23:40",
                    "weatherLabel": "暴雨",
                    "atmosphere": "紧绷",
                    "currentLocationId": "room_study",
                    "currentLocationName": "书房"
                },
                "locations": [
                    {
                        "id": "manor_west",
                        "name": "西翼公馆",
                        "kind": "building",
                        "persistentDesc": "断电中的老宅西翼，走廊点着蜡烛。",
                        "appendDetails": ["二楼楼梯第三阶会发出吱呀声"]
                    },
                    {
                        "id": "room_study",
                        "name": "书房",
                        "parentId": "manor_west",
                        "kind": "room",
                        "persistentDesc": "窗帘拉紧，壁炉灰烬里藏着半张焦纸。",
                        "appendDetails": ["地毯边缘沾着泥印"]
                    }
                ],
                "characters": [
                    {
                        "name": "白露",
                        "present": true,
                        "mood": "警觉",
                        "outfitOuter": "深蓝风衣",
                        "outfitInner": "黑色高领毛衣",
                        "bodyCondition": "左腕缠着纱布",
                        "addInventory": ["手电筒"]
                    },
                    {
                        "name": "管家老周",
                        "present": false,
                        "locationName": "一楼厨房",
                        "outfitOuter": "灰黑管家燕尾服",
                        "bodyCondition": "右腿微跛",
                        "addInventory": ["银托盘"]
                    }
                ],
                "addEvents": [
                    { "summary": "事件一" },
                    { "summary": "事件二" },
                    { "summary": "事件三" },
                    { "summary": "事件四" }
                ]
            }"#,
        )
        .unwrap();
        apply_universal_state_patch(&mut state, &patch, 5000);

        let proj =
            format_universal_state_d2_projection(&state, TheaterUniversalTheme::Modern).unwrap();
        assert!(proj.contains("西翼公馆 > 书房"));
        assert!(proj.contains("壁炉灰烬里藏着半张焦纸"));
        assert!(proj.contains("地毯边缘沾着泥印"));
        assert!(proj.contains("二楼楼梯第三阶会发出吱呀声"));
        assert!(proj.contains("深蓝风衣"));
        assert!(proj.contains("左腕缠着纱布"));
        // Off-screen character gets 1-line anchor only (no outfit/inventory bloat).
        assert!(proj.contains("管家老周：位于 一楼厨房"));
        assert!(!proj.contains("灰黑管家燕尾服"));
        assert!(!proj.contains("银托盘"));
        // Only last 3 events projected.
        assert!(!proj.contains("事件一"));
        assert!(proj.contains("事件二"));
        assert!(proj.contains("事件四"));
    }

    #[test]
    fn parse_universal_state_patch_handles_code_fences_and_extra_prose() {
        let raw = "<think>先分析一下角色换装与移动轨迹</think>\n好的，这是本幕的增量状态补丁：\n```json\n{\"scene\":{\"timeLabel\":\"清晨 07:30\",\"currentLocationName\":\"庭院\"},\"characters\":[{\"name\":\"苏晚\",\"mood\":\"愉悦\",\"outfitOuter\":\"白色连衣裙\"}]}\n```\n以上内容已按要求保持非破坏性增量更新。";
        let parsed = parse_universal_state_patch(raw).expect("should extract fenced JSON");
        assert_eq!(
            parsed.scene.as_ref().and_then(|s| s.time_label.as_deref()),
            Some("清晨 07:30")
        );
        assert_eq!(parsed.characters.len(), 1);
        assert_eq!(parsed.characters[0].name.as_deref(), Some("苏晚"));
    }
}
