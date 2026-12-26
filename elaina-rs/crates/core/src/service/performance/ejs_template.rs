//! Sandboxed `ST-Prompt-Template` (EJS) evaluator powered by pure-Rust `boa_engine`.
//!
//! Evaluates SillyTavern EJS prompt templates (`<% %>`, `<%_ _%>`, `<%- %>`, `<%= %>`, `<%# %>`)
//! inside an isolated, bounded JS context (strict loop-iteration and recursion limits; zero
//! filesystem, network, OS, or DOM access).
//!
//! Supported bindings:
//! - `getvar(path, opts?)`, `setvar(path, val)`
//! - `getwi(bookOrNull, entryName)` (including disabled lorebook entries & nested EJS)
//! - `activewi(bookOrNull, entryName, active)` (dynamic worldbook activation overrides)
//! - `YAML.stringify(val, opts?)`, `YAML.parse(str)` (backed by Rust `serde_yaml`)
//! - `print(...)` / `echo(...)`
//! - `variables`, `stat_data`, `chat`, `char`, `user`, `name1`, `name2`, `lastUserMessage`, `lastCharMessage`
//! - `getMessageVar`, `getVariables`, `format_message_variable`, `getWorldInfoData`
//! - Read-only `SillyTavern`, `TavernHelper`, `Mvu` shims
//! - Lightweight Lodash `_` helpers (`get`, `set`, `has`, `isEmpty`, `cloneDeep`, `clamp`, `chain`, etc.)

use std::collections::BTreeMap;

use boa_engine::{
    js_string, Context, JsArgs, JsNativeError, JsResult, JsString, JsValue, NativeFunction, Source,
};
use serde_json::{json, Value};

use crate::domain::stage::{LorebookEntry, PromptBlock};

const MAX_LOOP_ITERATIONS: u64 = 25_000;
const MAX_RECURSION_DEPTH: usize = 128;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EjsChatMessage {
    pub message: String,
    pub is_user: bool,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EjsWorldInfoOverride {
    pub book_name: Option<String>,
    pub entry_id: Option<String>,
    pub entry_name: String,
    pub active: bool,
}

pub struct EjsEvalContext<'a> {
    pub char_name: &'a str,
    pub user_name: &'a str,
    pub last_user_message: &'a str,
    pub last_char_message: &'a str,
    pub stat_data: Option<&'a Value>,
    pub local_vars: &'a mut BTreeMap<String, String>,
    pub global_vars: &'a BTreeMap<String, String>,
    pub lorebook_entries: &'a [LorebookEntry],
    pub preset_prompts: &'a [PromptBlock],
    pub history_messages: &'a [String],
}

#[derive(Debug, Clone, Default)]
pub struct EjsEvalResult {
    pub output: String,
    pub evaluated: bool,
    pub warnings: Vec<String>,
    pub world_info_overrides: Vec<EjsWorldInfoOverride>,
}

/// Reusable per-turn Boa JS session for evaluating multiple `<% %>` EJS blocks
/// without rebuilding the JS VM or re-serializing worldbooks/presets/history per block.
pub struct EjsEvalSession<'a> {
    char_name: &'a str,
    user_name: &'a str,
    last_user_message: &'a str,
    last_char_message: &'a str,
    stat_data: Option<&'a Value>,
    global_vars: &'a BTreeMap<String, String>,
    lorebook_entries: &'a [LorebookEntry],
    lorebook_book_names: &'a [String],
    preset_prompts: &'a [PromptBlock],
    history_messages: &'a [String],
    chat_messages: Option<&'a [EjsChatMessage]>,
    run_type: &'a str,
    js_ctx: Option<Context>,
    init_error: Option<String>,
}

impl<'a> EjsEvalSession<'a> {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        char_name: &'a str,
        user_name: &'a str,
        last_user_message: &'a str,
        last_char_message: &'a str,
        stat_data: Option<&'a Value>,
        global_vars: &'a BTreeMap<String, String>,
        lorebook_entries: &'a [LorebookEntry],
        preset_prompts: &'a [PromptBlock],
        history_messages: &'a [String],
    ) -> Self {
        Self {
            char_name,
            user_name,
            last_user_message,
            last_char_message,
            stat_data,
            global_vars,
            lorebook_entries,
            lorebook_book_names: &[],
            preset_prompts,
            history_messages,
            chat_messages: None,
            run_type: "normal",
            js_ctx: None,
            init_error: None,
        }
    }

    pub fn with_lorebook_book_names(mut self, names: &'a [String]) -> Self {
        self.lorebook_book_names = names;
        self
    }

    pub fn with_chat_messages(mut self, messages: &'a [EjsChatMessage]) -> Self {
        self.chat_messages = Some(messages);
        self
    }

    pub fn with_run_type(mut self, run_type: &'a str) -> Self {
        if !run_type.trim().is_empty() {
            self.run_type = run_type.trim();
        }
        self
    }

    fn ensure_initialized(&mut self) -> Result<&mut Context, String> {
        if let Some(ref err) = self.init_error {
            return Err(err.clone());
        }
        if self.js_ctx.is_none() {
            let lore_payload: Vec<Value> = self
                .lorebook_entries
                .iter()
                .enumerate()
                .map(|(idx, entry)| {
                    let compiled = if entry.content.contains("<%") {
                        Value::String(compile_ejs_to_js_body(&entry.content))
                    } else {
                        Value::Null
                    };
                    let book = self
                        .lorebook_book_names
                        .get(idx)
                        .map(String::as_str)
                        .unwrap_or("");
                    let uid = entry
                        .id
                        .parse::<i64>()
                        .map(Value::from)
                        .unwrap_or_else(|_| {
                            if entry.id.is_empty() {
                                Value::from(idx as u64)
                            } else {
                                Value::String(entry.id.clone())
                            }
                        });
                    json!({
                        "uid": uid,
                        "id": entry.id,
                        "book": book,
                        "name": entry.name,
                        "comment": entry.name,
                        "content": entry.content,
                        "key": entry.keys,
                        "keys": entry.keys,
                        "keysecondary": entry.secondary_keys,
                        "enabled": entry.enabled,
                        "disable": !entry.enabled,
                        "constant": entry.constant,
                        "order": entry.order,
                        "priority": entry.priority,
                        "depth": entry.depth,
                        "compiled": compiled,
                    })
                })
                .collect();
            let preset_payload: Vec<Value> = self
                .preset_prompts
                .iter()
                .map(|block| {
                    let compiled = if block.content.contains("<%") {
                        Value::String(compile_ejs_to_js_body(&block.content))
                    } else {
                        Value::Null
                    };
                    json!({
                        "id": block.id,
                        "identifier": block.identifier,
                        "name": block.name,
                        "enabled": block.enabled,
                        "content": block.content,
                        "compiled": compiled,
                    })
                })
                .collect();
            let chat_payload: Vec<Value> = if let Some(msgs) = self.chat_messages {
                msgs.iter()
                    .enumerate()
                    .map(|(idx, msg)| {
                        json!({
                            "mes": msg.message,
                            "message": msg.message,
                            "is_user": msg.is_user,
                            "name": msg.name,
                            "message_id": idx,
                        })
                    })
                    .collect()
            } else {
                self.history_messages
                    .iter()
                    .enumerate()
                    .map(|(idx, text)| {
                        let is_user = if !self.last_user_message.is_empty()
                            && text == self.last_user_message
                            && text != self.last_char_message
                        {
                            true
                        } else if !self.last_char_message.is_empty()
                            && text == self.last_char_message
                            && text != self.last_user_message
                        {
                            false
                        } else if self.history_messages.len() == 1 {
                            !self.last_user_message.is_empty() && self.last_char_message.is_empty()
                        } else {
                            idx % 2 == 1
                        };
                        let name = if is_user {
                            self.user_name
                        } else {
                            self.char_name
                        };
                        json!({
                            "mes": text,
                            "message": text,
                            "is_user": is_user,
                            "name": name,
                            "message_id": idx,
                        })
                    })
                    .collect()
            };

            let stat_json = serde_json::to_string(
                self.stat_data
                    .unwrap_or(&Value::Object(serde_json::Map::new())),
            )
            .unwrap_or_else(|_| "{}".to_string());
            let global_json =
                serde_json::to_string(self.global_vars).unwrap_or_else(|_| "{}".to_string());
            let lore_json =
                serde_json::to_string(&lore_payload).unwrap_or_else(|_| "[]".to_string());
            let preset_json =
                serde_json::to_string(&preset_payload).unwrap_or_else(|_| "[]".to_string());
            let history_json =
                serde_json::to_string(self.history_messages).unwrap_or_else(|_| "[]".to_string());
            let chat_json =
                serde_json::to_string(&chat_payload).unwrap_or_else(|_| "[]".to_string());
            let char_json =
                serde_json::to_string(self.char_name).unwrap_or_else(|_| "\"\"".to_string());
            let user_json =
                serde_json::to_string(self.user_name).unwrap_or_else(|_| "\"\"".to_string());
            let last_user_json = serde_json::to_string(self.last_user_message)
                .unwrap_or_else(|_| "\"\"".to_string());
            let last_char_json = serde_json::to_string(self.last_char_message)
                .unwrap_or_else(|_| "\"\"".to_string());
            let run_type_json = serde_json::to_string(self.run_type)
                .unwrap_or_else(|_| "\"normal\"".to_string());

            let init_script = build_ejs_session_bootstrap(
                &stat_json,
                &global_json,
                &lore_json,
                &preset_json,
                &history_json,
                &chat_json,
                &char_json,
                &user_json,
                &last_user_json,
                &last_char_json,
                &run_type_json,
            );

            let mut js_ctx = Context::default();
            js_ctx
                .runtime_limits_mut()
                .set_loop_iteration_limit(MAX_LOOP_ITERATIONS);
            js_ctx
                .runtime_limits_mut()
                .set_recursion_limit(MAX_RECURSION_DEPTH);
            if let Err(err) = js_ctx.register_global_builtin_callable(
                js_string!("__elainaYamlStringify"),
                2,
                NativeFunction::from_fn_ptr(native_yaml_stringify),
            ) {
                let msg = format!("EJS 模板沙箱 YAML.stringify 注册失败: {err}");
                self.init_error = Some(msg.clone());
                return Err(msg);
            }
            if let Err(err) = js_ctx.register_global_builtin_callable(
                js_string!("__elainaYamlParse"),
                1,
                NativeFunction::from_fn_ptr(native_yaml_parse),
            ) {
                let msg = format!("EJS 模板沙箱 YAML.parse 注册失败: {err}");
                self.init_error = Some(msg.clone());
                return Err(msg);
            }
            if let Err(err) = js_ctx.eval(Source::from_bytes(init_script.as_bytes())) {
                let msg = format!("EJS 模板沙箱初始化失败: {err}");
                self.init_error = Some(msg.clone());
                return Err(msg);
            }
            self.js_ctx = Some(js_ctx);
        }
        Ok(self.js_ctx.as_mut().expect("js_ctx initialized"))
    }

    pub fn evaluate(
        &mut self,
        template: &str,
        local_vars: &mut BTreeMap<String, String>,
    ) -> EjsEvalResult {
        let mut global_copy = self.global_vars.clone();
        self.evaluate_with_globals(template, local_vars, &mut global_copy)
    }

    /// Evaluate an EJS template while synchronizing BOTH `local_vars` and `global_vars`
    /// bidirectionally between CBS macros and the sandboxed Boa JS context.
    pub fn evaluate_with_globals(
        &mut self,
        template: &str,
        local_vars: &mut BTreeMap<String, String>,
        global_vars: &mut BTreeMap<String, String>,
    ) -> EjsEvalResult {
        if !template.contains("<%") {
            return EjsEvalResult {
                output: template.to_string(),
                evaluated: false,
                warnings: Vec::new(),
                world_info_overrides: Vec::new(),
            };
        }

        let compiled_body = compile_ejs_to_js_body(template);
        let compiled_json =
            serde_json::to_string(&compiled_body).unwrap_or_else(|_| "\"\"".to_string());
        let local_json = serde_json::to_string(local_vars).unwrap_or_else(|_| "{}".to_string());
        let global_json = serde_json::to_string(global_vars).unwrap_or_else(|_| "{}".to_string());

        let js_ctx = match self.ensure_initialized() {
            Ok(ctx) => ctx,
            Err(err) => {
                return EjsEvalResult {
                    output: template.to_string(),
                    evaluated: false,
                    warnings: vec![err],
                    world_info_overrides: Vec::new(),
                };
            }
        };

        let call_script =
            format!("globalThis.__elainaEjsRun({compiled_json}, {local_json}, {global_json})");
        let eval_res = js_ctx.eval(Source::from_bytes(call_script.as_bytes()));
        let raw_json = match eval_res {
            Ok(val) => match val.to_string(js_ctx) {
                Ok(s) => s.to_std_string_escaped(),
                Err(err) => {
                    return EjsEvalResult {
                        output: template.to_string(),
                        evaluated: false,
                        warnings: vec![format!("EJS 模板结果转换失败: {err}")],
                        world_info_overrides: Vec::new(),
                    };
                }
            },
            Err(err) => {
                return EjsEvalResult {
                    output: template.to_string(),
                    evaluated: false,
                    warnings: vec![format!("EJS 模板沙箱执行中止: {err}")],
                    world_info_overrides: Vec::new(),
                };
            }
        };

        let parsed: Value = match serde_json::from_str(&raw_json) {
            Ok(v) => v,
            Err(err) => {
                return EjsEvalResult {
                    output: template.to_string(),
                    evaluated: false,
                    warnings: vec![format!("EJS 模板输出解析失败: {err}")],
                    world_info_overrides: Vec::new(),
                };
            }
        };

        if let Some(obj) = parsed.get("localVars").and_then(Value::as_object) {
            for (k, v) in obj {
                let s = match v {
                    Value::String(s) => s.clone(),
                    other => other.to_string(),
                };
                local_vars.insert(k.clone(), s);
            }
        }
        if let Some(obj) = parsed.get("globalVars").and_then(Value::as_object) {
            for (k, v) in obj {
                let s = match v {
                    Value::String(s) => s.clone(),
                    other => other.to_string(),
                };
                global_vars.insert(k.clone(), s);
            }
        }

        let mut world_info_overrides = Vec::new();
        if let Some(arr) = parsed.get("worldInfoOverrides").and_then(Value::as_array) {
            for item in arr {
                let Some(entry_name) = item
                    .get("name")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                else {
                    continue;
                };
                let active = item.get("active").and_then(Value::as_bool).unwrap_or(true);
                let book_name = item
                    .get("book")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned);
                let entry_id = item
                    .get("id")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned);
                world_info_overrides.push(EjsWorldInfoOverride {
                    book_name,
                    entry_id,
                    entry_name: entry_name.to_string(),
                    active,
                });
            }
        }

        let mut warnings = Vec::new();
        if let Some(err_msg) = parsed.get("err").and_then(Value::as_str) {
            if !err_msg.trim().is_empty() {
                warnings.push(format!("EJS 模板运行时异常: {err_msg}"));
            }
        }

        let output = parsed
            .get("out")
            .and_then(Value::as_str)
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| template.to_string());

        EjsEvalResult {
            output,
            evaluated: true,
            warnings,
            world_info_overrides,
        }
    }
}

/// Evaluate an EJS template string if it contains `<%` tags; otherwise return verbatim
/// without spinning up a JS runtime.
pub fn evaluate_ejs_template(template: &str, ctx: &mut EjsEvalContext<'_>) -> EjsEvalResult {
    if !template.contains("<%") {
        return EjsEvalResult {
            output: template.to_string(),
            evaluated: false,
            warnings: Vec::new(),
            world_info_overrides: Vec::new(),
        };
    }
    let mut session = EjsEvalSession::new(
        ctx.char_name,
        ctx.user_name,
        ctx.last_user_message,
        ctx.last_char_message,
        ctx.stat_data,
        ctx.global_vars,
        ctx.lorebook_entries,
        ctx.preset_prompts,
        ctx.history_messages,
    );
    session.evaluate(template, ctx.local_vars)
}

fn yaml_value_to_json(val: serde_yaml::Value) -> Value {
    match val {
        serde_yaml::Value::Null => Value::Null,
        serde_yaml::Value::Bool(b) => Value::Bool(b),
        serde_yaml::Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Value::Number(i.into())
            } else if let Some(u) = n.as_u64() {
                Value::Number(u.into())
            } else if let Some(f) = n.as_f64() {
                serde_json::Number::from_f64(f)
                    .map(Value::Number)
                    .unwrap_or(Value::Null)
            } else {
                Value::Null
            }
        }
        serde_yaml::Value::String(s) => Value::String(s),
        serde_yaml::Value::Sequence(seq) => {
            Value::Array(seq.into_iter().map(yaml_value_to_json).collect())
        }
        serde_yaml::Value::Mapping(map) => {
            let mut out = serde_json::Map::with_capacity(map.len());
            for (k, v) in map {
                let key = match k {
                    serde_yaml::Value::String(s) => s,
                    serde_yaml::Value::Number(n) => n.to_string(),
                    serde_yaml::Value::Bool(b) => b.to_string(),
                    serde_yaml::Value::Null => "null".to_string(),
                    other => serde_yaml::to_string(&other)
                        .map(|s| s.trim().to_string())
                        .unwrap_or_default(),
                };
                out.insert(key, yaml_value_to_json(v));
            }
            Value::Object(out)
        }
        serde_yaml::Value::Tagged(tagged) => yaml_value_to_json(tagged.value),
    }
}

fn native_yaml_stringify(
    _this: &JsValue,
    args: &[JsValue],
    ctx: &mut Context,
) -> JsResult<JsValue> {
    let json_arg = args.get_or_undefined(0);
    if json_arg.is_undefined() {
        return Ok(JsValue::from(js_string!("")));
    }
    let json_str = json_arg.to_string(ctx)?.to_std_string_escaped();
    let parsed: Value = serde_json::from_str(&json_str).map_err(|err| {
        JsNativeError::typ().with_message(format!("YAML.stringify input error: {err}"))
    })?;
    let yaml_str = serde_yaml::to_string(&parsed).map_err(|err| {
        JsNativeError::error().with_message(format!("YAML.stringify error: {err}"))
    })?;
    Ok(JsValue::from(JsString::from(yaml_str)))
}

fn native_yaml_parse(_this: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let yaml_arg = args.get_or_undefined(0);
    if yaml_arg.is_null_or_undefined() {
        return Ok(JsValue::from(js_string!("null")));
    }
    let yaml_str = yaml_arg.to_string(ctx)?.to_std_string_escaped();
    let parsed: serde_yaml::Value = serde_yaml::from_str(&yaml_str).map_err(|err| {
        JsNativeError::syntax().with_message(format!("YAML.parse error: {err}"))
    })?;
    let json_val = yaml_value_to_json(parsed);
    let json_str = serde_json::to_string(&json_val).unwrap_or_else(|_| "null".to_string());
    Ok(JsValue::from(JsString::from(json_str)))
}

#[allow(clippy::too_many_arguments)]
fn build_ejs_session_bootstrap(
    stat_json: &str,
    global_json: &str,
    lore_json: &str,
    preset_json: &str,
    history_json: &str,
    chat_json: &str,
    char_json: &str,
    user_json: &str,
    last_user_json: &str,
    last_char_json: &str,
    run_type_json: &str,
) -> String {
    format!(
        r#"(function() {{
const __statData = {stat_json};
const __localVars = {{}};
const __globalVars = {global_json};
const __lorebook = {lore_json};
const __presets = {preset_json};
const __history = {history_json};
const chat = {chat_json};
const __activeWiOverrides = [];
const char = {char_json};
const user = {user_json};
const charName = char;
const userName = user;
const name1 = user;
const name2 = char;
const lastUserMessage = {last_user_json};
const lastCharMessage = {last_char_json};
const lastMessage = (__history.length > 0 ? String(__history[__history.length - 1] || "") : (lastUserMessage || lastCharMessage));
const lastMessageId = __history.length > 0 ? __history.length - 1 : -1;
const runType = {run_type_json};
const is_first_turn = __history.length <= 1;
function __isFirstTurnFn() {{ return is_first_turn; }}
function getChatLength() {{ return __history.length; }}
const stat_data = __statData;
const variables = {{ stat_data: __statData }};

function __sanitizeForJson(val, seen) {{
  if (val === undefined || typeof val === "function" || typeof val === "symbol") return undefined;
  if (val === null) return null;
  if (typeof val === "bigint") return Number(val);
  if (typeof val === "number") return Number.isFinite(val) ? val : null;
  if (typeof val !== "object") return val;
  if (seen.has(val)) return "[Circular]";
  seen.add(val);
  try {{
    if (Array.isArray(val)) {{
      const out = [];
      for (let i = 0; i < val.length; i++) {{
        const item = __sanitizeForJson(val[i], seen);
        out.push(item === undefined ? null : item);
      }}
      return out;
    }}
    const out = {{}};
    for (const [k, v] of Object.entries(val)) {{
      const cleaned = __sanitizeForJson(v, seen);
      if (cleaned !== undefined) out[k] = cleaned;
    }}
    return out;
  }} finally {{
    seen.delete(val);
  }}
}}

const YAML = {{
  stringify: function(val, opts) {{
    if (val === undefined) return "";
    const cleaned = __sanitizeForJson(val, new Set());
    if (cleaned === undefined) return "";
    const jsonStr = JSON.stringify(cleaned);
    const optsStr = opts && typeof opts === "object"
      ? JSON.stringify(__sanitizeForJson(opts, new Set()) || {{}})
      : "";
    return globalThis.__elainaYamlStringify(jsonStr, optsStr);
  }},
  parse: function(str) {{
    if (str === null || str === undefined) return null;
    const raw = String(str);
    if (!raw.trim()) return null;
    const jsonStr = globalThis.__elainaYamlParse(raw);
    return JSON.parse(jsonStr);
  }},
}};
globalThis.YAML = YAML;

function __splitPath(p) {{
  if (Array.isArray(p)) return p.map(String);
  if (typeof p !== "string") return [];
  const raw = p.trim();
  if (!raw) return [];
  const out = [];
  let buf = "";
  let i = 0;
  while (i < raw.length) {{
    const ch = raw[i];
    if (ch === "." || ch === "/") {{
      if (buf) {{ out.push(buf); buf = ""; }}
      i++;
    }} else if (ch === "[") {{
      if (buf) {{ out.push(buf); buf = ""; }}
      const end = raw.indexOf("]", i + 1);
      if (end < 0) {{ buf += raw.slice(i); break; }}
      let inner = raw.slice(i + 1, end).trim();
      if ((inner.startsWith("'") && inner.endsWith("'")) || (inner.startsWith('"') && inner.endsWith('"'))) {{
        inner = inner.slice(1, -1);
      }}
      if (inner) out.push(inner);
      i = end + 1;
    }} else {{
      buf += ch;
      i++;
    }}
  }}
  if (buf) out.push(buf);
  return out;
}}

function __getPath(obj, path, defaultVal) {{
  if (obj === null || obj === undefined) return defaultVal;
  const segs = __splitPath(path);
  let cur = obj;
  for (let i = 0; i < segs.length; i++) {{
    if (cur === null || cur === undefined) return defaultVal;
    const key = segs[i];
    if (Array.isArray(cur)) {{
      const idx = Number(key);
      if (!Number.isInteger(idx) || idx < 0 || idx >= cur.length) return defaultVal;
      cur = cur[idx];
    }} else if (typeof cur === "object") {{
      if (!(key in cur)) return defaultVal;
      cur = cur[key];
    }} else {{
      return defaultVal;
    }}
  }}
  return cur === undefined ? defaultVal : cur;
}}

function __setPath(obj, path, val) {{
  if (!obj || typeof obj !== "object") return obj;
  const segs = __splitPath(path);
  if (segs.length === 0) return obj;
  let cur = obj;
  for (let i = 0; i < segs.length - 1; i++) {{
    const key = segs[i];
    if (cur[key] === null || cur[key] === undefined || typeof cur[key] !== "object") {{
      cur[key] = {{}};
    }}
    cur = cur[key];
  }}
  cur[segs[segs.length - 1]] = val;
  return obj;
}}

function __hasPath(obj, path) {{
  const sentinel = Symbol("missing");
  return __getPath(obj, path, sentinel) !== sentinel;
}}

function __isEqual(a, b) {{
  if (a === b) return true;
  if (Number.isNaN(a) && Number.isNaN(b)) return true;
  if (!a || !b || typeof a !== "object" || typeof b !== "object") return false;
  if (Array.isArray(a) !== Array.isArray(b)) return false;
  if (Array.isArray(a)) {{
    if (a.length !== b.length) return false;
    for (let i = 0; i < a.length; i++) if (!__isEqual(a[i], b[i])) return false;
    return true;
  }}
  const ka = Object.keys(a), kb = Object.keys(b);
  if (ka.length !== kb.length) return false;
  for (let i = 0; i < ka.length; i++) {{
    const k = ka[i];
    if (!Object.prototype.hasOwnProperty.call(b, k) || !__isEqual(a[k], b[k])) return false;
  }}
  return true;
}}

function __matches(src) {{
  return (obj) => {{
    if (!obj || typeof obj !== "object") return false;
    for (const k of Object.keys(src)) {{
      if (!__isEqual(obj[k], src[k])) return false;
    }}
    return true;
  }};
}}

function __iteratee(fn) {{
  if (typeof fn === "function") return fn;
  if (fn === null || fn === undefined) return (v) => v;
  if (typeof fn === "string") return (v) => __getPath(v, fn);
  if (Array.isArray(fn) && fn.length >= 2) return (v) => __isEqual(__getPath(v, fn[0]), fn[1]);
  if (typeof fn === "object") return __matches(fn);
  return (v) => v;
}}

function __toEntries(col) {{
  if (!col) return [];
  if (Array.isArray(col)) return col.map((v, i) => [i, v]);
  if (typeof col === "object") return Object.entries(col);
  return [];
}}

function __toValues(col) {{
  if (!col) return [];
  if (Array.isArray(col)) return col;
  if (typeof col === "object") return Object.values(col);
  return [];
}}

function __words(s) {{
  return String(s || "")
    .replace(/([a-z0-9])([A-Z])/g, "$1 $2")
    .replace(/[^A-Za-z0-9\u4e00-\u9fff]+/g, " ")
    .trim()
    .split(/\s+/)
    .filter(Boolean);
}}

const _ = {{
  get: __getPath,
  set: __setPath,
  has: __hasPath,
  isEmpty: (v) => {{
    if (v === null || v === undefined) return true;
    if (typeof v === "string" || Array.isArray(v)) return v.length === 0;
    if (typeof v === "object") return Object.keys(v).length === 0;
    return false;
  }},
  isNil: (v) => v === null || v === undefined,
  isNull: (v) => v === null,
  isUndefined: (v) => v === undefined,
  isBoolean: (v) => typeof v === "boolean",
  isFunction: (v) => typeof v === "function",
  isObject: (v) => v !== null && (typeof v === "object" || typeof v === "function"),
  isObjectLike: (v) => v !== null && typeof v === "object",
  isPlainObject: (v) => v !== null && typeof v === "object" && !Array.isArray(v),
  isArray: Array.isArray,
  isNumber: (v) => typeof v === "number" && !Number.isNaN(v),
  isFinite: (v) => typeof v === "number" && Number.isFinite(v),
  isString: (v) => typeof v === "string",
  isEqual: __isEqual,
  clone: (v) => Array.isArray(v) ? v.slice() : (v && typeof v === "object" ? Object.assign({{}}, v) : v),
  cloneDeep: (v) => v === undefined ? undefined : JSON.parse(JSON.stringify(v)),
  clamp: (n, lo, hi) => Math.min(Math.max(Number(n), Number(lo)), Number(hi)),
  assign: Object.assign,
  defaults: (target, ...sources) => {{
    const out = target && typeof target === "object" ? target : {{}};
    for (const src of sources) {{
      if (src && typeof src === "object") {{
        for (const k of Object.keys(src)) {{
          if (out[k] === undefined) out[k] = src[k];
        }}
      }}
    }}
    return out;
  }},
  defaultsDeep: (target, ...sources) => {{
    const out = target && typeof target === "object" ? target : {{}};
    for (const src of sources) {{
      if (src && typeof src === "object") {{
        for (const k of Object.keys(src)) {{
          if (out[k] === undefined) {{
            out[k] = _.cloneDeep(src[k]);
          }} else if (out[k] && typeof out[k] === "object" && !Array.isArray(out[k]) && src[k] && typeof src[k] === "object" && !Array.isArray(src[k])) {{
            _.defaultsDeep(out[k], src[k]);
          }}
        }}
      }}
    }}
    return out;
  }},
  merge: (target, ...sources) => {{
    for (const src of sources) {{
      if (src && typeof src === "object") {{
        for (const k of Object.keys(src)) {{
          if (src[k] && typeof src[k] === "object" && !Array.isArray(src[k]) && target[k] && typeof target[k] === "object" && !Array.isArray(target[k])) {{
            _.merge(target[k], src[k]);
          }} else {{
            target[k] = src[k];
          }}
        }}
      }}
    }}
    return target;
  }},
  keys: (v) => (v && typeof v === "object") ? Object.keys(v) : [],
  values: (v) => (v && typeof v === "object") ? Object.values(v) : [],
  entries: (v) => (v && typeof v === "object") ? Object.entries(v) : [],
  toPairs: (v) => (v && typeof v === "object") ? Object.entries(v) : [],
  fromPairs: (pairs) => {{
    const out = {{}};
    if (Array.isArray(pairs)) {{
      for (const p of pairs) if (Array.isArray(p) && p.length >= 2) out[p[0]] = p[1];
    }}
    return out;
  }},
  size: (v) => {{
    if (v === null || v === undefined) return 0;
    if (typeof v === "string" || Array.isArray(v)) return v.length;
    if (typeof v === "object") return Object.keys(v).length;
    return 0;
  }},
  filter: (col, pred) => {{
    const fn = __iteratee(pred);
    const out = [];
    for (const [k, v] of __toEntries(col)) if (fn(v, k, col)) out.push(v);
    return out;
  }},
  reject: (col, pred) => {{
    const fn = __iteratee(pred);
    const out = [];
    for (const [k, v] of __toEntries(col)) if (!fn(v, k, col)) out.push(v);
    return out;
  }},
  map: (col, iter) => {{
    const fn = __iteratee(iter);
    const out = [];
    for (const [k, v] of __toEntries(col)) out.push(fn(v, k, col));
    return out;
  }},
  flatMap: (col, iter) => {{
    const fn = __iteratee(iter);
    const out = [];
    for (const [k, v] of __toEntries(col)) {{
      const r = fn(v, k, col);
      if (Array.isArray(r)) out.push(...r);
      else out.push(r);
    }}
    return out;
  }},
  find: (col, pred) => {{
    const fn = __iteratee(pred);
    for (const [k, v] of __toEntries(col)) if (fn(v, k, col)) return v;
    return undefined;
  }},
  findLast: (col, pred) => {{
    const fn = __iteratee(pred);
    const list = __toEntries(col);
    for (let i = list.length - 1; i >= 0; i--) {{
      if (fn(list[i][1], list[i][0], col)) return list[i][1];
    }}
    return undefined;
  }},
  findIndex: (arr, pred) => {{
    if (!Array.isArray(arr)) return -1;
    const fn = __iteratee(pred);
    for (let i = 0; i < arr.length; i++) if (fn(arr[i], i, arr)) return i;
    return -1;
  }},
  some: (col, pred) => {{
    const fn = __iteratee(pred);
    for (const [k, v] of __toEntries(col)) if (fn(v, k, col)) return true;
    return false;
  }},
  every: (col, pred) => {{
    const fn = __iteratee(pred);
    for (const [k, v] of __toEntries(col)) if (!fn(v, k, col)) return false;
    return true;
  }},
  forEach: (col, iter) => {{
    if (typeof iter !== "function") return col;
    for (const [k, v] of __toEntries(col)) {{
      if (iter(v, k, col) === false) break;
    }}
    return col;
  }},
  forOwn: (obj, iter) => {{
    if (!obj || typeof obj !== "object" || typeof iter !== "function") return obj;
    for (const [k, v] of Object.entries(obj)) {{
      if (iter(v, k, obj) === false) break;
    }}
    return obj;
  }},
  each: (col, iter) => _.forEach(col, iter),
  reduce: function(col, iter, acc) {{
    const entries = __toEntries(col);
    let i = 0;
    let res = acc;
    if (arguments.length < 3) {{
      if (entries.length === 0) return undefined;
      res = entries[0][1];
      i = 1;
    }}
    for (; i < entries.length; i++) res = iter(res, entries[i][1], entries[i][0], col);
    return res;
  }},
  mapKeys: (obj, iter) => {{
    const out = {{}};
    if (!obj || typeof obj !== "object") return out;
    const fn = __iteratee(iter);
    for (const [k, v] of Object.entries(obj)) {{
      out[String(fn(v, k, obj))] = v;
    }}
    return out;
  }},
  mapValues: (obj, iter) => {{
    const out = {{}};
    if (!obj || typeof obj !== "object") return out;
    const fn = __iteratee(iter);
    for (const [k, v] of Object.entries(obj)) {{
      out[k] = fn(v, k, obj);
    }}
    return out;
  }},
  pick: (obj, ...paths) => {{
    const out = {{}};
    if (!obj || typeof obj !== "object") return out;
    const flat = paths.reduce((a, p) => a.concat(Array.isArray(p) ? p : [p]), []);
    for (const k of flat) {{
      if (Object.prototype.hasOwnProperty.call(obj, k)) out[k] = obj[k];
    }}
    return out;
  }},
  pickBy: (obj, pred) => {{
    const out = {{}};
    if (!obj || typeof obj !== "object") return out;
    const fn = pred === undefined ? ((v) => Boolean(v)) : __iteratee(pred);
    for (const [k, v] of Object.entries(obj)) {{
      if (fn(v, k, obj)) out[k] = v;
    }}
    return out;
  }},
  omit: (obj, ...paths) => {{
    const out = {{}};
    if (!obj || typeof obj !== "object") return out;
    const drop = new Set(paths.reduce((a, p) => a.concat(Array.isArray(p) ? p : [p]), []).map(String));
    for (const k of Object.keys(obj)) {{
      if (!drop.has(k)) out[k] = obj[k];
    }}
    return out;
  }},
  omitBy: (obj, pred) => {{
    const out = {{}};
    if (!obj || typeof obj !== "object") return out;
    const fn = pred === undefined ? ((v) => Boolean(v)) : __iteratee(pred);
    for (const [k, v] of Object.entries(obj)) {{
      if (!fn(v, k, obj)) out[k] = v;
    }}
    return out;
  }},
  uniq: (arr) => Array.isArray(arr) ? Array.from(new Set(arr)) : [],
  uniqBy: (arr, iter) => {{
    if (!Array.isArray(arr)) return [];
    const fn = __iteratee(iter);
    const seen = new Set();
    const out = [];
    for (const v of arr) {{
      const k = fn(v);
      if (!seen.has(k)) {{ seen.add(k); out.push(v); }}
    }}
    return out;
  }},
  sortBy: (col, ...iteratees) => {{
    const fns = iteratees.reduce((a, p) => a.concat(Array.isArray(p) ? p : [p]), []).map(__iteratee);
    return __toValues(col).slice().sort((a, b) => {{
      for (const fn of fns) {{
        const va = fn(a), vb = fn(b);
        if (va < vb) return -1;
        if (va > vb) return 1;
      }}
      return 0;
    }});
  }},
  orderBy: (col, iteratees, orders) => {{
    const fns = (Array.isArray(iteratees) ? iteratees : [iteratees]).map(__iteratee);
    const ords = Array.isArray(orders) ? orders : [orders || "asc"];
    return __toValues(col).slice().sort((a, b) => {{
      for (let i = 0; i < fns.length; i++) {{
        const va = fns[i](a), vb = fns[i](b);
        const dir = String(ords[i] || "asc").toLowerCase() === "desc" ? -1 : 1;
        if (va < vb) return -1 * dir;
        if (va > vb) return 1 * dir;
      }}
      return 0;
    }});
  }},
  groupBy: (col, iter) => {{
    const fn = __iteratee(iter);
    const out = {{}};
    for (const v of __toValues(col)) {{
      const k = String(fn(v));
      if (!out[k]) out[k] = [];
      out[k].push(v);
    }}
    return out;
  }},
  keyBy: (col, iter) => {{
    const fn = __iteratee(iter);
    const out = {{}};
    for (const v of __toValues(col)) out[String(fn(v))] = v;
    return out;
  }},
  countBy: (col, iter) => {{
    const fn = __iteratee(iter);
    const out = {{}};
    for (const v of __toValues(col)) {{
      const k = String(fn(v));
      out[k] = (out[k] || 0) + 1;
    }}
    return out;
  }},
  partition: (col, pred) => {{
    const fn = __iteratee(pred);
    const t = [], f = [];
    for (const [k, v] of __toEntries(col)) (fn(v, k, col) ? t : f).push(v);
    return [t, f];
  }},
  flatten: (arr) => Array.isArray(arr) ? arr.reduce((a, b) => a.concat(b), []) : [],
  flattenDeep: (arr) => Array.isArray(arr) ? arr.reduce((a, b) => a.concat(Array.isArray(b) ? _.flattenDeep(b) : b), []) : [],
  compact: (arr) => Array.isArray(arr) ? arr.filter(Boolean) : [],
  chunk: (arr, size) => {{
    const n = Math.max(1, Number(size) || 1);
    if (!Array.isArray(arr)) return [];
    const out = [];
    for (let i = 0; i < arr.length; i += n) out.push(arr.slice(i, i + n));
    return out;
  }},
  take: (arr, n) => Array.isArray(arr) ? arr.slice(0, n === undefined ? 1 : Math.max(0, Number(n))) : [],
  takeRight: (arr, n) => {{
    if (!Array.isArray(arr)) return [];
    const c = n === undefined ? 1 : Math.max(0, Number(n));
    return c === 0 ? [] : arr.slice(-c);
  }},
  drop: (arr, n) => Array.isArray(arr) ? arr.slice(n === undefined ? 1 : Math.max(0, Number(n))) : [],
  dropRight: (arr, n) => {{
    if (!Array.isArray(arr)) return [];
    const c = n === undefined ? 1 : Math.max(0, Number(n));
    return arr.slice(0, Math.max(0, arr.length - c));
  }},
  head: (arr) => Array.isArray(arr) && arr.length ? arr[0] : undefined,
  first: (arr) => Array.isArray(arr) && arr.length ? arr[0] : undefined,
  last: (arr) => Array.isArray(arr) && arr.length ? arr[arr.length - 1] : undefined,
  tail: (arr) => Array.isArray(arr) ? arr.slice(1) : [],
  initial: (arr) => Array.isArray(arr) ? arr.slice(0, -1) : [],
  zip: (...arrs) => {{
    const len = arrs.reduce((m, a) => Math.max(m, Array.isArray(a) ? a.length : 0), 0);
    const out = [];
    for (let i = 0; i < len; i++) out.push(arrs.map((a) => Array.isArray(a) ? a[i] : undefined));
    return out;
  }},
  intersection: (...arrs) => {{
    if (!arrs.length || !Array.isArray(arrs[0])) return [];
    return _.uniq(arrs[0]).filter((v) => arrs.slice(1).every((a) => Array.isArray(a) && a.includes(v)));
  }},
  difference: (arr, ...others) => {{
    if (!Array.isArray(arr)) return [];
    const drop = new Set(others.reduce((a, b) => a.concat(Array.isArray(b) ? b : []), []));
    return arr.filter((v) => !drop.has(v));
  }},
  union: (...arrs) => _.uniq(arrs.reduce((a, b) => a.concat(Array.isArray(b) ? b : []), [])),
  without: (arr, ...vals) => Array.isArray(arr) ? arr.filter((v) => !vals.includes(v)) : [],
  includes: (col, val) => {{
    if (typeof col === "string" || Array.isArray(col)) return col.includes(val);
    if (col && typeof col === "object") return Object.values(col).includes(val);
    return false;
  }},
  range: (start, end, step) => {{
    let s = Number(start), e = end === undefined ? s : Number(end);
    if (end === undefined) s = 0;
    const st = step === undefined ? (s < e ? 1 : -1) : Number(step);
    if (st === 0) return [];
    const out = [];
    for (let v = s; st > 0 ? v < e : v > e; v += st) {{
      out.push(v);
      if (out.length >= 10000) break;
    }}
    return out;
  }},
  sample: (col) => {{
    const vals = __toValues(col);
    return vals.length ? vals[Math.floor(Math.random() * vals.length)] : undefined;
  }},
  shuffle: (col) => {{
    const vals = __toValues(col).slice();
    for (let i = vals.length - 1; i > 0; i--) {{
      const j = Math.floor(Math.random() * (i + 1));
      const tmp = vals[i]; vals[i] = vals[j]; vals[j] = tmp;
    }}
    return vals;
  }},
  sum: (arr) => Array.isArray(arr) ? arr.reduce((a, b) => a + Number(b || 0), 0) : 0,
  sumBy: (col, iter) => {{
    const fn = __iteratee(iter);
    return __toValues(col).reduce((a, b) => a + Number(fn(b) || 0), 0);
  }},
  mean: (arr) => Array.isArray(arr) && arr.length ? _.sum(arr) / arr.length : 0,
  meanBy: (col, iter) => {{
    const vals = __toValues(col);
    return vals.length ? _.sumBy(vals, iter) / vals.length : 0;
  }},
  min: (arr) => Array.isArray(arr) && arr.length ? Math.min(...arr.map(Number)) : undefined,
  minBy: (col, iter) => {{
    const fn = __iteratee(iter);
    let best, bestK;
    for (const v of __toValues(col)) {{
      const k = fn(v);
      if (best === undefined || k < bestK) {{ best = v; bestK = k; }}
    }}
    return best;
  }},
  max: (arr) => Array.isArray(arr) && arr.length ? Math.max(...arr.map(Number)) : undefined,
  maxBy: (col, iter) => {{
    const fn = __iteratee(iter);
    let best, bestK;
    for (const v of __toValues(col)) {{
      const k = fn(v);
      if (best === undefined || k > bestK) {{ best = v; bestK = k; }}
    }}
    return best;
  }},
  round: (n, p) => {{ const f = Math.pow(10, p || 0); return Math.round(Number(n) * f) / f; }},
  truncate: (s, opts) => {{
    const str = String(s || "");
    const len = opts && typeof opts.length === "number" ? opts.length : 30;
    const om = opts && typeof opts.omission === "string" ? opts.omission : "...";
    return str.length <= len ? str : str.slice(0, Math.max(0, len - om.length)) + om;
  }},
  capitalize: (s) => {{ const str = String(s || ""); return str ? str[0].toUpperCase() + str.slice(1).toLowerCase() : ""; }},
  upperFirst: (s) => {{ const str = String(s || ""); return str ? str[0].toUpperCase() + str.slice(1) : ""; }},
  lowerFirst: (s) => {{ const str = String(s || ""); return str ? str[0].toLowerCase() + str.slice(1) : ""; }},
  camelCase: (s) => __words(s).map((w, i) => i === 0 ? w.toLowerCase() : w[0].toUpperCase() + w.slice(1).toLowerCase()).join(""),
  snakeCase: (s) => __words(s).map((w) => w.toLowerCase()).join("_"),
  kebabCase: (s) => __words(s).map((w) => w.toLowerCase()).join("-"),
  startCase: (s) => __words(s).map((w) => w[0].toUpperCase() + w.slice(1)).join(" "),
  trim: (s) => String(s || "").trim(),
  trimStart: (s) => String(s || "").trimStart(),
  trimEnd: (s) => String(s || "").trimEnd(),
  padStart: (s, n, ch) => String(s || "").padStart(Number(n) || 0, ch === undefined ? " " : String(ch)),
  padEnd: (s, n, ch) => String(s || "").padEnd(Number(n) || 0, ch === undefined ? " " : String(ch)),
  repeat: (s, n) => String(s || "").repeat(Math.max(0, Number(n) || 0)),
  escape: (s) => String(s || "").replace(/[&<>"']/g, (c) => ({{ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }}[c])),
  unescape: (s) => String(s || "").replace(/&(amp|lt|gt|quot);|&#39;/g, (m, k) => k ? ({{ amp: "&", lt: "<", gt: ">", quot: '"' }}[k]) : "'"),
  escapeRegExp: (s) => String(s === null || s === undefined ? "" : s).replace(/[\\^$.*+?()[\]{{}}|]/g, "\\$&"),
  slice: (arr, start, end) => (Array.isArray(arr) || typeof arr === "string") ? arr.slice(start, end) : __toValues(arr).slice(start, end),
  join: (arr, sep) => Array.isArray(arr) ? arr.join(sep === undefined ? "," : sep) : __toValues(arr).join(sep === undefined ? "," : sep),
  noop: () => undefined,
  identity: (v) => v,
  constant: (v) => () => v,
  chain: (val) => __makeChain(val),
}};

function __makeChain(val) {{
  const wrap = (next) => __makeChain(next);
  const chainObj = {{
    value: () => val,
    valueOf: () => val,
    toJSON: () => val,
    tap: (fn) => {{ if (typeof fn === "function") fn(val); return wrap(val); }},
    thru: (fn) => wrap(typeof fn === "function" ? fn(val) : val),
    reverse: () => wrap(Array.isArray(val) ? val.slice().reverse() : __toValues(val).slice().reverse()),
    concat: (...args) => wrap((Array.isArray(val) ? val : [val]).concat(...args)),
  }};
  const methods = [
    "filter", "reject", "map", "flatMap", "uniq", "uniqBy",
    "sortBy", "orderBy", "slice", "take", "takeRight", "drop", "dropRight",
    "compact", "flatten", "flattenDeep", "chunk",
    "values", "keys", "entries", "toPairs", "fromPairs",
    "pick", "omit", "pickBy", "omitBy", "mapValues", "mapKeys",
    "groupBy", "keyBy", "countBy", "partition",
    "reduce", "join", "size", "first", "last", "head", "tail", "initial",
    "find", "findLast", "findIndex", "some", "every", "includes",
    "forEach", "each", "forOwn",
    "sum", "sumBy", "mean", "meanBy", "min", "minBy", "max", "maxBy",
    "defaults", "defaultsDeep", "merge", "assign", "clone", "cloneDeep",
  ];
  for (let i = 0; i < methods.length; i++) {{
    const m = methods[i];
    chainObj[m] = function() {{
      const args = [val];
      for (let j = 0; j < arguments.length; j++) args.push(arguments[j]);
      return wrap(_[m].apply(_, args));
    }};
  }}
  return chainObj;
}}

function __coerceVar(val) {{
  if (typeof val !== "string") return val;
  const t = val.trim();
  if (t === "true") return true;
  if (t === "false") return false;
  if (t !== "" && !Number.isNaN(Number(t)) && /^-?\d+(?:\.\d+)?$/.test(t)) return Number(t);
  return val;
}}

function getvar(path, opts) {{
  const def = (opts && typeof opts === "object")
    ? ("defaults" in opts ? opts.defaults : ("default" in opts ? opts.default : undefined))
    : undefined;
  const key = String(path || "").trim();
  if (!key) return def;
  if (key === "stat_data") return __statData;
  if (key.startsWith("stat_data.") || key.startsWith("stat_data/")) {{
    const sub = key.slice("stat_data.".length);
    const v = __getPath(__statData, sub, undefined);
    return v !== undefined ? v : def;
  }}
  if (key in __localVars) return __coerceVar(__localVars[key]);
  if (key in __globalVars) return __coerceVar(__globalVars[key]);
  const fromStat = __getPath(__statData, key, undefined);
  if (fromStat !== undefined) return fromStat;
  return def;
}}

function getGlobalVar(path, opts) {{
  const def = (opts && typeof opts === "object")
    ? ("defaults" in opts ? opts.defaults : ("default" in opts ? opts.default : undefined))
    : undefined;
  const key = String(path || "").trim();
  if (key in __globalVars) return __coerceVar(__globalVars[key]);
  return def;
}}

function setvar(path, val) {{
  const key = String(path || "").trim();
  if (!key) return "";
  if (key.startsWith("stat_data.") || key.startsWith("stat_data/")) {{
    const sub = key.slice("stat_data.".length);
    __setPath(__statData, sub, val);
  }} else {{
    __localVars[key] = typeof val === "string" ? val : JSON.stringify(val);
    variables[key] = val;
  }}
  return "";
}}
const setLocalVar = setvar;

function setGlobalVar(path, val) {{
  const key = String(path || "").trim();
  if (!key) return "";
  __globalVars[key] = typeof val === "string" ? val : JSON.stringify(val);
  return "";
}}

function get_message_variable(path, defaults) {{
  const def = (defaults && typeof defaults === "object" && !Array.isArray(defaults))
    ? ("defaults" in defaults ? defaults.defaults : ("default" in defaults ? defaults.default : defaults))
    : defaults;
  const key = String(path || "").trim();
  if (!key || key === "stat_data") return __statData;
  const sub = key.startsWith("stat_data.") || key.startsWith("stat_data/")
    ? key.slice("stat_data.".length)
    : key;
  const v = __getPath(__statData, sub, undefined);
  return v !== undefined ? v : def;
}}
const getMessageVar = get_message_variable;

function __unwrapMvuValue(v) {{
  if (v === null || v === undefined) return v;
  if (Array.isArray(v)) {{
    if (v.length === 2 && typeof v[1] === "string") {{
      const inner = v[0];
      if (inner && typeof inner === "object" && !Array.isArray(inner)) {{
        return __unwrapMvuValue(inner);
      }}
      return inner;
    }}
    return v.map(__unwrapMvuValue);
  }}
  if (typeof v === "object") {{
    const out = {{}};
    for (const [k, val] of Object.entries(v)) {{
      if (k === "$meta" || k === "$schema" || k === "__meta" || k.startsWith("$__")) continue;
      out[k] = __unwrapMvuValue(val);
    }}
    return out;
  }}
  return v;
}}

function format_message_variable(path, defaults) {{
  const raw = get_message_variable(path, defaults);
  if (raw === undefined || raw === null) return "";
  const unwrapped = __unwrapMvuValue(raw);
  if (unwrapped === undefined || unwrapped === null) return "";
  if (typeof unwrapped === "string" || typeof unwrapped === "number" || typeof unwrapped === "boolean") {{
    return String(unwrapped);
  }}
  if (typeof unwrapped === "object" && !Array.isArray(unwrapped) && Object.keys(unwrapped).length === 0) {{
    return "";
  }}
  return YAML.stringify(unwrapped).trim();
}}

function getVariables(opts) {{
  const scope = typeof opts === "string"
    ? opts.trim().toLowerCase()
    : (opts && typeof opts === "object" && typeof opts.type === "string"
        ? opts.type.trim().toLowerCase()
        : "chat");
  if (scope === "global") {{
    const out = {{}};
    for (const [k, v] of Object.entries(__globalVars)) out[k] = __coerceVar(v);
    return out;
  }}
  if (scope === "message") {{
    return {{ stat_data: __statData }};
  }}
  const out = {{}};
  if (scope === "all") {{
    for (const [k, v] of Object.entries(__globalVars)) out[k] = __coerceVar(v);
  }}
  for (const [k, v] of Object.entries(__localVars)) out[k] = __coerceVar(v);
  out.stat_data = __statData;
  return out;
}}

function define(key, val) {{
  const k = String(key || "").trim();
  if (!k) return "";
  setvar(k, val);
  return "";
}}

const local = new Proxy(__localVars, {{
  get(target, prop) {{
    if (typeof prop !== "string") return target[prop];
    if (prop in target) return __coerceVar(target[prop]);
    return undefined;
  }},
  set(_target, prop, value) {{
    if (typeof prop === "string") setvar(prop, value);
    return true;
  }},
  deleteProperty(target, prop) {{
    if (typeof prop === "string") {{
      delete target[prop];
      if (prop !== "stat_data") delete variables[prop];
    }}
    return true;
  }},
}});

const global = new Proxy(__globalVars, {{
  get(target, prop) {{
    if (typeof prop !== "string") return target[prop];
    if (prop in target) return __coerceVar(target[prop]);
    return undefined;
  }},
  set(_target, prop, value) {{
    if (typeof prop === "string") setGlobalVar(prop, value);
    return true;
  }},
  deleteProperty(target, prop) {{
    if (typeof prop === "string") delete target[prop];
    return true;
  }},
}});

function incvar(path, delta) {{
  const step = delta === undefined ? 1 : Number(delta);
  const cur = Number(getvar(path, {{ defaults: 0 }})) || 0;
  const next = cur + (Number.isNaN(step) ? 1 : step);
  setvar(path, next);
  return next;
}}

function decvar(path, delta) {{
  const step = delta === undefined ? 1 : Number(delta);
  return incvar(path, -(Number.isNaN(step) ? 1 : step));
}}

function getLastMessageId() {{
  return lastMessageId;
}}

function substituteParams(raw) {{
  let s = String(raw === null || raw === undefined ? "" : raw);
  if (s.includes("{{{{")) {{
    s = s.replace(/\{{\{{([\s\S]*?)\}}\}}/g, (whole, inner) => {{
      const tok = String(inner || "").trim();
      const low = tok.toLowerCase();
      if (tok.startsWith("//")) return "";
      if (low === "char") return String(char || "");
      if (low === "user") return String(user || "");
      if (low === "lastusermessage") return String(lastUserMessage || "");
      if (low === "lastcharmessage") return String(lastCharMessage || "");
      if (low === "lastmessage") return String(lastMessage || "");
      if (low === "lastmessageid") return String(lastMessageId);
      if (low === "newline") return "\n";
      if (low.startsWith("getvar::")) {{
        const rest = tok.slice("getvar::".length);
        const parts = rest.split("::");
        const v = getvar(parts[0].trim(), {{ defaults: parts.length > 1 ? parts.slice(1).join("::") : "" }});
        return v === undefined || v === null ? "" : String(v);
      }}
      if (low.startsWith("getglobalvar::")) {{
        const rest = tok.slice("getglobalvar::".length);
        const parts = rest.split("::");
        const v = getGlobalVar(parts[0].trim(), {{ defaults: parts.length > 1 ? parts.slice(1).join("::") : "" }});
        return v === undefined || v === null ? "" : String(v);
      }}
      return whole;
    }});
  }}
  if (s.includes("<")) {{
    s = s.replace(/<user>/gi, String(user || "")).replace(/<char>/gi, String(char || ""));
  }}
  return s;
}}

function getChatMessages(range) {{
  const len = chat.length;
  if (len === 0) return [];
  const makeMsg = (idx) => {{
    const c = chat[idx];
    return {{
      message_id: idx,
      message: String((c && c.message) || __history[idx] || ""),
      mes: String((c && c.mes) || __history[idx] || ""),
      is_user: Boolean(c && c.is_user),
      name: String((c && c.name) || ""),
    }};
  }};
  if (range === undefined || range === null || range === "") {{
    return chat.map((_, idx) => makeMsg(idx));
  }}
  let start = 0;
  let end = len - 1;
  if (typeof range === "number") {{
    const idx = range < 0 ? len + range : range;
    if (idx < 0 || idx >= len) return [];
    return [makeMsg(idx)];
  }}
  const spec = substituteParams(String(range)).trim();
  const rangeMatch = spec.match(/^(-?\d+)\s*-\s*(-?\d+)$/);
  if (rangeMatch) {{
    let a = Number(rangeMatch[1]);
    let b = Number(rangeMatch[2]);
    if (a < 0) a = len + a;
    if (b < 0) b = len + b;
    start = Math.max(0, Math.min(a, b));
    end = Math.min(len - 1, Math.max(a, b));
  }} else if (/^-?\d+$/.test(spec)) {{
    const n = Number(spec);
    const idx = n < 0 ? len + n : n;
    if (idx < 0 || idx >= len) return [];
    return [makeMsg(idx)];
  }}
  const out = [];
  for (let i = start; i <= end; i++) {{
    out.push(makeMsg(i));
  }}
  return out;
}}

function getmessage(index) {{
  const len = __history.length;
  if (len === 0) return "";
  const n = Number(index);
  if (Number.isNaN(n)) return __history[len - 1] || "";
  const idx = n < 0 ? len + n : n;
  if (idx < 0 || idx >= len) return "";
  return String(__history[idx] || "");
}}
const getChatMessage = getmessage;

function matchKeys(textOrKeys, maybeKeys) {{
  const haystack = maybeKeys === undefined
    ? __history.join("\n")
    : String(textOrKeys || "");
  const rawKeys = maybeKeys === undefined ? textOrKeys : maybeKeys;
  const list = Array.isArray(rawKeys)
    ? rawKeys
    : String(rawKeys || "").split(/[,，\n]/).map((s) => s.trim()).filter(Boolean);
  if (!list.length) return false;
  const lowerHay = haystack.toLowerCase();
  for (let i = 0; i < list.length; i++) {{
    const k = String(list[i] || "").trim();
    if (!k) continue;
    if (k.startsWith("/") && k.lastIndexOf("/") > 0) {{
      const lastSlash = k.lastIndexOf("/");
      try {{
        const re = new RegExp(k.slice(1, lastSlash), k.slice(lastSlash + 1));
        if (re.test(haystack)) return true;
        continue;
      }} catch (_e) {{}}
    }}
    if (lowerHay.includes(k.toLowerCase())) return true;
  }}
  return false;
}}

let __wiDepth = 0;
function __evalNestedCompiled(found) {{
  if (!found.compiled || __wiDepth >= 4) {{
    return String(found.content || "");
  }}
  __wiDepth++;
  try {{
    const __nestedFn = new Function(
      "__print", "print", "echo", "getvar", "setvar", "setLocalVar", "getGlobalVar", "setGlobalVar",
      "get_message_variable", "getMessageVar", "getVariables", "format_message_variable",
      "define", "local", "global", "is_first_turn", "__isFirstTurnFn",
      "runType", "getChatLength",
      "incvar", "decvar", "getwi", "activewi", "getWorldInfoData",
      "getpreset", "getPresetPrompt", "getmessage", "getChatMessage",
      "getChatMessages", "getLastMessageId", "substituteParams", "matchKeys",
      "variables", "stat_data", "chat", "char", "user", "charName", "userName", "name1", "name2",
      "lastUserMessage", "lastCharMessage", "lastMessage", "lastMessageId",
      "YAML", "SillyTavern", "TavernHelper", "Mvu", "_",
      found.compiled
    );
    let __nestedOut = "";
    const __np = function() {{
      for (let i = 0; i < arguments.length; i++) {{
        const v = arguments[i];
        if (v !== null && v !== undefined) __nestedOut += String(v);
      }}
    }};
    __nestedFn(
      __np, __np, __np, getvar, setvar, setLocalVar, getGlobalVar, setGlobalVar,
      get_message_variable, getMessageVar, getVariables, format_message_variable,
      define, local, global, is_first_turn, __isFirstTurnFn,
      runType, getChatLength,
      incvar, decvar, getwi, activewi, getWorldInfoData,
      getpreset, getPresetPrompt, getmessage, getChatMessage,
      getChatMessages, getLastMessageId, substituteParams, matchKeys,
      variables, stat_data, chat, char, user, charName, userName, name1, name2,
      lastUserMessage, lastCharMessage, lastMessage, lastMessageId,
      YAML, SillyTavern, TavernHelper, Mvu, _
    );
    return __nestedOut;
  }} catch (_e) {{
    return String(found.content || "");
  }} finally {{
    __wiDepth--;
  }}
}}

function __filterLoreByBook(rawBook) {{
  if (!rawBook || rawBook === "null" || rawBook === "undefined") {{
    return __lorebook;
  }}
  const lowerBook = rawBook.toLowerCase();
  let scoped = __lorebook.filter((e) => String(e.book || "").trim() === rawBook);
  if (scoped.length === 0) {{
    scoped = __lorebook.filter(
      (e) => String(e.book || "").trim().toLowerCase() === lowerBook
    );
  }}
  if (scoped.length === 0) {{
    scoped = __lorebook.filter(
      (e) => String(e.book || "").toLowerCase().includes(lowerBook)
    );
  }}
  return scoped;
}}

function __findLoreEntry(pool, target) {{
  let found = pool.find((e) => e.name === target);
  if (!found) {{
    const lower = target.toLowerCase();
    found = pool.find((e) => String(e.name || "").trim().toLowerCase() === lower);
  }}
  if (!found) {{
    found = pool.find((e) => String(e.id || "") === target || String(e.uid) === target);
  }}
  if (!found) {{
    const lower = target.toLowerCase();
    found = pool.find((e) => String(e.name || "").toLowerCase().includes(lower));
  }}
  return found || null;
}}

function __resolveLoreEntry(rawBook, target) {{
  if (!target) return null;
  let found = null;
  if (rawBook && rawBook !== "null" && rawBook !== "undefined") {{
    const scoped = __filterLoreByBook(rawBook);
    if (scoped.length > 0) {{
      found = __findLoreEntry(scoped, target);
    }}
  }}
  if (!found) {{
    found = __findLoreEntry(__lorebook, target);
  }}
  return found;
}}

function getwi(bookName, entryName) {{
  let rawBook = "";
  let target = "";
  if (arguments.length === 1 || entryName === undefined) {{
    target = String(bookName || "").trim();
  }} else {{
    rawBook = bookName === null || bookName === undefined ? "" : String(bookName).trim();
    target = String(entryName || "").trim();
  }}
  const found = __resolveLoreEntry(rawBook, target);
  if (!found) return "";
  return __evalNestedCompiled(found);
}}

function activewi(bookName, entryName, active) {{
  let rawBook = "";
  let target = "";
  let isActive = true;
  if (arguments.length === 1) {{
    target = String(bookName || "").trim();
    isActive = true;
  }} else if (arguments.length === 2 && typeof entryName === "boolean") {{
    target = String(bookName || "").trim();
    isActive = entryName;
  }} else {{
    rawBook = bookName === null || bookName === undefined ? "" : String(bookName).trim();
    target = String(entryName || "").trim();
    isActive = active === undefined ? true : Boolean(active);
  }}
  if (!target) return false;
  const found = __resolveLoreEntry(rawBook, target);
  if (found) {{
    found.enabled = isActive;
    found.disable = !isActive;
  }}
  __activeWiOverrides.push({{
    book: (found && found.book) ? String(found.book) : (rawBook && rawBook !== "null" && rawBook !== "undefined" ? rawBook : null),
    id: (found && found.id) ? String(found.id) : null,
    name: found ? String(found.name) : target,
    active: isActive,
  }});
  return Boolean(found);
}}

function getWorldInfoData(bookName) {{
  const rawBook = bookName === null || bookName === undefined ? "" : String(bookName).trim();
  const pool = __filterLoreByBook(rawBook);
  return pool.map((e) => ({{
    uid: e.uid,
    id: e.id,
    comment: e.comment,
    name: e.name,
    content: e.content,
    key: Array.isArray(e.key) ? e.key.slice() : [],
    enabled: Boolean(e.enabled),
    constant: Boolean(e.constant),
    order: e.order,
    book: e.book,
  }}));
}}

const SillyTavern = {{
  getContext: () => ({{
    chat,
    name1,
    name2,
    variables,
    chatMetadata: {{ variables }},
    substituteParams,
  }}),
}};

const TavernHelper = {{
  getVariables,
  getAllVariables: () => getVariables({{ type: "all" }}),
  getChatMessages,
  getLastMessageId,
  substitudeMacros: substituteParams,
  substituteParams,
  getWorldbook: getWorldInfoData,
  getLorebookEntries: getWorldInfoData,
  getWorldInfoData,
}};

const Mvu = {{
  getMvuData: (_opts) => ({{ stat_data: __statData, initialized_lorebooks: {{}} }}),
  getVariables: () => ({{ stat_data: __statData }}),
  getRecordFromMvuData: (data, path) => __getPath((data && data.stat_data) || __statData, path),
}};

globalThis.SillyTavern = SillyTavern;
globalThis.TavernHelper = TavernHelper;
globalThis.Mvu = Mvu;

function getpreset(nameOrId) {{
  const target = String(nameOrId || "").trim();
  if (!target) return "";
  let found = __presets.find((p) => p.name === target || p.identifier === target || p.id === target);
  if (!found) {{
    const lower = target.toLowerCase();
    found = __presets.find(
      (p) =>
        String(p.name || "").trim().toLowerCase() === lower ||
        String(p.identifier || "").trim().toLowerCase() === lower
    );
  }}
  if (!found) return "";
  return __evalNestedCompiled(found);
}}
const getPresetPrompt = getpreset;

globalThis.__elainaEjsRun = function(__compiledBody, __incomingLocalVars, __incomingGlobalVars) {{
  __activeWiOverrides.length = 0;
  for (const k of Object.keys(__localVars)) delete __localVars[k];
  for (const k of Object.keys(variables)) {{
    if (k !== "stat_data") delete variables[k];
  }}
  if (__incomingLocalVars && typeof __incomingLocalVars === "object") {{
    for (const [k, v] of Object.entries(__incomingLocalVars)) {{
      __localVars[k] = v;
      variables[k] = v;
    }}
  }}
  if (__incomingGlobalVars && typeof __incomingGlobalVars === "object") {{
    for (const k of Object.keys(__globalVars)) delete __globalVars[k];
    for (const [k, v] of Object.entries(__incomingGlobalVars)) {{
      __globalVars[k] = v;
    }}
  }}
  variables.stat_data = __statData;

  let __out = "";
  function __print() {{
    for (let i = 0; i < arguments.length; i++) {{
      const v = arguments[i];
      if (v !== null && v !== undefined) __out += String(v);
    }}
  }}
  let __err = null;
  try {{
    const __fn = new Function(
      "__print", "print", "echo", "getvar", "setvar", "setLocalVar", "getGlobalVar", "setGlobalVar",
      "get_message_variable", "getMessageVar", "getVariables", "format_message_variable",
      "define", "local", "global", "is_first_turn", "__isFirstTurnFn",
      "runType", "getChatLength",
      "incvar", "decvar", "getwi", "activewi", "getWorldInfoData",
      "getpreset", "getPresetPrompt", "getmessage", "getChatMessage",
      "getChatMessages", "getLastMessageId", "substituteParams", "matchKeys",
      "variables", "stat_data", "chat", "char", "user", "charName", "userName", "name1", "name2",
      "lastUserMessage", "lastCharMessage", "lastMessage", "lastMessageId",
      "YAML", "SillyTavern", "TavernHelper", "Mvu", "_",
      __compiledBody
    );
    __fn(
      __print, __print, __print, getvar, setvar, setLocalVar, getGlobalVar, setGlobalVar,
      get_message_variable, getMessageVar, getVariables, format_message_variable,
      define, local, global, is_first_turn, __isFirstTurnFn,
      runType, getChatLength,
      incvar, decvar, getwi, activewi, getWorldInfoData,
      getpreset, getPresetPrompt, getmessage, getChatMessage,
      getChatMessages, getLastMessageId, substituteParams, matchKeys,
      variables, stat_data, chat, char, user, charName, userName, name1, name2,
      lastUserMessage, lastCharMessage, lastMessage, lastMessageId,
      YAML, SillyTavern, TavernHelper, Mvu, _
    );
  }} catch (e) {{
    __err = (e && e.message) ? String(e.message) : String(e);
  }}
  return JSON.stringify({{
    out: __out,
    err: __err,
    localVars: __localVars,
    globalVars: __globalVars,
    worldInfoOverrides: __activeWiOverrides,
  }});
}};
}})();"#
    )
}

/// Compile an EJS template string into a JS function body that calls `__print(...)`.
fn compile_ejs_to_js_body(template: &str) -> String {
    #[derive(Debug)]
    enum Token {
        Text(String),
        Code {
            kind: TagKind,
            body: String,
            slurp_before: bool,
            slurp_after: bool,
        },
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum TagKind {
        Exec,
        Output,
        Comment,
    }

    let bytes = template.as_bytes();
    let len = bytes.len();
    let mut tokens: Vec<Token> = Vec::new();
    let mut i = 0usize;
    let mut text_start = 0usize;

    while i < len {
        if bytes[i] == b'<' && i + 1 < len && bytes[i + 1] == b'%' {
            // Escaped literal `<%%`
            if i + 2 < len && bytes[i + 2] == b'%' {
                if i > text_start {
                    tokens.push(Token::Text(template[text_start..i].to_string()));
                }
                tokens.push(Token::Text("<%".to_string()));
                i += 3;
                text_start = i;
                continue;
            }

            if i > text_start {
                tokens.push(Token::Text(template[text_start..i].to_string()));
            }

            let mut cursor = i + 2;
            let mut slurp_before = false;
            let kind = if cursor < len {
                match bytes[cursor] {
                    b'#' => {
                        cursor += 1;
                        TagKind::Comment
                    }
                    b'=' | b'-' => {
                        cursor += 1;
                        TagKind::Output
                    }
                    b'_' => {
                        cursor += 1;
                        slurp_before = true;
                        TagKind::Exec
                    }
                    _ => TagKind::Exec,
                }
            } else {
                TagKind::Exec
            };

            // Find matching closing `%>`: comment tags (`<%# ... %>`) scan raw text directly,
            // while JS code/output tags skip string literals and JS comments (`//`, `/* */`).
            let close_match = if kind == TagKind::Comment {
                find_ejs_comment_close(template, cursor)
            } else {
                find_ejs_close(template, cursor)
            };
            if let Some((close_idx, slurp_after, next_idx)) = close_match {
                let raw_code = &template[cursor..close_idx];
                tokens.push(Token::Code {
                    kind,
                    body: raw_code.to_string(),
                    slurp_before,
                    slurp_after,
                });
                i = next_idx;
                text_start = i;
                continue;
            } else {
                // Unclosed `<%` -> treat remainder as literal text
                tokens.push(Token::Text(template[i..].to_string()));
                text_start = len;
                break;
            }
        }
        i += 1;
    }

    if text_start < len {
        tokens.push(Token::Text(template[text_start..].to_string()));
    }

    // Apply whitespace slurping (`<%_` trims trailing horizontal whitespace before tag;
    // `_%>` / `-%>` trims leading horizontal whitespace + single newline after tag).
    for idx in 0..tokens.len() {
        let (slurp_before, slurp_after) = match &tokens[idx] {
            Token::Code {
                slurp_before,
                slurp_after,
                ..
            } => (*slurp_before, *slurp_after),
            Token::Text(_) => continue,
        };
        if slurp_before && idx > 0 {
            if let Token::Text(ref mut prev) = tokens[idx - 1] {
                let trimmed_len = prev.trim_end_matches([' ', '\t']).len();
                prev.truncate(trimmed_len);
            }
        }
        if slurp_after && idx + 1 < tokens.len() {
            if let Token::Text(ref mut next) = tokens[idx + 1] {
                let stripped = next.trim_start_matches([' ', '\t']);
                let stripped = stripped
                    .strip_prefix("\r\n")
                    .or_else(|| stripped.strip_prefix('\n'))
                    .unwrap_or(stripped);
                *next = stripped.to_string();
            }
        }
    }

    let mut js = String::with_capacity(template.len() + 128);
    for token in tokens {
        match token {
            Token::Text(t) => {
                if !t.is_empty() {
                    let lit = serde_json::to_string(&t).unwrap_or_else(|_| "\"\"".to_string());
                    js.push_str("__print(");
                    js.push_str(&lit);
                    js.push_str(");\n");
                }
            }
            Token::Code { kind, body, .. } => match kind {
                TagKind::Comment => {}
                TagKind::Output => {
                    let expr = rewrite_sync_awaits(body.trim());
                    if !expr.is_empty() {
                        js.push_str("__print(");
                        js.push_str(&expr);
                        js.push_str(");\n");
                    }
                }
                TagKind::Exec => {
                    let stmt = rewrite_sync_awaits(&body);
                    js.push_str(&stmt);
                    js.push('\n');
                }
            },
        }
    }
    js
}

/// Find the closing `%>`, `-%>`, or `_%>` for a `<%# ... %>` EJS comment tag.
fn find_ejs_comment_close(src: &str, start: usize) -> Option<(usize, bool, usize)> {
    let rel = src[start..].find("%>")?;
    let idx = start + rel;
    let bytes = src.as_bytes();
    if idx > start && (bytes[idx - 1] == b'-' || bytes[idx - 1] == b'_') {
        Some((idx - 1, true, idx + 2))
    } else {
        Some((idx, false, idx + 2))
    }
}

/// Find the closing `%>`, `-%>`, or `_%>` starting at `start`, ignoring `%>` inside JS strings
/// and skipping `// ...` line comments and `/* ... */` block comments so apostrophes/quotes
/// inside comments (e.g. `// don't`) never swallow `%>`.
fn find_ejs_close(src: &str, start: usize) -> Option<(usize, bool, usize)> {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut i = start;
    let mut quote: Option<u8> = None;

    while i < len {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' {
                i += 2;
                continue;
            }
            if b == q {
                quote = None;
            }
            i += 1;
            continue;
        }

        // Skip JS line comments (`// ...`) up to newline or closing `%>`.
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            i += 2;
            while i < len && bytes[i] != b'\n' {
                if bytes[i] == b'%' && i + 1 < len && bytes[i + 1] == b'>' {
                    break;
                }
                i += 1;
            }
            continue;
        }

        // Skip JS block comments (`/* ... */`) so quotes/apostrophes inside them never open strings.
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < len && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(len);
            continue;
        }

        if b == b'\'' || b == b'"' || b == b'`' {
            quote = Some(b);
            i += 1;
            continue;
        }

        if b == b'%' && i + 1 < len && bytes[i + 1] == b'>' {
            if i > start && (bytes[i - 1] == b'-' || bytes[i - 1] == b'_') {
                return Some((i - 1, true, i + 2));
            }
            return Some((i, false, i + 2));
        }

        i += 1;
    }
    None
}

/// Rewrite SillyTavern async `await getwi(...)` / `await getvar(...)` / `await getpreset(...)`
/// etc. into synchronous calls supported inside our bounded single-shot Boa evaluation, and
/// support both boolean `is_first_turn` and callable `is_first_turn()`.
fn rewrite_sync_awaits(code: &str) -> String {
    let mut out = if code.contains("await") {
        static AWAIT_RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
            regex::Regex::new(
                r"\bawait\s+(getwi|activewi|getWorldInfoData|getvar|setvar|setLocalVar|getGlobalVar|setGlobalVar|get_message_variable|getMessageVar|getVariables|format_message_variable|define|incvar|decvar|getpreset|getPresetPrompt|getmessage|getChatMessage|getChatMessages|getLastMessageId|getChatLength|substituteParams|matchKeys|TavernHelper\.(?:getVariables|getAllVariables|getChatMessages|getLastMessageId|getWorldbook|getLorebookEntries|getWorldInfoData)|Mvu\.(?:getMvuData|getVariables))\b",
            )
            .expect("valid await rewrite regex")
        });
        AWAIT_RE.replace_all(code, "$1").into_owned()
    } else {
        code.to_string()
    };
    if out.contains("is_first_turn") {
        static FIRST_TURN_CALL_RE: std::sync::LazyLock<regex::Regex> =
            std::sync::LazyLock::new(|| {
                regex::Regex::new(r"\bis_first_turn\s*\(\s*\)")
                    .expect("valid is_first_turn call regex")
            });
        out = FIRST_TURN_CALL_RE
            .replace_all(&out, "__isFirstTurnFn()")
            .into_owned();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::stage::{LorebookPosition, PromptRole};

    fn sample_entry(name: &str, content: &str, enabled: bool) -> LorebookEntry {
        LorebookEntry {
            id: format!("id_{name}"),
            name: name.into(),
            keys: vec![],
            secondary_keys: vec![],
            content: content.into(),
            priority: 10,
            order: 0,
            position: LorebookPosition::BeforeChar,
            depth: 4,
            role: PromptRole::System,
            enabled,
            constant: false,
            selective: false,
            use_regex: false,
            recursive: false,
            prevent_recursion: false,
            case_sensitive: false,
            match_whole_words: false,
            scan_depth: None,
            selective_logic: crate::domain::stage::LorebookSelectiveLogic::AndAny,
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

    #[test]
    fn evaluates_conditionals_loops_getvar_and_disabled_getwi_in_sandbox() {
        let stat = json!({
            "世界": { "天气": "微雨" },
            "艾莉": { "好感度": 75, "物品": ["星辰徽章", "红茶罐"] }
        });
        let entries = vec![
            sample_entry("阶段_信任", "艾莉对<%= user %>露出了信任的微笑。", false),
            sample_entry("阶段_陌生", "艾莉保持着礼貌的距离。", false),
        ];
        let mut local = BTreeMap::new();
        let global = BTreeMap::new();
        let mut ctx = EjsEvalContext {
            char_name: "艾莉",
            user_name: "旅人",
            last_user_message: "早安",
            last_char_message: "你好",
            stat_data: Some(&stat),
            local_vars: &mut local,
            global_vars: &global,
            lorebook_entries: &entries,
            preset_prompts: &[],
            history_messages: &[],
        };

        let tpl = r#"<%# 注释不应输出 %>天气：<%= getvar('stat_data.世界.天气') %>
<%_ const aff = getvar('stat_data.艾莉.好感度', { defaults: 0 }); _%>
<%_ if (aff >= 60) { _%>
<%- await getwi(null, '阶段_信任') %>
<%_ } else { _%>
<%- await getwi(null, '阶段_陌生') %>
<%_ } _%>
物品：<% for (const item of getvar('stat_data.艾莉.物品')) { %><% print('[' + item + ']') %><% } %>"#;

        let res = evaluate_ejs_template(tpl, &mut ctx);
        assert!(res.evaluated);
        assert!(res.warnings.is_empty(), "unexpected warnings: {:?}", res.warnings);
        assert!(res.output.contains("天气：微雨"));
        assert!(res.output.contains("艾莉对旅人露出了信任的微笑。"));
        assert!(!res.output.contains("保持着礼貌的距离"));
        assert!(res.output.contains("物品：[星辰徽章][红茶罐]"));
        assert!(!res.output.contains("注释不应输出"));
    }

    #[test]
    fn aborts_infinite_loop_safely_within_sandbox_limit() {
        let mut local = BTreeMap::new();
        let global = BTreeMap::new();
        let mut ctx = EjsEvalContext {
            char_name: "艾莉",
            user_name: "旅人",
            last_user_message: "",
            last_char_message: "",
            stat_data: None,
            local_vars: &mut local,
            global_vars: &global,
            lorebook_entries: &[],
            preset_prompts: &[],
            history_messages: &[],
        };
        let tpl = "<% while (true) {} %>safe";
        let res = evaluate_ejs_template(tpl, &mut ctx);
        assert!(!res.warnings.is_empty());
        assert_eq!(res.output, tpl);
    }

    #[test]
    fn supports_await_getpreset_getmessage_incvar_decvar_and_match_keys() {
        let prompts = vec![PromptBlock {
            id: "pb_style".into(),
            name: "文风片段".into(),
            identifier: "style_snippet".into(),
            role: PromptRole::System,
            content: "保持冷峻克制（主角：<%= char %>）".into(),
            enabled: false,
            marker: false,
            injection_position: crate::domain::stage::InjectionPosition::Relative,
            injection_depth: 4,
            injection_order: 100,
            forbid_overrides: false,
        }];
        let history = vec![
            "旅人推开了酒馆的木门。".to_string(),
            "艾莉抬眼望向雨夜。".to_string(),
        ];
        let mut local = BTreeMap::new();
        local.insert("score".into(), "10".into());
        let global = BTreeMap::new();
        let mut ctx = EjsEvalContext {
            char_name: "艾莉",
            user_name: "旅人",
            last_user_message: "旅人推开了酒馆的木门。",
            last_char_message: "艾莉抬眼望向雨夜。",
            stat_data: None,
            local_vars: &mut local,
            global_vars: &global,
            lorebook_entries: &[],
            preset_prompts: &prompts,
            history_messages: &history,
        };
        let tpl = r#"<%_
await incvar('score', 5);
await decvar('score', 2);
await setGlobalVar('mood', 'rainy');
_%>片段：<%- await getpreset('文风片段') %>|末句：<%= await getmessage(-1) %>|分：<%= getvar('score') %>|匹配：<%= await matchKeys('雨夜,晴空') %>|全局：<%= getGlobalVar('mood') %>"#;
        let res = evaluate_ejs_template(tpl, &mut ctx);
        assert!(res.evaluated);
        assert!(res.warnings.is_empty(), "warnings: {:?}", res.warnings);
        assert_eq!(
            res.output,
            "片段：保持冷峻克制（主角：艾莉）|末句：艾莉抬眼望向雨夜。|分：13|匹配：true|全局：rainy"
        );
        assert_eq!(local.get("score").map(String::as_str), Some("13"));
    }

    #[test]
    fn ejs_eval_session_reuses_vm_across_multiple_blocks() {
        let mut local = BTreeMap::new();
        local.insert("step".into(), "1".into());
        let global = BTreeMap::new();
        let history = vec!["hello".to_string()];
        let mut session = EjsEvalSession::new(
            "Elaina",
            "Traveler",
            "hi",
            "hello",
            None,
            &global,
            &[],
            &[],
            &history,
        );
        let r1 = session.evaluate("<% setvar('step', '2'); %><%= char %>:<%= getvar('step') %>", &mut local);
        assert!(r1.evaluated);
        assert!(r1.warnings.is_empty(), "warnings: {:?}", r1.warnings);
        assert_eq!(r1.output, "Elaina:2");
        assert_eq!(local.get("step").map(String::as_str), Some("2"));

        local.insert("from_cbs".into(), "ok".into());
        let r2 = session.evaluate("<%= user %>:<%= getvar('step') %>:<%= getvar('from_cbs') %>", &mut local);
        assert!(r2.evaluated);
        assert!(r2.warnings.is_empty(), "warnings: {:?}", r2.warnings);
        assert_eq!(r2.output, "Traveler:2:ok");
    }

    #[test]
    fn getwi_filters_by_worldbook_name_before_fallback() {
        let entries = vec![
            sample_entry("初始化", "来自星港卷的内容", false),
            sample_entry("初始化", "来自荒原卷的内容", false),
        ];
        let book_names = vec!["星港卷".to_string(), "荒原卷".to_string()];
        let mut local = BTreeMap::new();
        let global = BTreeMap::new();
        let mut session = EjsEvalSession::new(
            "艾莉",
            "旅人",
            "",
            "",
            None,
            &global,
            &entries,
            &[],
            &[],
        )
        .with_lorebook_book_names(&book_names);

        let res = session.evaluate(
            "<%- await getwi('荒原卷', '初始化') %>|<%- await getwi('星港卷', '初始化') %>|<%- await getwi(null, '初始化') %>",
            &mut local,
        );
        assert!(res.evaluated);
        assert!(res.warnings.is_empty(), "warnings: {:?}", res.warnings);
        assert_eq!(res.output, "来自荒原卷的内容|来自星港卷的内容|来自星港卷的内容");
    }

    #[test]
    fn lodash_collection_and_object_helpers_work_in_ejs() {
        let stat = json!({
            "npcs": [
                { "name": "薇薇安", "present": true, "affection": 82, "role": "mage" },
                { "name": "克莱尔", "present": false, "affection": 40, "role": "knight" },
                { "name": "艾莉", "present": true, "affection": 95, "role": "mage" }
            ]
        });
        let mut local = BTreeMap::new();
        let global = BTreeMap::new();
        let mut ctx = EjsEvalContext {
            char_name: "艾莉",
            user_name: "旅人",
            last_user_message: "",
            last_char_message: "",
            stat_data: Some(&stat),
            local_vars: &mut local,
            global_vars: &global,
            lorebook_entries: &[],
            preset_prompts: &[],
            history_messages: &[],
        };
        let tpl = r#"<%_
const present = _.filter(stat_data.npcs, { present: true });
const sorted = _.orderBy(present, ['affection'], ['desc']);
const names = _.map(sorted, 'name').join(',');
const top = _.pick(sorted[0], ['name', 'role']);
const sum = _.sumBy(present, 'affection');
const grouped = _.groupBy(stat_data.npcs, 'role');
_%>在场:<%= names %>|首:<%= top.name %>(<%= top.role %>)|总:<%= sum %>|法师数:<%= _.size(grouped.mage) %>|eq:<%= _.isEqual([1,2],[1,2]) %>"#;
        let res = evaluate_ejs_template(tpl, &mut ctx);
        assert!(res.evaluated);
        assert!(res.warnings.is_empty(), "warnings: {:?}", res.warnings);
        assert_eq!(res.output, "在场:艾莉,薇薇安|首:艾莉(mage)|总:177|法师数:2|eq:true");
    }

    #[test]
    fn supports_one_arg_getwi_global_vars_writeback_and_st_globals() {
        let entries = vec![sample_entry(
            "阶段1_极度抗拒期",
            "顾清澜仍对<%= user %>保持戒备。",
            false,
        )];
        let history = vec![
            "第0句开场".to_string(),
            "第1句用户输入".to_string(),
            "第2句回复".to_string(),
        ];
        let mut local = BTreeMap::new();
        let mut global = BTreeMap::new();
        global.insert("seed_g".into(), "init_v".into());
        let global_snapshot = global.clone();

        let mut session = EjsEvalSession::new(
            "顾清澜",
            "龙傲天",
            "第1句用户输入",
            "第2句回复",
            None,
            &global_snapshot,
            &entries,
            &[],
            &history,
        );

        let r1 = session.evaluate_with_globals(
            "<% setGlobalVar('ejs_flag', 'yes'); %><%- await getwi('阶段1_极度抗拒期') %>|id=<%= lastMessageId %>/<%= getLastMessageId() %>|last=<%= lastMessage %>|range=<%= getChatMessages('1-{{lastMessageId}}').map(m => m.message).join('+') %>|sub=<%= substituteParams('{{char}}&{{user}}') %>",
            &mut local,
            &mut global,
        );
        assert!(r1.evaluated);
        assert!(r1.warnings.is_empty(), "warnings: {:?}", r1.warnings);
        assert_eq!(
            r1.output,
            "顾清澜仍对龙傲天保持戒备。|id=2/2|last=第2句回复|range=第1句用户输入+第2句回复|sub=顾清澜&龙傲天"
        );
        assert_eq!(global.get("ejs_flag").map(String::as_str), Some("yes"));

        // CBS mutating global_vars between EJS evaluations must be visible in the next EJS call
        global.insert("cbs_global".into(), "from_cbs".into());
        let r2 = session.evaluate_with_globals(
            "<%= getGlobalVar('cbs_global') %>/<%= getGlobalVar('ejs_flag') %>",
            &mut local,
            &mut global,
        );
        assert!(r2.warnings.is_empty(), "warnings: {:?}", r2.warnings);
        assert_eq!(r2.output, "from_cbs/yes");
    }

    #[test]
    fn find_ejs_close_skips_apostrophes_and_quotes_inside_js_comments() {
        let mut local = BTreeMap::new();
        let global = BTreeMap::new();
        let mut ctx = EjsEvalContext {
            char_name: "艾莉",
            user_name: "旅人",
            last_user_message: "",
            last_char_message: "",
            stat_data: None,
            local_vars: &mut local,
            global_vars: &global,
            lorebook_entries: &[],
            preset_prompts: &[],
            history_messages: &[],
        };

        let tpl = concat!(
            "<% // don't break on apostrophe %>",
            "A",
            "<% /* can't \"break\" `here` either */ const v = 'ok'; %>",
            "<%# it's an ejs comment %>",
            "<%= v %>",
            "<% // single line with slurp _%>\n",
            "B"
        );
        let res = evaluate_ejs_template(tpl, &mut ctx);
        assert!(res.evaluated);
        assert!(res.warnings.is_empty(), "warnings: {:?}", res.warnings);
        assert_eq!(res.output, "AokB");
    }

    #[test]
    fn supports_get_message_variable_is_first_turn_define_local_global_run_type_and_chat_length() {
        let stat = json!({
            "hero": { "hp": 85, "title": "星旅人" }
        });
        let mut local = BTreeMap::new();
        let mut global = BTreeMap::new();
        global.insert("world_flag".into(), "dawn".into());

        let global_snapshot = global.clone();

        // Turn 0 (history len == 1): is_first_turn is true both as boolean and callable.
        let history_first = vec!["你好".to_string()];
        let mut sess_first = EjsEvalSession::new(
            "艾莉",
            "旅人",
            "你好",
            "",
            Some(&stat),
            &global_snapshot,
            &[],
            &[],
            &history_first,
        )
        .with_run_type("continue");

        let tpl = concat!(
            "<% define('defined_tag', 'alpha'); local.temp_num = 42; global.g_counter = 'ok'; %>",
            "mv=<%= get_message_variable('hero.hp') %>;",
            "mv_def=<%= get_message_variable('hero.missing', 99) %>;",
            "ft=<%= is_first_turn %>;",
            "ft_fn=<%= is_first_turn() %>;",
            "def=<%= getvar('defined_tag') %>;",
            "loc=<%= local.temp_num %>;",
            "glb=<%= global.world_flag %>/<%= global.g_counter %>;",
            "rt=<%= runType %>;",
            "len=<%= getChatLength() %>"
        );
        let r1 = sess_first.evaluate_with_globals(tpl, &mut local, &mut global);
        assert!(r1.warnings.is_empty(), "warnings: {:?}", r1.warnings);
        assert_eq!(
            r1.output,
            "mv=85;mv_def=99;ft=true;ft_fn=true;def=alpha;loc=42;glb=dawn/ok;rt=continue;len=1"
        );
        assert_eq!(local.get("defined_tag").map(String::as_str), Some("alpha"));
        assert_eq!(local.get("temp_num").map(String::as_str), Some("42"));
        assert_eq!(global.get("g_counter").map(String::as_str), Some("ok"));

        // Later turn (history len == 3): is_first_turn is false both as boolean and callable.
        let global_snapshot2 = global.clone();
        let history_later = vec!["m1".into(), "m2".into(), "m3".into()];
        let mut sess_later = EjsEvalSession::new(
            "艾莉",
            "旅人",
            "m3",
            "m2",
            Some(&stat),
            &global_snapshot2,
            &[],
            &[],
            &history_later,
        );
        let r2 = sess_later.evaluate_with_globals(
            "<%= is_first_turn ? 'Y' : 'N' %>|<%= is_first_turn() ? 'Y' : 'N' %>|<%= getChatLength() %>",
            &mut local,
            &mut global,
        );
        assert!(r2.warnings.is_empty(), "warnings: {:?}", r2.warnings);
        assert_eq!(r2.output, "N|N|3");
    }

    #[test]
    fn supports_await_activewi_and_records_world_info_overrides() {
        let mut entry_a = sample_entry("设定/A", "隐藏设定A内容", false);
        entry_a.keys = vec!["密钥A".into()];
        let entry_b = sample_entry("设定/B", "常驻设定B内容", true);
        let entries = vec![entry_a, entry_b];
        let book_names = vec!["主卷".to_string(), "主卷".to_string()];
        let mut local = BTreeMap::new();
        let mut global = BTreeMap::new();
        let global_snapshot = global.clone();

        let mut session = EjsEvalSession::new(
            "艾莉",
            "旅人",
            "",
            "",
            None,
            &global_snapshot,
            &entries,
            &[],
            &[],
        )
        .with_lorebook_book_names(&book_names);

        let tpl = r#"<%_
const okA = await activewi(null, '设定/A', true);
const okB = await activewi('主卷', '设定/B', false);
const okMissing = await activewi(null, '设定/不存在', true);
const wi = await getWorldInfoData('主卷');
const aEnabled = wi.find(e => e.name === '设定/A').enabled;
const bEnabled = wi.find(e => e.name === '设定/B').enabled;
_%>ok=<%= okA %>,<%= okB %>,<%= okMissing %>|state=<%= aEnabled %>,<%= bEnabled %>"#;

        let res = session.evaluate_with_globals(tpl, &mut local, &mut global);
        assert!(res.evaluated);
        assert!(res.warnings.is_empty(), "warnings: {:?}", res.warnings);
        assert_eq!(res.output, "ok=true,true,false|state=true,false");
        assert_eq!(res.world_info_overrides.len(), 3);
        assert_eq!(res.world_info_overrides[0].entry_name, "设定/A");
        assert!(res.world_info_overrides[0].active);
        assert_eq!(res.world_info_overrides[1].entry_name, "设定/B");
        assert!(!res.world_info_overrides[1].active);
        assert_eq!(res.world_info_overrides[2].entry_name, "设定/不存在");
        assert!(res.world_info_overrides[2].active);
    }

    #[test]
    fn supports_yaml_stringify_and_parse_with_literal_block_quote_and_undef_stripping() {
        let stat = json!({
            "世界": {
                "天数": 4,
                "日志": "第一行\n第二行"
            },
            "队伍": ["艾莉", "旅人"]
        });
        let mut local = BTreeMap::new();
        let global = BTreeMap::new();
        let mut ctx = EjsEvalContext {
            char_name: "艾莉",
            user_name: "旅人",
            last_user_message: "",
            last_char_message: "",
            stat_data: Some(&stat),
            local_vars: &mut local,
            global_vars: &global,
            lorebook_entries: &[],
            preset_prompts: &[],
            history_messages: &[],
        };

        let tpl = r#"<%_
const payload = {
  世界: stat_data.世界,
  队伍: stat_data.队伍,
  skipUndef: undefined,
  skipFn: () => 123,
};
const yamlText = YAML.stringify(payload, { blockQuote: 'literal' });
const roundTrip = YAML.parse(yamlText);
let parseErr = false;
try { YAML.parse("a: [1, 2"); } catch (_e) { parseErr = true; }
_%>round=<%= roundTrip.世界.天数 %>/<%= roundTrip.队伍.join('+') %>/undef=<%= 'skipUndef' in roundTrip %>/fn=<%= 'skipFn' in roundTrip %>/err=<%= parseErr %>
---
<%- yamlText %>"#;

        let res = evaluate_ejs_template(tpl, &mut ctx);
        assert!(res.evaluated);
        assert!(res.warnings.is_empty(), "warnings: {:?}", res.warnings);
        assert!(
            res.output.starts_with("round=4/艾莉+旅人/undef=false/fn=false/err=true\n---\n"),
            "unexpected output: {}",
            res.output
        );
        assert!(res.output.contains("天数: 4"));
        assert!(res.output.contains("第一行"));
        assert!(res.output.contains("第二行"));
        assert!(!res.output.contains("skipUndef"));
        assert!(!res.output.contains("skipFn"));
    }

    #[test]
    fn supports_chat_message_var_variables_format_wi_and_readonly_st_shims() {
        let stat = json!({
            "$meta": { "extensible": true },
            "世界": {
                "天数": [7, "当前经历的天数"],
                "天气": ["微雨", "实时天气"],
                "背包": [["星辰徽章", "红茶罐"], "随身物品"]
            }
        });
        let mut e1 = sample_entry("词条_甲", "正文甲", true);
        e1.keys = vec!["关键字甲".into()];
        let e2 = sample_entry("词条_乙", "正文乙", false);
        let entries = vec![e1, e2];
        let book_names = vec!["卷一".to_string(), "卷二".to_string()];
        let history = vec!["开场白".to_string(), "早安艾莉".to_string()];
        let chat_msgs = vec![
            EjsChatMessage {
                message: "开场白".into(),
                is_user: false,
                name: "艾莉".into(),
            },
            EjsChatMessage {
                message: "早安艾莉".into(),
                is_user: true,
                name: "旅人".into(),
            },
        ];
        let mut local = BTreeMap::new();
        local.insert("chapter".into(), "3".into());
        let mut global = BTreeMap::new();
        global.insert("theme".into(), "dusk".into());
        let global_snapshot = global.clone();

        let mut session = EjsEvalSession::new(
            "艾莉",
            "旅人",
            "早安艾莉",
            "开场白",
            Some(&stat),
            &global_snapshot,
            &entries,
            &[],
            &history,
        )
        .with_lorebook_book_names(&book_names)
        .with_chat_messages(&chat_msgs);

        let tpl = r#"<%_
const stCtx = SillyTavern.getContext();
const allVars = await getVariables();
const globVars = await getVariables({ type: 'global' });
const thVars = await TavernHelper.getVariables({ type: 'message' });
const mvu = await Mvu.getMvuData();
const wi1 = await getWorldInfoData('卷一');
const wiAll = await getWorldInfoData();
const dayFmt = await format_message_variable('stat_data.世界.天数');
const weatherFmt = await format_message_variable('世界.天气');
const statFmt = await format_message_variable('stat_data');
const rawDay = await getMessageVar('stat_data.世界.天数');
_%>chat=<%= chat.length %>:<%= chat[0].is_user %>/<%= chat[0].name %>:<%= chat[1].is_user %>/<%= chat[1].mes %>|st=<%= stCtx.name1 %>/<%= stCtx.name2 %>/<%= stCtx.chat.length %>|vars=<%= allVars.chapter %>/<%= globVars.theme %>/<%= thVars.stat_data.世界.天数[0] %>/<%= mvu.stat_data.世界.天气[0] %>|mv=<%= rawDay[0] %>|fmt=<%= dayFmt %>/<%= weatherFmt %>|wi=<%= wi1.length %>:<%= wi1[0].comment %>:<%= wi1[0].key[0] %>:<%= wi1[0].enabled %>/<%= wiAll.length %>|meta=<%= statFmt.includes('$meta') %>"#;

        let res = session.evaluate_with_globals(tpl, &mut local, &mut global);
        assert!(res.evaluated);
        assert!(res.warnings.is_empty(), "warnings: {:?}", res.warnings);
        assert_eq!(
            res.output,
            "chat=2:false/艾莉:true/早安艾莉|st=旅人/艾莉/2|vars=3/dusk/7/微雨|mv=7|fmt=7/微雨|wi=1:词条_甲:关键字甲:true/2|meta=false"
        );
    }

    #[test]
    fn supports_all_eight_new_lodash_helpers_and_chain() {
        let mut local = BTreeMap::new();
        let global = BTreeMap::new();
        let mut ctx = EjsEvalContext {
            char_name: "艾莉",
            user_name: "旅人",
            last_user_message: "",
            last_char_message: "",
            stat_data: None,
            local_vars: &mut local,
            global_vars: &global,
            lorebook_entries: &[],
            preset_prompts: &[],
            history_messages: &[],
        };

        let tpl = r#"<%_
const esc = _.escapeRegExp('a+b*(c)?[1].$');
const objLike = [_.isObjectLike({}), _.isObjectLike([1]), _.isObjectLike(null), _.isObjectLike(() => {})].join(',');
const mappedKeys = _.mapKeys({ a: 1, b: 2 }, (_v, k) => 'k_' + k);
const mappedVals = _.mapValues({ a: 1, b: 2 }, (v) => v * 10);
const picked = _.pickBy({ a: 1, b: 0, c: 3 }, (v) => v > 0);
const omitted = _.omitBy({ a: 1, b: 0, c: 3 }, (v) => v === 0);
const ownVisited = [];
_.forOwn({ x: 1, y: 2, z: 3 }, (v, k) => { ownVisited.push(k + '=' + v); if (k === 'y') return false; });

const arrChain = _.chain([3, null, 1, 2, 2, 0, 4])
  .compact()
  .uniq()
  .filter((n) => n >= 1)
  .sortBy((n) => n)
  .slice(0, 4)
  .take(3)
  .map((n) => n * 2)
  .join('-')
  .value();

const objChain = _.chain({ a: 1, b: 2, c: 3, d: 0 })
  .omit('c')
  .omitBy((v) => v === 0)
  .pickBy((v) => v >= 1)
  .pick(['a', 'b'])
  .mapKeys((_v, k) => k.toUpperCase())
  .mapValues((v) => v + 10)
  .toPairs()
  .fromPairs()
  .value();

const moreChain = [
  _.chain([1, 2, 3]).flatMap((n) => [n, n * 10]).size().value(),
  _.chain([{ k: 'a', v: 2 }, { k: 'b', v: 5 }]).orderBy(['v'], ['desc']).first().value().k,
  _.chain([10, 20, 30]).head().value(),
  _.chain([10, 20, 30]).last().value(),
  _.chain([10, 20, 30]).tail().join(',').value(),
  _.chain([1, 2, 3]).reduce((acc, v) => acc + v, 10).value(),
  _.chain({ p: 1, q: 2 }).keys().join(',').value(),
  _.chain({ p: 1, q: 2 }).values().join(',').value(),
  _.chain({ p: 1 }).entries().value()[0].join(':'),
  _.chain([{ t: 'x' }, { t: 'y' }, { t: 'x' }]).groupBy('t').mapValues((g) => g.length).value().x,
].join('|');
_%>esc=<%= esc %>|ol=<%= objLike %>|mk=<%= Object.keys(mappedKeys).join(',') %>|mv=<%= mappedVals.a %>,<%= mappedVals.b %>|pb=<%= Object.keys(picked).join(',') %>|ob=<%= Object.keys(omitted).join(',') %>|fo=<%= ownVisited.join(',') %>|ac=<%= arrChain %>|oc=<%= objChain.A %>,<%= objChain.B %>|mc=<%= moreChain %>"#;

        let res = evaluate_ejs_template(tpl, &mut ctx);
        assert!(res.evaluated);
        assert!(res.warnings.is_empty(), "warnings: {:?}", res.warnings);
        assert_eq!(
            res.output,
            r#"esc=a\+b\*\(c\)\?\[1\]\.\$|ol=true,true,false,false|mk=k_a,k_b|mv=10,20|pb=a,c|ob=a,c|fo=x=1,y=2|ac=2-4-6|oc=11,12|mc=6|b|10|30|20,30|16|p,q|1,2|p:1|2"#
        );
    }
}
