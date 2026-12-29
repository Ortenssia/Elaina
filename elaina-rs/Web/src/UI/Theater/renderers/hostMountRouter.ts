import type { TheaterTavernHelperScript } from "../../../Service/theaterApi";
import {
  buildSafeDynamicImportBootstrapScript,
  transformSessionScriptForScopedAsync,
} from "../TheaterSessionScriptHost";
import { isStaticCssOnlyHtmlMarkup } from "./theaterDisplayRegex";

export interface ExtractedHostMountTokens {
  dataAttrs: string[];
  ids: string[];
  classes: string[];
}

export interface HostMountSlotWidgetOptions {
  messageId?: number;
  title?: string;
  isOpening?: boolean;
  /**
   * When true, marks initial direct children of `#chat > .mes > .mes_text` with
   * `data-elaina-slot-origin="1"` right before script execution, tags `.mes_text` with
   * `data-elaina-suppress-status-chrome="1"`, and hides extra sibling chrome appended by
   * multi-role status scripts while keeping the promoted inline slot and body modals visible.
   */
  suppressHostStatusChrome?: boolean;
}

/**
 * Generic layout/utility/state classes excluded from interactive host-mount matching
 * so common prose/card styling classes never cause false-positive iframe promotions.
 */
const GENERIC_LAYOUT_CLASSES = new Set([
  "container",
  "wrapper",
  "row",
  "col",
  "card",
  "box",
  "btn",
  "button",
  "title",
  "text",
  "content",
  "header",
  "footer",
  "body",
  "main",
  "item",
  "list",
  "active",
  "hidden",
  "open",
  "show",
  "close",
  "panel",
  "label",
  "value",
  "icon",
  "badge",
  "tag",
  "section",
  "block",
  "group",
  "grid",
  "flex",
  "inner",
  "outer",
  "wrap",
  "left",
  "right",
  "top",
  "bottom",
  "center",
  "line",
  "bar",
  "tab",
  "tabs",
  "nav",
  "menu",
  "modal",
  "overlay",
  "popup",
  "toast",
  "loading",
  "empty",
  "error",
  "disabled",
  "selected",
  "checked",
  "collapsed",
  "expanded",
  "dark",
  "light",
  "small",
  "large",
  "primary",
  "secondary",
  "info",
  "warn",
  "warning",
  "success",
  "danger",
  "name",
  "desc",
  "meta",
  "img",
  "image",
  "avatar",
  "divider",
  "spacer",
  "pill",
  "chip",
  "dot",
  "note",
  "hint",
  "tip",
  "sub",
  "subtitle",
  "stat",
  "stats",
  "status",
  "field",
  "form",
  "input",
  "select",
  "option",
  "options",
  "link",
  "page",
  "view",
  "root",
  "app",
  "frame",
  "slot",
  "cell",
  "table",
  "head",
  "foot",
  "caption",
  "num",
  "count",
  "val",
  "key",
  "msg",
  "message",
  "mes",
  "mes_text",
  "chat",
]);

const GENERIC_ELEMENT_IDS = new Set([
  "chat",
  "app",
  "root",
  "main",
  "body",
  "content",
  "header",
  "footer",
  "container",
  "wrapper",
]);

const HOST_CONTAINER_STYLE_TOKENS = new Set([
  "#chat",
  ".mes",
  ".mes_text",
  ".mes_block",
]);

const HTML_COMMENT_RE = /<!--[\s\S]*?-->/g;
const STYLE_BLOCK_RE = /<style\b[^>]*>[\s\S]*?<\/style\s*>/gi;
const OPEN_TAG_ATTRS_RE = /<[a-z][a-z0-9-]*\b([^>]*)>/gi;
const DATA_ATTR_TOKEN_RE = /(?:^|\s)(data-[a-z][a-z0-9_-]{2,})(?=[\s=/>]|$)/gi;
const ID_ATTR_RE = /(?:^|\s)id\s*=\s*(?:"([^"]+)"|'([^']+)'|([^\s"'=<>`]+))/i;
const CLASS_ATTR_RE = /(?:^|\s)class\s*=\s*(?:"([^"]+)"|'([^']+)'|([^\s"'=<>`]+))/i;
const VALID_ID_RE = /^[a-zA-Z][a-zA-Z0-9_-]{1,}$/;
const VALID_CLASS_RE = /^[a-zA-Z_][a-zA-Z0-9_-]{2,}$/;

const PURE_SCHEMA_REGISTER_RE = /\b(?:registerMvuSchema|registerVariableSchema)\b/;
const ZOD_SCHEMA_OBJECT_RE = /\bz\.object\s*\(/;
const SCHEMA_SCRIPT_NAME_RE =
  /(?:^|\b)(?:mvu|zod|schema|变量结构|变量管理|变量初始化|变量定义)/i;
const DOM_MOUNT_RE =
  /\b(?:innerHTML|outerHTML|appendChild|insertAdjacentHTML|attachShadow|createElement|replaceWith|insertBefore|mount)\b|\.html\s*\(|\.append\s*\(/;
const INTERACTIVE_BIND_RE =
  /\b(?:addEventListener|onclick|createApp|createChatMessages|triggerSlash)\b|\.on\s*\(/;
const DOM_QUERY_RE =
  /\b(?:querySelector|querySelectorAll|getElementById|closest|matches|getAttribute|hasAttribute|getElementsByClassName)\b|\.dataset\b|\$\s*\(/;

interface ScriptMountProfile {
  eligible: boolean;
  content: string;
  contentLower: string;
}

const scriptProfileCache = new WeakMap<TheaterTavernHelperScript, ScriptMountProfile>();

function escapeRegExp(raw: string): string {
  return raw.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

function dataAttrToDatasetProp(attr: string): string | null {
  const body = attr.slice(5); // strip "data-"
  if (!body || !body.includes("-")) return null;
  return body.replace(/-([a-z0-9])/gi, (_m, ch: string) => ch.toUpperCase());
}

function getScriptMountProfile(script: TheaterTavernHelperScript): ScriptMountProfile {
  const cached = scriptProfileCache.get(script);
  if (cached && cached.content === script.content) {
    return cached;
  }
  const content = script.content ?? "";
  let eligible = false;
  if (script.enabled && content.trim().length > 0) {
    const hasDomMount = DOM_MOUNT_RE.test(content);
    const hasInteractive = INTERACTIVE_BIND_RE.test(content);
    const hasDomQuery = DOM_QUERY_RE.test(content);
    const isPureSchema =
      PURE_SCHEMA_REGISTER_RE.test(content) ||
      (ZOD_SCHEMA_OBJECT_RE.test(content) &&
        SCHEMA_SCRIPT_NAME_RE.test((script.name ?? "").trim()) &&
        !(hasDomMount && hasInteractive && hasDomQuery));
    eligible = !isPureSchema && hasDomMount && hasInteractive && hasDomQuery;
  }
  const profile: ScriptMountProfile = {
    eligible,
    content,
    contentLower: eligible ? content.toLowerCase() : "",
  };
  scriptProfileCache.set(script, profile);
  return profile;
}

/**
 * Extracts card-agnostic candidate mount tokens (`data-*`, `#id`, and non-generic `.class`)
 * from static CSS-only HTML markup (no `<script>`).
 */
export function extractHostMountTokens(html: string): ExtractedHostMountTokens {
  if (!html || !html.includes("<") || !isStaticCssOnlyHtmlMarkup(html)) {
    return { dataAttrs: [], ids: [], classes: [] };
  }

  const stripped = html
    .replace(HTML_COMMENT_RE, "")
    .replace(STYLE_BLOCK_RE, "");

  const dataAttrSet = new Set<string>();
  const idSet = new Set<string>();
  const classSet = new Set<string>();

  OPEN_TAG_ATTRS_RE.lastIndex = 0;
  let tagMatch: RegExpExecArray | null;
  while ((tagMatch = OPEN_TAG_ATTRS_RE.exec(stripped)) !== null) {
    const attrs = tagMatch[1] ?? "";
    if (!attrs) continue;

    if (attrs.includes("data-") || attrs.includes("DATA-")) {
      DATA_ATTR_TOKEN_RE.lastIndex = 0;
      let dm: RegExpExecArray | null;
      while ((dm = DATA_ATTR_TOKEN_RE.exec(attrs)) !== null) {
        const attrName = (dm[1] ?? "").toLowerCase();
        if (
          attrName &&
          !attrName.startsWith("data-elaina-") &&
          attrName !== "data-testid"
        ) {
          dataAttrSet.add(attrName);
        }
      }
    }

    const idMatch = ID_ATTR_RE.exec(attrs);
    const rawId = (idMatch?.[1] ?? idMatch?.[2] ?? idMatch?.[3] ?? "").trim();
    if (rawId && VALID_ID_RE.test(rawId)) {
      const lowerId = rawId.toLowerCase();
      if (!lowerId.startsWith("elaina-") && !GENERIC_ELEMENT_IDS.has(lowerId)) {
        idSet.add(rawId);
      }
    }

    const classMatch = CLASS_ATTR_RE.exec(attrs);
    const rawClass = (classMatch?.[1] ?? classMatch?.[2] ?? classMatch?.[3] ?? "").trim();
    if (rawClass) {
      for (const cls of rawClass.split(/\s+/)) {
        if (!cls || !VALID_CLASS_RE.test(cls)) continue;
        const lowerCls = cls.toLowerCase();
        if (lowerCls.startsWith("elaina-") || GENERIC_LAYOUT_CLASSES.has(lowerCls)) {
          continue;
        }
        classSet.add(cls);
      }
    }
  }

  return {
    dataAttrs: Array.from(dataAttrSet),
    ids: Array.from(idSet),
    classes: Array.from(classSet),
  };
}

const GENERIC_STYLING_DATA_ATTRS = new Set([
  "data-type",
  "data-theme",
  "data-variant",
  "data-state",
  "data-size",
  "data-mode",
  "data-status",
  "data-role",
  "data-active",
  "data-empty",
  "data-align",
  "data-tone",
  "data-color",
]);

/**
 * Strip CSS rule bodies (`selector { prop: val; }`) and `<style>...</style>` blocks from a
 * script's source before token matching so CSS-only references inside template strings (e.g.
 * `.gds-sys-hd { display: flex; }` or `[data-type="警告"] { ... }`) never falsely promote
 * pure-display cards into heavy JS sandbox iframes.
 */
const SCRIPT_EMBEDDED_STYLE_RE = /<style\b[^>]*>[\s\S]*?<\/style\s*>/gi;
const CSS_SELECTOR_RULE_BLOCK_RE =
  /(?:^|[\n\r;`'"])\s*(?:(?:[.#\[][A-Za-z0-9_:*.,\s="'>~+\-\[\]()^$|]+)\s*,\s*)*(?:[.#\[][A-Za-z0-9_:*.,\s="'>~+\-\[\]()^$|]+)\s*\{[^{}\n]{0,600}(?:\n[^{}]{0,600}){0,24}\}/g;

function stripCssRulesFromScript(source: string): string {
  return source
    .replace(SCRIPT_EMBEDDED_STYLE_RE, " ")
    .replace(CSS_SELECTOR_RULE_BLOCK_RE, " ");
}

function scriptReferencesToken(
  profile: ScriptMountProfile,
  tokens: ExtractedHostMountTokens,
): boolean {
  const codeOnly = stripCssRulesFromScript(profile.content);
  const codeLower = codeOnly.toLowerCase();

  // 1. Custom `data-*` attribute reference:
  //    - Generic styling `data-*` attrs (`data-type`, `data-theme`, `data-state`, ...) require
  //      an explicit JS DOM API reference (`getAttribute`/`hasAttribute`/`querySelector`/`.dataset`)
  //      so CSS styling selectors never falsely promote pure display widgets.
  for (const attr of tokens.dataAttrs) {
    const isGenericStylingAttr = GENERIC_STYLING_DATA_ATTRS.has(attr);
    if (codeLower.includes(attr)) {
      if (isGenericStylingAttr) {
        const esc = escapeRegExp(attr);
        const jsDataAttrRe = new RegExp(
          `(?:(?:get|has|set|remove)Attribute|querySelector(?:All)?|closest|matches|\\$)\\s*\\([^)\\n]{0,160}${esc}(?![A-Za-z0-9_-])`,
          "i",
        );
        if (jsDataAttrRe.test(codeOnly)) return true;
      } else {
        const re = new RegExp(
          `(?<![A-Za-z0-9_-])${escapeRegExp(attr)}(?![A-Za-z0-9_-])`,
          "i",
        );
        if (re.test(codeOnly)) return true;
      }
    }
    const datasetProp = dataAttrToDatasetProp(attr);
    if (datasetProp && codeOnly.includes(datasetProp)) {
      const dsRe = new RegExp(`\\.dataset\\.${escapeRegExp(datasetProp)}(?![A-Za-z0-9_$])`);
      if (dsRe.test(codeOnly)) return true;
    }
    if (isGenericStylingAttr) {
      const shortProp = attr.slice(5);
      if (shortProp && !shortProp.includes("-") && codeOnly.includes(`.dataset.${shortProp}`)) {
        const dsShortRe = new RegExp(`\\.dataset\\.${escapeRegExp(shortProp)}(?![A-Za-z0-9_$])`);
        if (dsShortRe.test(codeOnly)) return true;
      }
    }
  }

  // 2. `#id` reference via `getElementById` or selector string (outside CSS `{}` rules)
  for (const id of tokens.ids) {
    if (!codeOnly.includes(id)) continue;
    const esc = escapeRegExp(id);
    const byIdRe = new RegExp(`getElementById\\s*\\(\\s*['"\`]${esc}['"\`]\\s*\\)`);
    if (byIdRe.test(codeOnly)) return true;
    const selRe = new RegExp(
      `['"\`][^'"\`\\n{}]{0,160}#${esc}(?![A-Za-z0-9_-])[^'"\`\\n{}]{0,160}['"\`]`,
    );
    if (selRe.test(codeOnly)) return true;
  }

  // 3. Specific non-generic `.class` reference via DOM query/classList or JS selector string
  for (const cls of tokens.classes) {
    if (!codeOnly.includes(cls)) continue;
    const esc = escapeRegExp(cls);
    const directQueryRe = new RegExp(
      `(?:querySelector(?:All)?|closest|matches|getElementsByClassName|classList\\.(?:contains|add|remove|toggle)|\\$)\\s*\\([^)\\n]{0,160}(?:\\.|['"\`])${esc}(?![A-Za-z0-9_-])`,
    );
    if (directQueryRe.test(codeOnly)) return true;
    const selLiteralRe = new RegExp(
      `['"\`][^'"\`\\n{}]{0,120}\\.${esc}(?![A-Za-z0-9_-])[^'"\`\\n{}]{0,120}['"\`]`,
    );
    if (selLiteralRe.test(codeOnly)) return true;
  }

  return false;
}

const GENERIC_GLOBAL_EXPORTS = new Set([
  "Mvu",
  "mvu",
  "SillyTavern",
  "TavernHelper",
  "tavernHelper",
  "location",
  "name",
  "status",
  "title",
  "onerror",
  "onload",
  "onresize",
  "onscroll",
  "onmessage",
  "console",
  "document",
  "innerHTML",
  "outerHTML",
  "textContent",
  "className",
  "style",
  "value",
  "checked",
  "disabled",
  "dataset",
  "length",
  "prototype",
  "constructor",
  "default",
  "exports",
  "module",
]);

const REMOTE_IMPORT_ONLY_RE = /^\s*(?:\/\/[^\n]*\n|\/\*[\s\S]*?\*\/\s*)*import\s+['"]https?:\/\/[^'"]+['"]\s*;?\s*$/i;
const BRIDGE_CONFIG_API_RE = /(?:["']api["']|\bapi)\s*:\s*["']([A-Za-z_$][\w$]{2,})["']/g;
const DYNAMIC_HOST_ASSIGN_RE = /\b(?:host|window|globalThis|self|top|parent)\s*\[\s*[^\]]+\]\s*=/;
const NAMED_HOST_ASSIGN_RE =
  /\b(?:host|window|globalThis|self|top|parent)\s*(?:\.\s*([A-Za-z_$][\w$]{3,})|\[\s*['"]([A-Za-z_$][\w$]{3,})['"]\s*\])\s*=/g;

function extractExportedBridgeSymbols(script: TheaterTavernHelperScript): string[] {
  const content = script.content ?? "";
  if (!script.enabled || !content.trim() || REMOTE_IMPORT_ONLY_RE.test(content)) {
    return [];
  }
  // Never co-inject pure Zod schema registration scripts as UI bridge companions.
  const isPureSchema =
    PURE_SCHEMA_REGISTER_RE.test(content) ||
    (ZOD_SCHEMA_OBJECT_RE.test(content) &&
      SCHEMA_SCRIPT_NAME_RE.test((script.name ?? "").trim()) &&
      !DYNAMIC_HOST_ASSIGN_RE.test(content));
  if (isPureSchema) {
    return [];
  }

  const codeOnly = stripCssRulesFromScript(content);
  const symbols = new Set<string>();

  // 1. Config-driven bridge engines (e.g. `CFG = { api: "SincerelyYours", ... }; host[bridgeName] = api;`)
  if (DYNAMIC_HOST_ASSIGN_RE.test(codeOnly)) {
    BRIDGE_CONFIG_API_RE.lastIndex = 0;
    let m: RegExpExecArray | null;
    while ((m = BRIDGE_CONFIG_API_RE.exec(codeOnly)) !== null) {
      const apiName = m[1]?.trim();
      if (apiName && !GENERIC_GLOBAL_EXPORTS.has(apiName)) {
        symbols.add(apiName);
        symbols.add(`${apiName}Bridge`);
        symbols.add(`${apiName}Core`);
      }
    }
  }

  // 2. Direct named global/host bridge exports (e.g. `host.FooBridge = api`, `window["FooCore"] = ...`)
  NAMED_HOST_ASSIGN_RE.lastIndex = 0;
  let nm: RegExpExecArray | null;
  while ((nm = NAMED_HOST_ASSIGN_RE.exec(codeOnly)) !== null) {
    const ident = (nm[1] ?? nm[2] ?? "").trim();
    if (!ident || GENERIC_GLOBAL_EXPORTS.has(ident)) continue;
    // Focus on bridge/engine/core/api/store/runtime exports to avoid pulling unrelated helper scripts.
    if (/(?:Bridge|Core|Engine|Api|API|Runtime|Store|State|Manager|Controller|Hub)$/i.test(ident)) {
      symbols.add(ident);
    }
  }

  return Array.from(symbols);
}

/**
 * Resolves companion bridge/engine scripts on the same card whose exported `host`/`window`
 * bridge symbols are referenced by `matchedUiScripts`, returning `[...companions, ...matchedUiScripts]`
 * so variable/bridge engines initialize on the shared sandbox `window` before the UI connects.
 */
function prependCompanionBridgeScripts(
  matchedUiScripts: TheaterTavernHelperScript[],
  allScripts: TheaterTavernHelperScript[],
  seenKeys: Set<string>,
): TheaterTavernHelperScript[] {
  if (matchedUiScripts.length === 0 || allScripts.length <= matchedUiScripts.length) {
    return matchedUiScripts;
  }
  const combinedUiCode = matchedUiScripts
    .map((sc) => stripCssRulesFromScript(sc.content ?? ""))
    .join("\n");
  if (!combinedUiCode.trim()) {
    return matchedUiScripts;
  }

  const companions: TheaterTavernHelperScript[] = [];
  for (const candidate of allScripts) {
    if (!candidate?.enabled || !candidate.content) continue;
    const key = candidate.id || candidate.name;
    if (key && seenKeys.has(key)) continue;

    const exported = extractExportedBridgeSymbols(candidate);
    if (exported.length === 0) continue;

    const isReferenced = exported.some((sym) => {
      if (!combinedUiCode.includes(sym)) return false;
      const re = new RegExp(`(?<![A-Za-z0-9_$])${escapeRegExp(sym)}(?![A-Za-z0-9_$])`);
      return re.test(combinedUiCode);
    });
    if (isReferenced) {
      if (key) seenKeys.add(key);
      companions.push(candidate);
    }
  }

  return companions.length > 0 ? [...companions, ...matchedUiScripts] : matchedUiScripts;
}

const DIALOGUE_BUBBLE_TOKEN_RE =
  /(?:^|[-_])(?:dlg|dialog|dialogue|bubble|speech|utterance|speaker)(?:$|[-_])/i;
const MOUNT_STUB_TOKEN_RE =
  /(?:^|[-_])(?:mount|loader|slot|placeholder|host|shell|widget)(?:$|[-_])/i;
const INTERACTIVE_CONTROL_HTML_RE =
  /<(?:button|input|select|textarea)\b|\brole\s*=\s*["'](?:button|tab|menuitem|switch|checkbox|radio|slider)["']|\btabindex\s*=/i;
const STRUCTURED_PAYLOAD_HTML_RE =
  /<(?:pre|template)\b|<script\b[^>]*type\s*=\s*["']application\/json["']/i;
const ROLE_STATUS_ATTR_RE = /\brole\s*=\s*["']status["']/i;
const DATA_ATTR_PAIR_RE =
  /(?:^|\s)(data-[a-z][a-z0-9_-]{1,})(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'=<>`]+)))?/gi;
const FIRST_OPEN_TAG_RE = /<([a-z][a-z0-9-]*)\b([^>]*)>/i;
const DETAILS_MUTATION_OR_EVENT_RE =
  /\b(?:addEventListener|onclick|onchange|ontoggle|innerHTML|outerHTML|appendChild|insertAdjacentHTML|replaceWith|removeChild|createElement|cloneNode|setAttribute|classList\.(?:contains|add|remove|toggle)|matches|closest)\b|\.on\s*\(/;

function stripHtmlForClassification(html: string): string {
  return (html ?? "")
    .replace(HTML_COMMENT_RE, "")
    .replace(STYLE_BLOCK_RE, "")
    .trim();
}

function extractVisibleTextLength(strippedHtml: string): number {
  return strippedHtml
    .replace(/<[^>]+>/g, " ")
    .replace(/&nbsp;/gi, " ")
    .replace(/\s+/g, " ")
    .trim().length;
}

function outerTagMatchesTokenPattern(strippedHtml: string, tokenRe: RegExp): boolean {
  const firstTag = FIRST_OPEN_TAG_RE.exec(strippedHtml);
  if (!firstTag) return false;
  const attrs = firstTag[2] ?? "";
  if (!attrs) return false;

  const classMatch = CLASS_ATTR_RE.exec(attrs);
  const rawClass = (classMatch?.[1] ?? classMatch?.[2] ?? classMatch?.[3] ?? "").trim();
  if (rawClass) {
    for (const cls of rawClass.split(/\s+/)) {
      if (cls && tokenRe.test(cls)) return true;
    }
  }

  if (attrs.includes("data-") || attrs.includes("DATA-")) {
    DATA_ATTR_PAIR_RE.lastIndex = 0;
    let dm: RegExpExecArray | null;
    while ((dm = DATA_ATTR_PAIR_RE.exec(attrs)) !== null) {
      const attrName = (dm[1] ?? "").trim();
      const attrVal = (dm[2] ?? dm[3] ?? dm[4] ?? "").trim();
      if (attrName && tokenRe.test(attrName)) return true;
      if (attrVal && tokenRe.test(attrVal)) return true;
    }
  }

  return false;
}

/**
 * Returns true when an HTML fragment is a pure-display dialogue/speaker bubble:
 * - Outer element carries a dialogue/speaker token in `class` or `data-*`
 * - Contains NO interactive form/action controls (button, input, select, textarea, `role="button"|"tab"`)
 * - Contains NO structured raw-data payload container (`pre`, `template`, `type="application/json"`)
 * - Carries non-empty visible dialogue text (not an empty mount stub)
 */
export function isPureDisplayDialogueBubbleHtml(html: string): boolean {
  const stripped = stripHtmlForClassification(html);
  if (!stripped || !stripped.includes("<")) return false;
  if (INTERACTIVE_CONTROL_HTML_RE.test(stripped)) return false;
  if (STRUCTURED_PAYLOAD_HTML_RE.test(stripped)) return false;
  if (extractVisibleTextLength(stripped) === 0) return false;
  return outerTagMatchesTokenPattern(stripped, DIALOGUE_BUBBLE_TOKEN_RE);
}

function scriptHasInteractiveDetailsBinding(
  script: TheaterTavernHelperScript,
  tokens: ExtractedHostMountTokens,
): boolean {
  const codeOnly = stripCssRulesFromScript(script.content ?? "");
  if (!codeOnly.trim()) return false;

  const tokenList = [...tokens.dataAttrs, ...tokens.ids, ...tokens.classes];
  if (tokenList.length === 0) return false;

  const lines = codeOnly.split(/\r?\n/);
  let sawAnyTokenRef = false;
  let sawInteractiveRef = false;

  for (let i = 0; i < lines.length; i += 1) {
    const line = lines[i] ?? "";
    const matchedToken = tokenList.find((tok) => line.includes(tok));
    if (!matchedToken) continue;

    // Ignore pure HTML string literals emitting `<details ...>` markup in regex templates.
    if (/<details\b/i.test(line) && !/(?:querySelector|classList|closest|matches|getAttribute|addEventListener|onclick)/i.test(line)) {
      continue;
    }

    sawAnyTokenRef = true;
    const windowText = lines.slice(Math.max(0, i - 1), Math.min(lines.length, i + 5)).join("\n");

    // Detect pure `const x = ...querySelector('...token...'); ...insertBefore(..., x)` anchor pattern.
    const anchorVarMatch =
      /(?:const|let|var)\s+([A-Za-z_$][\w$]*)\s*=\s*[^;\n]*querySelector\s*\([^)\n]*\)/.exec(line);
    if (anchorVarMatch) {
      const varName = anchorVarMatch[1];
      const insertBeforeRe = new RegExp(
        `\\.insertBefore\\s*\\([^,\\n]+,\\s*${escapeRegExp(varName)}\\s*\\)`,
      );
      const varMutateRe = new RegExp(
        `\\b${escapeRegExp(varName)}\\s*(?:\\?\\.)?\\s*(?:addEventListener|onclick|ontoggle|innerHTML|outerHTML|appendChild|insertAdjacentHTML|replaceWith|setAttribute|classList|querySelector|on\\s*\\()`,
      );
      if (insertBeforeRe.test(windowText) && !varMutateRe.test(windowText)) {
        continue;
      }
    }

    if (DETAILS_MUTATION_OR_EVENT_RE.test(windowText)) {
      sawInteractiveRef = true;
      break;
    }
  }

  return sawAnyTokenRef && sawInteractiveRef;
}

/**
 * Determines whether a static HTML slot is eligible for promotion by a multi-role script that is
 * already mounted as a dedicated status bar (`dedicatedStatusScriptIds`).
 *
 * Excludes pure-display dialogue bubbles and `insertBefore`-only `<details>` foldout anchors while
 * admitting:
 *   (a) empty/stub mount containers (<= 80 visible chars, `role="status"`, or mount/loader token),
 *   (b) structured raw-data payload containers (`<pre>`, `<template>`, `<script type="application/json">`),
 *   (c) interactive `<details>` widgets whose matched script actually mutates or binds handlers on them.
 */
export function isEligibleMultiRoleInlineSlotHtml(
  html: string,
  matchedScripts: TheaterTavernHelperScript[],
): boolean {
  const stripped = stripHtmlForClassification(html);
  if (!stripped || !stripped.includes("<")) return false;
  if (isPureDisplayDialogueBubbleHtml(stripped)) return false;

  // (b) Structured raw-data payload container (`<pre>`, `<template>`, JSON script)
  if (STRUCTURED_PAYLOAD_HTML_RE.test(stripped)) {
    return true;
  }

  // (c) `<details>` root: require genuine mutation/event binding rather than an `insertBefore` anchor
  if (/^<details\b/i.test(stripped)) {
    if (INTERACTIVE_CONTROL_HTML_RE.test(stripped)) return true;
    const tokens = extractHostMountTokens(html);
    return matchedScripts.some((sc) => scriptHasInteractiveDetailsBinding(sc, tokens));
  }

  // (a) Empty/stub mount container or explicit interactive controls
  if (INTERACTIVE_CONTROL_HTML_RE.test(stripped)) return true;
  if (ROLE_STATUS_ATTR_RE.test(stripped)) return true;
  if (outerTagMatchesTokenPattern(stripped, MOUNT_STUB_TOKEN_RE)) return true;
  if (extractVisibleTextLength(stripped) <= 80) return true;

  return false;
}

/**
 * Cross-matches static HTML mount tokens against enabled, non-schema `tavernHelperScripts`
 * that both query those tokens and mount/bind interactive UI, automatically prepending any
 * same-card companion bridge/engine scripts referenced by the matched UI scripts.
 */
export function findMatchingInteractiveMountScripts(
  html: string,
  scripts?: TheaterTavernHelperScript[] | null,
): TheaterTavernHelperScript[] {
  if (!html || !html.trim() || !Array.isArray(scripts) || scripts.length === 0) {
    return [];
  }
  if (!isStaticCssOnlyHtmlMarkup(html)) {
    return [];
  }

  const tokens = extractHostMountTokens(html);
  if (
    tokens.dataAttrs.length === 0 &&
    tokens.ids.length === 0 &&
    tokens.classes.length === 0
  ) {
    return [];
  }

  const matched: TheaterTavernHelperScript[] = [];
  const seenKeys = new Set<string>();

  for (const script of scripts) {
    if (!script?.enabled || !script.content) continue;
    const dedupKey = script.id || script.name;
    if (dedupKey && seenKeys.has(dedupKey)) continue;
    const profile = getScriptMountProfile(script);
    if (!profile.eligible) continue;
    if (scriptReferencesToken(profile, tokens)) {
      if (dedupKey) seenKeys.add(dedupKey);
      matched.push(script);
    }
  }

  return prependCompanionBridgeScripts(matched, scripts, seenKeys);
}

function extractSlotHeadAndBody(slotHtml: string): { extraHead: string; bodyHtml: string } {
  const safeRaw = (slotHtml ?? "").replace(/<\/script/gi, "<\\/script");
  const bodyMatch = safeRaw.match(/<body\b[^>]*>([\s\S]*?)<\/body\s*>/i);
  if (!bodyMatch) {
    const cleaned = safeRaw.replace(/<!doctype\b[^>]*>/gi, "").trim();
    return { extraHead: "", bodyHtml: cleaned };
  }
  const headMatch = safeRaw.match(/<head\b[^>]*>([\s\S]*?)<\/head\s*>/i);
  const headPieces: string[] = [];
  if (headMatch) {
    const headContent = headMatch[1] ?? "";
    const styleRe = /<style\b[^>]*>[\s\S]*?<\/style\s*>|<link\b[^>]*rel\s*=\s*["']?stylesheet[^>]*>/gi;
    let m: RegExpExecArray | null;
    while ((m = styleRe.exec(headContent)) !== null) {
      headPieces.push(m[0]);
    }
  }
  return {
    extraHead: headPieces.join("\n"),
    bodyHtml: (bodyMatch[1] ?? "").trim(),
  };
}

function escapeAttrValue(raw: string): string {
  return raw
    .replace(/&/g, "&amp;")
    .replace(/"/g, "&quot;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;");
}

/**
 * Builds a self-contained interactive sandbox HTML document that mounts `slotHtml` UNESCAPED
 * inside `#chat > .mes[mesid] > .mes_text`, runs each matched helper script in isolated
 * scoped `<script>` tags, and emits `character_message_rendered`/`message_rendered` (plus a
 * transient MutationObserver nudge) after script boot so both MutationObserver and render-event
 * scripts mount reliably.
 */
export function buildHostMountSlotWidgetHtml(
  slotHtml: string,
  scripts: TheaterTavernHelperScript[],
  options?: HostMountSlotWidgetOptions,
): string {
  const hasExplicitMessageId =
    typeof options?.messageId === "number" && Number.isFinite(options.messageId);
  const mesId = hasExplicitMessageId
    ? Math.max(0, Math.floor(options!.messageId!))
    : 0;
  const shouldSyncLastMessageId = !options?.isOpening && !hasExplicitMessageId;
  const suppressHostStatusChrome = Boolean(options?.suppressHostStatusChrome);
  const { extraHead, bodyHtml } = extractSlotHeadAndBody(slotHtml);
  const titleMarkup = options?.title
    ? `<title>${escapeAttrValue(options.title)}</title>\n`
    : "";
  const suppressChromeStyleRule = suppressHostStatusChrome
    ? `\n  #chat > .mes > .mes_text[data-elaina-suppress-status-chrome="1"]:has(> [data-elaina-slot-origin="1"]:not([style*="display: none"]):not([style*="display:none"])) > :not([data-elaina-slot-origin="1"]) { display: none !important; }`
    : "";
  const mesTextAttrs = suppressHostStatusChrome
    ? 'class="mes_text" data-elaina-suppress-status-chrome="1"'
    : 'class="mes_text"';
  const slotOriginMarkScript = suppressHostStatusChrome
    ? `<script data-elaina-host-mount-origin-mark="1">
(function () {
  var mesText = document.querySelector("#chat > .mes > .mes_text");
  if (!mesText) return;
  for (var i = 0; i < mesText.children.length; i++) {
    mesText.children[i].setAttribute("data-elaina-slot-origin", "1");
  }
})();
</script>`
    : "";

  const dedupedScripts: TheaterTavernHelperScript[] = [];
  const seenScriptKeys = new Set<string>();
  for (const sc of scripts ?? []) {
    if (!sc?.content) continue;
    const key = sc.id || sc.name;
    if (key && seenScriptKeys.has(key)) continue;
    if (key) seenScriptKeys.add(key);
    dedupedScripts.push(sc);
  }

  const needsNtrPreviewHost = dedupedScripts.some((sc) =>
    sc.content.includes("ntr-hud-preview-host"),
  );
  const previewHostMarkup = needsNtrPreviewHost
    ? '<div id="ntr-hud-preview-host"></div>\n'
    : "";

  const mesIdSyncScript = shouldSyncLastMessageId
    ? `<script data-elaina-host-mount-mesid="1">
(function () {
  if (typeof window.getLastMessageId === "function") {
    try {
      var __lastId = Number(window.getLastMessageId());
      if (Number.isFinite(__lastId) && __lastId >= 0) {
        var __mesEl = document.querySelector("#chat > .mes");
        if (__mesEl) __mesEl.setAttribute("mesid", String(Math.floor(__lastId)));
      }
    } catch (_e) {}
  }
})();
</script>`
    : "";

  const perScriptTags = dedupedScripts
    .map((sc) => {
      const safeCode = transformSessionScriptForScopedAsync(sc.content).replace(
        /<\/script/gi,
        "<\\/script",
      );
      const safeId = JSON.stringify(sc.id || sc.name || "host-mount-slot");
      const safeName = JSON.stringify(sc.name || sc.id || "host-mount-slot");
      const attrId = escapeAttrValue(sc.id || sc.name || "host-mount-slot");
      const attrName = escapeAttrValue(sc.name || sc.id || "host-mount-slot");
      const initialButtons = JSON.stringify(sc.buttons ?? []);
      return `<script data-elaina-host-mount-slot="1" data-script-id="${attrId}" data-script-name="${attrName}">
(function () {
  if (typeof window.__elainaSeedScriptButtons === "function") {
    window.__elainaSeedScriptButtons(${safeId}, ${initialButtons});
  }
  var __scoped = typeof window.__elainaCreateScopedScriptBridge === "function"
    ? window.__elainaCreateScopedScriptBridge(${safeId}, ${safeName})
    : null;
  var TavernHelper = __scoped ? __scoped.TavernHelper : window.TavernHelper;
  var tavernHelper = TavernHelper;
  var getScriptId = __scoped ? __scoped.getScriptId : window.getScriptId;
  var getScriptName = __scoped ? __scoped.getScriptName : window.getScriptName;
  var getScriptInfo = __scoped ? __scoped.getScriptInfo : window.getScriptInfo;
  var getScriptButtons = __scoped ? __scoped.getScriptButtons : window.getScriptButtons;
  var replaceScriptButtons = __scoped ? __scoped.replaceScriptButtons : window.replaceScriptButtons;
  var appendInexistentScriptButtons = __scoped ? __scoped.appendInexistentScriptButtons : window.appendInexistentScriptButtons;
  var updateScriptButtonsWith = __scoped ? __scoped.updateScriptButtonsWith : window.updateScriptButtonsWith;
  var getButtonEvent = __scoped ? __scoped.getButtonEvent : window.getButtonEvent;
  var __elainaName = ${safeName};
  if (!Array.isArray(window.__elainaSlotScriptPromises)) {
    window.__elainaSlotScriptPromises = [];
  }
  try {
    var __p = (async function () {
      ${safeCode}
    })().catch(function (err) {
      console.error("[HostMountSlot] runtime error in", __elainaName, err);
      if (typeof window.__elainaReportScriptError === "function") {
        window.__elainaReportScriptError(__elainaName, err);
      }
    });
    window.__elainaSlotScriptPromises.push(__p);
  } catch (err) {
    console.error("[HostMountSlot] sync error in", __elainaName, err);
    if (typeof window.__elainaReportScriptError === "function") {
      window.__elainaReportScriptError(__elainaName, err);
    }
  }
})();
</script>`;
    })
    .join("\n");

  const bootEventsScript = `<script data-elaina-host-mount-boot="1">
(async function () {
  var promises = Array.isArray(window.__elainaSlotScriptPromises)
    ? window.__elainaSlotScriptPromises
    : [];
  if (promises.length > 0) {
    await Promise.race([
      Promise.allSettled(promises),
      new Promise(function (resolve) { setTimeout(resolve, 120); })
    ]);
  }
  await new Promise(function (resolve) { setTimeout(resolve, 0); });
  var mesEl = document.querySelector("#chat > .mes");
  var resolvedMesId = mesEl ? Number(mesEl.getAttribute("mesid")) : ${mesId};
  if (!Number.isFinite(resolvedMesId) || resolvedMesId < 0) resolvedMesId = ${mesId};
  try {
    if (mesEl) {
      var marker = document.createComment("elaina-slot-boot");
      mesEl.appendChild(marker);
      mesEl.removeChild(marker);
    }
  } catch (_e) {}
  var emitFn =
    typeof window.eventEmit === "function"
      ? window.eventEmit
      : window.eventSource && typeof window.eventSource.emit === "function"
        ? window.eventSource.emit.bind(window.eventSource)
        : window.SillyTavern &&
            typeof window.SillyTavern.getContext === "function" &&
            window.SillyTavern.getContext() &&
            window.SillyTavern.getContext().eventSource &&
            typeof window.SillyTavern.getContext().eventSource.emit === "function"
          ? function () {
              var ctx = window.SillyTavern.getContext();
              return ctx.eventSource.emit.apply(ctx.eventSource, arguments);
            }
          : null;
  if (emitFn) {
    var evTypes =
      window.tavern_events ||
      (window.SillyTavern &&
      typeof window.SillyTavern.getContext === "function" &&
      window.SillyTavern.getContext()
        ? window.SillyTavern.getContext().event_types
        : null) ||
      {};
    var charRendered = evTypes.CHARACTER_MESSAGE_RENDERED || "character_message_rendered";
    var msgRendered = evTypes.MESSAGE_RENDERED || "message_rendered";
    try { emitFn(charRendered, resolvedMesId); } catch (_e) {}
    if (msgRendered !== charRendered) {
      try { emitFn(msgRendered, resolvedMesId); } catch (_e) {}
    }
  }
})();
</script>`;

  return `<!DOCTYPE html>
<html lang="zh-CN">
<head>
<meta charset="UTF-8" />
${titleMarkup}<style>
  html, body { margin: 0; padding: 0; background: transparent; font-family: system-ui, sans-serif; }
  #ntr-hud-preview-host, #chat, #chat .mes, #chat .mes_text { width: 100%; box-sizing: border-box; }${suppressChromeStyleRule}
</style>
${extraHead}
</head>
<body>
${previewHostMarkup}<div id="chat"><div class="mes" mesid="${mesId}" is_user="false" is_system="false"><div ${mesTextAttrs}>${bodyHtml}</div></div></div>
${buildSafeDynamicImportBootstrapScript()}
${mesIdSyncScript}
${slotOriginMarkScript}
${perScriptTags}
${bootEventsScript}
</body>
</html>`;
}

const CSS_AT_GROUP_RE = /^@(?:media|supports|layer|container|scope|document|starting-style)\b/i;
const CSS_SELECTOR_TOKEN_RE = /([.#])([a-zA-Z_-][a-zA-Z0-9_-]*)/g;

/**
 * Extracts `.class` and `#id` selector tokens from injected CSS stylesheets (skipping
 * CSS comments, quoted strings, and declaration bodies) once per `sessionHydrationRevision`
 * for signal-driven static fragment hydration.
 */
export function extractStyleSelectorTokens(styles: string[]): Set<string> {
  const tokens = new Set<string>();
  if (!Array.isArray(styles) || styles.length === 0) return tokens;

  const collectFromSelector = (selector: string) => {
    CSS_SELECTOR_TOKEN_RE.lastIndex = 0;
    let m: RegExpExecArray | null;
    while ((m = CSS_SELECTOR_TOKEN_RE.exec(selector)) !== null) {
      const sigil = m[1];
      const ident = m[2];
      if (!ident) continue;
      const token = `${sigil}${ident}`;
      if (HOST_CONTAINER_STYLE_TOKENS.has(token)) continue;
      tokens.add(token);
    }
  };

  for (const rawCss of styles) {
    if (typeof rawCss !== "string" || !rawCss.trim()) continue;
    const css = rawCss.replace(/\/\*[\s\S]*?\*\//g, "");
    const len = css.length;
    const stack: Array<"at-group" | "decl"> = [];
    let buf = "";
    let i = 0;
    while (i < len) {
      const ch = css[i];
      if (ch === "'" || ch === '"') {
        const quote = ch;
        i += 1;
        while (i < len) {
          if (css[i] === "\\") {
            i += 2;
            continue;
          }
          if (css[i] === quote) {
            i += 1;
            break;
          }
          i += 1;
        }
        buf += " ";
        continue;
      }
      if (ch === "{") {
        const header = buf.trim();
        const insideDecl = stack.includes("decl");
        if (header.startsWith("@")) {
          if (!insideDecl && CSS_AT_GROUP_RE.test(header)) {
            stack.push("at-group");
          } else {
            stack.push("decl");
          }
        } else {
          if (!insideDecl && header) {
            collectFromSelector(header);
          }
          stack.push("decl");
        }
        buf = "";
        i += 1;
        continue;
      }
      if (ch === "}") {
        if (stack.length > 0) stack.pop();
        buf = "";
        i += 1;
        continue;
      }
      if (ch === ";") {
        buf = "";
        i += 1;
        continue;
      }
      buf += ch;
      i += 1;
    }
  }

  return tokens;
}
