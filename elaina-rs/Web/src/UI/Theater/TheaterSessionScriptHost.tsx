import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import type {
  TheaterCharacterCard,
  TheaterPreset,
  TheaterRegexScript,
  TheaterSession,
  TheaterTavernHelperScript,
  TheaterWorldbook,
} from "../../Service/theaterApi";
import type {
  SandboxDiagnosticsSnapshot,
  SandboxSeedContext,
  SandboxSessionHydrationCapability,
  SandboxSessionOverlayState,
} from "../../Sandbox/types";
import {
  broadcastTheaterHostEvent,
  subscribeTheaterHostEvents,
} from "../../Service/theaterBridgeHost";
import { TheaterHtmlWidget, type ExtractedCardHtmlWidget } from "./TheaterHtmlWidget";
import { getTheaterPortalContainer } from "./theaterPortal";

export interface TheaterScriptShortcutItem {
  scriptId: string;
  scriptName: string;
  buttonName: string;
}

export type TheaterFragmentHydrator = (
  fragments: Record<string, string>,
  messageId?: number,
) => Promise<Record<string, string>>;

interface TheaterSessionScriptHostProps {
  sessionId: string | null;
  scripts: TheaterTavernHelperScript[];
  seed: SandboxSeedContext;
  hideInlineBar?: boolean;
  panelExpanded?: boolean;
  onSetPanelExpanded?: (expanded: boolean) => void;
  onScriptShortcutsChange?: (info: {
    buttons: TheaterScriptShortcutItem[];
    hasHostWidget: boolean;
  }) => void;
  onInjectedStylesChange?: (styles: string[]) => void;
  onHydrationCapabilityChange?: (cap: SandboxSessionHydrationCapability) => void;
  onFragmentHydratorReady?: (hydrator: TheaterFragmentHydrator | null) => void;
  onUpdateStatData?: (statData: Record<string, unknown>, merge: boolean) => void;
  onSetMessage?: (messageId: number, message: string, swipeId?: number) => void;
  onCreateMessages?: (
    messages: Array<{ role: "user" | "assistant"; message: string }>,
  ) => void;
  onSendText?: (text: string) => void;
  onSetInput?: (text: string) => void;
  onNotice?: (message: string) => void;
  onSessionUpdated?: (session: TheaterSession) => void;
  onWorldbooksUpdated?: (worldbooks: TheaterWorldbook[]) => void;
  onGlobalVarsUpdated?: (globalVars: Record<string, string>) => void;
  onPresetUpdated?: (preset: TheaterPreset) => void;
  onCardUpdated?: (card: TheaterCharacterCard) => void;
  onGlobalRegexUpdated?: (regexes: TheaterRegexScript[]) => void;
  onTriggerContinue?: (overrideSession?: TheaterSession) => void;
}

const EMPTY_SESSION_OVERLAY_STATE: SandboxSessionOverlayState = {
  hasVisibleUi: false,
  fullViewport: false,
  dragging: false,
  rects: [],
};

/**
 * Builds a CSS `clip-path` matching only the visible floating rectangles inside a viewport-sized
 * session script host iframe so every transparent pixel outside the floating widgets/orbs passes
 * mouse clicks, wheel scrolling, and text selection directly through to the Theater stage below.
 */
export function buildSessionOverlayClipPath(
  overlay: SandboxSessionOverlayState,
  viewportWidth: number,
  viewportHeight: number,
): string {
  if (!overlay.hasVisibleUi) return "inset(100%)";
  if (overlay.fullViewport || overlay.dragging) return "none";
  const rects = overlay.rects ?? [];
  if (rects.length === 0) return "inset(100%)";
  const vw = Math.max(1, Math.round(viewportWidth));
  const vh = Math.max(1, Math.round(viewportHeight));
  if (rects.length === 1) {
    const r = rects[0];
    const left = Math.max(0, Math.min(vw, Math.floor(r.left)));
    const top = Math.max(0, Math.min(vh, Math.floor(r.top)));
    const right = Math.max(left, Math.min(vw, Math.ceil(r.right)));
    const bottom = Math.max(top, Math.min(vh, Math.ceil(r.bottom)));
    return `inset(${top}px ${Math.max(0, vw - right)}px ${Math.max(0, vh - bottom)}px ${left}px round 16px)`;
  }
  const segments = rects.map((r) => {
    const left = Math.max(0, Math.min(vw, Math.floor(r.left)));
    const top = Math.max(0, Math.min(vh, Math.floor(r.top)));
    const right = Math.max(left, Math.min(vw, Math.ceil(r.right)));
    const bottom = Math.max(top, Math.min(vh, Math.ceil(r.bottom)));
    return `M ${left},${top} H ${right} V ${bottom} H ${left} Z`;
  });
  return `path(evenodd, "${segments.join(" ")}")`;
}

function convertNamedImportSpecifiers(specBlock: string): string {
  return specBlock.replace(
    /([A-Za-z_$][\w$]*)\s+as\s+([A-Za-z_$][\w$]*)/g,
    "$1: $2",
  );
}

const MAX_SCRIPT_TRANSFORM_CACHE = 48;
const scriptTransformCache = new Map<string, string>();

function fastScriptHash(raw: string): string {
  // Full-string dual-seed FNV-1a (collision-resistant across arbitrary script lengths).
  let h1 = 2166136261;
  let h2 = 33554467;
  const len = raw.length;
  for (let i = 0; i < len; i++) {
    const c = raw.charCodeAt(i);
    h1 ^= c;
    h1 = Math.imul(h1, 16777619);
    h2 ^= c ^ (i & 0xff);
    h2 = Math.imul(h2, 16777619);
  }
  return `${len}:${(h1 >>> 0).toString(36)}_${(h2 >>> 0).toString(36)}`;
}

const REGEX_PREFIX_KEYWORDS = new Set([
  "return",
  "case",
  "throw",
  "delete",
  "void",
  "typeof",
  "yield",
  "await",
  "in",
  "instanceof",
  "of",
  "new",
  "else",
  "do",
  "export",
  "default",
]);

const CONTROL_PAREN_KEYWORDS = new Set(["if", "while", "for", "with"]);

/**
 * Masks string literals, template literal text chunks, regex literals, and JS comments with unique
 * tokens so ESM `import` / `export` rewrites never corrupt embedded HTML, regexes, or JS snippets.
 */
function maskJsStringsAndComments(source: string): { masked: string; tokens: string[] } {
  const tokens: string[] = [];
  const pushToken = (raw: string, kind: "LIT" | "CMT" = "LIT"): string => {
    const idx = tokens.length;
    tokens.push(raw);
    return `__ELAINA_${kind}_${idx}__`;
  };
  const out: string[] = [];
  const len = source.length;
  let i = 0;
  // Tracks nested `${ ... }` brace depths inside active template literals.
  const templateBraceStack: number[] = [];
  const parenIsControlStack: boolean[] = [];
  let canStartRegex = true;
  let lastIdentWasControl = false;

  const scanTemplateChunk = (startIdx: number, scanFrom: number): number => {
    let j = scanFrom;
    while (j < len) {
      const ch = source[j];
      if (ch === "\\") {
        j += 2;
        continue;
      }
      if (ch === "`") {
        out.push(pushToken(source.slice(startIdx, j + 1)));
        canStartRegex = false;
        lastIdentWasControl = false;
        return j + 1;
      }
      if (ch === "$" && j + 1 < len && source[j + 1] === "{") {
        out.push(pushToken(source.slice(startIdx, j)));
        out.push("${");
        templateBraceStack.push(0);
        canStartRegex = true;
        lastIdentWasControl = false;
        return j + 2;
      }
      j += 1;
    }
    out.push(pushToken(source.slice(startIdx)));
    canStartRegex = false;
    lastIdentWasControl = false;
    return len;
  };

  while (i < len) {
    const ch = source[i];
    const next = i + 1 < len ? source[i + 1] : "";

    // Line comment
    if (ch === "/" && next === "/") {
      let j = i + 2;
      while (j < len && source[j] !== "\n" && source[j] !== "\r") j++;
      out.push(pushToken(source.slice(i, j), "CMT"));
      i = j;
      continue;
    }
    // Block comment
    if (ch === "/" && next === "*") {
      let j = i + 2;
      while (j + 1 < len && !(source[j] === "*" && source[j + 1] === "/")) j++;
      j = j + 1 < len ? j + 2 : len;
      out.push(pushToken(source.slice(i, j), "CMT"));
      i = j;
      continue;
    }
    // Regex literal
    if (ch === "/" && canStartRegex) {
      let j = i + 1;
      let inCharClass = false;
      let closed = false;
      while (j < len) {
        const c = source[j];
        if (c === "\\") {
          if (j + 1 >= len || source[j + 1] === "\n" || source[j + 1] === "\r") break;
          j += 2;
          continue;
        }
        if (c === "\n" || c === "\r") break;
        if (c === "[") {
          inCharClass = true;
          j += 1;
          continue;
        }
        if (c === "]") {
          inCharClass = false;
          j += 1;
          continue;
        }
        if (c === "/" && !inCharClass) {
          j += 1;
          while (j < len && /[A-Za-z]/.test(source[j])) j += 1;
          closed = true;
          break;
        }
        j += 1;
      }
      if (closed) {
        out.push(pushToken(source.slice(i, j)));
        canStartRegex = false;
        lastIdentWasControl = false;
        i = j;
        continue;
      }
    }
    // Single or double quoted string
    if (ch === "'" || ch === '"') {
      const quote = ch;
      let j = i + 1;
      while (j < len) {
        if (source[j] === "\\") {
          j += 2;
          continue;
        }
        if (source[j] === quote || source[j] === "\n") {
          if (source[j] === quote) j += 1;
          break;
        }
        j += 1;
      }
      out.push(pushToken(source.slice(i, j)));
      canStartRegex = false;
      lastIdentWasControl = false;
      i = j;
      continue;
    }
    // Template literal start
    if (ch === "`") {
      i = scanTemplateChunk(i, i + 1);
      continue;
    }
    // Track braces inside template literal `${...}` expressions
    if (templateBraceStack.length > 0) {
      if (ch === "{") {
        templateBraceStack[templateBraceStack.length - 1] += 1;
        out.push(ch);
        canStartRegex = true;
        lastIdentWasControl = false;
        i += 1;
        continue;
      }
      if (ch === "}") {
        const depth = templateBraceStack[templateBraceStack.length - 1];
        if (depth === 0) {
          templateBraceStack.pop();
          out.push("}");
          i = scanTemplateChunk(i + 1, i + 1);
          continue;
        }
        templateBraceStack[templateBraceStack.length - 1] = depth - 1;
        out.push(ch);
        canStartRegex = true;
        lastIdentWasControl = false;
        i += 1;
        continue;
      }
    }

    // Track token state to disambiguate `/` regex literals vs division
    if (/[A-Za-z_$]/.test(ch)) {
      let j = i + 1;
      while (j < len && /[\w$]/.test(source[j])) j += 1;
      const ident = source.slice(i, j);
      out.push(ident);
      lastIdentWasControl = CONTROL_PAREN_KEYWORDS.has(ident);
      canStartRegex = REGEX_PREFIX_KEYWORDS.has(ident);
      i = j;
      continue;
    }
    if (/[0-9]/.test(ch)) {
      let j = i + 1;
      while (j < len && /[\w.]/.test(source[j])) j += 1;
      out.push(source.slice(i, j));
      canStartRegex = false;
      lastIdentWasControl = false;
      i = j;
      continue;
    }
    if (ch === "(") {
      parenIsControlStack.push(lastIdentWasControl);
      lastIdentWasControl = false;
      canStartRegex = true;
    } else if (ch === ")") {
      canStartRegex = parenIsControlStack.pop() ?? false;
      lastIdentWasControl = false;
    } else if (ch === "]") {
      canStartRegex = false;
      lastIdentWasControl = false;
    } else if (ch === "+" && next === "+") {
      out.push("++");
      lastIdentWasControl = false;
      i += 2;
      continue;
    } else if (ch === "-" && next === "-") {
      out.push("--");
      lastIdentWasControl = false;
      i += 2;
      continue;
    } else if (!/\s/.test(ch)) {
      canStartRegex = true;
      lastIdentWasControl = false;
    }

    out.push(ch);
    i += 1;
  }

  return { masked: out.join(""), tokens };
}

function restoreJsStringsAndComments(masked: string, tokens: string[]): string {
  if (tokens.length === 0) return masked;
  return masked.replace(/__ELAINA_(?:LIT|CMT)_(\d+)__/g, (whole, idxStr: string) => {
    const idx = Number(idxStr);
    return Number.isInteger(idx) && idx >= 0 && idx < tokens.length ? tokens[idx] : whole;
  });
}

/**
 * Transforms SillyTavern `tavern_helper` script source containing ES module `import` / `export`
 * syntax (including minified & single-line `;`-chained ESM, comments before `import`, and optional
 * markdown code fences) into valid code runnable inside a per-script scoped async IIFE, routing
 * imports through `window.__elainaSafeDynamicImport`.
 */
export function transformSessionScriptForScopedAsync(rawContent: string): string {
  const raw = rawContent ?? "";
  const cacheKey = fastScriptHash(raw);
  const cached = scriptTransformCache.get(cacheKey);
  if (cached !== undefined) {
    // Refresh LRU order
    scriptTransformCache.delete(cacheKey);
    scriptTransformCache.set(cacheKey, cached);
    return cached;
  }

  let code = raw.trim();
  const fenceMatch = code.match(
    /^```(?:js|javascript|ts|typescript|mjs)?[ \t]*\r?\n([\s\S]*?)\r?\n?```$/i,
  );
  if (fenceMatch) {
    code = fenceMatch[1];
  }
  code = code.replace(/<\/script/gi, "<\\/script");

  const { masked, tokens } = maskJsStringsAndComments(code);
  let transformed = masked;
  let impSeq = 0;

  // Non-consuming statement boundary lookbehind: handles start-of-file, newlines, `;`, `{`, `}`,
  // consecutive single-line `;import...` statements (never eating the `;` needed by the next
  // lookbehind!), and masked comments (`__ELAINA_CMT_N__`) immediately before `import`/`export`.
  const STMT_LEAD = "(?<=^|[\\r\\n;{}])((?:[ \\t]|__ELAINA_CMT_\\d+__)*)";
  const SPEC = "(['\"][^'\"]+['\"]|__ELAINA_LIT_\\d+__)";

  // 1. Default + named: `import def, { a, b as c } from 'url';` or minified `import d,{a as b}from'url';`
  transformed = transformed.replace(
    new RegExp(
      `${STMT_LEAD}import\\s+([A-Za-z_$][\\w$]*)\\s*,\\s*\\{([\\s\\S]*?)\\}\\s*from\\s*${SPEC}[ \\t]*;?`,
      "g",
    ),
    (_m, lead: string, defId: string, named: string, spec: string) => {
      const tmp = `__elainaImp_${impSeq++}`;
      const destruct = convertNamedImportSpecifiers(named);
      return `${lead}const ${tmp} = await __elainaSafeDynamicImport(${spec}); const ${defId} = (${tmp} && "default" in ${tmp}) ? ${tmp}.default : ${tmp}; const {${destruct}} = ${tmp} || {};`;
    },
  );

  // 2. Default + namespace: `import def, * as ns from 'url';` or minified `import d,*as n from'url';`
  transformed = transformed.replace(
    new RegExp(
      `${STMT_LEAD}import\\s+([A-Za-z_$][\\w$]*)\\s*,\\s*\\*\\s*as\\s+([A-Za-z_$][\\w$]*)\\s+from\\s*${SPEC}[ \\t]*;?`,
      "g",
    ),
    (_m, lead: string, defId: string, nsId: string, spec: string) =>
      `${lead}const ${nsId} = await __elainaSafeDynamicImport(${spec}); const ${defId} = (${nsId} && "default" in ${nsId}) ? ${nsId}.default : ${nsId};`,
  );

  // 3. Namespace: `import * as ns from 'url';` or minified `import*as n from'url';`
  transformed = transformed.replace(
    new RegExp(
      `${STMT_LEAD}import\\s*\\*\\s*as\\s+([A-Za-z_$][\\w$]*)\\s+from\\s*${SPEC}[ \\t]*;?`,
      "g",
    ),
    (_m, lead: string, nsId: string, spec: string) =>
      `${lead}const ${nsId} = await __elainaSafeDynamicImport(${spec});`,
  );

  // 4. Named (supports multiline & minified): `import{toDotPath as t}from'url';`
  transformed = transformed.replace(
    new RegExp(
      `${STMT_LEAD}import\\s*\\{([\\s\\S]*?)\\}\\s*from\\s*${SPEC}[ \\t]*;?`,
      "g",
    ),
    (_m, lead: string, named: string, spec: string) => {
      const destruct = convertNamedImportSpecifiers(named);
      return `${lead}const {${destruct}} = (await __elainaSafeDynamicImport(${spec})) || {};`;
    },
  );

  // 5. Default only: `import Foo from 'url';` or minified `import Foo from'url';`
  transformed = transformed.replace(
    new RegExp(
      `${STMT_LEAD}import\\s+([A-Za-z_$][\\w$]*)\\s+from\\s*${SPEC}[ \\t]*;?`,
      "g",
    ),
    (_m, lead: string, defId: string, spec: string) => {
      const tmp = `__elainaImp_${impSeq++}`;
      return `${lead}const ${tmp} = await __elainaSafeDynamicImport(${spec}); const ${defId} = (${tmp} && "default" in ${tmp}) ? ${tmp}.default : ${tmp};`;
    },
  );

  // 6. Side-effect only: `import 'url';` or minified `import'url';`
  transformed = transformed.replace(
    new RegExp(`${STMT_LEAD}import\\s*${SPEC}[ \\t]*;?`, "g"),
    (_m, lead: string, spec: string) => `${lead}await __elainaSafeDynamicImport(${spec});`,
  );

  // 7. Route dynamic `import(...)` expressions through `__elainaSafeDynamicImport(...)` as well
  transformed = transformed.replace(/(?<![.\w$])import\s*\(/g, "__elainaSafeDynamicImport(");

  // 8. Strip top-level ESM `export` keywords & re-exports so declarations execute cleanly inside the async IIFE
  transformed = transformed
    .replace(
      new RegExp(`${STMT_LEAD}export\\s*\\{[\\s\\S]*?\\}\\s*from\\s*${SPEC}[ \\t]*;?`, "g"),
      (_m, lead: string, spec: string) => `${lead}await __elainaSafeDynamicImport(${spec});`,
    )
    .replace(
      new RegExp(
        `${STMT_LEAD}export\\s*\\*(?:\\s*as\\s+[A-Za-z_$][\\w$]*\\s+|\\s*)from\\s*${SPEC}[ \\t]*;?`,
        "g",
      ),
      (_m, lead: string, spec: string) => `${lead}await __elainaSafeDynamicImport(${spec});`,
    )
    .replace(
      new RegExp(
        `${STMT_LEAD}export\\s+default(?:\\s+|(?=[{\\[('"\\+\\-!~\`]|__ELAINA_LIT_\\d+__))`,
        "g",
      ),
      (_m, lead: string) => `${lead}const __elainaDefaultExport_${impSeq++} = `,
    )
    .replace(
      new RegExp(
        `${STMT_LEAD}export\\s+(?=(?:async\\s+function|function|class|const|let|var)\\b)`,
        "g",
      ),
      "$1",
    )
    .replace(
      new RegExp(`${STMT_LEAD}export\\s*\\{[\\s\\S]*?\\}[ \\t]*;?`, "g"),
      "$1",
    );

  code = restoreJsStringsAndComments(transformed, tokens);

  if (scriptTransformCache.size >= MAX_SCRIPT_TRANSFORM_CACHE) {
    const oldest = scriptTransformCache.keys().next().value;
    if (oldest !== undefined) scriptTransformCache.delete(oldest);
  }
  scriptTransformCache.set(cacheKey, code);
  return code;
}

/**
 * Shared sandbox bootstrap defining `window.__elainaSafeDynamicImport` with offline compatibility
 * shims for SillyTavern core (`/scripts/extensions.js`, `/script.js`), `pinia`, `async-wait-until`,
 * `vue`, MVU (`mvu_zod` / `MagVarUpdate`), `zod` / `zod/v4` / `zod/v4/core` (`toDotPath`), and `klona`.
 * Preserves the richer host-installed resolver when already injected by `Sandbox/host.ts`.
 */
export function buildSafeDynamicImportBootstrapScript(): string {
  return `<script data-elaina-session-bootstrap="1">
if (typeof window.__elainaSafeDynamicImport !== "function") {
  window.__elainaSafeDynamicImport = (function () {
    var cachedPinia = null;
    var cachedWaitUntil = null;
    var cachedKlona = null;
    var cachedZodCore = null;

    function getStContext() {
      if (window.SillyTavern && typeof window.SillyTavern.getContext === "function") {
        return window.SillyTavern.getContext() || {};
      }
      return window.SillyTavern || {};
    }

    function makeExtensionsMod() {
      var mod = {
        getContext: getStContext,
        saveMetadata: function () {
          var ctx = getStContext();
          return typeof ctx.saveMetadata === "function" ? ctx.saveMetadata.apply(ctx, arguments) : Promise.resolve(true);
        },
        saveMetadataDebounced: function () {
          var ctx = getStContext();
          return typeof ctx.saveMetadataDebounced === "function" ? ctx.saveMetadataDebounced.apply(ctx, arguments) : undefined;
        },
        saveSettingsDebounced: function () {
          var ctx = getStContext();
          return typeof ctx.saveSettingsDebounced === "function" ? ctx.saveSettingsDebounced.apply(ctx, arguments) : undefined;
        },
        renderExtensionTemplateAsync: async function () { return ""; },
        doExtrasFetch: async function () { return new Response("{}"); },
        modules: [],
      };
      Object.defineProperties(mod, {
        extension_settings: { enumerable: true, get: function () { return getStContext().extensionSettings || {}; } },
        extensionSettings: { enumerable: true, get: function () { return getStContext().extensionSettings || {}; } },
      });
      mod.default = mod;
      return mod;
    }

    function makeScriptMod() {
      var mod = {
        saveSettingsDebounced: function () {
          var ctx = getStContext();
          return typeof ctx.saveSettingsDebounced === "function" ? ctx.saveSettingsDebounced.apply(ctx, arguments) : undefined;
        },
        saveSettings: function () {
          var ctx = getStContext();
          return typeof ctx.saveSettings === "function" ? ctx.saveSettings.apply(ctx, arguments) : Promise.resolve(true);
        },
        saveMetadata: function () {
          var ctx = getStContext();
          return typeof ctx.saveMetadata === "function" ? ctx.saveMetadata.apply(ctx, arguments) : Promise.resolve(true);
        },
        saveMetadataDebounced: function () {
          var ctx = getStContext();
          return typeof ctx.saveMetadataDebounced === "function" ? ctx.saveMetadataDebounced.apply(ctx, arguments) : undefined;
        },
        saveChat: function () {
          var ctx = getStContext();
          return typeof ctx.saveChat === "function" ? ctx.saveChat.apply(ctx, arguments) : Promise.resolve(true);
        },
        saveChatConditional: function () {
          var ctx = getStContext();
          return typeof ctx.saveChat === "function" ? ctx.saveChat.apply(ctx, arguments) : Promise.resolve(true);
        },
        substituteParams: function () {
          var ctx = getStContext();
          return typeof ctx.substituteParams === "function" ? ctx.substituteParams.apply(ctx, arguments) : String(arguments[0] || "");
        },
        substituteParamsExtended: function () {
          var ctx = getStContext();
          return typeof ctx.substituteParams === "function" ? ctx.substituteParams.apply(ctx, arguments) : String(arguments[0] || "");
        },
        generateQuietPrompt: async function (opts) {
          if (window.TavernHelper && typeof window.TavernHelper.generateRaw === "function") {
            return window.TavernHelper.generateRaw(typeof opts === "string" ? { user_input: opts } : opts);
          }
          return "";
        },
        generateRaw: async function (opts) {
          if (window.TavernHelper && typeof window.TavernHelper.generateRaw === "function") {
            return window.TavernHelper.generateRaw(opts);
          }
          return "";
        },
        stopGeneration: function () {
          var ctx = getStContext();
          return typeof ctx.stopGeneration === "function" ? ctx.stopGeneration.apply(ctx, arguments) : Promise.resolve(false);
        },
        reloadCurrentChat: function () {
          var ctx = getStContext();
          return typeof ctx.reloadCurrentChat === "function" ? ctx.reloadCurrentChat.apply(ctx, arguments) : Promise.resolve(true);
        },
        getRequestHeaders: function () {
          var ctx = getStContext();
          return typeof ctx.getRequestHeaders === "function" ? ctx.getRequestHeaders.apply(ctx, arguments) : { "Content-Type": "application/json" };
        },
        getCurrentChatId: function () {
          var ctx = getStContext();
          return typeof ctx.getCurrentChatId === "function" ? ctx.getCurrentChatId.apply(ctx, arguments) : "";
        },
        getContext: getStContext,
      };
      Object.defineProperties(mod, {
        extension_settings: { enumerable: true, get: function () { return getStContext().extensionSettings || {}; } },
        extensionSettings: { enumerable: true, get: function () { return getStContext().extensionSettings || {}; } },
        chat: { enumerable: true, get: function () { return getStContext().chat || []; } },
        characters: { enumerable: true, get: function () { return getStContext().characters || []; } },
        this_chid: { enumerable: true, get: function () { return getStContext().this_chid || 0; } },
        name1: { enumerable: true, get: function () { return getStContext().name1 || ""; } },
        name2: { enumerable: true, get: function () { return getStContext().name2 || ""; } },
        chat_metadata: { enumerable: true, get: function () { return getStContext().chatMetadata || {}; } },
        chatMetadata: { enumerable: true, get: function () { return getStContext().chatMetadata || {}; } },
        power_user: { enumerable: true, get: function () { return getStContext().powerUserSettings || {}; } },
        eventSource: { enumerable: true, get: function () { return getStContext().eventSource; } },
        event_types: { enumerable: true, get: function () { return getStContext().event_types || {}; } },
        online_status: { enumerable: true, get: function () { return getStContext().onlineStatus || "online"; } },
      });
      mod.default = mod;
      return mod;
    }

    function makePiniaMod() {
      var activePinia = null;
      function createPinia() {
        var vue = window.Vue || null;
        var pinia = {
          _s: new Map(),
          _p: [],
          state: vue && typeof vue.ref === "function" ? vue.ref({}) : { value: {} },
          use: function (plugin) { if (typeof plugin === "function") pinia._p.push(plugin); return pinia; },
          install: function (app) {
            activePinia = pinia;
            if (app && typeof app.provide === "function") app.provide("pinia", pinia);
            if (app && app.config && app.config.globalProperties) app.config.globalProperties.$pinia = pinia;
          },
        };
        activePinia = pinia;
        return pinia;
      }
      function defineStore(idOrOptions, setupOrOptions, maybeSetupOptions) {
        var id = typeof idOrOptions === "string" ? idOrOptions : String((idOrOptions && idOrOptions.id) || "default");
        var isSetup = typeof setupOrOptions === "function";
        var options = typeof idOrOptions === "string" ? (isSetup ? (maybeSetupOptions || {}) : (setupOrOptions || {})) : (idOrOptions || {});
        function useStore(pinia) {
          var target = pinia || activePinia || createPinia();
          if (target._s.has(id)) return target._s.get(id);
          var vue = window.Vue || null;
          var store;
          if (isSetup) {
            var res = setupOrOptions() || {};
            store = vue && typeof vue.reactive === "function" ? vue.reactive(res) : res;
          } else {
            var init = typeof options.state === "function" ? (options.state() || {}) : {};
            store = vue && typeof vue.reactive === "function" ? vue.reactive(init) : init;
            var getters = options.getters || {};
            Object.keys(getters).forEach(function (gName) {
              var gFn = getters[gName];
              if (typeof gFn !== "function") return;
              if (vue && typeof vue.computed === "function") {
                var comp = vue.computed(function () { return gFn.call(store, store); });
                Object.defineProperty(store, gName, { enumerable: true, configurable: true, get: function () { return comp.value; } });
              } else {
                Object.defineProperty(store, gName, { enumerable: true, configurable: true, get: function () { return gFn.call(store, store); } });
              }
            });
            var actions = options.actions || {};
            Object.keys(actions).forEach(function (aName) {
              var aFn = actions[aName];
              if (typeof aFn === "function") store[aName] = function () { return aFn.apply(store, arguments); };
            });
          }
          try {
            Object.defineProperty(store, "$id", { value: id, enumerable: false, configurable: true });
            Object.defineProperty(store, "$patch", {
              enumerable: false,
              configurable: true,
              value: function (p) {
                if (typeof p === "function") p(store);
                else if (p && typeof p === "object") Object.assign(store, p);
              },
            });
            Object.defineProperty(store, "$reset", {
              enumerable: false,
              configurable: true,
              value: function () {
                if (!isSetup && typeof options.state === "function") Object.assign(store, options.state() || {});
              },
            });
            Object.defineProperty(store, "$subscribe", { enumerable: false, configurable: true, value: function () { return function () {}; } });
            Object.defineProperty(store, "$onAction", { enumerable: false, configurable: true, value: function () { return function () {}; } });
            Object.defineProperty(store, "$dispose", { enumerable: false, configurable: true, value: function () { target._s.delete(id); } });
            Object.defineProperty(store, "$state", {
              enumerable: false,
              configurable: true,
              get: function () { return store; },
              set: function (v) { if (v && typeof v === "object") Object.assign(store, v); },
            });
          } catch (_e) {}
          target._s.set(id, store);
          return store;
        }
        useStore.$id = id;
        return useStore;
      }
      function storeToRefs(store) {
        var vue = window.Vue || null;
        var out = {};
        if (!store || typeof store !== "object") return out;
        var raw = vue && typeof vue.toRaw === "function" ? vue.toRaw(store) : store;
        Object.keys(raw).forEach(function (k) {
          if (k.charAt(0) === "$" || typeof raw[k] === "function") return;
          if (vue && typeof vue.toRef === "function") out[k] = vue.toRef(store, k);
          else out[k] = { get value() { return store[k]; }, set value(v) { store[k] = v; } };
        });
        return out;
      }
      var mod = {
        createPinia: createPinia,
        defineStore: defineStore,
        storeToRefs: storeToRefs,
        setActivePinia: function (p) { activePinia = p; return p; },
        getActivePinia: function () { return activePinia; },
        acceptHMRUpdate: function () { return function () {}; },
      };
      mod.default = mod;
      return mod;
    }

    function makeWaitUntilMod() {
      function TimeoutError(msg) {
        var e = new Error(msg);
        e.name = "TimeoutError";
        return e;
      }
      async function waitUntil(predicate, optionsOrTimeout, intervalArg) {
        var timeout = 5000;
        var interval = 50;
        if (typeof optionsOrTimeout === "number") {
          timeout = optionsOrTimeout;
          if (typeof intervalArg === "number") interval = intervalArg;
        } else if (optionsOrTimeout && typeof optionsOrTimeout === "object") {
          if (typeof optionsOrTimeout.timeout === "number") timeout = optionsOrTimeout.timeout;
          if (typeof optionsOrTimeout.intervalBetweenAttempts === "number") interval = optionsOrTimeout.intervalBetweenAttempts;
          else if (typeof optionsOrTimeout.interval === "number") interval = optionsOrTimeout.interval;
        }
        var safeInterval = Number.isFinite(interval) && interval > 0 ? Math.max(5, interval) : 50;
        var unlimited = !Number.isFinite(timeout) || timeout <= 0;
        var deadline = unlimited ? Infinity : Date.now() + timeout;
        while (true) {
          var res = await predicate();
          if (res) return res;
          if (!unlimited && Date.now() >= deadline) {
            throw TimeoutError("Timed out after waiting for " + timeout + " ms");
          }
          var waitMs = unlimited ? safeInterval : Math.max(1, Math.min(safeInterval, deadline - Date.now()));
          await new Promise(function (resolve) { setTimeout(resolve, waitMs); });
        }
      }
      return { default: waitUntil, waitUntil: waitUntil, TimeoutError: TimeoutError, WAIT_FOREVER: Infinity };
    }

    return async function (specifier) {
      var raw = String(specifier || "").trim();
      if (!raw) return {};
      if (/(?:^|\\/)scripts\\/extensions\\.js(?:[?#]|$)/i.test(raw)) {
        return makeExtensionsMod();
      }
      if (/(?:^|\\/)script\\.js(?:[?#]|$)/i.test(raw)) {
        return makeScriptMod();
      }
      if (/(?:MagVarUpdate|mvu[_-]?zod|MVU-offline|mvu[_-]?bundle)/i.test(raw)) {
        var regFn =
          typeof window.__elainaRegisterMvuSchema === "function"
            ? window.__elainaRegisterMvuSchema
            : typeof window.registerMvuSchema === "function"
              ? window.registerMvuSchema
              : function () { return true; };
        return {
          default: window.Mvu || {},
          Mvu: window.Mvu || {},
          registerMvuSchema: regFn,
        };
      }
      if (/(?:^|\\/)async-wait-until(?:@[^/]+)?(?:\\/|$|\\+|#|\\?)/i.test(raw)) {
        if (!cachedWaitUntil) cachedWaitUntil = makeWaitUntilMod();
        return cachedWaitUntil;
      }
      if (/(?:^|\\/)pinia(?:@[^/]+)?(?:\\/|$|\\+|#|\\?)/i.test(raw)) {
        if (!cachedPinia) cachedPinia = makePiniaMod();
        return cachedPinia;
      }
      if (/(?:^|\\/)vue(?:@[^/]+)?(?:\\/\\+esm|\\/index\\.js|\\/dist\\/[^/?#]+)?(?:[?#]|$)/i.test(raw)) {
        var vueObj = window.Vue && typeof window.Vue === "object" ? window.Vue : {};
        return Object.assign({ default: vueObj }, vueObj);
      }
      if (/(?:^|\\/)zod(?:@[^/]+)?\\/v4\\/core(?:\\/|$|\\+|#|\\?)/i.test(raw)) {
        if (!cachedZodCore) {
          var toDotPath = function (path) {
            if (!Array.isArray(path) || path.length === 0) return "";
            var out = "";
            for (var i = 0; i < path.length; i++) {
              var seg = path[i];
              var key = seg && typeof seg === "object" && "key" in seg ? seg.key : seg;
              if (typeof key === "number") {
                out += "[" + key + "]";
              } else {
                var s = String(key);
                if (/^[A-Za-z_$][\\w$]*$/.test(s)) {
                  out += (out ? "." : "") + s;
                } else {
                  out += "[" + JSON.stringify(s) + "]";
                }
              }
            }
            return out;
          };
          cachedZodCore = { default: { toDotPath: toDotPath }, toDotPath: toDotPath };
        }
        return cachedZodCore;
      }
      if (/(?:^|\\/)zod(?:@[^/]+)?(?:\\/v4)?(?:\\/\\+esm)?(?:\\/|$|\\+|#|\\?)/i.test(raw)) {
        var zObj = window.z && typeof window.z === "object" ? window.z : {};
        return Object.assign({ default: zObj, z: zObj, zod: zObj }, zObj);
      }
      if (/(?:^|\\/)klona(?:@[^/]+)?(?:\\/(?:full|lite|json))?(?:\\/|$|\\+|#|\\?)/i.test(raw)) {
        if (!cachedKlona) {
          var fallbackClone = function (val, seen) {
            if (val === null || typeof val !== "object") return val;
            if (val instanceof Date) return new Date(val.getTime());
            if (val instanceof RegExp) return new RegExp(val.source, val.flags);
            if (!seen) seen = new WeakMap();
            if (seen.has(val)) return seen.get(val);
            if (Array.isArray(val)) {
              var arr = new Array(val.length);
              seen.set(val, arr);
              for (var i = 0; i < val.length; i++) arr[i] = fallbackClone(val[i], seen);
              return arr;
            }
            if (val instanceof Map) {
              var map = new Map();
              seen.set(val, map);
              val.forEach(function (v, k) { map.set(fallbackClone(k, seen), fallbackClone(v, seen)); });
              return map;
            }
            if (val instanceof Set) {
              var set = new Set();
              seen.set(val, set);
              val.forEach(function (v) { set.add(fallbackClone(v, seen)); });
              return set;
            }
            var copy = {};
            seen.set(val, copy);
            var keys = Object.keys(val);
            for (var j = 0; j < keys.length; j++) {
              var k = keys[j];
              copy[k] = fallbackClone(val[k], seen);
            }
            return copy;
          };
          var klona = function (val) {
            if (val === null || typeof val !== "object") return val;
            if (typeof structuredClone === "function") {
              try {
                return structuredClone(val);
              } catch (_e) {}
            }
            return fallbackClone(val);
          };
          cachedKlona = { default: klona, klona: klona };
        }
        return cachedKlona;
      }
      if (/(?:^|\\/)birpc(?:@[^/]+)?(?:\\/|$|\\+|#|\\?)/i.test(raw)) {
        var noopBirpc = function () { return {}; };
        return {
          default: { createBirpc: noopBirpc, createBirpcGroup: noopBirpc },
          createBirpc: noopBirpc,
          createBirpcGroup: noopBirpc,
        };
      }
      try {
        var target =
          typeof window.__elainaResolveSandboxUrl === "function" && /^https?:\\/\\//i.test(raw)
            ? window.__elainaResolveSandboxUrl(raw)
            : raw;
        return await import(target);
      } catch (e) {
        console.warn("[SessionScriptHost] remote import fallback:", raw, e);
        if (typeof window.__elainaReportScriptError === "function") {
          window.__elainaReportScriptError("dynamicImport:" + raw, e);
        }
        return {};
      }
    };
  })();
}
</script>`;
}

function buildSessionScriptHostHtml(scripts: TheaterTavernHelperScript[]): string {
  // Emit each enabled script in its own `<script>` element so a parse/syntax error in one
  // script never aborts `__elainaSafeDynamicImport` or subsequent sibling scripts.
  const perScriptTags = scripts
    .map((sc) => {
      const safeCode = transformSessionScriptForScopedAsync(sc.content);
      const safeId = JSON.stringify(sc.id);
      const safeName = JSON.stringify(sc.name);
      const initialButtons = JSON.stringify(sc.buttons ?? []);
      const initialInfo = JSON.stringify(typeof sc.info === "string" ? sc.info : "");
      const attrId = sc.id.replace(/[^A-Za-z0-9_-]/g, "_");
      return `<script data-elaina-session-script="${attrId}">
        (function () {
          if (typeof window.__elainaSeedScriptButtons === "function") {
            window.__elainaSeedScriptButtons(${safeId}, ${initialButtons});
          }
          if (typeof window.__elainaSeedScriptInfo === "function") {
            window.__elainaSeedScriptInfo(${safeId}, ${initialInfo});
          }
          var __scoped = typeof window.__elainaCreateScopedScriptBridge === "function"
            ? window.__elainaCreateScopedScriptBridge(${safeId}, ${safeName}, ${initialInfo})
            : null;
          var TavernHelper = __scoped ? __scoped.TavernHelper : window.TavernHelper;
          var tavernHelper = TavernHelper;
          var getScriptId = __scoped ? __scoped.getScriptId : window.getScriptId;
          var getScriptName = __scoped ? __scoped.getScriptName : window.getScriptName;
          var getScriptInfo = __scoped ? __scoped.getScriptInfo : window.getScriptInfo;
          var replaceScriptInfo = __scoped ? __scoped.replaceScriptInfo : window.replaceScriptInfo;
          var getScriptButtons = __scoped ? __scoped.getScriptButtons : window.getScriptButtons;
          var replaceScriptButtons = __scoped ? __scoped.replaceScriptButtons : window.replaceScriptButtons;
          var appendInexistentScriptButtons = __scoped ? __scoped.appendInexistentScriptButtons : window.appendInexistentScriptButtons;
          var updateScriptButtonsWith = __scoped ? __scoped.updateScriptButtonsWith : window.updateScriptButtonsWith;
          var getButtonEvent = __scoped ? __scoped.getButtonEvent : window.getButtonEvent;
          try {
            (async function () {
              ${safeCode}
            })().catch(function (e) {
              console.warn("[SessionScriptHost]", ${safeName}, e);
              if (typeof window.__elainaReportScriptError === "function") {
                window.__elainaReportScriptError(${safeName}, e);
              }
            });
          } catch (e) {
            console.warn("[SessionScriptHost]", ${safeName}, e);
            if (typeof window.__elainaReportScriptError === "function") {
              window.__elainaReportScriptError(${safeName}, e);
            }
          }
        })();
      </script>`;
    })
    .join("\n");

  return `<!DOCTYPE html>
<html lang="zh-CN">
<head>
<meta charset="UTF-8" />
<style>
  html, body { margin: 0; padding: 0; background: transparent; font-family: system-ui, sans-serif; }
  #elaina-script-host-slot { width: 100%; }
</style>
</head>
<body>
<div id="elaina-script-host-slot"></div>
<div id="elaina-st-wi-stub" style="display:none" aria-hidden="true"><div id="wiActivationSettings"></div></div>
<script>
(function () {
  var stub = document.getElementById("elaina-st-wi-stub");
  if (stub && !document.getElementById("world_info_sort_order")) {
    var sel = document.createElement("select");
    sel.id = "world_info_sort_order";
    var opt0 = document.createElement("option");
    opt0.value = "0";
    var opt13 = document.createElement("option");
    opt13.value = "13";
    opt13.selected = true;
    sel.appendChild(opt0);
    sel.appendChild(opt13);
    stub.insertBefore(sel, stub.firstChild);
  }
})();
</script>
${buildSafeDynamicImportBootstrapScript()}
${perScriptTags}
</body>
</html>`;
}

/**
 * Builds a visible sandbox HTML document for host-DOM opening scripts (e.g. `[[GF_OPENING]]`
 * `灰雾开局选角器`) by supplying a real `#chat > .mes[mesid="0"] > .mes_text` container with
 * the marker text and executing the matched `tavernHelperScript` inside the visible iframe.
 */
export function buildHostOpeningScriptWidgetHtml(
  rawMarkerText: string,
  script: TheaterTavernHelperScript,
): string {
  const escapedMarker = rawMarkerText
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;");
  const safeName = JSON.stringify(script.name || script.id || "host-opening");
  const safeId = JSON.stringify(script.id || "host-opening");
  const safeSource = transformSessionScriptForScopedAsync(script.content).replace(
    /<\/script/gi,
    "<\\/script",
  );
  return `<!DOCTYPE html>
<html lang="zh-CN">
<head>
<meta charset="UTF-8" />
<style>
  html, body { margin: 0; padding: 0; background: transparent; font-family: system-ui, sans-serif; }
  #chat, #chat .mes, #chat .mes_text { width: 100%; box-sizing: border-box; }
</style>
</head>
<body>
<div id="chat"><div class="mes" mesid="0" is_user="false"><div class="mes_text">${escapedMarker}</div></div></div>
${buildSafeDynamicImportBootstrapScript()}
<script data-elaina-host-opening="1" data-script-id=${safeId}>
(async function () {
  var __elainaName = ${safeName};
  try {
    ${safeSource}
  } catch (err) {
    console.error("[HostOpeningScript] runtime error in", __elainaName, err);
    if (typeof window.__elainaReportScriptError === "function") {
      window.__elainaReportScriptError(__elainaName, err);
    }
  }
})();
</script>
</body>
</html>`;
}

export interface HostStatusScriptWidgetOptions {
  /** Optional message ID for `.mes[mesid]`; defaults to `0` (and syncs dynamically to latest assistant floor when omitted). */
  messageId?: number;
  /** Optional raw message text/HTML to seed inside `.mes_text`. */
  rawMessageText?: string;
}

/**
 * Builds a visible sandbox HTML document for host-DOM native status bar / HUD scripts
 * (`tavernHelperScripts` without an HTML status regex) by supplying a visible
 * `#chat > .mes[mesid="0"] > .mes_text` container (plus `#ntr-hud-preview-host` when referenced
 * by the script) and executing the transformed script with scoped bridge helpers.
 */
export function buildHostStatusScriptWidgetHtml(
  script: TheaterTavernHelperScript,
  options?: HostStatusScriptWidgetOptions,
): string {
  const mesId =
    typeof options?.messageId === "number" && Number.isFinite(options.messageId)
      ? Math.max(0, Math.floor(options.messageId))
      : 0;
  const hasExplicitMessageId =
    typeof options?.messageId === "number" && Number.isFinite(options.messageId);
  const escapedBody = (options?.rawMessageText ?? "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;");
  const safeName = JSON.stringify(script.name || script.id || "host-status");
  const safeId = JSON.stringify(script.id || "host-status");
  const initialButtons = JSON.stringify(script.buttons ?? []);
  const initialInfo = JSON.stringify(typeof script.info === "string" ? script.info : "");
  const needsNtrPreviewHost = script.content.includes("ntr-hud-preview-host");
  const safeSource = transformSessionScriptForScopedAsync(script.content).replace(
    /<\/script/gi,
    "<\\/script",
  );
  const previewHostMarkup = needsNtrPreviewHost
    ? '<div id="ntr-hud-preview-host"></div>\n'
    : "";
  return `<!DOCTYPE html>
<html lang="zh-CN">
<head>
<meta charset="UTF-8" />
<style>
  html, body { margin: 0; padding: 0; background: transparent; font-family: system-ui, sans-serif; }
  #ntr-hud-preview-host, #chat, #chat .mes, #chat .mes_text { width: 100%; box-sizing: border-box; }
</style>
</head>
<body>
${previewHostMarkup}<div id="chat"><div class="mes" mesid="${mesId}" is_user="false" is_system="false"><div class="mes_text">${escapedBody}</div></div></div>
${buildSafeDynamicImportBootstrapScript()}
<script data-elaina-host-status="1" data-script-id=${safeId}>
(function () {
  if (${!hasExplicitMessageId ? "true" : "false"} && typeof window.getLastMessageId === "function") {
    try {
      var __lastId = Number(window.getLastMessageId());
      if (Number.isFinite(__lastId) && __lastId >= 0) {
        var __mesEl = document.querySelector("#chat > .mes");
        if (__mesEl) __mesEl.setAttribute("mesid", String(Math.floor(__lastId)));
      }
    } catch (_e) {}
  }
  if (typeof window.__elainaSeedScriptButtons === "function") {
    window.__elainaSeedScriptButtons(${safeId}, ${initialButtons});
  }
  if (typeof window.__elainaSeedScriptInfo === "function") {
    window.__elainaSeedScriptInfo(${safeId}, ${initialInfo});
  }
  var __scoped = typeof window.__elainaCreateScopedScriptBridge === "function"
    ? window.__elainaCreateScopedScriptBridge(${safeId}, ${safeName}, ${initialInfo})
    : null;
  var TavernHelper = __scoped ? __scoped.TavernHelper : window.TavernHelper;
  var tavernHelper = TavernHelper;
  var getScriptId = __scoped ? __scoped.getScriptId : window.getScriptId;
  var getScriptName = __scoped ? __scoped.getScriptName : window.getScriptName;
  var getScriptInfo = __scoped ? __scoped.getScriptInfo : window.getScriptInfo;
  var replaceScriptInfo = __scoped ? __scoped.replaceScriptInfo : window.replaceScriptInfo;
  var getScriptButtons = __scoped ? __scoped.getScriptButtons : window.getScriptButtons;
  var replaceScriptButtons = __scoped ? __scoped.replaceScriptButtons : window.replaceScriptButtons;
  var appendInexistentScriptButtons = __scoped ? __scoped.appendInexistentScriptButtons : window.appendInexistentScriptButtons;
  var updateScriptButtonsWith = __scoped ? __scoped.updateScriptButtonsWith : window.updateScriptButtonsWith;
  var getButtonEvent = __scoped ? __scoped.getButtonEvent : window.getButtonEvent;
  var __elainaName = ${safeName};
  try {
    (async function () {
      ${safeSource}
    })().catch(function (err) {
      console.error("[HostStatusScript] runtime error in", __elainaName, err);
      if (typeof window.__elainaReportScriptError === "function") {
        window.__elainaReportScriptError(__elainaName, err);
      }
    });
  } catch (err) {
    console.error("[HostStatusScript] runtime error in", __elainaName, err);
    if (typeof window.__elainaReportScriptError === "function") {
      window.__elainaReportScriptError(__elainaName, err);
    }
  }
})();
</script>
</body>
</html>`;
}

/**
 * Isolated session-level script host for SillyTavern `extensions.tavern_helper` scripts
 * attached to imported character cards or presets (e.g. TRANS-AM kernels & script button bars).
 * Runs strictly inside the cross-origin `elaina-sandbox` iframe — never in the main Tauri origin.
 */
export const TheaterSessionScriptHost: React.FC<TheaterSessionScriptHostProps> = React.memo(
  ({
    sessionId,
    scripts,
    seed,
    hideInlineBar = false,
    panelExpanded: controlledExpanded,
    onSetPanelExpanded,
    onScriptShortcutsChange,
    onInjectedStylesChange,
    onHydrationCapabilityChange,
    onFragmentHydratorReady,
    onUpdateStatData,
    onSetMessage,
    onCreateMessages,
    onSendText,
    onSetInput,
    onNotice,
    onSessionUpdated,
    onWorldbooksUpdated,
    onGlobalVarsUpdated,
    onPresetUpdated,
    onCardUpdated,
    onGlobalRegexUpdated,
    onTriggerContinue,
  }) => {
    const enabledScripts = useMemo(
      () => scripts.filter((s) => s.enabled && s.content.trim().length > 0),
      [scripts],
    );
    const [internalExpanded, setInternalExpanded] = useState(false);
    const panelExpanded =
      typeof controlledExpanded === "boolean" ? controlledExpanded : internalExpanded;
    const setPanelExpanded = (next: boolean | ((v: boolean) => boolean)) => {
      const resolved = typeof next === "function" ? next(panelExpanded) : next;
      if (onSetPanelExpanded) onSetPanelExpanded(resolved);
      else setInternalExpanded(resolved);
    };
    const [deferredMountReady, setDeferredMountReady] = useState(false);
    const [dynamicButtonsByScript, setDynamicButtonsByScript] = useState<
      Record<string, { scriptName: string; buttons: Array<{ name: string; visible: boolean }> }>
    >({});
    const [hostDiagnostics, setHostDiagnostics] = useState<SandboxDiagnosticsSnapshot | null>(null);
    const [diagDetailsOpen, setDiagDetailsOpen] = useState(false);
    const [diagDismissed, setDiagDismissed] = useState(false);
    const [overlayState, setOverlayState] = useState<SandboxSessionOverlayState>(
      EMPTY_SESSION_OVERLAY_STATE,
    );
    const [viewportSize, setViewportSize] = useState<{ w: number; h: number }>(() => ({
      w: typeof window !== "undefined" ? window.innerWidth : 1280,
      h: typeof window !== "undefined" ? window.innerHeight : 800,
    }));

    useEffect(() => {
      if (typeof window === "undefined") return;
      const syncViewport = () => {
        setViewportSize({ w: window.innerWidth, h: window.innerHeight });
      };
      window.addEventListener("resize", syncViewport);
      return () => window.removeEventListener("resize", syncViewport);
    }, []);

    const enabledScriptsKey = useMemo(
      () => enabledScripts.map((s) => `${s.id}:${fastScriptHash(s.content)}`).join("|"),
      [enabledScripts],
    );

    useEffect(() => {
      if (enabledScripts.length === 0) {
        setDeferredMountReady(false);
        return;
      }
      setDeferredMountReady(false);
      let cancelled = false;
      let timerId: number | null = null;
      const rafId = window.requestAnimationFrame(() => {
        timerId = window.setTimeout(() => {
          if (!cancelled) setDeferredMountReady(true);
        }, 0);
      });
      return () => {
        cancelled = true;
        window.cancelAnimationFrame(rafId);
        if (timerId !== null) window.clearTimeout(timerId);
      };
    }, [sessionId, enabledScriptsKey, enabledScripts.length]);

    useEffect(() => {
      setDynamicButtonsByScript({});
      setHostDiagnostics(null);
      setDiagDetailsOpen(false);
      setDiagDismissed(false);
      setOverlayState(EMPTY_SESSION_OVERLAY_STATE);
    }, [sessionId, enabledScriptsKey]);

    useEffect(() => {
      if (!sessionId) return;
      return subscribeTheaterHostEvents((eventName, payload) => {
        if (eventName !== "elaina_script_buttons_updated") return;
        const data = payload as {
          scriptId?: string;
          scriptName?: string;
          buttons?: Array<{ name: string; visible: boolean }>;
        } | null;
        if (!data?.scriptId || !Array.isArray(data.buttons)) return;
        setDynamicButtonsByScript((prev) => ({
          ...prev,
          [data.scriptId!]: {
            scriptName: data.scriptName || data.scriptId!,
            buttons: data.buttons!,
          },
        }));
      }, sessionId);
    }, [sessionId]);

    const visibleButtons = useMemo(() => {
      const out: Array<{ scriptId: string; scriptName: string; buttonName: string }> = [];
      const seen = new Set<string>();
      const pushBtn = (scriptId: string, scriptName: string, buttonName: string) => {
        const trimmed = buttonName.trim();
        if (!trimmed) return;
        const key = `${scriptId}:${trimmed}`;
        if (seen.has(key)) return;
        seen.add(key);
        out.push({ scriptId, scriptName, buttonName: trimmed });
      };
      for (const sc of enabledScripts) {
        const dynamicOverride = dynamicButtonsByScript[sc.id];
        const sourceButtons = dynamicOverride ? dynamicOverride.buttons : (sc.buttons ?? []);
        for (const btn of sourceButtons) {
          if (btn.visible && btn.name.trim()) {
            pushBtn(sc.id, sc.name, btn.name);
          }
        }
      }
      for (const [scriptId, entry] of Object.entries(dynamicButtonsByScript)) {
        if (enabledScripts.some((s) => s.id === scriptId)) continue;
        for (const btn of entry.buttons) {
          if (btn.visible && btn.name.trim()) {
            pushBtn(scriptId, entry.scriptName, btn.name);
          }
        }
      }
      return out;
    }, [enabledScripts, dynamicButtonsByScript]);

    const hostWidget = useMemo<ExtractedCardHtmlWidget | null>(() => {
      if (!deferredMountReady || enabledScripts.length === 0) return null;
      return {
        id: `session_script_host_${sessionId ?? "none"}_${fastScriptHash(enabledScriptsKey)}`,
        name: `会话脚本宿主（${enabledScripts.length} 项）`,
        html: buildSessionScriptHostHtml(enabledScripts),
        isStatusWidget: false,
      };
    }, [deferredMountReady, enabledScripts, enabledScriptsKey, sessionId]);

    const onInjectedStylesChangeRef = useRef(onInjectedStylesChange);
    onInjectedStylesChangeRef.current = onInjectedStylesChange;
    const onHydrationCapabilityChangeRef = useRef(onHydrationCapabilityChange);
    onHydrationCapabilityChangeRef.current = onHydrationCapabilityChange;
    const onFragmentHydratorReadyRef = useRef(onFragmentHydratorReady);
    onFragmentHydratorReadyRef.current = onFragmentHydratorReady;

    const handleSessionInjectedStylesChange = useCallback((styles: string[]) => {
      onInjectedStylesChangeRef.current?.(styles);
    }, []);

    const handleSessionHydrationCapabilityChange = useCallback(
      (cap: SandboxSessionHydrationCapability) => {
        onHydrationCapabilityChangeRef.current?.(cap);
      },
      [],
    );

    const handleSessionFragmentHydratorReady = useCallback(
      (hydrator: TheaterFragmentHydrator | null) => {
        onFragmentHydratorReadyRef.current?.(hydrator);
      },
      [],
    );

    useEffect(() => {
      onScriptShortcutsChange?.({
        buttons: visibleButtons,
        hasHostWidget: Boolean(hostWidget),
      });
    }, [visibleButtons, hostWidget, onScriptShortcutsChange]);

    const hostWidgetId = hostWidget?.id ?? null;
    useEffect(() => {
      if (!hostWidgetId) {
        onInjectedStylesChangeRef.current?.([]);
        onHydrationCapabilityChangeRef.current?.({
          hasDomObserver: false,
          hasRenderListener: false,
          injectedStyleCount: 0,
        });
        onFragmentHydratorReadyRef.current?.(null);
      }
      return () => {
        onInjectedStylesChangeRef.current?.([]);
        onHydrationCapabilityChangeRef.current?.({
          hasDomObserver: false,
          hasRenderListener: false,
          injectedStyleCount: 0,
        });
        onFragmentHydratorReadyRef.current?.(null);
      };
    }, [hostWidgetId]);

    const hostScriptErrors = hostDiagnostics?.scriptErrors ?? [];
    const showDiagPill = !diagDismissed && hostScriptErrors.length > 0;
    const overlayActive = !panelExpanded && overlayState.hasVisibleUi;
    const overlayClipPath = useMemo(
      () =>
        panelExpanded
          ? "none"
          : buildSessionOverlayClipPath(overlayState, viewportSize.w, viewportSize.h),
      [panelExpanded, overlayState, viewportSize.w, viewportSize.h],
    );

    const persistentHostOverlay =
      hostWidget && typeof document !== "undefined"
        ? createPortal(
            <div
              data-testid="theater-session-script-overlay"
              data-overlay-active={panelExpanded || overlayActive ? "1" : "0"}
              className={
                panelExpanded
                  ? "fixed right-4 bottom-16 z-[var(--th-z-drawer,45)] flex h-[min(640px,calc(100vh-120px))] w-[min(460px,calc(100vw-32px))] flex-col overflow-hidden rounded-xl border border-[var(--th-border-strong)] bg-[var(--th-bg-surface)] text-[var(--th-ink-primary)] backdrop-blur-md"
                  : "fixed inset-0 z-[var(--th-z-drawer,45)]"
              }
              style={
                panelExpanded
                  ? { boxShadow: "var(--th-shadow-popover)" }
                  : {
                      opacity: overlayActive ? 1 : 0,
                      pointerEvents: overlayActive ? "auto" : "none",
                      clipPath: overlayClipPath,
                      WebkitClipPath: overlayClipPath,
                    }
              }
            >
              {panelExpanded && (
                <div className="flex shrink-0 items-center justify-between border-b border-[var(--th-border)] bg-[var(--th-bg-subtle)] px-3 py-1.5 text-[11.5px] font-medium text-[var(--th-ink-primary)]">
                  <span>⚙ 会话脚本视口（{enabledScripts.length} 项）</span>
                  <button
                    type="button"
                    onClick={() => setPanelExpanded(false)}
                    className="rounded px-1.5 py-0.5 text-[11px] text-[var(--th-ink-muted)] hover:bg-[var(--th-bg-hover)] hover:text-[var(--th-ink-primary)] cursor-pointer transition-colors"
                  >
                    收起 ✕
                  </button>
                </div>
              )}
              <div className={panelExpanded ? "min-h-0 flex-1 w-full" : "h-full w-full"}>
                <TheaterHtmlWidget
                  sessionId={sessionId}
                  widget={hostWidget}
                  seed={seed}
                  enablePromptReadyHook
                  isSessionScriptHost
                  viewportOverlayMode
                  onSessionInjectedStylesChange={handleSessionInjectedStylesChange}
                  onSessionHydrationCapabilityChange={handleSessionHydrationCapabilityChange}
                  onSessionOverlayStateChange={setOverlayState}
                  onSessionFragmentHydratorReady={handleSessionFragmentHydratorReady}
                  onDiagnosticsChange={setHostDiagnostics}
                  minHeight={1}
                  maxHeight={2000}
                  onUpdateStatData={onUpdateStatData}
                  onSetMessage={onSetMessage}
                  onCreateMessages={onCreateMessages}
                  onSendText={onSendText}
                  onSetInput={onSetInput}
                  onNotice={onNotice}
                  onSessionUpdated={onSessionUpdated}
                  onWorldbooksUpdated={onWorldbooksUpdated}
                  onGlobalVarsUpdated={onGlobalVarsUpdated}
                  onPresetUpdated={onPresetUpdated}
                  onCardUpdated={onCardUpdated}
                  onGlobalRegexUpdated={onGlobalRegexUpdated}
                  onTriggerContinue={onTriggerContinue}
                />
              </div>
            </div>,
            getTheaterPortalContainer(),
          )
        : null;

    if (!hostWidget && !showDiagPill && (hideInlineBar || visibleButtons.length === 0)) return null;

    return (
      <>
        {((!hideInlineBar && visibleButtons.length > 0) || showDiagPill) && (
          <div className="mb-2.5">
            {!hideInlineBar && visibleButtons.length > 0 && (
              <div className="mb-1.5 flex flex-wrap items-center gap-1.5 rounded-lg border border-[var(--th-border)] bg-[var(--th-bg-surface)] px-2.5 py-1.5 text-[11px]">
                <span className="text-[10.5px] font-medium text-[var(--th-ink-muted)]">
                  ⚙ 卡内脚本快捷栏 ({Math.max(enabledScripts.length, visibleButtons.length)})
                </span>
                {visibleButtons.map((btn) => (
                  <button
                    key={`${btn.scriptId}:${btn.buttonName}`}
                    type="button"
                    onClick={() => {
                      const payload = {
                        scriptId: btn.scriptId,
                        button: btn.buttonName,
                      };
                      broadcastTheaterHostEvent(btn.buttonName, payload, undefined, {
                        sessionId,
                      });
                      broadcastTheaterHostEvent(`button_clicked_${btn.buttonName}`, payload, undefined, {
                        sessionId,
                      });
                    }}
                    className="rounded-md border border-[var(--th-border)] bg-[var(--th-bg-elevated)] px-2 py-0.5 text-[10.5px] font-medium text-[var(--th-ink-primary)] hover:border-[var(--th-border-strong)] hover:bg-[var(--th-bg-hover)] cursor-pointer transition-colors"
                    title={`触发脚本「${btn.scriptName}」按钮：${btn.buttonName}`}
                  >
                    {btn.buttonName}
                  </button>
                ))}
                {hostWidget && (
                  <button
                    type="button"
                    onClick={() => setPanelExpanded((v) => !v)}
                    className="ml-auto text-[10px] text-[var(--th-ink-muted)] hover:text-[var(--th-ink-primary)] cursor-pointer"
                  >
                    {panelExpanded ? "隐藏脚本视口 ▴" : "展开脚本视口 ▾"}
                  </button>
                )}
              </div>
            )}
            {showDiagPill && (
              <div className="mb-1.5 rounded-md border border-[var(--th-danger)]/45 bg-[var(--th-danger-soft)] px-2.5 py-1 text-[11px] text-[var(--th-danger)]">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="flex min-w-0 items-center gap-1.5">
                    <span aria-hidden="true">▲</span>
                    <span className="truncate font-medium">
                      会话脚本运行异常（{hostScriptErrors.length} 项）
                    </span>
                    <button
                      type="button"
                      onClick={() => setDiagDetailsOpen((v) => !v)}
                      className="shrink-0 font-medium hover:underline cursor-pointer"
                    >
                      {diagDetailsOpen ? "收起 ▴" : "详情 ▾"}
                    </button>
                  </div>
                  <button
                    type="button"
                    onClick={() => setDiagDismissed(true)}
                    className="shrink-0 text-[10px] opacity-80 hover:opacity-100 cursor-pointer"
                    title="暂时隐藏此异常提示"
                  >
                    忽略
                  </button>
                </div>
                {diagDetailsOpen && (
                  <div className="mt-1 space-y-0.5 border-t border-[var(--th-danger)]/25 pt-1 font-mono text-[10px] leading-[1.45] break-all select-text">
                    {hostScriptErrors.map((err, idx) => (
                      <div key={idx}>{err}</div>
                    ))}
                  </div>
                )}
              </div>
            )}
          </div>
        )}
        {persistentHostOverlay}
      </>
    );
  },
);
