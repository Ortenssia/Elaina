//! Sandboxed `ST-Prompt-Template` (EJS) evaluator powered by pure-Rust `boa_engine`.
//!
//! Evaluates SillyTavern EJS prompt templates (`<% %>`, `<%_ _%>`, `<%- %>`, `<%= %>`, `<%# %>`)
//! inside an isolated, bounded JS context (strict loop-iteration and recursion limits; zero
//! filesystem, network, OS, or DOM access).
//!
//! Supported bindings:
//! - `getvar(path, opts?)`, `setvar(path, val)`
//! - `getwi(bookOrNull, entryName)` (including disabled lorebook entries & nested EJS)
//! - `print(...)` / `echo(...)`
//! - `variables`, `stat_data`, `char`, `user`, `lastUserMessage`, `lastCharMessage`
//! - Lightweight Lodash `_` helpers (`get`, `set`, `has`, `isEmpty`, `cloneDeep`, `clamp`, etc.)

use std::collections::BTreeMap;

use boa_engine::{Context, Source};
use serde_json::{json, Value};

use crate::domain::stage::{LorebookEntry, PromptBlock};

const MAX_LOOP_ITERATIONS: u64 = 25_000;
const MAX_RECURSION_DEPTH: usize = 128;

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
    preset_prompts: &'a [PromptBlock],
    history_messages: &'a [String],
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
            preset_prompts,
            history_messages,
            js_ctx: None,
            init_error: None,
        }
    }

    fn ensure_initialized(&mut self) -> Result<&mut Context, String> {
        if let Some(ref err) = self.init_error {
            return Err(err.clone());
        }
        if self.js_ctx.is_none() {
            let lore_payload: Vec<Value> = self
                .lorebook_entries
                .iter()
                .map(|entry| {
                    let compiled = if entry.content.contains("<%") {
                        Value::String(compile_ejs_to_js_body(&entry.content))
                    } else {
                        Value::Null
                    };
                    json!({
                        "name": entry.name,
                        "content": entry.content,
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
            let char_json =
                serde_json::to_string(self.char_name).unwrap_or_else(|_| "\"\"".to_string());
            let user_json =
                serde_json::to_string(self.user_name).unwrap_or_else(|_| "\"\"".to_string());
            let last_user_json = serde_json::to_string(self.last_user_message)
                .unwrap_or_else(|_| "\"\"".to_string());
            let last_char_json = serde_json::to_string(self.last_char_message)
                .unwrap_or_else(|_| "\"\"".to_string());

            let init_script = build_ejs_session_bootstrap(
                &stat_json,
                &global_json,
                &lore_json,
                &preset_json,
                &history_json,
                &char_json,
                &user_json,
                &last_user_json,
                &last_char_json,
            );

            let mut js_ctx = Context::default();
            js_ctx
                .runtime_limits_mut()
                .set_loop_iteration_limit(MAX_LOOP_ITERATIONS);
            js_ctx
                .runtime_limits_mut()
                .set_recursion_limit(MAX_RECURSION_DEPTH);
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
        if !template.contains("<%") {
            return EjsEvalResult {
                output: template.to_string(),
                evaluated: false,
                warnings: Vec::new(),
            };
        }

        let compiled_body = compile_ejs_to_js_body(template);
        let compiled_json =
            serde_json::to_string(&compiled_body).unwrap_or_else(|_| "\"\"".to_string());
        let local_json = serde_json::to_string(local_vars).unwrap_or_else(|_| "{}".to_string());

        let js_ctx = match self.ensure_initialized() {
            Ok(ctx) => ctx,
            Err(err) => {
                return EjsEvalResult {
                    output: template.to_string(),
                    evaluated: false,
                    warnings: vec![err],
                };
            }
        };

        let call_script = format!("globalThis.__elainaEjsRun({compiled_json}, {local_json})");
        let eval_res = js_ctx.eval(Source::from_bytes(call_script.as_bytes()));
        let raw_json = match eval_res {
            Ok(val) => match val.to_string(js_ctx) {
                Ok(s) => s.to_std_string_escaped(),
                Err(err) => {
                    return EjsEvalResult {
                        output: template.to_string(),
                        evaluated: false,
                        warnings: vec![format!("EJS 模板结果转换失败: {err}")],
                    };
                }
            },
            Err(err) => {
                return EjsEvalResult {
                    output: template.to_string(),
                    evaluated: false,
                    warnings: vec![format!("EJS 模板沙箱执行中止: {err}")],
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

#[allow(clippy::too_many_arguments)]
fn build_ejs_session_bootstrap(
    stat_json: &str,
    global_json: &str,
    lore_json: &str,
    preset_json: &str,
    history_json: &str,
    char_json: &str,
    user_json: &str,
    last_user_json: &str,
    last_char_json: &str,
) -> String {
    format!(
        r#"(function() {{
const __statData = {stat_json};
const __localVars = {{}};
const __globalVars = {global_json};
const __lorebook = {lore_json};
const __presets = {preset_json};
const __history = {history_json};
const char = {char_json};
const user = {user_json};
const charName = char;
const userName = user;
const lastUserMessage = {last_user_json};
const lastCharMessage = {last_char_json};
const stat_data = __statData;
const variables = {{ stat_data: __statData }};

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
  isObject: (v) => v !== null && (typeof v === "object" || typeof v === "function"),
  isArray: Array.isArray,
  isNumber: (v) => typeof v === "number" && !Number.isNaN(v),
  isString: (v) => typeof v === "string",
  cloneDeep: (v) => v === undefined ? undefined : JSON.parse(JSON.stringify(v)),
  clamp: (n, lo, hi) => Math.min(Math.max(Number(n), Number(lo)), Number(hi)),
  assign: Object.assign,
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
  includes: (col, val) => {{
    if (typeof col === "string" || Array.isArray(col)) return col.includes(val);
    if (col && typeof col === "object") return Object.values(col).includes(val);
    return false;
  }},
  sum: (arr) => Array.isArray(arr) ? arr.reduce((a, b) => a + Number(b || 0), 0) : 0,
  mean: (arr) => Array.isArray(arr) && arr.length ? _.sum(arr) / arr.length : 0,
  min: (arr) => Array.isArray(arr) && arr.length ? Math.min(...arr.map(Number)) : undefined,
  max: (arr) => Array.isArray(arr) && arr.length ? Math.max(...arr.map(Number)) : undefined,
  round: (n, p) => {{ const f = Math.pow(10, p || 0); return Math.round(Number(n) * f) / f; }},
}};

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
      "incvar", "decvar", "getwi", "getpreset", "getPresetPrompt", "getmessage", "getChatMessage", "matchKeys",
      "variables", "stat_data", "char", "user", "charName", "userName", "lastUserMessage", "lastCharMessage", "_",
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
      incvar, decvar, getwi, getpreset, getPresetPrompt, getmessage, getChatMessage, matchKeys,
      variables, stat_data, char, user, charName, userName, lastUserMessage, lastCharMessage, _
    );
    return __nestedOut;
  }} catch (_e) {{
    return String(found.content || "");
  }} finally {{
    __wiDepth--;
  }}
}}

function getwi(_bookName, entryName) {{
  const target = String(entryName || "").trim();
  if (!target) return "";
  let found = __lorebook.find((e) => e.name === target);
  if (!found) {{
    const lower = target.toLowerCase();
    found = __lorebook.find((e) => e.name.trim().toLowerCase() === lower);
  }}
  if (!found) {{
    const lower = target.toLowerCase();
    found = __lorebook.find((e) => e.name.toLowerCase().includes(lower));
  }}
  if (!found) return "";
  return __evalNestedCompiled(found);
}}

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

globalThis.__elainaEjsRun = function(__compiledBody, __incomingLocalVars) {{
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
      "incvar", "decvar", "getwi", "getpreset", "getPresetPrompt", "getmessage", "getChatMessage", "matchKeys",
      "variables", "stat_data", "char", "user", "charName", "userName", "lastUserMessage", "lastCharMessage", "_",
      __compiledBody
    );
    __fn(
      __print, __print, __print, getvar, setvar, setLocalVar, getGlobalVar, setGlobalVar,
      incvar, decvar, getwi, getpreset, getPresetPrompt, getmessage, getChatMessage, matchKeys,
      variables, stat_data, char, user, charName, userName, lastUserMessage, lastCharMessage, _
    );
  }} catch (e) {{
    __err = (e && e.message) ? String(e.message) : String(e);
  }}
  return JSON.stringify({{ out: __out, err: __err, localVars: __localVars }});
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

            // Find matching closing `%>`, skipping string literals inside JS tags
            if let Some((close_idx, slurp_after, next_idx)) = find_ejs_close(template, cursor) {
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

/// Find the closing `%>`, `-%>`, or `_%>` starting at `start`, ignoring `%>` inside JS strings.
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
/// etc. into synchronous calls supported inside our bounded single-shot Boa evaluation.
fn rewrite_sync_awaits(code: &str) -> String {
    if !code.contains("await") {
        return code.to_string();
    }
    static AWAIT_RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(
            r"\bawait\s+(getwi|getvar|setvar|setLocalVar|getGlobalVar|setGlobalVar|incvar|decvar|getpreset|getPresetPrompt|getmessage|getChatMessage|matchKeys)\b",
        )
        .expect("valid await rewrite regex")
    });
    AWAIT_RE.replace_all(code, "$1").into_owned()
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
}
