//! Integrated SillyTavern Card Authoring Workbench ("写卡工坊") core engine:
//! - Standard Chara Card v2/v3 JSON & pure-Rust PNG (`chara` + `ccv3` tEXt chunk) encoder
//! - Real-BPE Token budget analyzer & static Card Linter
//! - Built-in AI Card Copilot prompt builder & reviewable structured Diff proposal parser
//! - Human/External-Agent friendly source workspace directory export & reload

use base64::Engine as _;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;

use crate::domain::memory::semantic::stable_text_hash;
use crate::domain::stage::{
    CharacterCard, CharacterVisualKind, LorebookEntry, LorebookPosition, MemoryScope, PromptRole,
    RegexPlacement, RegexScript,
};
use crate::service::performance::prompt_assembler::estimate_prompt_tokens;
use crate::{AppError, Result};

const PNG_SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CardTokenBudget {
    pub description: usize,
    pub personality: usize,
    pub scenario: usize,
    pub system_prompt: usize,
    pub post_history_instructions: usize,
    pub mes_example: usize,
    pub first_mes: usize,
    pub constant_lorebook: usize,
    pub selective_lorebook: usize,
    pub always_on_total: usize,
    pub total_with_selective: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CardLintIssue {
    /// `"error"` | `"warn"` | `"info"`
    pub severity: String,
    /// `"basic"` | `"greetings"` | `"worldbook"` | `"regex"` | `"cover"`
    pub section: String,
    pub message: String,
    pub suggestion: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CardLintReport {
    pub token_budget: CardTokenBudget,
    pub issues: Vec<CardLintIssue>,
    pub error_count: usize,
    pub warn_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CardCopilotProposal {
    pub id: String,
    /// `"set_field"` | `"set_tags"` | `"add_greeting"` | `"update_greeting"` | `"upsert_lorebook"` | `"delete_lorebook"` | `"upsert_regex"`
    pub op: String,
    pub summary: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lorebook_entry: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub regex_script: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CardCopilotResponse {
    pub reply: String,
    pub proposals: Vec<CardCopilotProposal>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CardWorkspaceSyncReport {
    pub directory: String,
    pub files_written: usize,
    pub lorebook_files: usize,
    pub greeting_files: usize,
}

fn lorebook_position_to_st_str(pos: LorebookPosition) -> &'static str {
    match pos {
        LorebookPosition::BeforeChar => "before_char",
        LorebookPosition::AfterChar => "after_char",
        LorebookPosition::ANTop => "an_top",
        LorebookPosition::ANBottom => "an_bottom",
        LorebookPosition::AtDepth => "at_depth",
        LorebookPosition::EMTop => "em_top",
        LorebookPosition::EMBottom => "em_bottom",
        LorebookPosition::Outlet => "outlet",
    }
}

fn lorebook_position_to_st_ext_num(pos: LorebookPosition) -> u8 {
    match pos {
        LorebookPosition::BeforeChar => 0,
        LorebookPosition::AfterChar => 1,
        LorebookPosition::ANTop => 2,
        LorebookPosition::ANBottom => 3,
        LorebookPosition::AtDepth => 4,
        LorebookPosition::EMTop => 5,
        LorebookPosition::EMBottom => 6,
        LorebookPosition::Outlet => 7,
    }
}

fn prompt_role_to_st_num(role: PromptRole) -> u8 {
    match role {
        PromptRole::System => 0,
        PromptRole::User => 1,
        PromptRole::Assistant => 2,
    }
}

fn regex_placement_to_st_nums(placements: &[RegexPlacement]) -> Vec<u8> {
    if placements.is_empty() {
        return vec![2];
    }
    placements
        .iter()
        .map(|p| match p {
            RegexPlacement::UserInput => 1,
            RegexPlacement::AiOutput => 2,
            RegexPlacement::SlashCommand => 3,
            RegexPlacement::WorldInfo => 5,
            RegexPlacement::Reasoning => 6,
            RegexPlacement::PromptOnly => 6,
        })
        .collect()
}

/// Build a spec-compliant SillyTavern Chara Card v2 (`chara_card_v2`) or v3 (`chara_card_v3`) Value.
pub fn build_chara_card_spec_value(card: &CharacterCard, spec_v3: bool) -> Value {
    let entries: Vec<Value> = card
        .lorebook
        .iter()
        .enumerate()
        .map(|(idx, e)| {
            let mut ext_map = e
                .extensions
                .as_ref()
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default();
            ext_map.insert("position".into(), json!(lorebook_position_to_st_ext_num(e.position)));
            ext_map.insert("depth".into(), json!(e.depth));
            ext_map.insert("role".into(), json!(prompt_role_to_st_num(e.role)));
            ext_map.insert(
                "selectiveLogic".into(),
                json!(match e.selective_logic {
                    crate::domain::stage::LorebookSelectiveLogic::AndAny => 0,
                    crate::domain::stage::LorebookSelectiveLogic::NotAll => 1,
                    crate::domain::stage::LorebookSelectiveLogic::NotAny => 2,
                    crate::domain::stage::LorebookSelectiveLogic::AndAll => 3,
                }),
            );
            ext_map.insert("probability".into(), json!(e.probability));
            ext_map.insert("useProbability".into(), json!(e.use_probability));
            ext_map.insert("exclude_recursion".into(), json!(e.exclude_recursion));
            ext_map.insert("prevent_recursion".into(), json!(e.prevent_recursion));
            ext_map.insert("match_whole_words".into(), json!(e.match_whole_words));
            ext_map.insert("case_sensitive".into(), json!(e.case_sensitive));
            ext_map.insert("group".into(), json!(e.group));
            ext_map.insert("group_weight".into(), json!(e.group_weight));
            if let Some(s) = e.sticky {
                ext_map.insert("sticky".into(), json!(s));
            }
            if let Some(c) = e.cooldown {
                ext_map.insert("cooldown".into(), json!(c));
            }
            if let Some(d) = e.delay {
                ext_map.insert("delay".into(), json!(d));
            }
            if let Some(sd) = e.scan_depth {
                ext_map.insert("scan_depth".into(), json!(sd));
            }
            if let Some(ref outlet) = e.outlet_name {
                if !outlet.trim().is_empty() {
                    ext_map.insert("outlet_name".into(), json!(outlet));
                }
            }
            if let Some(dur) = e.delay_until_recursion {
                ext_map.insert("delay_until_recursion".into(), json!(dur));
            }
            let ext = Value::Object(ext_map);
            json!({
                "id": idx,
                "keys": e.keys,
                "secondary_keys": e.secondary_keys,
                "comment": if e.name.trim().is_empty() { format!("Entry {}", idx + 1) } else { e.name.clone() },
                "content": e.content,
                "constant": e.constant,
                "selective": e.selective,
                "insertion_order": e.order,
                "enabled": e.enabled,
                "position": lorebook_position_to_st_str(e.position),
                "use_regex": e.use_regex,
                "priority": e.priority,
                "extensions": ext,
            })
        })
        .collect();

    let regex_scripts: Vec<Value> = card
        .regex_scripts
        .iter()
        .map(|r| {
            json!({
                "id": r.id,
                "scriptName": r.name,
                "findRegex": r.find_regex,
                "replaceString": r.replace_string,
                "trimStrings": r.trim_strings,
                "placement": regex_placement_to_st_nums(&r.placement),
                "disabled": !r.enabled,
                "markdownOnly": r.markdown_only,
                "promptOnly": r.prompt_only,
                "runOnEdit": r.run_on_edit,
                "minDepth": r.min_depth,
                "substituteRegex": r.substitute_regex,
                "maxDepth": r.max_depth,
            })
        })
        .collect();

    let mut extensions = card.extensions.clone().unwrap_or_default();
    if !regex_scripts.is_empty() {
        extensions.insert("regex_scripts".into(), Value::Array(regex_scripts));
    } else {
        extensions.remove("regex_scripts");
    }
    if !card.tavern_helper_scripts.is_empty() {
        let th_scripts: Vec<Value> = card
            .tavern_helper_scripts
            .iter()
            .map(|s| {
                let mut obj = serde_json::Map::new();
                obj.insert("type".into(), json!("script"));
                obj.insert("id".into(), json!(s.id));
                obj.insert("name".into(), json!(s.name));
                obj.insert("content".into(), json!(s.content));
                obj.insert("info".into(), json!(s.info));
                obj.insert("enabled".into(), json!(s.enabled));
                if !s.buttons.is_empty() {
                    obj.insert(
                        "button".into(),
                        json!({
                            "enabled": true,
                            "buttons": s.buttons.iter().map(|b| json!({
                                "name": b.name,
                                "visible": b.visible,
                            })).collect::<Vec<_>>()
                        }),
                    );
                }
                if let Some(ref dj) = s.data_json {
                    if let Ok(parsed) = serde_json::from_str::<Value>(dj) {
                        obj.insert("data".into(), parsed);
                    }
                }
                Value::Object(obj)
            })
            .collect();
        let mut th_obj = extensions
            .remove("tavern_helper")
            .and_then(|v| v.as_object().cloned())
            .unwrap_or_default();
        th_obj.insert("scripts".into(), Value::Array(th_scripts));
        extensions.insert("tavern_helper".into(), Value::Object(th_obj));
    }
    if let Some(ref dp) = card.depth_prompt {
        if !dp.is_null() {
            extensions.insert("depth_prompt".into(), dp.clone());
        }
    }
    if let Some(first_wb) = card.linked_worldbooks.first() {
        extensions.insert("world".into(), json!(first_wb));
    }
    if card.linked_worldbooks.len() > 1 {
        extensions.insert("extra_worlds".into(), json!(card.linked_worldbooks[1..]));
    }
    if let Some(url) = card.source_update_url.as_deref().filter(|s| !s.trim().is_empty()) {
        extensions.insert("elaina_update_url".into(), json!(url));
    }
    let extensions = Value::Object(extensions);

    let character_book = if entries.is_empty() {
        Value::Null
    } else {
        json!({
            "name": format!("{} Lorebook", card.name),
            "entries": entries,
        })
    };

    let creator = card
        .creator
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Elaina Card Workshop");

    let data = json!({
        "name": card.name,
        "description": card.description,
        "personality": card.personality,
        "scenario": card.scenario,
        "first_mes": card.first_mes,
        "mes_example": card.mes_example,
        "creator_notes": card.creator_notes,
        "system_prompt": card.system_prompt,
        "post_history_instructions": card.post_history_instructions,
        "alternate_greetings": card.alternate_greetings,
        "tags": card.tags,
        "creator": creator,
        "character_version": if card.character_version.trim().is_empty() { "1.0.0" } else { card.character_version.as_str() },
        "character_book": character_book,
        "extensions": extensions,
    });

    json!({
        "spec": if spec_v3 { "chara_card_v3" } else { "chara_card_v2" },
        "spec_version": if spec_v3 { "3.0" } else { "2.0" },
        "data": data,
    })
}

pub fn export_chara_card_json(card: &CharacterCard, spec_v3: bool) -> Result<String> {
    let val = build_chara_card_spec_value(card, spec_v3);
    serde_json::to_string_pretty(&val)
        .map_err(|e| AppError::Parse(format!("Failed to serialize Chara Card JSON: {e}")))
}

fn write_png_chunk(out: &mut Vec<u8>, chunk_type: &[u8; 4], data: &[u8]) {
    let len = data.len() as u32;
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(chunk_type);
    out.extend_from_slice(data);
    let mut crc_input = Vec::with_capacity(4 + data.len());
    crc_input.extend_from_slice(chunk_type);
    crc_input.extend_from_slice(data);
    let crc = crc32fast::hash(&crc_input);
    out.extend_from_slice(&crc.to_be_bytes());
}

fn build_text_chunk_payload(keyword: &str, text: &str) -> Vec<u8> {
    let mut buf = Vec::with_capacity(keyword.len() + 1 + text.len());
    buf.extend_from_slice(keyword.as_bytes());
    buf.push(0);
    buf.extend_from_slice(text.as_bytes());
    buf
}

/// Synthesize a crisp 256x320 sunlit parchment framed fallback PNG purely in Rust (`flate2` + `crc32fast`)
/// so cards without a custom PNG cover still export as valid, visually clean SillyTavern PNG cards.
fn generate_fallback_parchment_png() -> Result<Vec<u8>> {
    const W: u32 = 256;
    const H: u32 = 320;
    let mut raw_scanlines = Vec::with_capacity((H as usize) * (1 + (W as usize) * 3));
    for y in 0..H {
        raw_scanlines.push(0u8); // Filter type 0 (None)
        for x in 0..W {
            let border_outer = x < 6 || x >= W - 6 || y < 6 || y >= H - 6;
            let border_inner = (x == 14 || x == W - 15) && y >= 14 && y <= H - 15
                || (y == 14 || y == H - 15) && x >= 14 && x <= W - 15;
            // Subtle centered diamond emblem
            let dx = (x as i32 - (W as i32 / 2)).abs();
            let dy = (y as i32 - (H as i32 / 2)).abs();
            let manhattan = dx + dy;
            let emblem = (manhattan >= 36 && manhattan <= 40) || (manhattan <= 10);
            let (r, g, b) = if border_outer {
                (197u8, 162u8, 101u8) // antique brass
            } else if border_inner || emblem {
                (158u8, 59u8, 73u8) // crimson wax accent
            } else {
                // Soft vertical parchment gradient
                let t = (y * 10 / H) as u8;
                (250u8.saturating_sub(t / 2), 243u8.saturating_sub(t), 229u8.saturating_sub(t))
            };
            raw_scanlines.push(r);
            raw_scanlines.push(g);
            raw_scanlines.push(b);
        }
    }

    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder
        .write_all(&raw_scanlines)
        .map_err(|e| AppError::Other(format!("Failed to compress fallback PNG: {e}")))?;
    let idat = encoder
        .finish()
        .map_err(|e| AppError::Other(format!("Failed to finalize fallback PNG: {e}")))?;

    let mut png = Vec::with_capacity(idat.len() + 128);
    png.extend_from_slice(PNG_SIGNATURE);

    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&W.to_be_bytes());
    ihdr.extend_from_slice(&H.to_be_bytes());
    ihdr.push(8); // bit depth
    ihdr.push(2); // color type: Truecolor RGB
    ihdr.push(0); // compression
    ihdr.push(0); // filter
    ihdr.push(0); // interlace
    write_png_chunk(&mut png, b"IHDR", &ihdr);
    write_png_chunk(&mut png, b"IDAT", &idat);
    write_png_chunk(&mut png, b"IEND", &[]);
    Ok(png)
}

/// Validate or transcode an uploaded/stored cover image (PNG, JPEG, WebP) into a standard PNG.
/// Returns an explicit error if the bytes are empty, corrupted, or an unsupported format —
/// never silently discards a user's cover image.
pub fn ensure_png_cover_bytes(bytes: &[u8]) -> Result<Vec<u8>> {
    if bytes.is_empty() {
        return Err(AppError::Parse(
            "封面图片数据为空，无法编码为 PNG 角色卡。".into(),
        ));
    }
    if bytes.len() > 16 && bytes.starts_with(PNG_SIGNATURE) {
        // Quick structural check of chunk framing before passing through raw PNG bytes.
        let mut offset = PNG_SIGNATURE.len();
        let mut saw_iend = false;
        while offset + 12 <= bytes.len() {
            let len = u32::from_be_bytes([
                bytes[offset],
                bytes[offset + 1],
                bytes[offset + 2],
                bytes[offset + 3],
            ]) as usize;
            let chunk_type = &bytes[offset + 4..offset + 8];
            let chunk_end = offset.saturating_add(12).saturating_add(len);
            if chunk_end > bytes.len() {
                return Err(AppError::Parse("封面 PNG 文件结构损坏（区块越界）。".into()));
            }
            if chunk_type == b"IEND" {
                saw_iend = true;
                break;
            }
            offset = chunk_end;
        }
        if !saw_iend {
            return Err(AppError::Parse("封面 PNG 文件缺少 IEND 结束区块。".into()));
        }
        return Ok(bytes.to_vec());
    }

    let decoded = image::load_from_memory(bytes).map_err(|e| {
        AppError::Parse(format!(
            "封面图片解码失败（支持 PNG/JPG/WebP，请确认文件未损坏）：{e}"
        ))
    })?;
    let mut png_buf = Vec::new();
    let mut cursor = std::io::Cursor::new(&mut png_buf);
    decoded
        .write_to(&mut cursor, image::ImageFormat::Png)
        .map_err(|e| AppError::Other(format!("封面图片转码为 PNG 失败：{e}")))?;
    if !png_buf.starts_with(PNG_SIGNATURE) {
        return Err(AppError::Other("封面图片转码后的 PNG 头无效。".into()));
    }
    Ok(png_buf)
}

/// Encode `CharacterCard` into a standard SillyTavern PNG containing both `chara` (V2 base64)
/// and `ccv3` (V3 base64) `tEXt` metadata chunks.
/// - If `cover_image_bytes` is `Some(bytes)`, preserves valid PNG bytes or transcodes JPG/WebP to
///   standard PNG (returning an explicit error if decoding fails — never silently substituting).
/// - If `cover_image_bytes` is `None`, synthesizes a clean parchment cover PNG automatically.
pub fn encode_chara_card_png(
    card: &CharacterCard,
    cover_image_bytes: Option<&[u8]>,
) -> Result<Vec<u8>> {
    let base_png: Vec<u8> = match cover_image_bytes {
        Some(bytes) => ensure_png_cover_bytes(bytes)?,
        None => generate_fallback_parchment_png()?,
    };

    let v2_json = serde_json::to_string(&build_chara_card_spec_value(card, false))
        .map_err(|e| AppError::Parse(format!("Failed to serialize V2 card JSON: {e}")))?;
    let v3_json = serde_json::to_string(&build_chara_card_spec_value(card, true))
        .map_err(|e| AppError::Parse(format!("Failed to serialize V3 card JSON: {e}")))?;
    let v2_b64 = base64::engine::general_purpose::STANDARD.encode(v2_json.as_bytes());
    let v3_b64 = base64::engine::general_purpose::STANDARD.encode(v3_json.as_bytes());

    let mut out = Vec::with_capacity(base_png.len() + v2_b64.len() + v3_b64.len() + 64);
    out.extend_from_slice(PNG_SIGNATURE);

    let mut offset = PNG_SIGNATURE.len();
    let mut inserted_metadata = false;
    while offset + 12 <= base_png.len() {
        let len = u32::from_be_bytes([
            base_png[offset],
            base_png[offset + 1],
            base_png[offset + 2],
            base_png[offset + 3],
        ]) as usize;
        let chunk_type: [u8; 4] = [
            base_png[offset + 4],
            base_png[offset + 5],
            base_png[offset + 6],
            base_png[offset + 7],
        ];
        let data_start = offset + 8;
        let data_end = data_start.saturating_add(len);
        let chunk_end = data_end.saturating_add(4);
        if chunk_end > base_png.len() {
            return Err(AppError::Parse("Corrupted PNG chunk while encoding Chara Card".into()));
        }
        let chunk_data = &base_png[data_start..data_end];

        // Strip stale card metadata chunks before inserting fresh V2 + V3 chunks
        let is_stale_card_chunk = matches!(&chunk_type, b"tEXt" | b"zTXt" | b"iTXt")
            && chunk_data
                .iter()
                .position(|&b| b == 0)
                .and_then(|nul| std::str::from_utf8(&chunk_data[..nul]).ok())
                .is_some_and(|kw| kw.eq_ignore_ascii_case("chara") || kw.eq_ignore_ascii_case("ccv3"));

        if &chunk_type == b"IEND" {
            if !inserted_metadata {
                write_png_chunk(&mut out, b"tEXt", &build_text_chunk_payload("chara", &v2_b64));
                write_png_chunk(&mut out, b"tEXt", &build_text_chunk_payload("ccv3", &v3_b64));
                inserted_metadata = true;
            }
            out.extend_from_slice(&base_png[offset..chunk_end]);
            break;
        }

        if !is_stale_card_chunk {
            out.extend_from_slice(&base_png[offset..chunk_end]);
        }
        offset = chunk_end;
    }

    if !inserted_metadata {
        write_png_chunk(&mut out, b"tEXt", &build_text_chunk_payload("chara", &v2_b64));
        write_png_chunk(&mut out, b"tEXt", &build_text_chunk_payload("ccv3", &v3_b64));
        write_png_chunk(&mut out, b"IEND", &[]);
    }

    Ok(out)
}

fn has_unbalanced_cbs_braces(text: &str) -> bool {
    let opens = text.matches("{{").count();
    let closes = text.matches("}}").count();
    opens != closes
}

/// Analyze real BPE token budgets and run static quality/compatibility checks on a CharacterCard.
pub fn lint_character_card(card: &CharacterCard) -> CardLintReport {
    let description = estimate_prompt_tokens(&card.description);
    let personality = estimate_prompt_tokens(&card.personality);
    let scenario = estimate_prompt_tokens(&card.scenario);
    let system_prompt = estimate_prompt_tokens(&card.system_prompt);
    let post_history_instructions = estimate_prompt_tokens(&card.post_history_instructions);
    let mes_example = estimate_prompt_tokens(&card.mes_example);
    let first_mes = estimate_prompt_tokens(&card.first_mes);

    let mut constant_lorebook = 0usize;
    let mut selective_lorebook = 0usize;
    for e in &card.lorebook {
        if !e.enabled {
            continue;
        }
        let t = estimate_prompt_tokens(&e.content);
        if e.constant {
            constant_lorebook += t;
        } else {
            selective_lorebook += t;
        }
    }

    let always_on_total = description
        + personality
        + scenario
        + system_prompt
        + post_history_instructions
        + constant_lorebook;
    let total_with_selective = always_on_total + mes_example + first_mes + selective_lorebook;

    let mut issues: Vec<CardLintIssue> = Vec::new();
    let mut push = |severity: &str, section: &str, message: String, suggestion: &str| {
        issues.push(CardLintIssue {
            severity: severity.to_string(),
            section: section.to_string(),
            message,
            suggestion: suggestion.to_string(),
        });
    };

    if card.name.trim().is_empty() {
        push(
            "error",
            "basic",
            "角色名称为空".into(),
            "请在「基础设定」中填写清晰的角色/世界名称。",
        );
    }
    if card.description.trim().is_empty() {
        push(
            "warn",
            "basic",
            "核心人设（Description）为空".into(),
            "补充人物背景、性格核心、外貌特征与行动底线，模型才能稳定扮演。",
        );
    }
    if card.first_mes.trim().is_empty() {
        push(
            "error",
            "greetings",
            "主开场白（First Message）为空".into(),
            "开场白决定文风、视角与第一幕张力，至少编写 1 条完整开场白。",
        );
    }

    if always_on_total > 8_000 {
        push(
            "error",
            "worldbook",
            format!("常驻上下文过高（约 {always_on_total} tokens），容易挤压对话记忆与抬高费用"),
            "将背景细节、次要地点与支线人物从主设定或蓝灯条目改为绿灯关键词触发。",
        );
    } else if always_on_total > 4_000 {
        push(
            "warn",
            "worldbook",
            format!("常驻上下文偏重（约 {always_on_total} tokens）"),
            "建议将非每轮必需的背景设定拆分进绿灯世界书条目以优化响应速度。",
        );
    }

    // Check unbalanced CBS `{{...}}` macros across core fields
    for (label, section, text) in [
        ("核心人设", "basic", card.description.as_str()),
        ("性格摘要", "basic", card.personality.as_str()),
        ("场景背景", "basic", card.scenario.as_str()),
        ("系统覆盖", "basic", card.system_prompt.as_str()),
        ("主开场白", "greetings", card.first_mes.as_str()),
    ] {
        if has_unbalanced_cbs_braces(text) {
            push(
                "warn",
                section,
                format!("「{label}」存在未闭合的 `{{{{...}}}}` 宏括号"),
                "检查 `{{char}}` / `{{user}}` / `{{getvar::...}}` 是否漏写成对大括号。",
            );
        }
    }

    for (idx, g) in card.alternate_greetings.iter().enumerate() {
        if has_unbalanced_cbs_braces(g) {
            push(
                "warn",
                "greetings",
                format!("备用开场白 #{} 存在未闭合的 `{{{{...}}}}` 宏括号", idx + 2),
                "补齐成对双大括号，避免宏展开失效。",
            );
        }
    }

    // Worldbook static hygiene checks
    for (idx, entry) in card.lorebook.iter().enumerate() {
        let title = if entry.name.trim().is_empty() {
            format!("词条 #{}", idx + 1)
        } else {
            entry.name.clone()
        };
        if entry.enabled && !entry.constant && entry.keys.iter().all(|k| k.trim().is_empty()) {
            push(
                "warn",
                "worldbook",
                format!("绿灯世界书「{title}」未设置任何触发关键词（永远不会被激活）"),
                "添加 2~5 个精准触发词，或勾选为「蓝灯常驻」。",
            );
        }
        if entry.enabled && entry.content.trim().is_empty() {
            push(
                "warn",
                "worldbook",
                format!("世界书「{title}」正文内容为空"),
                "填写具体设定内容或删除空条目。",
            );
        }
        if entry
            .keys
            .iter()
            .any(|k| !k.trim().is_empty() && k.trim().chars().count() == 1)
        {
            push(
                "info",
                "worldbook",
                format!("世界书「{title}」包含单字触发词，容易误触发"),
                "建议使用 ≥2 字的专名、地点或道具名作为关键词。",
            );
        }
    }

    // Regex & light-frontend hygiene checks
    for (idx, rx) in card.regex_scripts.iter().enumerate() {
        let title = if rx.name.trim().is_empty() {
            format!("正则 #{}", idx + 1)
        } else {
            rx.name.clone()
        };
        if rx.enabled && rx.find_regex.trim().is_empty() {
            push(
                "warn",
                "regex",
                format!("正则「{title}」匹配表达式为空"),
                "填写正则或关闭该脚本。",
            );
            continue;
        }
        if rx.enabled {
            let trimmed = rx.find_regex.trim();
            let pattern = if trimmed.starts_with('/') {
                if let Some(last) = trimmed.rfind('/') {
                    if last > 0 {
                        &trimmed[1..last]
                    } else {
                        trimmed
                    }
                } else {
                    trimmed
                }
            } else {
                trimmed
            };
            if let Err(err) = fancy_regex::Regex::new(pattern) {
                push(
                    "error",
                    "regex",
                    format!("正则「{title}」语法错误：{err}"),
                    "修正转义或括号配对，避免运行态渲染跳过该规则。",
                );
            }
            if rx.replace_string.contains("<img")
                && (rx.replace_string.contains("http://") || rx.replace_string.contains("https://"))
            {
                push(
                    "info",
                    "regex",
                    format!("轻前端正则「{title}」包含外链 `<img>` 图片"),
                    "外链图床可能失效或被跨域拦截，优先使用纯 CSS / 内联 SVG 或本地资源。",
                );
            }
        }
    }

    if card.avatar_path.as_deref().map(str::trim).unwrap_or("").is_empty() {
        push(
            "info",
            "cover",
            "尚未设置专属封面立绘（导出 PNG 时将使用默认羊皮纸纹章封面）".into(),
            "可在「立绘与封面」上传本地图片或调用 AI 生图生成封面。",
        );
    }

    let error_count = issues.iter().filter(|i| i.severity == "error").count();
    let warn_count = issues.iter().filter(|i| i.severity == "warn").count();

    CardLintReport {
        token_budget: CardTokenBudget {
            description,
            personality,
            scenario,
            system_prompt,
            post_history_instructions,
            mes_example,
            first_mes,
            constant_lorebook,
            selective_lorebook,
            always_on_total,
            total_with_selective,
        },
        issues,
        error_count,
        warn_count,
    }
}

/// Build LLM messages for the built-in Card Authoring Copilot.
/// Instructs the model to reply concisely AND return structured, reviewable `proposals[]`
/// that the user can inspect and selectively adopt (never silently overwriting user prose).
pub fn build_card_copilot_messages(
    card: &CharacterCard,
    history: &[(String, String)],
    user_message: &str,
    material_excerpt: Option<&str>,
) -> Vec<Value> {
    let lore_summary: Vec<String> = card
        .lorebook
        .iter()
        .take(24)
        .map(|e| {
            let lamp = if e.constant { "蓝灯常驻" } else { "绿灯触发" };
            let keys = e.keys.join("/");
            format!("- [{}|{}] {} (keys: {})", e.id, lamp, e.name, keys)
        })
        .collect();
    let regex_summary: Vec<String> = card
        .regex_scripts
        .iter()
        .take(12)
        .map(|r| format!("- [{}] {} (`{}`)", r.id, r.name, r.find_regex))
        .collect();

    let clip = |s: &str, max_chars: usize| -> String {
        let trimmed = s.trim();
        if trimmed.chars().count() <= max_chars {
            trimmed.to_string()
        } else {
            let head: String = trimmed.chars().take(max_chars).collect();
            format!("{head}…(已截断)")
        }
    };

    let card_snapshot = format!(
        "角色卡名称：{}\n版本：{}\n标签：{}\n\n[description]\n{}\n\n[personality]\n{}\n\n[scenario]\n{}\n\n[first_mes]\n{}\n\n[alternate_greetings 数量] {}\n\n[世界书条目 ({} 条)]\n{}\n\n[卡内正则 ({} 条)]\n{}",
        card.name,
        card.character_version,
        card.tags.join(", "),
        clip(&card.description, 1600),
        clip(&card.personality, 600),
        clip(&card.scenario, 800),
        clip(&card.first_mes, 1200),
        card.alternate_greetings.len(),
        card.lorebook.len(),
        if lore_summary.is_empty() { "（暂无）".into() } else { lore_summary.join("\n") },
        card.regex_scripts.len(),
        if regex_summary.is_empty() { "（暂无）".into() } else { regex_summary.join("\n") },
    );

    let system = concat!(
        "你是 Elaina 写卡工坊的资深 SillyTavern 角色卡设计师与编辑副驾驶。\n",
        "你需要结合当前角色卡快照、用户指令（以及可选的参考素材），给出简洁专业的建议，并把具体修改输出为可供用户一键采纳的结构化提案。\n\n",
        "请严格输出一个合法 JSON 对象（不要在 JSON 外写多余说明）：\n",
        "{\n",
        "  \"reply\": \"给创作者的简明回复与设计理由（中文，自然平实，无套话）\",\n",
        "  \"proposals\": [\n",
        "    // 仅当用户要求撰写、改写、扩写、拆世界书或做轻前端时才填充；纯提问可返回 []\n",
        "  ]\n",
        "}\n\n",
        "proposals 支持的 op 格式：\n",
        "1. 修改文本字段：{\"op\":\"set_field\",\"field\":\"name|description|personality|scenario|firstMes|mesExample|systemPrompt|postHistoryInstructions|creatorNotes|characterVersion\",\"value\":\"完整新内容\",\"summary\":\"简述改动\"}\n",
        "2. 设置标签：{\"op\":\"set_tags\",\"tags\":[\"标签1\",\"标签2\"],\"summary\":\"更新标签\"}\n",
        "3. 新增备用开场白：{\"op\":\"add_greeting\",\"value\":\"完整开场白正文\",\"summary\":\"新增开场白：...\"}\n",
        "4. 修改指定备用开场白（0 表示 alternate_greetings[0]）：{\"op\":\"update_greeting\",\"index\":0,\"value\":\"完整正文\",\"summary\":\"修订备用开场白\"}\n",
        "5. 新增或更新世界书条目：{\"op\":\"upsert_lorebook\",\"summary\":\"新增/更新世界书：名称\",\"lorebookEntry\":{\"id\":\"可选已有id\",\"name\":\"条目名\",\"keys\":[\"关键词1\",\"关键词2\"],\"content\":\"具体设定内容\",\"constant\":false,\"position\":\"after_char\",\"depth\":4,\"order\":100}}\n",
        "6. 删除世界书条目：{\"op\":\"delete_lorebook\",\"targetId\":\"条目id\",\"summary\":\"删除冗余条目\"}\n",
        "7. 新增或更新轻前端/展示正则（优先纯 HTML+CSS 零脚本，配色用 var(--SmartThemeBodyColor) 适配深浅底色）：{\"op\":\"upsert_regex\",\"summary\":\"新增轻前端组件：...\",\"regexScript\":{\"id\":\"可选id\",\"name\":\"组件名\",\"findRegex\":\"/<tag>([\\\\s\\\\S]*?)<\\\\/tag>/g\",\"replaceString\":\"<style>...</style><div>$1</div>\",\"markdownOnly\":true,\"promptOnly\":false}}\n\n",
        "写作准则：\n",
        "- 角色设定要具象、有行为逻辑、信息差与语言习惯，避免空洞形容词堆砌和公式化 AI 套话；\n",
        "- 中大世界观务必把非每轮必需的背景拆成绿灯世界书条目（配 2~4 个精准关键词），控制主卡常驻 Token；\n",
        "- 严禁擅自生成涉未成年人性暴力或违法违规内容。"
    );

    let mut messages = vec![
        json!({ "role": "system", "content": system }),
        json!({
            "role": "user",
            "content": format!("# 当前正在编辑的角色卡快照\n{card_snapshot}")
        }),
        json!({
            "role": "assistant",
            "content": "{\"reply\":\"已读取当前角色卡结构与条目，请告诉我你想创作、拆解或打磨哪一部分。\",\"proposals\":[]}"
        }),
    ];

    for (role, text) in history.iter().rev().take(8).rev() {
        let r = if role == "assistant" { "assistant" } else { "user" };
        messages.push(json!({ "role": r, "content": text }));
    }

    let final_user = match material_excerpt.map(str::trim).filter(|s| !s.is_empty()) {
        Some(mat) => format!(
            "# 附带参考素材（请基于素材忠实提炼，勿凭空编造冲突设定）\n{}\n\n# 创作者指令\n{}",
            clip(mat, 14_000),
            user_message.trim()
        ),
        None => user_message.trim().to_string(),
    };
    messages.push(json!({ "role": "user", "content": final_user }));
    messages
}

pub fn parse_card_copilot_reply(raw: &str) -> CardCopilotResponse {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return CardCopilotResponse {
            reply: "模型未返回有效内容，请重试。".into(),
            proposals: Vec::new(),
        };
    }

    let mut candidate = trimmed.to_string();
    if let Some(start) = candidate.find("```") {
        let after = &candidate[start + 3..];
        let body_start = after.find('\n').map(|i| i + 1).unwrap_or(0);
        let body = &after[body_start..];
        if let Some(end) = body.rfind("```") {
            candidate = body[..end].trim().to_string();
        }
    }

    let parsed: Option<Value> = serde_json::from_str::<Value>(&candidate).ok().or_else(|| {
        let start = candidate.find('{')?;
        let end = candidate.rfind('}')?;
        (end > start)
            .then(|| serde_json::from_str::<Value>(&candidate[start..=end]).ok())
            .flatten()
    });

    let Some(obj) = parsed.as_ref().and_then(Value::as_object) else {
        return CardCopilotResponse {
            reply: trimmed.to_string(),
            proposals: Vec::new(),
        };
    };

    let reply = obj
        .get("reply")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("已生成修改提案，请在下方核对后选择采纳。")
        .to_string();

    let mut proposals = Vec::new();
    if let Some(arr) = obj.get("proposals").and_then(Value::as_array) {
        for (idx, item) in arr.iter().enumerate() {
            let Some(p) = item.as_object() else {
                continue;
            };
            let op = p
                .get("op")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("")
                .to_string();
            if op.is_empty() {
                continue;
            }
            let summary = p
                .get("summary")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(&op)
                .to_string();
            let field = p.get("field").and_then(Value::as_str).map(|s| s.trim().to_string());
            let value = p.get("value").and_then(Value::as_str).map(ToOwned::to_owned);
            let index = p
                .get("index")
                .and_then(Value::as_u64)
                .and_then(|n| usize::try_from(n).ok());
            let tags = p.get("tags").and_then(Value::as_array).map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect()
            });
            let lorebook_entry = p
                .get("lorebookEntry")
                .or_else(|| p.get("lorebook_entry"))
                .cloned();
            let regex_script = p
                .get("regexScript")
                .or_else(|| p.get("regex_script"))
                .cloned();
            let target_id = p
                .get("targetId")
                .or_else(|| p.get("target_id"))
                .and_then(Value::as_str)
                .map(|s| s.trim().to_string());

            proposals.push(CardCopilotProposal {
                id: format!("prop_{}_{}", idx, &stable_text_hash(&format!("{op}|{summary}|{idx}"))[..6]),
                op,
                summary,
                field,
                value,
                index,
                tags,
                lorebook_entry,
                regex_script,
                target_id,
            });
        }
    }

    CardCopilotResponse { reply, proposals }
}

fn sanitize_filename_part(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, '_' | '-') {
                c
            } else {
                '_'
            }
        })
        .take(36)
        .collect();
    let trimmed = cleaned.trim_matches('_');
    if trimmed.is_empty() {
        "entry".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Export a CharacterCard into a human- and external-Agent-friendly source directory
/// (`card.json`, Markdown prose files, `greetings/*.md`, `worldbook/*.md`, `regex.json`).
pub fn export_card_workspace_dir(
    card: &CharacterCard,
    dir: &Path,
) -> Result<CardWorkspaceSyncReport> {
    if dir.exists() {
        if !dir.is_dir() {
            return Err(AppError::Parse(format!(
                "目标路径不是文件夹：{}",
                dir.display()
            )));
        }
        let has_card_manifest = dir.join("card.json").is_file();
        if !has_card_manifest {
            let has_any_entry = std::fs::read_dir(dir)
                .map(|mut rd| rd.next().is_some())
                .unwrap_or(true);
            if has_any_entry {
                return Err(AppError::Parse(format!(
                    "目标目录非空且不包含 card.json（{}），为避免误覆盖或误删无关文件，请指定新的或空的专用角色卡子目录。",
                    dir.display()
                )));
            }
        }
    }
    std::fs::create_dir_all(dir)?;
    let greetings_dir = dir.join("greetings");
    let worldbook_dir = dir.join("worldbook");
    std::fs::create_dir_all(&greetings_dir)?;
    std::fs::create_dir_all(&worldbook_dir)?;

    let mut files_written = 0usize;

    let meta = json!({
        "id": card.id,
        "name": card.name,
        "characterVersion": card.character_version,
        "sourceUpdateUrl": card.source_update_url,
        "tags": card.tags,
        "linkedWorldbooks": card.linked_worldbooks,
        "memoryScope": card.memory_scope,
    });
    std::fs::write(dir.join("card.json"), serde_json::to_string_pretty(&meta)?)?;
    files_written += 1;

    for (filename, content) in [
        ("description.md", card.description.as_str()),
        ("personality.md", card.personality.as_str()),
        ("scenario.md", card.scenario.as_str()),
        ("system_prompt.md", card.system_prompt.as_str()),
        ("post_history.md", card.post_history_instructions.as_str()),
        ("mes_example.md", card.mes_example.as_str()),
        ("creator_notes.md", card.creator_notes.as_str()),
    ] {
        std::fs::write(dir.join(filename), content)?;
        files_written += 1;
    }

    // Clear old greeting/worldbook `.md` files so re-exports never leave stale orphans
    if let Ok(rd) = std::fs::read_dir(&greetings_dir) {
        for entry in rd.flatten() {
            if entry.path().extension().and_then(|e| e.to_str()) == Some("md") {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
    if let Ok(rd) = std::fs::read_dir(&worldbook_dir) {
        for entry in rd.flatten() {
            if entry.path().extension().and_then(|e| e.to_str()) == Some("md") {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }

    let mut greeting_files = 0usize;
    std::fs::write(greetings_dir.join("00_first_mes.md"), &card.first_mes)?;
    files_written += 1;
    greeting_files += 1;
    for (idx, alt) in card.alternate_greetings.iter().enumerate() {
        std::fs::write(
            greetings_dir.join(format!("{:02}_alternate.md", idx + 1)),
            alt,
        )?;
        files_written += 1;
        greeting_files += 1;
    }

    let mut lorebook_files = 0usize;
    for (idx, entry) in card.lorebook.iter().enumerate() {
        let mut header_entry = entry.clone();
        header_entry.content.clear();
        let meta_line = serde_json::to_string(&header_entry)?;
        let body = format!("<!-- elaina-lore: {meta_line} -->\n{}", entry.content);
        let fname = format!(
            "{:03}_{}.md",
            idx + 1,
            sanitize_filename_part(if entry.name.trim().is_empty() {
                &entry.id
            } else {
                &entry.name
            })
        );
        std::fs::write(worldbook_dir.join(fname), body)?;
        files_written += 1;
        lorebook_files += 1;
    }

    std::fs::write(
        dir.join("regex.json"),
        serde_json::to_string_pretty(&card.regex_scripts)?,
    )?;
    files_written += 1;

    Ok(CardWorkspaceSyncReport {
        directory: dir.to_string_lossy().to_string(),
        files_written,
        lorebook_files,
        greeting_files,
    })
}

/// Reload a CharacterCard from a source workspace directory created by `export_card_workspace_dir`
/// (or edited directly by an external Agent like TavernWeave / Antigravity).
pub fn import_card_workspace_dir(
    dir: &Path,
    existing_card: Option<&CharacterCard>,
) -> Result<CharacterCard> {
    let meta_path = dir.join("card.json");
    if !meta_path.is_file() {
        return Err(AppError::NotFound(format!(
            "目录缺少 card.json：{}",
            dir.display()
        )));
    }
    let meta_raw = std::fs::read_to_string(&meta_path)?;
    let meta: Value = serde_json::from_str(&meta_raw)
        .map_err(|e| AppError::Parse(format!("Invalid card.json in workspace: {e}")))?;

    let read_opt = |fname: &str| -> String {
        std::fs::read_to_string(dir.join(fname)).unwrap_or_default()
    };

    let name = meta
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .or_else(|| existing_card.map(|c| c.name.clone()))
        .ok_or_else(|| AppError::Parse("card.json is missing 'name'".into()))?;

    let description = read_opt("description.md");
    let personality = read_opt("personality.md");
    let scenario = read_opt("scenario.md");
    let system_prompt = read_opt("system_prompt.md");
    let post_history_instructions = read_opt("post_history.md");
    let mes_example = read_opt("mes_example.md");
    let creator_notes = read_opt("creator_notes.md");

    let greetings_dir = dir.join("greetings");
    let mut greeting_entries: Vec<(String, String)> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(&greetings_dir) {
        for entry in rd.flatten() {
            let p = entry.path();
            if p.extension().and_then(|e| e.to_str()) == Some("md") {
                if let Ok(txt) = std::fs::read_to_string(&p) {
                    let fname = p
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("")
                        .to_string();
                    greeting_entries.push((fname, txt));
                }
            }
        }
    }
    greeting_entries.sort_by(|a, b| a.0.cmp(&b.0));
    let first_mes = greeting_entries
        .first()
        .map(|(_, s)| s.clone())
        .unwrap_or_default();
    let alternate_greetings: Vec<String> = greeting_entries
        .into_iter()
        .skip(1)
        .map(|(_, s)| s)
        .filter(|s| !s.trim().is_empty())
        .collect();

    let worldbook_dir = dir.join("worldbook");
    let mut wb_files: Vec<(String, std::path::PathBuf)> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(&worldbook_dir) {
        for entry in rd.flatten() {
            let p = entry.path();
            if p.extension().and_then(|e| e.to_str()) == Some("md") {
                let fname = p
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("")
                    .to_string();
                wb_files.push((fname, p));
            }
        }
    }
    wb_files.sort_by(|a, b| a.0.cmp(&b.0));

    let mut lorebook: Vec<LorebookEntry> = Vec::new();
    for (idx, (fname, path)) in wb_files.into_iter().enumerate() {
        let Ok(raw) = std::fs::read_to_string(&path) else {
            continue;
        };
        if let Some(rest) = raw.strip_prefix("<!-- elaina-lore:") {
            if let Some(end) = rest.find("-->") {
                let json_part = rest[..end].trim();
                let body = rest[end + 3..].trim_start_matches(['\r', '\n']).to_string();
                if let Ok(mut entry) = serde_json::from_str::<LorebookEntry>(json_part) {
                    entry.content = body;
                    lorebook.push(entry);
                    continue;
                }
            }
        }
        // Plain Markdown fallback: treat filename stem as entry name & keyword
        let stem = fname.trim_end_matches(".md").to_string();
        lorebook.push(LorebookEntry {
            id: format!("lore_ws_{idx}"),
            name: stem.clone(),
            keys: vec![stem],
            secondary_keys: Vec::new(),
            content: raw.trim().to_string(),
            priority: 10,
            order: 100 + idx as i32,
            position: LorebookPosition::AfterChar,
            depth: 4,
            role: PromptRole::System,
            enabled: true,
            constant: false,
            selective: false,
            use_regex: false,
            recursive: true,
            prevent_recursion: false,
            case_sensitive: false,
            match_whole_words: false,
            scan_depth: None,
            selective_logic: Default::default(),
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
        });
    }

    let regex_path = dir.join("regex.json");
    let regex_scripts: Vec<RegexScript> = if regex_path.is_file() {
        let raw = std::fs::read_to_string(&regex_path)?;
        serde_json::from_str(&raw).map_err(|e| {
            AppError::Parse(format!(
                "工作区 regex.json 解析失败（已阻断导入以防清空卡内正则脚本）：{e}"
            ))
        })?
    } else {
        Vec::new()
    };

    let id = meta
        .get("id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .or_else(|| existing_card.map(|c| c.id.clone()))
        .unwrap_or_else(|| {
            format!(
                "card_ws_{}",
                &stable_text_hash(&format!("{name}|{description}"))[..10]
            )
        });

    let tags = meta
        .get("tags")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default();
    let linked_worldbooks = meta
        .get("linkedWorldbooks")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default();

    Ok(CharacterCard {
        id,
        name,
        character_version: meta
            .get("characterVersion")
            .and_then(Value::as_str)
            .unwrap_or("1.0.0")
            .to_string(),
        source_update_url: meta
            .get("sourceUpdateUrl")
            .and_then(Value::as_str)
            .map(ToOwned::to_owned),
        description,
        personality,
        scenario,
        first_mes,
        mes_example,
        system_prompt,
        creator_notes,
        post_history_instructions,
        alternate_greetings,
        tags,
        visual_kind: existing_card
            .map(|c| c.visual_kind)
            .unwrap_or(CharacterVisualKind::CardAvatar),
        avatar_path: existing_card.and_then(|c| c.avatar_path.clone()),
        expression_sprites: existing_card
            .map(|c| c.expression_sprites.clone())
            .unwrap_or_else(BTreeMap::new),
        voice_binding: existing_card.and_then(|c| c.voice_binding.clone()),
        memory_scope: existing_card
            .map(|c| c.memory_scope)
            .unwrap_or(MemoryScope::Isolated),
        lorebook,
        linked_worldbooks,
        regex_scripts,
        tavern_helper_scripts: existing_card
            .map(|c| c.tavern_helper_scripts.clone())
            .unwrap_or_default(),
        ruby_analyzer_config: existing_card.and_then(|c| c.ruby_analyzer_config.clone()),
        creator: existing_card.and_then(|c| c.creator.clone()),
        depth_prompt: existing_card.and_then(|c| c.depth_prompt.clone()),
        extensions: existing_card.and_then(|c| c.extensions.clone()),
        is_summary: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::service::performance::parse_imported_card_bytes;

    fn sample_workshop_card() -> CharacterCard {
        CharacterCard {
            id: "card_workshop_demo".into(),
            name: "雾港守灯人·莉莎".into(),
            character_version: "1.2.0".into(),
            source_update_url: None,
            description: "守望北海雾港灯塔的炼金技师，随身佩戴银质怀表。".into(),
            personality: "外冷内热、毒舌但守信".into(),
            scenario: "暴风雨夜的灯塔顶层，煤油灯微弱晃动。".into(),
            first_mes: "（她抬手压住被风吹起的帽檐）“这么晚还敢摸上灯塔，胆子倒是不小。”".into(),
            mes_example: String::new(),
            system_prompt: String::new(),
            creator_notes: "适用于慢热悬疑日常。".into(),
            post_history_instructions: String::new(),
            alternate_greetings: vec!["清晨的雾港响起汽笛声，莉莎正擦拭透镜。".into()],
            tags: vec!["悬疑".into(), "蒸汽朋克".into()],
            visual_kind: CharacterVisualKind::CardAvatar,
            avatar_path: None,
            expression_sprites: BTreeMap::new(),
            voice_binding: None,
            memory_scope: MemoryScope::Isolated,
            lorebook: vec![
                LorebookEntry {
                    id: "lore_lamp".into(),
                    name: "雾港主灯塔".into(),
                    keys: vec!["灯塔".into(), "雾港".into()],
                    secondary_keys: Vec::new(),
                    content: "建于旧历 84 年的七层石砌灯塔，地下藏着旧航道海图。".into(),
                    priority: 10,
                    order: 100,
                    position: LorebookPosition::AfterChar,
                    depth: 4,
                    role: PromptRole::System,
                    enabled: true,
                    constant: false,
                    selective: false,
                    use_regex: false,
                    recursive: true,
                    prevent_recursion: false,
                    case_sensitive: false,
                    match_whole_words: false,
                    scan_depth: None,
                    selective_logic: Default::default(),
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
                },
                LorebookEntry {
                    id: "lore_dead".into(),
                    name: "未配词条".into(),
                    keys: Vec::new(),
                    secondary_keys: Vec::new(),
                    content: "这条没有触发词。".into(),
                    priority: 10,
                    order: 101,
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
                    scan_depth: None,
                    selective_logic: Default::default(),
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
                },
            ],
            linked_worldbooks: Vec::new(),
            regex_scripts: vec![RegexScript {
                id: "rx_note".into(),
                name: "电报卡片".into(),
                enabled: true,
                find_regex: "/<wire>([\\s\\S]*?)<\\/wire>/g".into(),
                replace_string: "<div class=\"wire\">$1</div>".into(),
                placement: vec![RegexPlacement::AiOutput],
                markdown_only: true,
                prompt_only: false,
                run_on_edit: false,
                min_depth: None,
                max_depth: None,
                trim_strings: Vec::new(),
                substitute_regex: 0,
            }],
            tavern_helper_scripts: Vec::new(),
            ruby_analyzer_config: None,
            creator: None,
            depth_prompt: None,
            extensions: None,
            is_summary: false,
        }
    }

    #[test]
    fn encodes_png_with_v2_and_v3_chunks_and_round_trips_through_importer() {
        let card = sample_workshop_card();
        let png_bytes = encode_chara_card_png(&card, None).expect("fallback PNG encode");
        assert!(png_bytes.starts_with(PNG_SIGNATURE));

        // Re-encoding over an existing PNG must replace stale metadata cleanly without duplicating
        let mut modified = card.clone();
        modified.name = "雾港守灯人·莉莎V2".into();
        let reencoded = encode_chara_card_png(&modified, Some(&png_bytes)).expect("re-encode PNG");

        let parsed = parse_imported_card_bytes(&reencoded).expect("round-trip parse");
        assert_eq!(parsed.card.name, "雾港守灯人·莉莎V2");
        assert_eq!(parsed.card.description, card.description);
        assert_eq!(parsed.card.alternate_greetings.len(), 1);
        assert_eq!(parsed.card.lorebook.len(), 2);
        assert_eq!(parsed.card.regex_scripts.len(), 1);
        assert_eq!(parsed.card.tags, vec!["悬疑".to_string(), "蒸汽朋克".to_string()]);
    }

    #[test]
    fn lints_card_token_budget_and_catches_dead_lorebook_and_bad_regex() {
        let mut card = sample_workshop_card();
        card.description.push_str(" {{char");
        card.regex_scripts[0].find_regex = "/[unclosed/g".into();
        let report = lint_character_card(&card);
        assert!(report.token_budget.always_on_total > 0);
        assert!(report.issues.iter().any(|i| i.message.contains("未闭合")));
        assert!(report.issues.iter().any(|i| i.message.contains("未设置任何触发关键词")));
        assert!(report.issues.iter().any(|i| i.severity == "error" && i.section == "regex"));
    }

    #[test]
    fn parses_fenced_copilot_json_proposals_and_degrades_plain_text() {
        let fenced = "```json\n{\"reply\":\"已补写场景并拆分世界书\",\"proposals\":[{\"op\":\"set_field\",\"field\":\"scenario\",\"value\":\"雨夜雾港\",\"summary\":\"完善场景\"},{\"op\":\"upsert_lorebook\",\"summary\":\"新增雾港词条\",\"lorebookEntry\":{\"name\":\"雾港\",\"keys\":[\"雾港\"],\"content\":\"北海小港\",\"constant\":false}}]}\n```";
        let res = parse_card_copilot_reply(fenced);
        assert_eq!(res.reply, "已补写场景并拆分世界书");
        assert_eq!(res.proposals.len(), 2);
        assert_eq!(res.proposals[0].op, "set_field");
        assert_eq!(res.proposals[1].op, "upsert_lorebook");

        let plain = parse_card_copilot_reply("建议把开场白改成第一人称切入。");
        assert_eq!(plain.proposals.len(), 0);
        assert!(plain.reply.contains("第一人称"));
    }

    #[test]
    fn exports_and_reloads_card_workspace_directory_losslessly() {
        let card = sample_workshop_card();
        let dir = std::env::temp_dir().join(format!("elaina_ws_roundtrip_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let report = export_card_workspace_dir(&card, &dir).expect("export workspace");
        assert_eq!(report.lorebook_files, 2);
        assert_eq!(report.greeting_files, 2);

        let reloaded = import_card_workspace_dir(&dir, Some(&card)).expect("import workspace");
        assert_eq!(reloaded.name, card.name);
        assert_eq!(reloaded.description, card.description);
        assert_eq!(reloaded.first_mes, card.first_mes);
        assert_eq!(reloaded.alternate_greetings, card.alternate_greetings);
        assert_eq!(reloaded.lorebook.len(), card.lorebook.len());
        assert_eq!(reloaded.lorebook[0].keys, card.lorebook[0].keys);
        assert_eq!(reloaded.regex_scripts.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn refuses_exporting_card_workspace_into_non_empty_non_card_directory() {
        let card = sample_workshop_card();
        let dir = std::env::temp_dir().join(format!("elaina_ws_guard_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("mkdir");
        std::fs::write(dir.join("unrelated.txt"), "keep me").expect("write marker");

        let err = export_card_workspace_dir(&card, &dir).expect_err("must reject unrelated non-empty dir");
        assert!(err.to_string().contains("card.json"));
        assert!(dir.join("unrelated.txt").is_file());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn transcodes_jpeg_and_webp_covers_to_png_and_rejects_corrupted_cover() {
        let card = sample_workshop_card();
        let img = image::RgbImage::from_fn(4, 4, |x, y| {
            image::Rgb([(x * 60) as u8, (y * 60) as u8, 128])
        });
        let dyn_img = image::DynamicImage::ImageRgb8(img);

        // 1. JPEG cover -> transcoded to valid PNG with embedded V2/V3 metadata
        let mut jpg_bytes = Vec::new();
        dyn_img
            .write_to(&mut std::io::Cursor::new(&mut jpg_bytes), image::ImageFormat::Jpeg)
            .expect("encode jpeg");
        assert!(jpg_bytes.starts_with(&[0xff, 0xd8]));

        let png_from_jpg = encode_chara_card_png(&card, Some(&jpg_bytes)).expect("transcode jpg");
        assert!(png_from_jpg.starts_with(PNG_SIGNATURE));
        let decoded_jpg_png = image::load_from_memory(&png_from_jpg).expect("valid transcoded png");
        assert_eq!(decoded_jpg_png.width(), 4);
        assert_eq!(decoded_jpg_png.height(), 4);
        let parsed_jpg = parse_imported_card_bytes(&png_from_jpg).expect("round-trip jpg card");
        assert_eq!(parsed_jpg.card.name, card.name);

        // 2. WebP cover -> transcoded to valid PNG with embedded metadata
        let mut webp_bytes = Vec::new();
        dyn_img
            .write_to(&mut std::io::Cursor::new(&mut webp_bytes), image::ImageFormat::WebP)
            .expect("encode webp");
        assert!(webp_bytes.starts_with(b"RIFF"));

        let png_from_webp =
            encode_chara_card_png(&card, Some(&webp_bytes)).expect("transcode webp");
        assert!(png_from_webp.starts_with(PNG_SIGNATURE));
        let decoded_webp_png =
            image::load_from_memory(&png_from_webp).expect("valid transcoded webp png");
        assert_eq!(decoded_webp_png.width(), 4);
        assert_eq!(decoded_webp_png.height(), 4);
        let parsed_webp = parse_imported_card_bytes(&png_from_webp).expect("round-trip webp card");
        assert_eq!(parsed_webp.card.name, card.name);

        // 3. Corrupted cover bytes -> explicit error (NEVER silently fall back to parchment!)
        let err = encode_chara_card_png(&card, Some(b"not-a-valid-image-payload"))
            .expect_err("corrupted cover must error explicitly");
        assert!(err.to_string().contains("封面图片解码失败"));
    }

    #[test]
    fn import_card_workspace_returns_error_on_corrupted_regex_json() {
        let card = sample_workshop_card();
        let dir = std::env::temp_dir().join(format!("elaina_ws_bad_regex_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        export_card_workspace_dir(&card, &dir).expect("export workspace");

        // Corrupt regex.json with a syntax error (e.g. trailing comma)
        std::fs::write(dir.join("regex.json"), "[{\"id\": \"rx1\",}]").expect("write broken regex");
        let err = import_card_workspace_dir(&dir, Some(&card))
            .expect_err("corrupted regex.json must block import");
        assert!(err.to_string().contains("regex.json"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn round_trips_tavern_helper_scripts_and_lorebook_entry_extensions_through_export_and_import() {
        let mut card = sample_workshop_card();
        card.creator = Some("OriginalAuthor".into());
        card.depth_prompt = Some(json!({
            "prompt": "Maintain atmospheric tension.",
            "depth": 2,
            "role": "system"
        }));
        let mut raw_ext = serde_json::Map::new();
        raw_ext.insert("talkativeness".into(), json!("0.85"));
        raw_ext.insert("custom_card_meta".into(), json!({ "origin": "chub" }));
        card.extensions = Some(raw_ext);
        card.lorebook[0].extensions = Some(json!({
            "display_index": 7,
            "custom_plugin_flag": "keep_me",
            "vectorized": true
        }));
        card.tavern_helper_scripts.push(crate::domain::stage::TavernHelperScript {
            id: "th_card_script_1".into(),
            name: "HUD Bootstrap".into(),
            content: "eventOn('msg', () => {});".into(),
            info: "card helper".into(),
            enabled: true,
            buttons: vec![crate::domain::stage::TavernHelperButton {
                name: "重置状态".into(),
                visible: true,
            }],
            data_json: Some(r#"{"theme":"parchment"}"#.into()),
        });

        let png = encode_chara_card_png(&card, None).expect("encode png");
        let parsed = parse_imported_card_bytes(&png).expect("round-trip parse");
        assert_eq!(parsed.card.creator.as_deref(), Some("OriginalAuthor"));
        assert_eq!(
            parsed
                .card
                .depth_prompt
                .as_ref()
                .and_then(|v| v.get("prompt"))
                .and_then(Value::as_str),
            Some("Maintain atmospheric tension.")
        );
        let parsed_ext = parsed
            .card
            .extensions
            .as_ref()
            .expect("card extensions preserved");
        assert_eq!(parsed_ext.get("talkativeness"), Some(&json!("0.85")));
        assert_eq!(
            parsed_ext
                .get("custom_card_meta")
                .and_then(|v| v.get("origin")),
            Some(&json!("chub"))
        );

        assert_eq!(parsed.card.tavern_helper_scripts.len(), 1);
        assert_eq!(parsed.card.tavern_helper_scripts[0].id, "th_card_script_1");
        assert_eq!(parsed.card.tavern_helper_scripts[0].buttons.len(), 1);
        assert_eq!(parsed.card.tavern_helper_scripts[0].buttons[0].name, "重置状态");
        assert!(parsed.card.tavern_helper_scripts[0].data_json.is_some());

        let lore_ext = parsed.card.lorebook[0]
            .extensions
            .as_ref()
            .expect("lorebook entry extensions preserved");
        assert_eq!(lore_ext["display_index"], json!(7));
        assert_eq!(lore_ext["custom_plugin_flag"], json!("keep_me"));
        assert_eq!(lore_ext["vectorized"], json!(true));

        // Empty creator falls back to "Elaina Card Workshop"
        let default_card = sample_workshop_card();
        let exported_default = build_chara_card_spec_value(&default_card, true);
        assert_eq!(
            exported_default["data"]["creator"],
            json!("Elaina Card Workshop")
        );
    }
}
