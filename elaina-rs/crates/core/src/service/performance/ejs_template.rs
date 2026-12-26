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
    lorebook_book_names: &'a [String],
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
            lorebook_book_names: &[],
            preset_prompts,
            history_messages,
            js_ctx: None,
            init_error: None,
        }
    }

    pub fn with_lorebook_book_names(mut self, names: &'a [String]) -> Self {
        self.lorebook_book_names = names;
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
                    json!({
                        "book": book,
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
        if let Some(obj) = parsed.get("globalVars").and_then(Value::as_object) {
            for (k, v) in obj {
                let s = match v {
                    Value::String(s) => s.clone(),
                    other => other.to_string(),
                };
                global_vars.insert(k.clone(), s);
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
const lastMessage = (__history.length > 0 ? String(__history[__history.length - 1] || "") : (lastUserMessage || lastCharMessage));
const lastMessageId = __history.length > 0 ? __history.length - 1 : -1;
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
  each: (col, iter) => _.forEach(col, iter),
  reduce: (col, iter, acc) => {{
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
  pick: (obj, ...paths) => {{
    const out = {{}};
    if (!obj || typeof obj !== "object") return out;
    const flat = paths.reduce((a, p) => a.concat(Array.isArray(p) ? p : [p]), []);
    for (const k of flat) {{
      if (Object.prototype.hasOwnProperty.call(obj, k)) out[k] = obj[k];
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
  noop: () => undefined,
  identity: (v) => v,
  constant: (v) => () => v,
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
  const len = __history.length;
  if (len === 0) return [];
  const makeMsg = (idx) => ({{
    message_id: idx,
    message: String(__history[idx] || ""),
    mes: String(__history[idx] || ""),
  }});
  if (range === undefined || range === null || range === "") {{
    return __history.map((_, idx) => makeMsg(idx));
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
      "incvar", "decvar", "getwi", "getpreset", "getPresetPrompt", "getmessage", "getChatMessage",
      "getChatMessages", "getLastMessageId", "substituteParams", "matchKeys",
      "variables", "stat_data", "char", "user", "charName", "userName",
      "lastUserMessage", "lastCharMessage", "lastMessage", "lastMessageId", "_",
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
      incvar, decvar, getwi, getpreset, getPresetPrompt, getmessage, getChatMessage,
      getChatMessages, getLastMessageId, substituteParams, matchKeys,
      variables, stat_data, char, user, charName, userName,
      lastUserMessage, lastCharMessage, lastMessage, lastMessageId, _
    );
    return __nestedOut;
  }} catch (_e) {{
    return String(found.content || "");
  }} finally {{
    __wiDepth--;
  }}
}}

function __findLoreEntry(pool, target) {{
  let found = pool.find((e) => e.name === target);
  if (!found) {{
    const lower = target.toLowerCase();
    found = pool.find((e) => String(e.name || "").trim().toLowerCase() === lower);
  }}
  if (!found) {{
    const lower = target.toLowerCase();
    found = pool.find((e) => String(e.name || "").toLowerCase().includes(lower));
  }}
  return found || null;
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
  if (!target) return "";
  let found = null;
  if (rawBook && rawBook !== "null" && rawBook !== "undefined") {{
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
    if (scoped.length > 0) {{
      found = __findLoreEntry(scoped, target);
    }}
  }}
  if (!found) {{
    found = __findLoreEntry(__lorebook, target);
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

globalThis.__elainaEjsRun = function(__compiledBody, __incomingLocalVars, __incomingGlobalVars) {{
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
      "incvar", "decvar", "getwi", "getpreset", "getPresetPrompt", "getmessage", "getChatMessage",
      "getChatMessages", "getLastMessageId", "substituteParams", "matchKeys",
      "variables", "stat_data", "char", "user", "charName", "userName",
      "lastUserMessage", "lastCharMessage", "lastMessage", "lastMessageId", "_",
      __compiledBody
    );
    __fn(
      __print, __print, __print, getvar, setvar, setLocalVar, getGlobalVar, setGlobalVar,
      incvar, decvar, getwi, getpreset, getPresetPrompt, getmessage, getChatMessage,
      getChatMessages, getLastMessageId, substituteParams, matchKeys,
      variables, stat_data, char, user, charName, userName,
      lastUserMessage, lastCharMessage, lastMessage, lastMessageId, _
    );
  }} catch (e) {{
    __err = (e && e.message) ? String(e.message) : String(e);
  }}
  return JSON.stringify({{ out: __out, err: __err, localVars: __localVars, globalVars: __globalVars }});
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
/// etc. into synchronous calls supported inside our bounded single-shot Boa evaluation.
fn rewrite_sync_awaits(code: &str) -> String {
    if !code.contains("await") {
        return code.to_string();
    }
    static AWAIT_RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(
            r"\bawait\s+(getwi|getvar|setvar|setLocalVar|getGlobalVar|setGlobalVar|incvar|decvar|getpreset|getPresetPrompt|getmessage|getChatMessage|getChatMessages|getLastMessageId|substituteParams|matchKeys)\b",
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
}
