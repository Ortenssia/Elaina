//! ComfyUI HTTP workflow adapter & portable workflow JSON store.
//!
//! Supports any ComfyUI API-format workflow graph (Anima3 DiT + Qwen3 CLIP + Qwen-Image VAE,
//! Flux, SDXL, Illustrious, Moss, LoRA chains, IP-Adapter/reference graphs) via pure HTTP:
//!   1. Optional `POST /upload/image` when reference image & `%reference_image%` are present
//!   2. JSON-tree-safe placeholder substitution (`%prompt%`, `%negative_prompt%`, `%width%`,
//!      `%height%`, `%seed%`, `%reference_image%`)
//!   3. `POST /prompt` -> bounded `GET /history/{prompt_id}` polling -> `GET /view`

use super::auxiliary_http::{bounded_body, client, http_url};
use super::image_generation::{
    raster_extension, DrawingOptions, GeneratedImage, ReferenceImageInput, MAX_IMAGE_BYTES,
};
use crate::infra::loader::config::ProviderConfig;
use crate::{AppError, Result};
use chrono::Utc;
use reqwest::Url;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const MAX_WORKFLOW_BYTES: usize = 2 * 1024 * 1024;
const COMFY_POLL_INTERVAL_MS: u64 = 750;
const COMFY_HISTORY_MAX_BYTES: usize = 8 * 1024 * 1024;

static SEED_COUNTER: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComfyWorkflowRecord {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub updated_at: String,
    #[serde(default)]
    pub placeholders: Vec<String>,
    pub workflow_json: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComfyWorkflowSummary {
    pub id: String,
    pub name: String,
    pub description: String,
    pub updated_at: String,
    pub placeholders: Vec<String>,
    pub node_count: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComfyAutoMapSummary {
    pub already_templated: bool,
    pub mapped_positive_node: Option<String>,
    pub mapped_negative_node: Option<String>,
    pub mapped_latent_node: Option<String>,
    pub mapped_seed_nodes: Vec<String>,
    pub detected_reference_nodes: Vec<String>,
    pub placeholders: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComfyProbeResult {
    pub ok: bool,
    pub base_url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comfy_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vram_total_mb: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vram_free_mb: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

pub fn comfy_workflows_dir(runtime_root: &Path) -> PathBuf {
    runtime_root.join("Data").join("ComfyWorkflows")
}

pub fn normalize_comfy_base_url(base: &str) -> Result<Url> {
    let mut url = http_url(base.trim())?;
    if url.query().is_some() {
        return Err(AppError::Config("ComfyUI 地址不能包含查询参数".into()));
    }
    let clean_path = url.path().trim_end_matches('/').to_string();
    url.set_path(&clean_path);
    Ok(url)
}

fn comfy_sub_url(base: &Url, subpath: &str) -> Result<Url> {
    let mut url = base.clone();
    let prefix = url.path().trim_end_matches('/');
    let suffix = subpath.trim_start_matches('/');
    url.set_path(&format!("{prefix}/{suffix}"));
    Ok(url)
}

pub fn parse_comfy_size(size: Option<&str>) -> Result<(u32, u32)> {
    let raw = size.map(str::trim).filter(|s| !s.is_empty() && *s != "auto");
    let Some(spec) = raw else {
        return Ok((1024, 1024));
    };
    let lower = spec.to_ascii_lowercase();
    let (w_str, h_str) = lower
        .split_once('x')
        .ok_or_else(|| AppError::Config("ComfyUI 尺寸格式须为 宽x高（例如 832x1216）".into()))?;
    let w: u32 = w_str
        .trim()
        .parse()
        .map_err(|_| AppError::Config("ComfyUI 宽度不是有效整数".into()))?;
    let h: u32 = h_str
        .trim()
        .parse()
        .map_err(|_| AppError::Config("ComfyUI 高度不是有效整数".into()))?;
    if !(256..=2048).contains(&w) || !(256..=2048).contains(&h) || w % 8 != 0 || h % 8 != 0 {
        return Err(AppError::Config(
            "ComfyUI 宽高须在 256–2048 像素之间且为 8 的倍数".into(),
        ));
    }
    Ok((w, h))
}

fn is_windows_reserved_device_name(name: &str) -> bool {
    let base = name.split('.').next().unwrap_or(name);
    matches!(
        base.to_ascii_uppercase().as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

fn sanitize_workflow_id(raw: &str) -> Result<String> {
    let cleaned: String = raw
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '_' | '-') {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches('_').to_string();
    if trimmed.is_empty() || trimmed.len() > 64 {
        return Err(AppError::Config(
            "工作流 ID 须为 1–64 个字母/数字/下划线字符".into(),
        ));
    }
    if is_windows_reserved_device_name(&trimmed) {
        return Err(AppError::Config(format!(
            "工作流 ID 不能使用 Windows 保留设备名：{trimmed}"
        )));
    }
    Ok(trimmed)
}

fn make_workflow_id_from_name(name: &str) -> String {
    let ascii: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
        .map(|c| c.to_ascii_lowercase())
        .take(28)
        .collect();
    let ts = Utc::now().timestamp_millis();
    if ascii.is_empty() {
        format!("wf_{ts}")
    } else {
        format!("wf_{ascii}_{ts}")
    }
}

pub fn collect_workflow_placeholders(value: &Value) -> Vec<String> {
    let mut found = BTreeSet::new();
    fn walk(v: &Value, out: &mut BTreeSet<String>) {
        match v {
            Value::String(s) => {
                for token in [
                    "%prompt%",
                    "%negative_prompt%",
                    "%width%",
                    "%height%",
                    "%seed%",
                    "%reference_image%",
                ] {
                    if s.contains(token) {
                        out.insert(token.to_string());
                    }
                }
            }
            Value::Array(arr) => {
                for item in arr {
                    walk(item, out);
                }
            }
            Value::Object(map) => {
                for val in map.values() {
                    walk(val, out);
                }
            }
            _ => {}
        }
    }
    walk(value, &mut found);
    found.into_iter().collect()
}

fn is_valid_api_workflow_object(value: &Value) -> bool {
    let Some(obj) = value.as_object() else {
        return false;
    };
    if obj.is_empty() {
        return false;
    }
    // Reject UI-format workflows (which have top-level `nodes` array + `links` array and no `class_type` node entries).
    let has_class_type_node = obj
        .values()
        .any(|node| node.get("class_type").and_then(Value::as_str).is_some());
    has_class_type_node
}

fn resolve_linked_node_id(input_val: Option<&Value>) -> Option<String> {
    let arr = input_val?.as_array()?;
    let first = arr.first()?;
    match first {
        Value::String(s) if !s.trim().is_empty() => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn find_prompt_text_fields(node: &Value) -> Vec<&'static str> {
    let Some(inputs) = node.get("inputs").and_then(Value::as_object) else {
        return Vec::new();
    };
    let mut fields = Vec::new();
    // Dual-encoder nodes like CLIPTextEncodeFlux expose both `clip_l` and `t5xxl`.
    for key in ["clip_l", "t5xxl"] {
        if inputs.get(key).is_some_and(Value::is_string) {
            fields.push(key);
        }
    }
    if !fields.is_empty() {
        return fields;
    }
    for key in ["text", "prompt", "string"] {
        if inputs.get(key).is_some_and(Value::is_string) {
            fields.push(key);
            break;
        }
    }
    fields
}

fn find_prompt_text_field(node: &Value) -> Option<&'static str> {
    find_prompt_text_fields(node).into_iter().next()
}

fn sort_node_ids_numerically(ids: &mut [String]) {
    ids.sort_by(|a, b| match (a.parse::<u64>(), b.parse::<u64>()) {
        (Ok(na), Ok(nb)) => na.cmp(&nb).then_with(|| a.cmp(b)),
        (Ok(_), Err(_)) => std::cmp::Ordering::Less,
        (Err(_), Ok(_)) => std::cmp::Ordering::Greater,
        (Err(_), Err(_)) => a.cmp(b),
    });
}

/// Trace from a node reference (possibly passing through helper conditioning nodes) to an editable text-encoding node.
fn trace_prompt_node_id(nodes: &Map<String, Value>, start_id: &str, depth: usize) -> Option<String> {
    if depth > 6 {
        return None;
    }
    let node = nodes.get(start_id)?;
    let class_type = node
        .get("class_type")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_ascii_lowercase();
    if (class_type.contains("cliptextencode")
        || class_type.contains("prompt")
        || class_type.contains("text"))
        && find_prompt_text_field(node).is_some()
    {
        return Some(start_id.to_string());
    }
    let inputs = node.get("inputs")?.as_object()?;
    for key in ["conditioning", "positive", "negative", "text", "prompt"] {
        if let Some(next_id) = resolve_linked_node_id(inputs.get(key)) {
            if let Some(found) = trace_prompt_node_id(nodes, &next_id, depth + 1) {
                return Some(found);
            }
        }
    }
    None
}

/// Inspect a raw ComfyUI `Save (API Format)` JSON graph and inject `%prompt%`,
/// `%negative_prompt%`, `%width%`, `%height%`, and `%seed%` placeholders when none exist yet.
pub fn auto_annotate_comfy_workflow(raw_workflow: &Value) -> Result<(Value, ComfyAutoMapSummary)> {
    if !is_valid_api_workflow_object(raw_workflow) {
        return Err(AppError::Parse(
            "请导出 ComfyUI 的 API 格式工作流（菜单 File -> Export (API) 或开启 Dev Mode 后 Save (API Format)），当前 JSON 不是包含 class_type 节点的 API 工作流。".into(),
        ));
    }

    let existing = collect_workflow_placeholders(raw_workflow);
    if existing.iter().any(|p| p == "%prompt%") {
        return Ok((
            raw_workflow.clone(),
            ComfyAutoMapSummary {
                already_templated: true,
                placeholders: existing,
                ..Default::default()
            },
        ));
    }

    let mut annotated = raw_workflow.clone();
    let mut summary = ComfyAutoMapSummary::default();
    let Some(nodes) = annotated.as_object_mut() else {
        return Err(AppError::Parse("工作流 JSON 顶层必须是对象".into()));
    };

    let snapshot = nodes.clone();
    let mut positive_node_id: Option<String> = None;
    let mut negative_node_id: Option<String> = None;

    // 1. Discover positive/negative prompt nodes by tracing from sampler / guider nodes.
    let mut ordered_ids: Vec<String> = snapshot.keys().cloned().collect();
    sort_node_ids_numerically(&mut ordered_ids);
    for id in &ordered_ids {
        let Some(node) = snapshot.get(id) else {
            continue;
        };
        let class_lower = node
            .get("class_type")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_ascii_lowercase();
        let Some(inputs) = node.get("inputs").and_then(Value::as_object) else {
            continue;
        };

        if class_lower.contains("sampler") || class_lower.contains("guider") {
            if positive_node_id.is_none() {
                if let Some(pos_ref) = resolve_linked_node_id(inputs.get("positive"))
                    .or_else(|| resolve_linked_node_id(inputs.get("conditioning")))
                {
                    positive_node_id = trace_prompt_node_id(&snapshot, &pos_ref, 0);
                }
            }
            if negative_node_id.is_none() {
                if let Some(neg_ref) = resolve_linked_node_id(inputs.get("negative")) {
                    negative_node_id = trace_prompt_node_id(&snapshot, &neg_ref, 0);
                }
            }
        }
    }

    // Fallback: if no sampler link resolved, pick CLIPTextEncode nodes by title or order.
    if positive_node_id.is_none() {
        let mut clip_nodes: Vec<(String, String)> = Vec::new();
        for id in &ordered_ids {
            if let Some(node) = snapshot.get(id) {
                let ct = node
                    .get("class_type")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if ct.contains("cliptextencode") && find_prompt_text_field(node).is_some() {
                    let title = node
                        .get("_meta")
                        .and_then(|m| m.get("title"))
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    clip_nodes.push((id.clone(), title));
                }
            }
        }
        for (id, title) in &clip_nodes {
            if positive_node_id.is_none()
                && (title.contains("pos") || title.contains("正") || !title.contains("neg"))
            {
                positive_node_id = Some(id.clone());
            } else if negative_node_id.is_none() && (title.contains("neg") || title.contains("负"))
            {
                negative_node_id = Some(id.clone());
            }
        }
        if negative_node_id.is_none() && clip_nodes.len() >= 2 {
            negative_node_id = clip_nodes
                .iter()
                .map(|(id, _)| id.clone())
                .find(|id| Some(id) != positive_node_id.as_ref());
        }
    }

    if let Some(pos_id) = positive_node_id {
        if let Some(node) = nodes.get_mut(&pos_id) {
            let fields = find_prompt_text_fields(node);
            if !fields.is_empty() {
                if let Some(inputs) = node.get_mut("inputs").and_then(Value::as_object_mut) {
                    for field in fields {
                        inputs.insert(field.to_string(), Value::String("%prompt%".into()));
                    }
                    summary.mapped_positive_node = Some(pos_id.clone());
                }
            }
        }
    }
    if let Some(neg_id) = negative_node_id {
        if summary.mapped_positive_node.as_deref() != Some(neg_id.as_str()) {
            if let Some(node) = nodes.get_mut(&neg_id) {
                let fields = find_prompt_text_fields(node);
                if !fields.is_empty() {
                    if let Some(inputs) = node.get_mut("inputs").and_then(Value::as_object_mut) {
                        for field in fields {
                            inputs.insert(
                                field.to_string(),
                                Value::String("%negative_prompt%".into()),
                            );
                        }
                        summary.mapped_negative_node = Some(neg_id.clone());
                    }
                }
            }
        }
    }

    // 2. Map Latent width/height, KSampler/RandomNoise seed, and report LoadImage reference nodes.
    for id in &ordered_ids {
        let Some(node) = nodes.get_mut(id) else {
            continue;
        };
        let class_lower = node
            .get("class_type")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_ascii_lowercase();
        let Some(inputs) = node.get_mut("inputs").and_then(Value::as_object_mut) else {
            continue;
        };

        if summary.mapped_latent_node.is_none()
            && class_lower.contains("latentimage")
            && inputs.get("width").is_some_and(Value::is_number)
            && inputs.get("height").is_some_and(Value::is_number)
        {
            inputs.insert("width".into(), Value::String("%width%".into()));
            inputs.insert("height".into(), Value::String("%height%".into()));
            summary.mapped_latent_node = Some(id.clone());
        }

        if class_lower.contains("sampler") || class_lower.contains("randomnoise") {
            for seed_key in ["seed", "noise_seed"] {
                if inputs.get(seed_key).is_some_and(Value::is_number) {
                    inputs.insert(seed_key.into(), Value::String("%seed%".into()));
                    summary.mapped_seed_nodes.push(format!("{id}.{seed_key}"));
                }
            }
        }

        if class_lower == "loadimage" && inputs.get("image").is_some_and(Value::is_string) {
            summary.detected_reference_nodes.push(id.clone());
        }
    }

    summary.placeholders = collect_workflow_placeholders(&annotated);
    Ok((annotated, summary))
}

/// Starter Anima (`circlestone-labs/Anima`) DiT ComfyUI API workflow template
/// parameterized by the official Hugging Face diffusion model filename.
pub fn starter_anima_workflow_json(variant_filename: Option<&str>) -> String {
    let unet_name = variant_filename
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("anima-aesthetic-v1.1.safetensors");
    let is_turbo = unet_name.to_ascii_lowercase().contains("turbo");
    let steps = if is_turbo { 10 } else { 28 };
    let cfg = if is_turbo { 1.0 } else { 4.5 };

    let graph = json!({
        "1": {
            "class_type": "UNETLoader",
            "_meta": { "title": format!("Load Diffusion Model ({unet_name})") },
            "inputs": {
                "unet_name": unet_name,
                "weight_dtype": "default"
            }
        },
        "2": {
            "class_type": "CLIPLoader",
            "_meta": { "title": "Load Text Encoder (Qwen3 0.6B)" },
            "inputs": {
                "clip_name": "qwen_3_06b_base.safetensors",
                "type": "qwen_image"
            }
        },
        "3": {
            "class_type": "VAELoader",
            "_meta": { "title": "Load VAE (Qwen-Image VAE)" },
            "inputs": {
                "vae_name": "qwen_image_vae.safetensors"
            }
        },
        "4": {
            "class_type": "CLIPTextEncode",
            "_meta": { "title": "Positive Prompt" },
            "inputs": {
                "text": "%prompt%",
                "clip": ["2", 0]
            }
        },
        "5": {
            "class_type": "CLIPTextEncode",
            "_meta": { "title": "Negative Prompt" },
            "inputs": {
                "text": "%negative_prompt%",
                "clip": ["2", 0]
            }
        },
        "6": {
            "class_type": "EmptySD3LatentImage",
            "_meta": { "title": "Empty Latent Image" },
            "inputs": {
                "width": "%width%",
                "height": "%height%",
                "batch_size": 1
            }
        },
        "7": {
            "class_type": "KSampler",
            "_meta": { "title": "KSampler" },
            "inputs": {
                "seed": "%seed%",
                "steps": steps,
                "cfg": cfg,
                "sampler_name": "euler",
                "scheduler": "simple",
                "denoise": 1.0,
                "model": ["1", 0],
                "positive": ["4", 0],
                "negative": ["5", 0],
                "latent_image": ["6", 0]
            }
        },
        "8": {
            "class_type": "VAEDecode",
            "_meta": { "title": "VAE Decode" },
            "inputs": {
                "samples": ["7", 0],
                "vae": ["3", 0]
            }
        },
        "9": {
            "class_type": "SaveImage",
            "_meta": { "title": "Save Image" },
            "inputs": {
                "filename_prefix": "elaina_theater",
                "images": ["8", 0]
            }
        }
    });
    serde_json::to_string_pretty(&graph).unwrap_or_default()
}

pub fn starter_anima3_workflow_json() -> String {
    starter_anima_workflow_json(Some("anima-aesthetic-v1.1.safetensors"))
}

pub fn list_comfy_workflows(runtime_root: &Path) -> Result<Vec<ComfyWorkflowSummary>> {
    let dir = comfy_workflows_dir(runtime_root);
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut items = Vec::new();
    for entry in std::fs::read_dir(&dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) != Some("json") {
            continue;
        }
        let Ok(raw) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(rec) = serde_json::from_str::<ComfyWorkflowRecord>(&raw) else {
            continue;
        };
        let node_count = serde_json::from_str::<Value>(&rec.workflow_json)
            .ok()
            .and_then(|v| v.as_object().map(Map::len))
            .unwrap_or(0);
        items.push(ComfyWorkflowSummary {
            id: rec.id,
            name: rec.name,
            description: rec.description,
            updated_at: rec.updated_at,
            placeholders: rec.placeholders,
            node_count,
        });
    }
    items.sort_by(|a, b| b.updated_at.cmp(&a.updated_at).then_with(|| a.name.cmp(&b.name)));
    Ok(items)
}

pub fn load_comfy_workflow(runtime_root: &Path, workflow_id: &str) -> Result<ComfyWorkflowRecord> {
    let id = sanitize_workflow_id(workflow_id)?;
    let path = comfy_workflows_dir(runtime_root).join(format!("{id}.json"));
    if !path.is_file() {
        return Err(AppError::NotFound(format!(
            "未找到 ComfyUI 工作流模板「{workflow_id}」，请先在插画工坊中导入。"
        )));
    }
    let raw = std::fs::read_to_string(&path)?;
    serde_json::from_str(&raw).map_err(|e| AppError::Parse(format!("工作流文件解析失败：{e}")))
}

pub fn import_comfy_workflow(
    runtime_root: &Path,
    name: &str,
    description: Option<&str>,
    raw_json: &str,
    explicit_id: Option<&str>,
    auto_map: bool,
) -> Result<(ComfyWorkflowRecord, ComfyAutoMapSummary)> {
    let trimmed_name = name.trim();
    if trimmed_name.is_empty() {
        return Err(AppError::Config("请填写工作流名称".into()));
    }
    if raw_json.len() > MAX_WORKFLOW_BYTES {
        return Err(AppError::Config("ComfyUI 工作流 JSON 不能超过 2 MiB".into()));
    }
    let parsed: Value = serde_json::from_str(raw_json)
        .map_err(|e| AppError::Parse(format!("工作流 JSON 格式错误：{e}")))?;

    let (final_val, summary) = if auto_map {
        auto_annotate_comfy_workflow(&parsed)?
    } else {
        if !is_valid_api_workflow_object(&parsed) {
            return Err(AppError::Parse(
                "当前 JSON 不是 ComfyUI API 格式工作流（缺少含 class_type 的节点对象）".into(),
            ));
        }
        let placeholders = collect_workflow_placeholders(&parsed);
        (
            parsed,
            ComfyAutoMapSummary {
                already_templated: placeholders.iter().any(|p| p == "%prompt%"),
                placeholders,
                ..Default::default()
            },
        )
    };

    let id = match explicit_id.map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => sanitize_workflow_id(raw)?,
        None => make_workflow_id_from_name(trimmed_name),
    };
    let workflow_json = serde_json::to_string_pretty(&final_val)?;
    let record = ComfyWorkflowRecord {
        id: id.clone(),
        name: trimmed_name.to_string(),
        description: description.unwrap_or("").trim().to_string(),
        updated_at: Utc::now().to_rfc3339(),
        placeholders: summary.placeholders.clone(),
        workflow_json,
    };

    let dir = comfy_workflows_dir(runtime_root);
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(format!("{id}.json"));
    let tmp = dir.join(format!("{id}.json.tmp"));
    std::fs::write(&tmp, serde_json::to_string_pretty(&record)?)?;
    std::fs::rename(&tmp, &path)?;

    Ok((record, summary))
}

pub fn delete_comfy_workflow(runtime_root: &Path, workflow_id: &str) -> Result<bool> {
    let id = sanitize_workflow_id(workflow_id)?;
    let path = comfy_workflows_dir(runtime_root).join(format!("{id}.json"));
    if path.is_file() {
        std::fs::remove_file(path)?;
        return Ok(true);
    }
    Ok(false)
}

fn next_random_seed() -> u64 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9E37_79B9_7F4A_7C15);
    let seq = SEED_COUNTER.fetch_add(1, Ordering::Relaxed);
    let mut z = nanos.wrapping_add(seq.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    // Keep within JS-safe 53-bit positive integer range.
    (z & 0x001F_FFFF_FFFF_FFFF).max(1)
}

pub fn substitute_workflow_placeholders(
    workflow: &Value,
    prompt: &str,
    negative_prompt: &str,
    width: u32,
    height: u32,
    seed: u64,
    reference_image_name: Option<&str>,
) -> Value {
    match workflow {
        Value::String(s) => {
            if s == "%width%" {
                return json!(width);
            }
            if s == "%height%" {
                return json!(height);
            }
            if s == "%seed%" {
                return json!(seed);
            }
            let mut out = s.replace("%prompt%", prompt);
            out = out.replace("%negative_prompt%", negative_prompt);
            out = out.replace("%width%", &width.to_string());
            out = out.replace("%height%", &height.to_string());
            out = out.replace("%seed%", &seed.to_string());
            if let Some(ref_name) = reference_image_name {
                out = out.replace("%reference_image%", ref_name);
            }
            Value::String(out)
        }
        Value::Array(arr) => Value::Array(
            arr.iter()
                .map(|v| {
                    substitute_workflow_placeholders(
                        v,
                        prompt,
                        negative_prompt,
                        width,
                        height,
                        seed,
                        reference_image_name,
                    )
                })
                .collect(),
        ),
        Value::Object(map) => {
            let mut next = Map::with_capacity(map.len());
            for (k, v) in map {
                next.insert(
                    k.clone(),
                    substitute_workflow_placeholders(
                        v,
                        prompt,
                        negative_prompt,
                        width,
                        height,
                        seed,
                        reference_image_name,
                    ),
                );
            }
            Value::Object(next)
        }
        other => other.clone(),
    }
}

fn apply_optional_auth(request: reqwest::RequestBuilder, api_key: &str) -> reqwest::RequestBuilder {
    let trimmed = api_key.trim();
    if trimmed.is_empty() {
        request
    } else if let Some(rest) = trimmed
        .strip_prefix("Bearer ")
        .or_else(|| trimmed.strip_prefix("bearer "))
    {
        request.bearer_auth(rest.trim())
    } else {
        request.bearer_auth(trimmed)
    }
}

pub async fn probe_comfyui_server(base_url: &str, api_key: &str) -> ComfyProbeResult {
    let parsed = match normalize_comfy_base_url(base_url) {
        Ok(u) => u,
        Err(err) => {
            return ComfyProbeResult {
                ok: false,
                base_url: base_url.to_string(),
                comfy_version: None,
                device_name: None,
                vram_total_mb: None,
                vram_free_mb: None,
                error: Some(err.to_string()),
            };
        }
    };
    let stats_url = match comfy_sub_url(&parsed, "/system_stats") {
        Ok(u) => u,
        Err(err) => {
            return ComfyProbeResult {
                ok: false,
                base_url: parsed.to_string(),
                comfy_version: None,
                device_name: None,
                vram_total_mb: None,
                vram_free_mb: None,
                error: Some(err.to_string()),
            };
        }
    };
    let http = match client(15) {
        Ok(c) => c,
        Err(err) => {
            return ComfyProbeResult {
                ok: false,
                base_url: parsed.to_string(),
                comfy_version: None,
                device_name: None,
                vram_total_mb: None,
                vram_free_mb: None,
                error: Some(err.to_string()),
            };
        }
    };
    let req = apply_optional_auth(
        http.get(stats_url).timeout(Duration::from_secs(8)),
        api_key,
    );
    let resp = match req.send().await {
        Ok(r) => r,
        Err(_) => {
            return ComfyProbeResult {
                ok: false,
                base_url: parsed.to_string(),
                comfy_version: None,
                device_name: None,
                vram_total_mb: None,
                vram_free_mb: None,
                error: Some("无法连接 ComfyUI 服务，请确认 ComfyUI 已启动且地址/端口正确（默认 http://127.0.0.1:8188）".into()),
            };
        }
    };
    let raw = match bounded_body(resp, 2 * 1024 * 1024).await {
        Ok(b) => b,
        Err(err) => {
            return ComfyProbeResult {
                ok: false,
                base_url: parsed.to_string(),
                comfy_version: None,
                device_name: None,
                vram_total_mb: None,
                vram_free_mb: None,
                error: Some(err.to_string()),
            };
        }
    };
    let val: Value = serde_json::from_slice(&raw).unwrap_or(Value::Null);
    let comfy_version = val
        .get("system")
        .and_then(|s| s.get("comfyui_version"))
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);
    let first_dev = val
        .get("devices")
        .and_then(Value::as_array)
        .and_then(|arr| arr.first());
    let device_name = first_dev
        .and_then(|d| d.get("name"))
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);
    let vram_total_mb = first_dev
        .and_then(|d| d.get("vram_total"))
        .and_then(Value::as_u64)
        .map(|b| b / (1024 * 1024));
    let vram_free_mb = first_dev
        .and_then(|d| d.get("vram_free"))
        .and_then(Value::as_u64)
        .map(|b| b / (1024 * 1024));

    ComfyProbeResult {
        ok: true,
        base_url: parsed.to_string(),
        comfy_version,
        device_name,
        vram_total_mb,
        vram_free_mb,
        error: None,
    }
}

fn build_upload_image_multipart(reference: &ReferenceImageInput) -> (String, Vec<u8>) {
    let boundary = format!("ElainaComfyUpload{}", next_random_seed());
    let safe_name: String = reference
        .file_name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        .collect();
    let final_name = if safe_name.is_empty() {
        "elaina_ref.png".to_string()
    } else {
        safe_name
    };
    let mut buf = Vec::with_capacity(reference.bytes.len() + 512);
    for (name, value) in [("type", "input"), ("overwrite", "true")] {
        buf.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        buf.extend_from_slice(
            format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n")
                .as_bytes(),
        );
    }
    buf.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    buf.extend_from_slice(
        format!(
            "Content-Disposition: form-data; name=\"image\"; filename=\"{final_name}\"\r\nContent-Type: {}\r\n\r\n",
            reference.mime_type
        )
        .as_bytes(),
    );
    buf.extend_from_slice(&reference.bytes);
    buf.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    (format!("multipart/form-data; boundary={boundary}"), buf)
}

async fn upload_comfy_reference_image(
    http: &reqwest::Client,
    base_url: &Url,
    api_key: &str,
    reference: &ReferenceImageInput,
) -> Result<String> {
    let url = comfy_sub_url(base_url, "/upload/image")?;
    let (content_type, body) = build_upload_image_multipart(reference);
    let req = apply_optional_auth(
        http.post(url)
            .timeout(Duration::from_secs(30))
            .header(reqwest::header::CONTENT_TYPE, content_type)
            .body(body),
        api_key,
    );
    let resp = req
        .send()
        .await
        .map_err(|_| AppError::Api("向 ComfyUI 上传参考图失败".into()))?;
    let raw = bounded_body(resp, 1024 * 1024).await?;
    let val: Value = serde_json::from_slice(&raw)?;
    let name = val
        .get("name")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| AppError::Api("ComfyUI /upload/image 未返回文件名".into()))?;
    let subfolder = val.get("subfolder").and_then(Value::as_str).unwrap_or("");
    if subfolder.trim().is_empty() {
        Ok(name.to_string())
    } else {
        Ok(format!("{}/{name}", subfolder.trim_end_matches('/')))
    }
}

fn extract_history_output_image(entry: &Value) -> Option<(String, String, String)> {
    let outputs = entry.get("outputs")?.as_object()?;
    let mut temp_fallback: Option<(String, String, String)> = None;
    let mut node_ids: Vec<&String> = outputs.keys().collect();
    node_ids.sort();
    for nid in node_ids {
        let Some(images) = outputs.get(nid).and_then(|o| o.get("images")).and_then(Value::as_array)
        else {
            continue;
        };
        for img in images {
            let Some(filename) = img.get("filename").and_then(Value::as_str) else {
                continue;
            };
            if filename.trim().is_empty() {
                continue;
            }
            let subfolder = img
                .get("subfolder")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let img_type = img
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or("output")
                .to_string();
            if img_type == "output" {
                return Some((filename.to_string(), subfolder, img_type));
            }
            if temp_fallback.is_none() {
                temp_fallback = Some((filename.to_string(), subfolder, img_type));
            }
        }
    }
    temp_fallback
}

fn extract_history_error(entry: &Value) -> Option<String> {
    let status = entry.get("status")?;
    if status.get("status_str").and_then(Value::as_str) != Some("error") {
        return None;
    }
    if let Some(messages) = status.get("messages").and_then(Value::as_array) {
        for msg in messages {
            if let Some(arr) = msg.as_array() {
                if arr.first().and_then(Value::as_str) == Some("execution_error") {
                    if let Some(detail) = arr.get(1) {
                        let node_type = detail
                            .get("node_type")
                            .and_then(Value::as_str)
                            .unwrap_or("Node");
                        let exc = detail
                            .get("exception_message")
                            .and_then(Value::as_str)
                            .unwrap_or("执行失败");
                        return Some(format!("ComfyUI 节点 {node_type} 报错：{}", exc.trim()));
                    }
                }
            }
        }
    }
    Some("ComfyUI 工作流执行失败，请检查 ComfyUI 终端日志".into())
}

pub(crate) fn format_comfy_prompt_rejection(status: u16, err_bytes: &[u8]) -> String {
    if let Ok(err_val) = serde_json::from_slice::<Value>(err_bytes) {
        let top_msg = err_val
            .get("error")
            .and_then(|e| e.get("message"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let top_details = err_val
            .get("error")
            .and_then(|e| e.get("details"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());

        let mut node_details: Vec<String> = Vec::new();
        if let Some(node_errors) = err_val.get("node_errors").and_then(Value::as_object) {
            let mut node_ids: Vec<String> = node_errors.keys().cloned().collect();
            sort_node_ids_numerically(&mut node_ids);
            for nid in node_ids {
                if node_details.len() >= 4 {
                    break;
                }
                let Some(nerr) = node_errors.get(&nid) else {
                    continue;
                };
                let class_type = nerr
                    .get("class_type")
                    .and_then(Value::as_str)
                    .unwrap_or("Node");
                if let Some(errors) = nerr.get("errors").and_then(Value::as_array) {
                    for e in errors {
                        if node_details.len() >= 4 {
                            break;
                        }
                        let msg = e.get("message").and_then(Value::as_str).unwrap_or("").trim();
                        let details = e.get("details").and_then(Value::as_str).unwrap_or("").trim();
                        let input_name = e
                            .get("extra_info")
                            .and_then(|x| x.get("input_name"))
                            .and_then(Value::as_str)
                            .map(str::trim)
                            .filter(|s| !s.is_empty());
                        let received = e
                            .get("extra_info")
                            .and_then(|x| x.get("received_value"))
                            .and_then(|v| match v {
                                Value::String(s) => Some(s.clone()),
                                Value::Number(n) => Some(n.to_string()),
                                Value::Bool(b) => Some(b.to_string()),
                                _ => None,
                            });
                        let mut parts: Vec<String> = Vec::new();
                        if !msg.is_empty() {
                            parts.push(msg.to_string());
                        }
                        if !details.is_empty() {
                            let compact: String = details.chars().take(160).collect();
                            parts.push(compact);
                        } else if let Some(iname) = input_name {
                            match received {
                                Some(rv) => parts.push(format!("{iname}={rv}")),
                                None => parts.push(iname.to_string()),
                            }
                        }
                        if !parts.is_empty() {
                            node_details.push(format!(
                                "[节点 #{nid} {class_type}] {}",
                                parts.join(" — ")
                            ));
                        }
                    }
                }
            }
        }

        if !node_details.is_empty() {
            let header = top_msg.unwrap_or("Prompt validation failed");
            return format!(
                "ComfyUI 拒绝了工作流（HTTP {status}）：{header}；{}",
                node_details.join(" | ")
            );
        }
        if let Some(msg) = top_msg {
            return match top_details {
                Some(det) => format!("ComfyUI 拒绝了工作流（HTTP {status}）：{msg}（{det}）"),
                None => format!("ComfyUI 拒绝了工作流（HTTP {status}）：{msg}"),
            };
        }
    }
    format!(
        "ComfyUI 提交任务失败（HTTP {status}），请检查工作流节点与本地模型文件名是否正确。"
    )
}

pub async fn generate_comfyui_image(
    provider: &ProviderConfig,
    options: &DrawingOptions,
    prompt: &str,
    references: &[ReferenceImageInput],
    timeout_secs: u32,
) -> Result<GeneratedImage> {
    let base_url = normalize_comfy_base_url(&provider.base_url)?;
    let workflow_raw = options
        .comfy_workflow_json
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            AppError::Config("未指定 ComfyUI 工作流 JSON，请在「本幕插画工坊」导入或选择工作流模板。".into())
        })?;
    let workflow_val: Value = serde_json::from_str(workflow_raw)
        .map_err(|e| AppError::Config(format!("ComfyUI 工作流 JSON 无效：{e}")))?;
    if !is_valid_api_workflow_object(&workflow_val) {
        return Err(AppError::Config(
            "ComfyUI 工作流必须是包含 class_type 节点的 API 格式 JSON。".into(),
        ));
    }

    let (width, height) = parse_comfy_size(options.size.as_deref())?;
    let seed = options.seed.unwrap_or_else(next_random_seed);
    let negative_prompt = options.negative_prompt.as_deref().unwrap_or("");
    let api_key = provider.primary_api_key();

    let total_timeout = Duration::from_secs(u64::from(timeout_secs.clamp(15, 900)));
    let deadline = Instant::now() + total_timeout;
    let http = client(60)?;

    let placeholders = collect_workflow_placeholders(&workflow_val);
    let uploaded_ref = if placeholders.iter().any(|p| p == "%reference_image%") {
        if let Some(first_ref) = references.first() {
            Some(upload_comfy_reference_image(&http, &base_url, api_key, first_ref).await?)
        } else {
            return Err(AppError::Config(
                "当前 ComfyUI 工作流包含 %reference_image% 参考图占位符，但本次生图未提供参考图（请开启「角色卡参考图」并确认角色卡已配置封面/立绘，或切换为不需要参考图的工作流）。".into(),
            ));
        }
    } else {
        None
    };

    let substituted = substitute_workflow_placeholders(
        &workflow_val,
        prompt,
        negative_prompt,
        width,
        height,
        seed,
        uploaded_ref.as_deref(),
    );
    if collect_workflow_placeholders(&substituted)
        .iter()
        .any(|p| p == "%reference_image%")
    {
        return Err(AppError::Config(
            "ComfyUI 工作流中仍有未替换的 %reference_image% 占位符，已中止提交。".into(),
        ));
    }

    // 1. Submit workflow to POST /prompt
    let prompt_url = comfy_sub_url(&base_url, "/prompt")?;
    let submit_body = json!({
        "prompt": substituted,
        "client_id": "elaina-theater",
    });
    let submit_resp = apply_optional_auth(
        http.post(prompt_url)
            .timeout(Duration::from_secs(30))
            .json(&submit_body),
        api_key,
    )
    .send()
    .await
    .map_err(|_| {
        AppError::Api("无法连接到 ComfyUI（POST /prompt 失败），请检查服务是否启动及地址配置。".into())
    })?;

    if !submit_resp.status().is_success() {
        let status = submit_resp.status().as_u16();
        let err_bytes = submit_resp.bytes().await.unwrap_or_default();
        return Err(AppError::Api(format_comfy_prompt_rejection(status, &err_bytes)));
    }

    let submit_raw = bounded_body(submit_resp, 2 * 1024 * 1024).await?;
    let submit_json: Value = serde_json::from_slice(&submit_raw)?;
    let prompt_id = submit_json
        .get("prompt_id")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| AppError::Api("ComfyUI 未返回 prompt_id".into()))?
        .to_string();

    // 2. Poll GET /history/{prompt_id} until output image appears or timeout/error occurs.
    // Allow bounded consecutive transient network/5xx retries (SSH tunnel / LAN hiccups).
    const MAX_CONSECUTIVE_POLL_ERRORS: u32 = 3;
    let history_url = comfy_sub_url(&base_url, &format!("/history/{prompt_id}"))?;
    let mut consecutive_poll_errors: u32 = 0;
    let (filename, subfolder, img_type) = loop {
        if Instant::now() >= deadline {
            return Err(AppError::Api(
                "ComfyUI 出图超时，可在供应商设置中调大超时秒数或检查 ComfyUI 队列状态。".into(),
            ));
        }
        let poll_timeout = deadline
            .saturating_duration_since(Instant::now())
            .min(Duration::from_secs(15));
        let poll_resp = match apply_optional_auth(
            http.get(history_url.clone()).timeout(poll_timeout),
            api_key,
        )
        .send()
        .await
        {
            Ok(resp) => resp,
            Err(err) => {
                consecutive_poll_errors += 1;
                if consecutive_poll_errors > MAX_CONSECUTIVE_POLL_ERRORS
                    || Instant::now() >= deadline
                {
                    return Err(AppError::Api(format!(
                        "轮询 ComfyUI 任务状态连续失败（已重试 {MAX_CONSECUTIVE_POLL_ERRORS} 次）：{err}"
                    )));
                }
                tracing::warn!(
                    attempt = consecutive_poll_errors,
                    "Transient ComfyUI /history poll error, retrying: {err}"
                );
                let backoff = Duration::from_secs(u64::from(consecutive_poll_errors))
                    .min(deadline.saturating_duration_since(Instant::now()));
                tokio::time::sleep(backoff).await;
                continue;
            }
        };

        if poll_resp.status().is_client_error() {
            let code = poll_resp.status().as_u16();
            let err_bytes = poll_resp.bytes().await.unwrap_or_default();
            let detail: String = String::from_utf8_lossy(&err_bytes)
                .trim()
                .chars()
                .take(200)
                .collect();
            return Err(AppError::Api(if detail.is_empty() {
                format!("轮询 ComfyUI 任务状态失败（HTTP {code}），请检查鉴权配置或服务地址")
            } else {
                format!("轮询 ComfyUI 任务状态失败（HTTP {code}）：{detail}")
            }));
        }

        if poll_resp.status().is_server_error() {
            let code = poll_resp.status().as_u16();
            consecutive_poll_errors += 1;
            if consecutive_poll_errors > MAX_CONSECUTIVE_POLL_ERRORS || Instant::now() >= deadline {
                return Err(AppError::Api(format!(
                    "轮询 ComfyUI 任务状态持续返回 HTTP {code}（已重试 {MAX_CONSECUTIVE_POLL_ERRORS} 次）"
                )));
            }
            tracing::warn!(
                attempt = consecutive_poll_errors,
                status = code,
                "Transient ComfyUI /history 5xx status, retrying"
            );
            let backoff = Duration::from_secs(u64::from(consecutive_poll_errors))
                .min(deadline.saturating_duration_since(Instant::now()));
            tokio::time::sleep(backoff).await;
            continue;
        }

        if poll_resp.status().is_success() {
            consecutive_poll_errors = 0;
            let hist_raw = bounded_body(poll_resp, COMFY_HISTORY_MAX_BYTES).await?;
            if let Ok(hist_val) = serde_json::from_slice::<Value>(&hist_raw) {
                if let Some(entry) = hist_val.get(&prompt_id) {
                    if let Some(err_msg) = extract_history_error(entry) {
                        return Err(AppError::Api(err_msg));
                    }
                    if let Some(img_meta) = extract_history_output_image(entry) {
                        break img_meta;
                    }
                    if entry
                        .get("status")
                        .and_then(|s| s.get("completed"))
                        .and_then(Value::as_bool)
                        == Some(true)
                    {
                        return Err(AppError::Api(
                            "ComfyUI 工作流已执行完成，但未在输出节点中找到生成图片（请确认包含 SaveImage 或 PreviewImage 节点）。".into(),
                        ));
                    }
                }
            }
        }
        tokio::time::sleep(Duration::from_millis(COMFY_POLL_INTERVAL_MS)).await;
    };

    // 3. Fetch final image from GET /view
    let mut view_url = comfy_sub_url(&base_url, "/view")?;
    {
        let mut pairs = view_url.query_pairs_mut();
        pairs.append_pair("filename", &filename);
        pairs.append_pair("subfolder", &subfolder);
        pairs.append_pair("type", &img_type);
    }
    let view_resp = apply_optional_auth(
        http.get(view_url).timeout(Duration::from_secs(60)),
        api_key,
    )
    .send()
    .await
    .map_err(|_| AppError::Api("从 ComfyUI 下载生成图片失败".into()))?;

    let bytes = bounded_body(view_resp, MAX_IMAGE_BYTES).await?;
    let extension = raster_extension(&bytes)?;
    Ok(GeneratedImage { bytes, extension })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infra::loader::config::{ProviderApiType, RuntimeConfig};
    use crate::infra::providers::image_generation::{generate_with_references, DrawingRoute};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[test]
    fn auto_annotate_detects_anima3_dit_graph_and_preserves_explicit_placeholders() {
        let raw = json!({
            "1": { "class_type": "UNETLoader", "inputs": { "unet_name": "anima3.safetensors" } },
            "2": { "class_type": "CLIPLoader", "inputs": { "clip_name": "qwen3.safetensors" } },
            "4": { "class_type": "CLIPTextEncode", "inputs": { "text": "1girl, silver hair", "clip": ["2", 0] } },
            "5": { "class_type": "CLIPTextEncode", "inputs": { "text": "lowres, bad hands", "clip": ["2", 0] } },
            "6": { "class_type": "EmptySD3LatentImage", "inputs": { "width": 832, "height": 1216, "batch_size": 1 } },
            "7": {
                "class_type": "KSampler",
                "inputs": {
                    "seed": 42,
                    "steps": 24,
                    "model": ["1", 0],
                    "positive": ["4", 0],
                    "negative": ["5", 0],
                    "latent_image": ["6", 0]
                }
            },
            "9": { "class_type": "SaveImage", "inputs": { "images": ["7", 0] } }
        });

        let (annotated, summary) = auto_annotate_comfy_workflow(&raw).unwrap();
        assert!(!summary.already_templated);
        assert_eq!(summary.mapped_positive_node.as_deref(), Some("4"));
        assert_eq!(summary.mapped_negative_node.as_deref(), Some("5"));
        assert_eq!(summary.mapped_latent_node.as_deref(), Some("6"));
        assert_eq!(summary.mapped_seed_nodes, vec!["7.seed"]);
        assert_eq!(annotated["4"]["inputs"]["text"], "%prompt%");
        assert_eq!(annotated["5"]["inputs"]["text"], "%negative_prompt%");
        assert_eq!(annotated["6"]["inputs"]["width"], "%width%");
        assert_eq!(annotated["6"]["inputs"]["height"], "%height%");
        assert_eq!(annotated["7"]["inputs"]["seed"], "%seed%");

        // Re-running on an already templated workflow must preserve it untouched.
        let (again, summary2) = auto_annotate_comfy_workflow(&annotated).unwrap();
        assert!(summary2.already_templated);
        assert_eq!(again, annotated);
    }

    #[test]
    fn substitute_placeholders_handles_quotes_newlines_and_numeric_types() {
        let tpl: Value = serde_json::from_str(&starter_anima3_workflow_json()).unwrap();
        let out = substitute_workflow_placeholders(
            &tpl,
            "1girl, \"witch hat\",\nmoonlit courtyard",
            "lowres, bad hands",
            832,
            1216,
            987654321,
            None,
        );
        assert_eq!(
            out["4"]["inputs"]["text"].as_str(),
            Some("1girl, \"witch hat\",\nmoonlit courtyard")
        );
        assert_eq!(out["5"]["inputs"]["text"].as_str(), Some("lowres, bad hands"));
        assert_eq!(out["6"]["inputs"]["width"].as_u64(), Some(832));
        assert_eq!(out["6"]["inputs"]["height"].as_u64(), Some(1216));
        assert_eq!(out["7"]["inputs"]["seed"].as_u64(), Some(987654321));
    }

    #[test]
    fn workflow_store_import_list_delete_roundtrip() {
        let tmp = std::env::temp_dir().join(format!(
            "elaina_comfy_store_test_{}",
            next_random_seed()
        ));
        let (rec, sum) = import_comfy_workflow(
            &tmp,
            "Anima3 测试工作流",
            Some("FP8 local test"),
            &starter_anima3_workflow_json(),
            Some("anima3_test"),
            true,
        )
        .unwrap();
        assert_eq!(rec.id, "anima3_test");
        assert!(sum.already_templated);

        let listed = list_comfy_workflows(&tmp).unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].id, "anima3_test");
        assert_eq!(listed[0].node_count, 9);

        let loaded = load_comfy_workflow(&tmp, "anima3_test").unwrap();
        assert_eq!(loaded.name, "Anima3 测试工作流");

        assert!(delete_comfy_workflow(&tmp, "anima3_test").unwrap());
        assert!(list_comfy_workflows(&tmp).unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[tokio::test]
    async fn mock_comfyui_server_probe_upload_prompt_history_view_roundtrip() {
        let png_bytes: Vec<u8> = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR\x00\x00\x00\x01\x00\x00\x00\x01\x08\x06\x00\x00\x00\x1f\x15\xc4\x89".to_vec();
        let png_for_server = png_bytes.clone();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        let server = tokio::spawn(async move {
            let mut seen_paths: Vec<String> = Vec::new();
            let mut saw_prompt_payload = String::new();
            for _ in 0..5 {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut req = Vec::new();
                let mut buf = [0u8; 8192];
                loop {
                    let n = stream.read(&mut buf).await.unwrap();
                    if n == 0 {
                        break;
                    }
                    req.extend_from_slice(&buf[..n]);
                    if let Some(pos) = req.windows(4).position(|w| w == b"\r\n\r\n") {
                        let headers = String::from_utf8_lossy(&req[..pos]).to_ascii_lowercase();
                        let cl = headers
                            .lines()
                            .find_map(|l| l.strip_prefix("content-length:"))
                            .and_then(|v| v.trim().parse::<usize>().ok())
                            .unwrap_or(0);
                        if req.len() >= pos + 4 + cl {
                            break;
                        }
                    }
                }
                let head = String::from_utf8_lossy(&req);
                let first_line = head.lines().next().unwrap_or("");
                let path = first_line.split_whitespace().nth(1).unwrap_or("").to_string();
                seen_paths.push(path.clone());

                if path == "/system_stats" {
                    let body = json!({
                        "system": { "comfyui_version": "0.3.26" },
                        "devices": [{ "name": "NVIDIA RTX 4070 Laptop", "vram_total": 8589934592u64, "vram_free": 6815744000u64 }]
                    })
                    .to_string();
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    stream.write_all(resp.as_bytes()).await.unwrap();
                } else if path == "/upload/image" {
                    let body = json!({ "name": "uploaded_ref.png", "subfolder": "" }).to_string();
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    stream.write_all(resp.as_bytes()).await.unwrap();
                } else if path == "/prompt" {
                    if let Some((_, body_part)) = head.split_once("\r\n\r\n") {
                        saw_prompt_payload = body_part.to_string();
                    }
                    let body = json!({ "prompt_id": "pid-anima3-001" }).to_string();
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    stream.write_all(resp.as_bytes()).await.unwrap();
                } else if path == "/history/pid-anima3-001" {
                    let body = json!({
                        "pid-anima3-001": {
                            "status": { "status_str": "success", "completed": true },
                            "outputs": {
                                "9": {
                                    "images": [{ "filename": "elaina_0001.png", "subfolder": "", "type": "output" }]
                                }
                            }
                        }
                    })
                    .to_string();
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    stream.write_all(resp.as_bytes()).await.unwrap();
                } else if path.starts_with("/view?") {
                    let header = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        png_for_server.len()
                    );
                    stream.write_all(header.as_bytes()).await.unwrap();
                    stream.write_all(&png_for_server).await.unwrap();
                }
            }
            (seen_paths, saw_prompt_payload)
        });

        let base = format!("http://{addr}");
        let probe = probe_comfyui_server(&base, "").await;
        assert!(probe.ok);
        assert_eq!(probe.comfy_version.as_deref(), Some("0.3.26"));
        assert_eq!(probe.device_name.as_deref(), Some("NVIDIA RTX 4070 Laptop"));

        let mut wf: Value = serde_json::from_str(&starter_anima3_workflow_json()).unwrap();
        wf["10"] = json!({
            "class_type": "LoadImage",
            "inputs": { "image": "%reference_image%" }
        });

        let mut config = RuntimeConfig::default();
        config.providers.insert(
            "LocalComfy".into(),
            ProviderConfig {
                base_url: base,
                api_key: String::new(),
                api_keys: Vec::new(),
                api_key_strategy: Default::default(),
                auto_prune_exhausted_keys: false,
                timeout_seconds: 30,
                model_parameters: Default::default(),
                enabled_models: Vec::new(),
                api_type: ProviderApiType::ComfyUi,
                max_tokens: 1024,
                temperature: 0.0,
            },
        );
        let route = DrawingRoute {
            provider: "LocalComfy".into(),
            model: "anima3_starter".into(),
        };
        let opts = DrawingOptions {
            size: Some("832x1216".into()),
            quality: None,
            negative_prompt: Some("lowres, worst quality".into()),
            comfy_workflow_json: Some(serde_json::to_string(&wf).unwrap()),
            seed: Some(777),
        };
        let refs = vec![ReferenceImageInput {
            slot_id: "card_avatar".into(),
            file_name: "card.png".into(),
            mime_type: "image/png",
            bytes: png_bytes.clone(),
        }];

        let out = generate_with_references(
            &config,
            &route,
            &opts,
            "masterpiece, 1girl, witch hat",
            &refs,
        )
        .await
        .unwrap();
        assert_eq!(out.extension, "png");
        assert_eq!(out.bytes, png_bytes);

        let (seen_paths, saw_prompt) = server.await.unwrap();
        assert_eq!(
            seen_paths,
            vec![
                "/system_stats",
                "/upload/image",
                "/prompt",
                "/history/pid-anima3-001",
                "/view?filename=elaina_0001.png&subfolder=&type=output"
            ]
        );
        assert!(saw_prompt.contains("masterpiece, 1girl, witch hat"));
        assert!(saw_prompt.contains("lowres, worst quality"));
        assert!(saw_prompt.contains("uploaded_ref.png"));
        assert!(saw_prompt.contains("832"));
        assert!(saw_prompt.contains("1216"));
        assert!(saw_prompt.contains("777"));
    }

    #[test]
    fn formats_comfy_400_node_errors_and_maps_dual_slot_flux_nodes() {
        let err_json = json!({
            "error": { "message": "Prompt outputs failed validation" },
            "node_errors": {
                "1": {
                    "class_type": "UNETLoader",
                    "errors": [{
                        "message": "Value not in list",
                        "details": "unet_name: 'missing-anima.safetensors' not in ['anima-v1.safetensors']",
                        "extra_info": { "input_name": "unet_name", "received_value": "missing-anima.safetensors" }
                    }]
                }
            }
        });
        let diag = format_comfy_prompt_rejection(400, err_json.to_string().as_bytes());
        assert!(diag.contains("UNETLoader"));
        assert!(diag.contains("missing-anima.safetensors"));
        assert!(diag.contains("Value not in list"));

        let flux_wf = json!({
            "10": { "class_type": "KSampler", "inputs": { "positive": ["2", 0], "seed": 1 } },
            "2": { "class_type": "CLIPTextEncodeFlux", "inputs": { "clip_l": "old_l", "t5xxl": "old_t5" } }
        });
        let (annotated, summary) = auto_annotate_comfy_workflow(&flux_wf).unwrap();
        assert_eq!(summary.mapped_positive_node.as_deref(), Some("2"));
        assert_eq!(annotated["2"]["inputs"]["clip_l"], "%prompt%");
        assert_eq!(annotated["2"]["inputs"]["t5xxl"], "%prompt%");
    }

    #[tokio::test]
    async fn rejects_unreplaced_reference_image_placeholder_before_submit() {
        let mut wf: Value = serde_json::from_str(&starter_anima3_workflow_json()).unwrap();
        wf["10"] = json!({
            "class_type": "LoadImage",
            "inputs": { "image": "%reference_image%" }
        });
        let provider = ProviderConfig {
            base_url: "http://127.0.0.1:1".into(),
            api_key: String::new(),
            api_keys: Vec::new(),
            api_key_strategy: Default::default(),
            auto_prune_exhausted_keys: false,
            timeout_seconds: 15,
            model_parameters: Default::default(),
            enabled_models: Vec::new(),
            api_type: ProviderApiType::ComfyUi,
            max_tokens: 1024,
            temperature: 0.0,
        };
        let opts = DrawingOptions {
            size: Some("832x1216".into()),
            comfy_workflow_json: Some(serde_json::to_string(&wf).unwrap()),
            ..Default::default()
        };
        let err = generate_comfyui_image(&provider, &opts, "1girl", &[], 15)
            .await
            .err()
            .expect("missing reference image must return explicit error");
        assert!(err.to_string().contains("%reference_image%"));
    }

    #[tokio::test]
    async fn history_poll_recovers_from_transient_network_drop() {
        let png_bytes: Vec<u8> = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR\x00\x00\x00\x01\x00\x00\x00\x01\x08\x06\x00\x00\x00\x1f\x15\xc4\x89".to_vec();
        let png_for_server = png_bytes.clone();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        let server = tokio::spawn(async move {
            let mut history_hits = 0usize;
            for _ in 0..4 {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut req = Vec::new();
                let mut buf = [0u8; 4096];
                loop {
                    let n = stream.read(&mut buf).await.unwrap();
                    if n == 0 {
                        break;
                    }
                    req.extend_from_slice(&buf[..n]);
                    if let Some(pos) = req.windows(4).position(|w| w == b"\r\n\r\n") {
                        let headers = String::from_utf8_lossy(&req[..pos]).to_ascii_lowercase();
                        let cl = headers
                            .lines()
                            .find_map(|l| l.strip_prefix("content-length:"))
                            .and_then(|v| v.trim().parse::<usize>().ok())
                            .unwrap_or(0);
                        if req.len() >= pos + 4 + cl {
                            break;
                        }
                    }
                }
                let head = String::from_utf8_lossy(&req);
                let path = head
                    .lines()
                    .next()
                    .and_then(|l| l.split_whitespace().nth(1))
                    .unwrap_or("");
                if path == "/prompt" {
                    let body = json!({ "prompt_id": "pid-retry-1" }).to_string();
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    stream.write_all(resp.as_bytes()).await.unwrap();
                } else if path == "/history/pid-retry-1" {
                    history_hits += 1;
                    if history_hits == 1 {
                        // Drop TCP connection without HTTP response to simulate SSH tunnel blip.
                        drop(stream);
                        continue;
                    }
                    let body = json!({
                        "pid-retry-1": {
                            "status": { "status_str": "success", "completed": true },
                            "outputs": { "9": { "images": [{ "filename": "ok.png", "subfolder": "", "type": "output" }] } }
                        }
                    })
                    .to_string();
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    stream.write_all(resp.as_bytes()).await.unwrap();
                } else if path.starts_with("/view?") {
                    let header = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        png_for_server.len()
                    );
                    stream.write_all(header.as_bytes()).await.unwrap();
                    stream.write_all(&png_for_server).await.unwrap();
                }
            }
            history_hits
        });

        let provider = ProviderConfig {
            base_url: format!("http://{addr}"),
            api_key: String::new(),
            api_keys: Vec::new(),
            api_key_strategy: Default::default(),
            auto_prune_exhausted_keys: false,
            timeout_seconds: 15,
            model_parameters: Default::default(),
            enabled_models: Vec::new(),
            api_type: ProviderApiType::ComfyUi,
            max_tokens: 1024,
            temperature: 0.0,
        };
        let opts = DrawingOptions {
            size: Some("832x1216".into()),
            comfy_workflow_json: Some(starter_anima3_workflow_json()),
            ..Default::default()
        };
        let img = generate_comfyui_image(&provider, &opts, "1girl", &[], 15)
            .await
            .expect("should recover from single transient history poll drop");
        assert_eq!(img.bytes, png_bytes);
        assert_eq!(server.await.unwrap(), 2);
    }

    #[test]
    fn sanitize_workflow_id_rejects_windows_reserved_device_names() {
        for bad in ["con", "CON", "prn", "AUX", "nul", "com1", "COM9", "lpt1", "LPT9"] {
            assert!(
                sanitize_workflow_id(bad).is_err(),
                "Windows reserved device name '{bad}' must be rejected"
            );
        }
        assert_eq!(sanitize_workflow_id("console").unwrap(), "console");
        assert_eq!(sanitize_workflow_id("wf_con").unwrap(), "wf_con");
    }

    #[tokio::test]
    async fn history_poll_fails_fast_on_4xx_client_error() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        let server = tokio::spawn(async move {
            let mut history_hits = 0usize;
            for _ in 0..2 {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut req = Vec::new();
                let mut buf = [0u8; 4096];
                loop {
                    let n = stream.read(&mut buf).await.unwrap();
                    if n == 0 {
                        break;
                    }
                    req.extend_from_slice(&buf[..n]);
                    if let Some(pos) = req.windows(4).position(|w| w == b"\r\n\r\n") {
                        let headers = String::from_utf8_lossy(&req[..pos]).to_ascii_lowercase();
                        let cl = headers
                            .lines()
                            .find_map(|l| l.strip_prefix("content-length:"))
                            .and_then(|v| v.trim().parse::<usize>().ok())
                            .unwrap_or(0);
                        if req.len() >= pos + 4 + cl {
                            break;
                        }
                    }
                }
                let head = String::from_utf8_lossy(&req);
                let path = head
                    .lines()
                    .next()
                    .and_then(|l| l.split_whitespace().nth(1))
                    .unwrap_or("");
                if path == "/prompt" {
                    let body = json!({ "prompt_id": "pid-401" }).to_string();
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    stream.write_all(resp.as_bytes()).await.unwrap();
                } else if path == "/history/pid-401" {
                    history_hits += 1;
                    let body = "Unauthorized";
                    let resp = format!(
                        "HTTP/1.1 401 Unauthorized\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    stream.write_all(resp.as_bytes()).await.unwrap();
                }
            }
            history_hits
        });

        let provider = ProviderConfig {
            base_url: format!("http://{addr}"),
            api_key: String::new(),
            api_keys: Vec::new(),
            api_key_strategy: Default::default(),
            auto_prune_exhausted_keys: false,
            timeout_seconds: 30,
            model_parameters: Default::default(),
            enabled_models: Vec::new(),
            api_type: ProviderApiType::ComfyUi,
            max_tokens: 1024,
            temperature: 0.0,
        };
        let opts = DrawingOptions {
            size: Some("832x1216".into()),
            comfy_workflow_json: Some(starter_anima3_workflow_json()),
            ..Default::default()
        };
        let started = Instant::now();
        let err = generate_comfyui_image(&provider, &opts, "1girl", &[], 30)
            .await
            .err()
            .expect("4xx /history poll must fail fast with Err");
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "4xx on /history must fail fast, took {:?}",
            started.elapsed()
        );
        assert!(err.to_string().contains("401"), "unexpected error: {err}");
        assert_eq!(server.await.unwrap(), 1);
    }
}
