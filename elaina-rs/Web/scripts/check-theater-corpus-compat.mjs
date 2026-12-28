#!/usr/bin/env node
/**
 * Permanent zero-eval SillyTavern real-corpus & synthetic-fixture compatibility regression harness.
 *
 * Tests Elaina Theater's transpiled TypeScript modules (`tavernCompatPipeline.ts`,
 * `theaterRichText.ts`, `scriptCgGallery.ts`, `cardAccentExtractor.ts`, `cardGallery.ts`,
 * `theaterTypography.ts`) against:
 *   1. Built-in synthetic regression fixtures (always executed, including in CI).
 *   2. Every real character card in `Data/Theater/cards/*.json` and preset in
 *      `Data/Theater/presets/*.json` when present locally (gracefully skipped with exit 0 if absent).
 *
 * Usage:
 *   node Web/scripts/check-theater-corpus-compat.mjs           # strict mode (non-zero on failures)
 *   node Web/scripts/check-theater-corpus-compat.mjs --report  # baseline/diagnostic scorecard (exit 0)
 *   node Web/scripts/check-theater-corpus-compat.mjs --json    # machine-readable JSON output
 */
import assert from "node:assert/strict";
import vm from "node:vm";
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  rmSync,
  statSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, relative, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import ts from "typescript";

const args = new Set(process.argv.slice(2));
const reportOnly = args.has("--report") || args.has("--baseline");
const jsonOutput = args.has("--json");
const traceCards = args.has("--trace");

const webRoot = fileURLToPath(new URL("..", import.meta.url));
const repoRoot = resolve(webRoot, "..", "..");
const defaultDataRoot = join(repoRoot, "Data", "Theater");
const dataRoot = process.env.ELAINA_THEATER_DATA_DIR
  ? resolve(process.env.ELAINA_THEATER_DATA_DIR)
  : defaultDataRoot;
const cardsDir = join(dataRoot, "cards");
const presetsDir = join(dataRoot, "presets");

const BRIDGE_PATH = join(webRoot, "src", "Sandbox", "tavernBridge.ts");
const ZOD_SHIM_PATH = join(webRoot, "src", "Sandbox", "zodShim.ts");
const PIPELINE_PATH = join(webRoot, "src", "UI", "Theater", "renderers", "tavernCompatPipeline.ts");

// ── 1. Transitive Zero-Eval TS Module Loader (via ts.transpileModule into mkdtempSync) ──

function createTsLoader() {
  const tempDir = mkdtempSync(join(tmpdir(), "elaina-theater-corpus-compat-"));
  const compiled = new Map(); // absTsPath -> absMjsPath

  const stubTauriCore = join(tempDir, "__stub_tauri_core.mjs");
  writeFileSync(
    stubTauriCore,
    `export function convertFileSrc(p) { return "asset://" + String(p ?? ""); }\n` +
      `export async function invoke() { return null; }\n`,
    "utf8",
  );

  const stubCommandBus = join(tempDir, "__stub_command_bus.mjs");
  writeFileSync(
    stubCommandBus,
    `export const commandBus = {};\n` +
      `export async function dispatchProtocolPayload() { return null; }\n`,
    "utf8",
  );

  const stubReact = join(tempDir, "__stub_react.mjs");
  writeFileSync(
    stubReact,
    `export function createElement() { return null; }\n` +
      `export const Fragment = Symbol("Fragment");\n` +
      `export function useEffect() {}\n` +
      `export function useLayoutEffect() {}\n` +
      `export function useMemo(f) { return f(); }\n` +
      `export function useRef(v) { return { current: v }; }\n` +
      `export function useState(v) { return [typeof v === "function" ? v() : v, () => {}]; }\n` +
      `export function useCallback(f) { return f; }\n` +
      `export function memo(c) { return c; }\n` +
      `export default { createElement, Fragment, useEffect, useLayoutEffect, useMemo, useRef, useState, useCallback, memo };\n`,
    "utf8",
  );

  const stubReactDom = join(tempDir, "__stub_react_dom.mjs");
  writeFileSync(
    stubReactDom,
    `export function createPortal(children) { return children ?? null; }\n` +
      `export default { createPortal };\n`,
    "utf8",
  );

  function resolveLocalTs(fromDir, spec) {
    const base = resolve(fromDir, spec);
    const candidates = [
      base,
      `${base}.ts`,
      `${base}.tsx`,
      `${base}.mjs`,
      join(base, "index.ts"),
      join(base, "index.tsx"),
    ];
    for (const c of candidates) {
      if (existsSync(c) && statSync(c).isFile()) return c;
    }
    return null;
  }

  function compileFile(absPath) {
    const norm = resolve(absPath);
    if (compiled.has(norm)) return compiled.get(norm);

    const rel = relative(join(webRoot, "src"), norm).replace(/\\/g, "/");
    const outPath = join(tempDir, rel.replace(/\.(?:tsx?|mts)$/i, ".mjs"));
    compiled.set(norm, outPath);

    const rawSrc = readFileSync(norm, "utf8");
    const transpiled = ts.transpileModule(rawSrc, {
      fileName: norm,
      compilerOptions: {
        module: ts.ModuleKind.ES2022,
        target: ts.ScriptTarget.ES2022,
        jsx: ts.JsxEmit.React,
        importsNotUsedAsValues: ts.ImportsNotUsedAsValues.Remove,
      },
    }).outputText;

    const fromDir = dirname(norm);
    const outDir = dirname(outPath);
    mkdirSync(outDir, { recursive: true });

    const rewritten = transpiled.replace(
      /(\bfrom\s+|\bimport\s*\(\s*)(['"])([^'"]+)\2/g,
      (full, prefix, quote, spec) => {
        if (spec === "react") {
          const relStub = relative(outDir, stubReact).replace(/\\/g, "/");
          return `${prefix}${quote}${relStub.startsWith(".") ? relStub : `./${relStub}`}${quote}`;
        }
        if (spec === "react-dom") {
          const relStub = relative(outDir, stubReactDom).replace(/\\/g, "/");
          return `${prefix}${quote}${relStub.startsWith(".") ? relStub : `./${relStub}`}${quote}`;
        }
        if (spec === "@tauri-apps/api/core") {
          const relStub = relative(outDir, stubTauriCore).replace(/\\/g, "/");
          return `${prefix}${quote}${relStub.startsWith(".") ? relStub : `./${relStub}`}${quote}`;
        }
        if (spec.endsWith("/commandBus") || spec === "./commandBus") {
          const relStub = relative(outDir, stubCommandBus).replace(/\\/g, "/");
          return `${prefix}${quote}${relStub.startsWith(".") ? relStub : `./${relStub}`}${quote}`;
        }
        if (!spec.startsWith(".")) return full;
        const targetTs = resolveLocalTs(fromDir, spec);
        if (!targetTs) return full;
        const targetMjs = compileFile(targetTs);
        let relMjs = relative(outDir, targetMjs).replace(/\\/g, "/");
        if (!relMjs.startsWith(".")) relMjs = `./${relMjs}`;
        return `${prefix}${quote}${relMjs}${quote}`;
      },
    );

    writeFileSync(outPath, rewritten, "utf8");
    return outPath;
  }

  return {
    tempDir,
    async load(relFromSrc) {
      const absTs = join(webRoot, "src", relFromSrc);
      const mjsPath = compileFile(absTs);
      return import(`${pathToFileURL(mjsPath).href}?t=${Date.now()}`);
    },
    cleanup() {
      rmSync(tempDir, { recursive: true, force: true });
    },
  };
}

// ── 2. Helper Parsers & Matchers (Strictly Zero-Eval) ──

const SENTINEL_RE = /@@ELAINA_TAVERN_WIDGET_\d+@@/;
const RAW_STATUS_OPTION_TAG_RE = /<\/?(?:Status_block|Option_List)\b[^>]*>/gi;
const DETAILS_BLOCK_RE = /<details\b[^>]*>[\s\S]*?<\/details>/gi;
const BOLD_QUOTE_RE = /\*\*(?:“[^”\r\n]{1,300}”|「[^」\r\n]{1,300}」)\*\*/g;
const NEUTRAL_DARK_DIALOGUE_FORBIDDEN = new Set([
  "#f3f4f6",
  "#e5e7eb",
  "#ffffff",
  "#d1d5db",
  "#f9fafb",
  "#f5f5f5",
]);

function parseDisplayRegex(raw) {
  const trimmed = String(raw || "").trim();
  if (!trimmed) return null;
  try {
    if (trimmed.startsWith("/")) {
      const last = trimmed.lastIndexOf("/");
      if (last > 0) {
        const pattern = trimmed.slice(1, last);
        const flags = trimmed.slice(last + 1).replace(/[^gimsuyd]/g, "");
        return new RegExp(pattern, flags || "g");
      }
    }
    return new RegExp(trimmed, "g");
  } catch {
    return null;
  }
}

function detectPipelineMatchCap() {
  try {
    const src = readFileSync(PIPELINE_PATH, "utf8");
    const m = src.match(/maxMatchesPerScript\s*=\s*(\d+)/);
    return m ? Number(m[1]) : 24;
  } catch {
    return 24;
  }
}

function measureDisplayRegexMatches(rawSource, scripts, floorDepth = 0) {
  let maxMatches = 0;
  let maxRuleName = "";
  const capHits = [];
  const cap = detectPipelineMatchCap();

  for (const script of scripts || []) {
    if (!script?.enabled || !script.findRegex?.trim()) continue;
    if (script.promptOnly && !script.markdownOnly) continue;
    if (typeof script.minDepth === "number" && floorDepth < script.minDepth) continue;
    if (typeof script.maxDepth === "number" && floorDepth > script.maxDepth) continue;
    if (script.placement?.length && !script.placement.includes("ai_output")) continue;
    const re = parseDisplayRegex(script.findRegex);
    if (!re) continue;
    try {
      const gFlags = re.flags.includes("g") ? re.flags : `${re.flags}g`;
      const globalRe = new RegExp(re.source, gFlags);
      let count = 0;
      let m;
      while ((m = globalRe.exec(rawSource)) !== null) {
        count += 1;
        if (m[0].length === 0) globalRe.lastIndex += 1;
        if (count > 2000) break;
      }
      if (count > maxMatches) {
        maxMatches = count;
        maxRuleName = script.name || script.id || "";
      }
      if (count > cap) {
        capHits.push({ rule: script.name || script.id, matches: count, cap });
      }
    } catch {
      // ignore malformed regex
    }
  }
  return { maxMatches, maxRuleName, cap, capHits };
}

function inspectDetailsStaticHtml(html) {
  const missingSummary = [];
  const rawFenceInsideDetails = [];
  if (!html || !/<details\b/i.test(html)) return { missingSummary, rawFenceInsideDetails };

  DETAILS_BLOCK_RE.lastIndex = 0;
  let m;
  while ((m = DETAILS_BLOCK_RE.exec(html)) !== null) {
    const block = m[0];
    if (!/<summary\b/i.test(block)) {
      missingSummary.push(block.slice(0, 120));
    }
    if (/```/.test(block)) {
      rawFenceInsideDetails.push(block.slice(0, 120));
    }
  }
  return { missingSummary, rawFenceInsideDetails };
}

function cardHasInitStatHint(card) {
  if ((card.lorebook || []).some((e) => /\[InitVar\]/i.test(e?.name || ""))) return true;
  return (card.regexScripts || []).some((r) => /StatusPlaceHolderImpl/i.test(r?.findRegex || ""));
}

const EXECUTABLE_JS_SCRIPT_TYPES = new Set([
  "",
  "text/javascript",
  "application/javascript",
  "application/ecmascript",
  "text/ecmascript",
  "application/x-javascript",
  "text/x-javascript",
  "text/x-ecmascript",
  "text/jscript",
  "text/livescript",
  "text/javascript1.0",
  "text/javascript1.1",
  "text/javascript1.2",
  "text/javascript1.3",
  "text/javascript1.4",
  "text/javascript1.5",
  "module",
]);

function extractExecutableInlineScriptTags(html) {
  if (!html || typeof html !== "string" || !/<script\b/i.test(html)) return [];
  const out = [];
  const re = /<script\b([^>]*)>([\s\S]*?)<\/script\s*>/gi;
  let m;
  while ((m = re.exec(html)) !== null) {
    const attrs = m[1] || "";
    const body = m[2] || "";
    if (!body.trim()) continue;
    const typeMatch = attrs.match(/\btype\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))/i);
    const rawType = (typeMatch ? (typeMatch[1] ?? typeMatch[2] ?? typeMatch[3] ?? "") : "")
      .trim()
      .toLowerCase()
      .split(";")[0]
      .trim();
    if (!EXECUTABLE_JS_SCRIPT_TYPES.has(rawType)) continue;
    out.push({ isModule: rawType === "module", body });
  }
  return out;
}

function extractInlineScriptsFromHtml(html) {
  return extractExecutableInlineScriptTags(html).map((s) => s.body);
}

// ── 3. Dynamic Bridge & Zod Contract Inspector ──

function inspectBridgeExports() {
  const bridgeSrc = readFileSync(BRIDGE_PATH, "utf8");
  const zodSrc = readFileSync(ZOD_SHIM_PATH, "utf8");

  const winGlobals = new Set();
  for (const m of bridgeSrc.matchAll(/\bwin\.([A-Za-z_$][\w$]*)\s*=/g)) {
    winGlobals.add(m[1]);
  }

  const tavernEvents = new Set();
  const teBlock = bridgeSrc.match(/const\s+tavernEvents\s*=\s*\{([\s\S]*?)\};/);
  if (teBlock) {
    for (const m of teBlock[1].matchAll(/\b([A-Z0-9_]+)\s*:/g)) {
      tavernEvents.add(m[1]);
    }
  }

  const mvuEvents = new Set();
  const meBlock = bridgeSrc.match(/events\s*:\s*\{([\s\S]*?)\},/);
  if (meBlock) {
    for (const m of meBlock[1].matchAll(/\b([A-Z0-9_]+)\s*:/g)) {
      mvuEvents.add(m[1]);
    }
  }

  const mvuMethods = new Set();
  const mvuBlock = bridgeSrc.match(/const\s+rawMvu\s*:\s*Record<string,\s*unknown>\s*=\s*\{([\s\S]*?)\n  \};/);
  if (mvuBlock) {
    for (const m of mvuBlock[1].matchAll(/^\s{4}([A-Za-z_$][\w$]*)\s*[,:]/gm)) {
      mvuMethods.add(m[1]);
    }
  }
  for (const m of bridgeSrc.matchAll(/\brawMvu\.([A-Za-z_$][\w$]*)\s*=/g)) {
    mvuMethods.add(m[1]);
  }

  const stDirect = new Set();
  const stBlock = bridgeSrc.match(/const\s+rawSillyTavern\s*:\s*Record<string,\s*unknown>\s*=\s*\{([\s\S]*?)\n  \};/);
  if (stBlock) {
    for (const m of stBlock[1].matchAll(/^\s{4}(?:get\s+|set\s+)?([A-Za-z_$][\w$]*)\s*(?:[:,(])/gm)) {
      stDirect.add(m[1]);
    }
  }
  const stDefProps = bridgeSrc.match(/Object\.defineProperties\(\s*rawSillyTavern\s*,\s*\{([\s\S]*?)\n  \}\);/);
  if (stDefProps) {
    for (const m of stDefProps[1].matchAll(/^\s{4}([A-Za-z_$][\w$]*)\s*:/gm)) {
      stDirect.add(m[1]);
    }
  }
  for (const m of bridgeSrc.matchAll(/\brawSillyTavern\.([A-Za-z_$][\w$]*)\s*=/g)) {
    stDirect.add(m[1]);
  }

  const stContext = new Set();
  const ctxBlock = bridgeSrc.match(/const\s+ctx\s*:\s*Record<string,\s*unknown>\s*=\s*\{([\s\S]*?)\n    \};/);
  if (ctxBlock) {
    for (const m of ctxBlock[1].matchAll(/^\s{6}(?:get\s+|set\s+)?([A-Za-z_$][\w$]*)\s*(?:[:,(])/gm)) {
      stContext.add(m[1]);
    }
  }
  const ctxDefProps = bridgeSrc.match(/Object\.defineProperties\(\s*ctx\s*,\s*\{([\s\S]*?)\n    \}\);/);
  if (ctxDefProps) {
    for (const m of ctxDefProps[1].matchAll(/^\s{6}([A-Za-z_$][\w$]*)\s*:/gm)) {
      stContext.add(m[1]);
    }
  }

  const thMethods = new Set();
  const thBlock = bridgeSrc.match(/const\s+rawTavernHelper\s*:\s*Record<string,\s*unknown>\s*=\s*\{([\s\S]*?)\n  \};/);
  if (thBlock) {
    for (const m of thBlock[1].matchAll(/^\s{4}([A-Za-z_$][\w$]*)\s*[,:]/gm)) {
      thMethods.add(m[1]);
    }
  }
  for (const m of bridgeSrc.matchAll(/\brawTavernHelper\.([A-Za-z_$][\w$]*)\s*=/g)) {
    thMethods.add(m[1]);
  }

  const zodTop = new Set();
  const zObjBlock = zodSrc.match(/const\s+zObj\s*:\s*Record<string,\s*unknown>\s*=\s*\{([\s\S]*?)\n  \};/);
  if (zObjBlock) {
    for (const m of zObjBlock[1].matchAll(/^\s{4}([A-Za-z_$][\w$]*)\s*[,:]/gm)) {
      zodTop.add(m[1]);
    }
  }
  zodTop.add("z");

  const zodMethods = new Set();
  const schemaBlock =
    zodSrc.match(/Object\.assign\(\s*schema\s*,\s*\{([\s\S]*?)\n  \}\);/) ||
    zodSrc.match(/const\s+schema\s*:\s*ZodLikeSchema<T>\s*=\s*\{([\s\S]*?)\n  \};/);
  if (schemaBlock) {
    for (const m of schemaBlock[1].matchAll(/^\s{4}(?:async\s+)?([A-Za-z_$][\w$]*)\s*(?:<[^>]+>)?\s*\(/gm)) {
      zodMethods.add(m[1]);
    }
  }

  return { winGlobals, thMethods, tavernEvents, mvuEvents, mvuMethods, stDirect, stContext, zodTop, zodMethods };
}

function stripJsCommentsAndStrings(rawCode) {
  if (!rawCode) return "";
  const sf = ts.createSourceFile("audit_chunk.js", rawCode, ts.ScriptTarget.Latest, false, ts.ScriptKind.JS);
  const literalSpans = [];
  const visit = (node) => {
    switch (node.kind) {
      case ts.SyntaxKind.StringLiteral:
      case ts.SyntaxKind.NoSubstitutionTemplateLiteral:
      case ts.SyntaxKind.TemplateHead:
      case ts.SyntaxKind.TemplateMiddle:
      case ts.SyntaxKind.TemplateTail:
      case ts.SyntaxKind.RegularExpressionLiteral:
        literalSpans.push([node.getStart(sf), node.getEnd()]);
        return;
      default:
        ts.forEachChild(node, visit);
    }
  };
  visit(sf);

  let noLiterals = rawCode;
  if (literalSpans.length > 0) {
    literalSpans.sort((a, b) => a[0] - b[0]);
    const parts = [];
    let cursor = 0;
    for (const [start, end] of literalSpans) {
      if (start < cursor) continue;
      parts.push(rawCode.slice(cursor, start));
      parts.push(" ");
      cursor = end;
    }
    parts.push(rawCode.slice(cursor));
    noLiterals = parts.join("");
  }

  // With all string, template static, and regex literals blanked out, remaining `/*...*/` and `//...` are comments.
  return noLiterals
    .replace(/\/\*[\s\S]*?\*\//g, " ")
    .replace(/\/\/[^\r\n]*/g, " ");
}

function auditCorpusApis(cards, presets) {
  const bridge = inspectBridgeExports();
  const bareTracked = [
    "registerMvuSchema", "eventOn", "eventOnce", "eventEmit", "eventEmitAndWait", "eventRemoveListener",
    "eventMakeFirst", "eventMakeLast", "eventClearEvent", "eventClearAll", "eventOnButton", "eventOnWithoutBeingBlocked",
    "waitGlobalInitialized", "errorCatched", "getVariables", "getAllVariables", "replaceVariables",
    "insertOrAssignVariables", "insertVariables", "updateVariablesWith", "deleteVariable",
    "getGlobalVariable", "setGlobalVariable", "getChatMessages", "getChatMessage", "setChatMessage",
    "setChatMessages", "createChatMessages", "deleteChatMessages", "getCurrentMessageId", "getLastMessageId",
    "triggerSlash", "triggerSlashWithResult", "STscript", "generate", "generateRaw",
    "stopGenerationById", "stopAllGeneration", "injectPrompts", "uninjectPrompts",
    "getWorldbook", "replaceWorldbook", "updateWorldbookWith", "createWorldbookEntries", "deleteWorldbookEntries",
    "getCharWorldbookNames", "getWorldbookNames", "getOrCreateChatWorldbook", "getLorebookEntries",
    "setLorebookEntries", "getLorebookSettings", "setLorebookSettings", "getCharLorebooks",
    "getScriptId", "getScriptName", "getScriptInfo", "getScriptButtons", "replaceScriptButtons",
    "appendInexistentScriptButtons", "getButtonEvent", "getLoadedPresetName", "getPreset", "replacePreset",
    "updatePresetWith", "getTavernVersion", "getTavernHelperVersion", "getCharacter", "getCharData",
    "getCurrentPersonaName", "substitudeMacros", "substituteMacros", "substituteParams",
    "playAudio", "pauseAudio", "stopAudio", "getAudioList", "insertAudioList", "replaceAudioList",
  ];

  const missingMap = new Map();
  const coveredSet = new Set();

  function record(key, isCovered, itemId, kind) {
    if (isCovered) {
      coveredSet.add(key);
      return;
    }
    if (!missingMap.has(key)) missingMap.set(key, { key, cards: new Set(), presets: new Set() });
    const entry = missingMap.get(key);
    if (kind === "card") entry.cards.add(itemId);
    else entry.presets.add(itemId);
  }

  for (const [kind, list] of [["card", cards], ["preset", presets]]) {
    for (const item of list) {
      const id = `${item.file} (${item.data.name || "?"})`;
      const jsChunks = [];
      for (const s of item.data.tavernHelperScripts || []) if (s?.content) jsChunks.push(s.content);
      for (const r of item.data.regexScripts || []) {
        for (const c of extractInlineScriptsFromHtml(r?.replaceString)) jsChunks.push(c);
      }
      if (kind === "card") {
        for (const c of extractInlineScriptsFromHtml(item.data.firstMes)) jsChunks.push(c);
        for (const g of item.data.alternateGreetings || []) {
          for (const c of extractInlineScriptsFromHtml(g)) jsChunks.push(c);
        }
      }
      const rawCode = jsChunks.join("\n");
      if (!rawCode.trim()) continue;
      const code = stripJsCommentsAndStrings(rawCode);
      if (!code.trim()) continue;

      // TavernHelper.<X>
      for (const m of code.matchAll(/\bTavernHelper\??\.([A-Za-z_$][\w$]*)/g)) {
        const name = m[1];
        record(`TavernHelper.${name}`, bridge.thMethods.has(name), id, kind);
      }
      // Bare global APIs
      for (const fn of bareTracked) {
        const re = new RegExp(`(?<!\\.)\\b${fn}\\s*\\(`);
        if (re.test(code)) {
          const ok = bridge.winGlobals.has(fn) || (fn === "registerMvuSchema" && bridge.mvuMethods.has("registerMvuSchema"));
          record(`global.${fn}`, ok, id, kind);
        }
      }
      // tavern_events.<X>
      for (const m of code.matchAll(/\btavern_events\??\.([A-Z0-9_]+)\b/g)) {
        record(`tavern_events.${m[1]}`, bridge.tavernEvents.has(m[1]), id, kind);
      }
      // Mvu.events.<X>
      for (const m of code.matchAll(/\bMvu\??\.events\??\.([A-Z0-9_]+)\b/g)) {
        if (m[1] === "XXX") continue; // comment/placeholder in card__349c44b900
        record(`Mvu.events.${m[1]}`, bridge.mvuEvents.has(m[1]), id, kind);
      }
      // Mvu.<X>
      for (const m of code.matchAll(/\bMvu\??\.([A-Za-z_$][\w$]*)/g)) {
        record(`Mvu.${m[1]}`, bridge.mvuMethods.has(m[1]), id, kind);
      }
      // SillyTavern.<X> (direct)
      for (const m of code.matchAll(/\bSillyTavern\??\.([A-Za-z_$][\w$]*)/g)) {
        record(`SillyTavern.${m[1]}`, bridge.stDirect.has(m[1]), id, kind);
      }
      // Zod top-level + key chain methods
      if (/\bz\.(?:object|looseObject|strictObject|string|number|boolean|array|record|coerce)\b/.test(code)) {
        for (const m of code.matchAll(/\bz\.(ZodObject|prettifyError|partialRecord|templateLiteral|NEVER|looseObject|strictObject|discriminatedUnion|nativeEnum|preprocess|coerce|z)\b/g)) {
          record(`z.${m[1]}`, bridge.zodTop.has(m[1]), id, kind);
        }
        for (const m of code.matchAll(/\.(prefault|default|catch|transform|refine|pipe|regex|parseAsync|length|min|max|int)\s*\(/g)) {
          record(`zodSchema.${m[1]}()`, bridge.zodMethods.has(m[1]), id, kind);
        }
      }
    }
  }

  const missing = [...missingMap.values()]
    .map((e) => ({
      api: e.key,
      cards: e.cards.size,
      presets: e.presets.size,
      total: e.cards.size + e.presets.size,
      samples: [...e.cards, ...e.presets].slice(0, 3),
    }))
    .sort((a, b) => b.total - a.total || a.api.localeCompare(b.api));

  return {
    coveredCount: coveredSet.size,
    missingCount: missing.length,
    missing,
  };
}

// ── 4. Synthetic Corpus Fixtures (Always Executed, Including CI) ──

function runSyntheticFixtures(mods) {
  const {
    pipeline,
    rich,
    scriptCg,
    accent,
    gallery,
    typography,
    sessionHost,
    host,
    vendorLoader,
    displayRegex,
    hostMountRouter,
  } = mods;
  const results = [];

  function check(name, fn) {
    try {
      fn();
      results.push({ name, pass: true });
    } catch (err) {
      results.push({ name, pass: false, error: err instanceof Error ? err.message : String(err) });
    }
  }

  // Fixture 1: Chained multi-stage HTML regex (32 child cards wrapped into outer container -> 0 sentinel leaks, 0 truncation)
  check("synthetic:chained_32_match_regex_pipeline", () => {
    const childLines = Array.from({ length: 32 }, (_, i) => `<attr_item>属性${i + 1}: ${10 + i}</attr_item>`).join("\n");
    const raw = `开篇叙述。\n<panel_wrap>\n${childLines}\n</panel_wrap>\n结尾叙述。`;
    const scripts = [
      {
        id: "rx_01",
        name: "01_属性卡片",
        enabled: true,
        markdownOnly: true,
        promptOnly: false,
        placement: ["ai_output"],
        findRegex: "/<attr_item>([^<]+)<\\/attr_item>/g",
        replaceString: `<div class="attr-card" style="padding:4px">$1</div>`,
      },
      {
        id: "rx_02",
        name: "02_主面板容器",
        enabled: true,
        markdownOnly: true,
        promptOnly: false,
        placement: ["ai_output"],
        findRegex: "/<panel_wrap>([\\s\\S]*?)<\\/panel_wrap>/g",
        replaceString: `<style>.panel{display:grid}</style><div class="panel">$1</div>`,
      },
    ];
    const prepared = pipeline.prepareTavernCompatPageContent({ rawSource: raw, scripts, statData: null });
    assert.ok(!SENTINEL_RE.test(prepared.prose), "prose must not contain @@ELAINA_TAVERN_WIDGET_ sentinel");
    for (const w of [...prepared.inlineWidgets, ...prepared.statusWidgets]) {
      assert.ok(!SENTINEL_RE.test(w.html), `widget '${w.name}' leaked @@ELAINA_TAVERN_WIDGET_ sentinel`);
    }
    const allWidgetHtml = prepared.inlineWidgets.map((w) => w.html).join("\n");
    const renderedItems = (allWidgetHtml.match(/class="attr-card"/g) || []).length;
    assert.equal(renderedItems, 32, `expected all 32 regex matches rendered (got ${renderedItems}, cap=${detectPipelineMatchCap()})`);
  });

  // Fixture 2: Unmatched <Status_block>, <Option_List> with header line, <details> without <summary>, fenced ``` inside <details>
  check("synthetic:status_block_option_list_details_clean", () => {
    const raw = [
      "清晨的阳光洒进客厅。",
      "<Status_block>",
      "<details>",
      "```",
      "『旅人的状态』",
      "体力: 100/100",
      "```",
      "</details>",
      "</Status_block>",
      "<HR style=\"FILTER: alpha(opacity=100,finishopacity=0,style=3)\" width=\"100%\" color=#987cb9 SIZE=1>",
      "<Option_List>",
      "旅人的晨间行动参考",
      "1. 下楼吃早餐",
      "2. 在阳台吹风",
      "3. 整理行囊",
      "4. 继续赖床",
      "</Option_List>",
    ].join("\n");
    const prepared = pipeline.prepareTavernCompatPageContent({ rawSource: raw, scripts: [], statData: null });
    assert.ok(!RAW_STATUS_OPTION_TAG_RE.test(prepared.prose), `raw <Status_block>/<Option_List> leaked into prose: ${prepared.prose}`);
    const segs = pipeline.splitTavernProseAndHtmlSegments(prepared.prose);
    for (const seg of segs) {
      if (seg.kind === "html") {
        const d = inspectDetailsStaticHtml(seg.text);
        assert.equal(d.missingSummary.length, 0, "static light HTML <details> must include a <summary>");
        assert.equal(d.rawFenceInsideDetails.length, 0, "static light HTML <details> must not leak raw ``` fence");
      }
    }
    for (const w of prepared.inlineWidgets) {
      if (w.isStaticLightHtml) {
        const d = inspectDetailsStaticHtml(w.html);
        assert.equal(d.missingSummary.length, 0, "static widget <details> must include a <summary>");
        assert.equal(d.rawFenceInsideDetails.length, 0, "static widget <details> must not leak raw ``` fence");
      }
    }
    const sparks = rich.extractTheaterNativeSparks(raw);
    assert.deepEqual(
      sparks,
      ["下楼吃早餐", "在阳台吹风", "整理行囊", "继续赖床"],
      "header-aware <Option_List> sparks must skip title line and keep all 4 numbered options",
    );
  });

  // Fixture 3: Script CG [cg:...] extraction, resolution & cardGallery collection
  check("synthetic:script_cg_resolution_and_gallery", () => {
    const fakeCard = {
      id: "syn_cg_card",
      name: "合成测试角色",
      firstMes: "她微笑着望过来。[cg:艾莉_微笑|晨光中的回眸]",
      alternateGreetings: [],
      lorebook: [],
      regexScripts: [],
      expressionSprites: {},
      tavernHelperScripts: [
        {
          id: "cg_1",
          name: "CG表",
          enabled: true,
          content: `
            const GALLERY = {
              艾莉: {
                shortName: "莉莉",
                accent: "#d4849a",
                poses: {
                  立绘: ["https://example.com/a1.webp"],
                  微笑: ["https://example.com/a2.webp", "https://example.com/a3.webp"],
                },
              },
            };
            const CHAR_ALIASES = { "少女": "艾莉" };
            const POSE_ALIASES = { "笑颜": "微笑" };
          `,
        },
      ],
    };
    const index = scriptCg.extractScriptCgGalleryFromCard(fakeCard);
    assert.ok(index, "must extract script CG gallery");
    assert.equal(index.allAssets.length, 3, "must collect all 3 CG assets");
    const resolved = scriptCg.resolveScriptCgTag("少女_笑颜|晨光中的回眸", index);
    assert.ok(resolved && resolved.urls.length === 2, "must resolve alias char + alias pose");
    const runs = rich.parseTheaterInlineRuns(fakeCard.firstMes);
    assert.ok(runs.some((r) => r.scriptCgTag?.body === "艾莉_微笑|晨光中的回眸"), "parseTheaterInlineRuns must emit scriptCgTag run");
    const items = gallery.collectCardGalleryItems({ card: fakeCard, session: null, localScan: null });
    assert.equal(items.length, 3, "collectCardGalleryItems must include script CG assets");
  });

  // Fixture 4: Bold-wrapped quotes **“...”** and **「...」** must classify as dialogue
  check("synthetic:bold_wrapped_quotes_classify_as_dialogue", () => {
    const sample = `她轻声道：**“你真的决定要走了吗？”**又补充了一句**「别忘了带伞。」**`;
    const runs = rich.parseTheaterInlineRuns(sample);
    const q1 = runs.find((r) => r.text.includes("你真的决定要走了吗"));
    const q2 = runs.find((r) => r.text.includes("别忘了带伞"));
    assert.equal(q1?.semantic, "dialogue", `**“...”** must classify as dialogue, got: ${JSON.stringify(q1)}`);
    assert.equal(q2?.semantic, "dialogue", `**「...」** must classify as dialogue, got: ${JSON.stringify(q2)}`);
  });

  // Fixture 5: Dark-stage dialogue color always distinct from narration & never neutral gray/white
  check("synthetic:dark_stage_dialogue_contrast", () => {
    const baseTypo = typography.createDefaultTypographyConfig();
    const darkHtmlPalette = accent.extractAccentFromHtmlSync({
      cardId: "syn_dark",
      htmlSamples: [`<style>body{background:#121318;color:#e5e7eb}.card{border:1px solid #9ca3af}</style><div class="card">hi</div>`],
    });
    const neutralDark = accent.createNeutralCardAccentPalette(true);
    for (const preset of typography.TYPOGRAPHY_PALETTE_PRESETS) {
      const cfg = typography.applyPalettePreset(baseTypo, preset.id);
      for (const stageTheme of ["nocturne", "adaptive"]) {
        for (const pal of [darkHtmlPalette, neutralDark, null]) {
          if (stageTheme === "adaptive" && !pal?.isDarkCard) continue;
          const eff = typography.resolveEffectiveTavernTypography({
            typography: cfg,
            stageTheme,
            cardAccent: pal,
          });
          const narr = eff.roles.narration.color.toLowerCase();
          const dial = eff.roles.dialogue.color.toLowerCase();
          assert.notEqual(dial, narr, `dark stage (${stageTheme}/${preset.id}) dialogue must differ from narration`);
          assert.ok(
            !NEUTRAL_DARK_DIALOGUE_FORBIDDEN.has(dial),
            `dark stage (${stageTheme}/${preset.id}) dialogue color must not be neutral gray/white: ${dial}`,
          );
        }
      }
    }
  });

  // Fixture 6: Minified chained ESM transform + local `parent` parameter safety + literal preservation
  check("synthetic:session_script_minified_esm_and_local_parent", () => {
    const rawScript = [
      "/* VARIABLE_SCHEMA_INLINE_START */",
      "import{toDotPath as t}from'https://fastly.jsdelivr.net/npm/zod/v4/core/+esm';import{klona as e}from'https://fastly.jsdelivr.net/npm/klona@2.0.6/+esm';",
      "function E(tag, attrs, parent) { if (parent) parent.appendChild(tag); return 'window.parent.document'; }",
      "export const ready = true;",
    ].join("\n");
    const transformed = sessionHost.transformSessionScriptForScopedAsync(rawScript);
    assert.equal(
      host.hasTopLevelEsmSyntax(transformed),
      false,
      "transformed session script must have 0 un-transformed top-level import/export statements",
    );
    const rewritten = host.rewriteLegacyParentDomScript(transformed);
    assert.ok(
      rewritten.includes("function E(tag, attrs, parent)"),
      "local `parent` parameter must not be rewritten to virtualParentWindow",
    );
    assert.ok(
      rewritten.includes("'window.parent.document'"),
      "string literal containing window.parent.document must be preserved verbatim",
    );
    new vm.Script(`(async function () {\n${rewritten}\n})();`, {
      filename: "synthetic:session_script_minified_esm_and_local_parent.js",
    });
  });

  // Fixture 7: Display regex `$'` / `$&` preservation inside `<script>` + `atob` vendor detection
  check("synthetic:display_regex_script_dollars_and_atob_vendors", () => {
    const raw = "<StatusPlaceHolderImpl/>\n后续多行正文\n<UpdateVariable>foo</UpdateVariable>";
    const scripts = [
      {
        id: "rx_dollar_script",
        name: "状态栏脚本美元符",
        enabled: true,
        markdownOnly: true,
        promptOnly: false,
        placement: ["ai_output"],
        findRegex: "/<StatusPlaceHolderImpl\\/>/g",
        replaceString:
          `<div class="sb"></div><script>function esc(s, k){ if (!k || k.charAt(0) === '$' || k.charAt(0) === '_') return ''; return s.replace(/[.*+?^$]/g, '\\\\$&'); }</script>`,
      },
    ];
    const rxRes = displayRegex.runTheaterDisplayRegexScripts(raw, scripts, {
      widgetPolicy: "capture",
      statData: { hp: 100 },
    });
    const allHtml = [...rxRes.inlineWidgets, ...rxRes.statusWidgets].map((w) => w.html).join("\n");
    const scriptTags = extractExecutableInlineScriptTags(allHtml);
    assert.equal(scriptTags.length, 1, "must extract 1 emitted inline <script>");
    const rewritten = host.rewriteLegacyParentDomScript(scriptTags[0].body);
    assert.ok(rewritten.includes("'$'"), "$' inside <script> must not expand trailing prose");
    assert.ok(rewritten.includes("'\\\\$&'"), "$& inside <script> must not expand matched tag");
    new vm.Script(rewritten, { filename: "synthetic:display_regex_script_dollars.js" });

    const innerHtml =
      `<!doctype html><html><body><div id="app"></div>` +
      `<script type="module">import{createPinia}from'https://testingcf.jsdelivr.net/npm/pinia@3.0.4/+esm';` +
      `const A = Vue; $(function(){ const c = _.cloneDeep({ a: 1 }); console.log(A, c); });</script></body></html>`;
    const b64 = Buffer.from(innerHtml, "utf8").toString("base64");
    const outerWrapper = `const bytes = Uint8Array.from(atob('${b64}'), c => c.charCodeAt(0));`;
    const vendors = vendorLoader.detectRequiredVendors("<div></div>", [outerWrapper]);
    assert.ok(vendors.includes("vue"), `expected 'vue' in atob vendors, got: ${JSON.stringify(vendors)}`);
    assert.ok(vendors.includes("jquery"), `expected 'jquery' in atob vendors, got: ${JSON.stringify(vendors)}`);
    assert.ok(vendors.includes("lodash"), `expected 'lodash' in atob vendors, got: ${JSON.stringify(vendors)}`);
  });

  // Fixture 8: Virtual parent document/window shim exposes full Document/Window APIs (createElement,
  // createTextNode, createDocumentFragment, head, body, documentElement, defaultView, etc.) without
  // TypeError: doc.createElement is not a function (regression for 层底状态栏与封面跳页 & corpus cards).
  check("synthetic:virtual_parent_doc_full_document_apis", () => {
    class FakeDocument {
      constructor() {
        this.head = { tagName: "HEAD", children: [], append(...els) { this.children.push(...els); } };
        this.body = { tagName: "BODY", children: [], append(...els) { this.children.push(...els); } };
        this.documentElement = { tagName: "HTML" };
        this.styleSheets = [];
        this.scripts = [];
        this.activeElement = null;
        this._listeners = new Map();
      }
      createElement(tag) {
        if (this !== fakeDoc) throw new TypeError("Illegal invocation");
        return { tagName: String(tag).toUpperCase(), id: "", value: "", addEventListener() {} };
      }
      createTextNode(text) {
        if (this !== fakeDoc) throw new TypeError("Illegal invocation");
        return { nodeType: 3, nodeValue: String(text) };
      }
      createDocumentFragment() {
        if (this !== fakeDoc) throw new TypeError("Illegal invocation");
        return { nodeType: 11, children: [] };
      }
      getElementById(id) {
        if (this !== fakeDoc) throw new TypeError("Illegal invocation");
        return id === "chat" ? { id: "chat" } : null;
      }
      querySelector(sel) {
        if (this !== fakeDoc) throw new TypeError("Illegal invocation");
        return sel === "#chat" ? { id: "chat" } : null;
      }
      querySelectorAll(sel) {
        if (this !== fakeDoc) throw new TypeError("Illegal invocation");
        return sel === ".la-floor" ? [{ className: "la-floor" }] : [];
      }
      addEventListener(type, fn) {
        if (this !== fakeDoc) throw new TypeError("Illegal invocation");
        this._listeners.set(type, fn);
      }
    }
    const fakeDoc = new FakeDocument();
    const fakeWin = {
      setTimeout: (fn) => { fn(); return 1; },
      clearTimeout() {},
      dispatchEvent: () => true,
      parent: { postMessage() {} },
      HTMLDialogElement: function HTMLDialogElement() {},
      SillyTavern: { getContext: () => ({ name1: "旅人" }) },
    };
    const posted = [];
    const { virtualParentDoc, virtualParentWindow } = host.createVirtualParentDomShim(
      fakeDoc,
      fakeWin,
      { post: (m) => posted.push(m) },
    );

    // Exact pattern from `雌小鬼抖m小南凉绝对不会败给腹黑暴力s` (`层底状态栏与封面跳页`) + corpus cards
    const cardScript = `
      let hostWin = window;
      if (window.parent.document) hostWin = window.parent;
      const doc = hostWin.document;
      const div = doc.createElement('div');
      const style = parent.document.createElement('style');
      const topSpan = top.document.createElement('span');
      const txt = window.parent.document.createTextNode('ok');
      const frag = window.top.document.createDocumentFragment();
      doc.head.append(style);
      doc.body.append(div);
      doc.addEventListener('click', () => {});
      const chat = doc.getElementById('chat');
      const sendTa = doc.getElementById('send_textarea');
      const iframes = doc.querySelectorAll('iframe');
      const floors = doc.querySelectorAll('.la-floor');
      const hasDialogProto = Boolean(doc.defaultView.HTMLDialogElement.prototype);
      ({
        isDoc: doc instanceof FakeDocument,
        tags: [div.tagName, style.tagName, topSpan.tagName],
        txtVal: txt.nodeValue,
        fragType: frag.nodeType,
        headLen: doc.head.children.length,
        bodyLen: doc.body.children.length,
        docElTag: doc.documentElement.tagName,
        chatId: chat && chat.id,
        sendTaId: sendTa && sendTa.id,
        iframesLen: iframes.length,
        floorsLen: floors.length,
        hasDialogProto,
        defaultViewSelf: doc.defaultView.document === doc,
      });
    `;
    const rewritten = host.rewriteLegacyParentDomScript(cardScript);
    const sandboxCtx = {
      FakeDocument,
      window: {
        __elainaVirtualParentDoc: virtualParentDoc,
        __elainaVirtualParentWindow: virtualParentWindow,
      },
    };
    const out = new vm.Script(rewritten, { filename: "synthetic:virtual_parent_doc.js" }).runInNewContext(sandboxCtx);
    assert.equal(out.isDoc, true, "virtualParentDoc must be instanceof Document");
    assert.deepEqual([...out.tags], ["DIV", "STYLE", "SPAN"]);
    assert.equal(out.txtVal, "ok");
    assert.equal(out.fragType, 11);
    assert.equal(out.headLen, 1);
    assert.equal(out.bodyLen, 1);
    assert.equal(out.docElTag, "HTML");
    assert.equal(out.chatId, "chat");
    assert.equal(out.sendTaId, "send_textarea");
    assert.equal(out.iframesLen, 0);
    assert.equal(out.floorsLen, 1);
    assert.equal(out.hasDialogProto, true);
    assert.equal(out.defaultViewSelf, true);
    assert.equal(fakeDoc._listeners.has("click"), true);
    assert.equal(posted.length, 0);
  });

  // Fixture 9: HTML-encoded `&amp;&amp;` inside fenced `<script type="module">` (regression for #89 掌中仙)
  // + offline `birpc` ESM shim + non-encoded normal HTML string literal preservation.
  check("synthetic:html_encoded_script_entities_and_birpc_shim", () => {
    const fencedHtml = [
      "```html",
      `<head><script type="module">import 'https://testingcf.jsdelivr.net/npm/birpc/+esm';`,
      `const ok = true &amp;&amp; 1 &lt;= 2; window.__res = ok;</script></head>`,
      "```",
    ].join("\n");
    const unwrapped = displayRegex.unwrapHtmlCodeFence(fencedHtml);
    const tags = extractExecutableInlineScriptTags(unwrapped);
    assert.equal(tags.length, 1);
    assert.ok(tags[0].body.includes("true && 1 <= 2"), "HTML-encoded JS operators must decode cleanly");
    assert.equal(host.isOfflineShimmableModuleSpecifier("https://testingcf.jsdelivr.net/npm/birpc/+esm"), true);
    const esm = host.rewriteOfflineEsmModuleScript(tags[0].body);
    assert.equal(esm.rewritten, true, "birpc side-effect import must rewrite to offline shim");
    new vm.Script(esm.code, { filename: "synthetic:html_encoded_script_birpc.js" });

    // Valid JS string literal containing `&amp;&amp;` must NOT be corrupted
    const untouched = displayRegex.decodeHtmlEncodedJsScript(`const html = "<span>a &amp;&amp; b</span>";`);
    assert.equal(untouched, `const html = "<span>a &amp;&amp; b</span>";`);
  });

  // Fixture 10 (Bundle G): Bare-fenced HTML opening (` ```\n<!doctype html>...``` `) -> 0 prose leak
  // while ordinary non-HTML bare/xml code fences remain untouched prose.
  check("synthetic:bare_fenced_html_opening_zero_prose_leak", () => {
    const bareHtmlOpening = [
      "```",
      "<!doctype html>",
      "<html><head><style>.opening-card{padding:12px;color:#f5efe4}</style></head>",
      "<body><div class=\"opening-card\"><h2>命运之门</h2><button onclick=\"void 0\">进入</button></div></body></html>",
      "```",
    ].join("\n");
    const prepared = pipeline.prepareTavernCompatPageContent({
      rawSource: bareHtmlOpening,
      scripts: [],
      statData: null,
    });
    assert.ok(prepared.inlineWidgets.length >= 1, "bare-fenced <!doctype html> opening must extract into inlineWidgets");
    assert.equal(prepared.prose.trim(), "", `bare-fenced HTML opening must leave 0 prose/fence leak, got: ${JSON.stringify(prepared.prose)}`);
    assert.ok(!prepared.prose.includes("```"), "bare-fenced HTML opening must not leave orphaned ``` fences");

    const plainCodeFence = "普通叙述段落。\n```\nconst a = 1;\nconsole.log(a);\n```\n结尾。";
    const plainPrepared = pipeline.prepareTavernCompatPageContent({
      rawSource: plainCodeFence,
      scripts: [],
      statData: null,
    });
    assert.equal(plainPrepared.inlineWidgets.length, 0, "ordinary JS bare code fence must not be extracted as HTML widget");
    assert.ok(plainPrepared.prose.includes("const a = 1;"), "ordinary JS bare code fence must remain in prose");
  });

  // Fixture 11 (Bundle G): Chained <UpdateVariable> -> downstream HUD slot (為了天下苍生 pattern)
  check("synthetic:chained_update_variable_downstream_hud_slot", () => {
    const raw = [
      "青石阶上微雨初歇。",
      "<UpdateVariable>",
      "<JSONPatch>[{\"op\":\"replace\",\"path\":\"/hp\",\"value\":88}]</JSONPatch>",
      "</UpdateVariable>",
    ].join("\n");
    const scripts = [
      {
        id: "rx_wt_0",
        name: "折叠变量更新并挂载玉简",
        enabled: true,
        markdownOnly: true,
        promptOnly: false,
        placement: ["ai_output"],
        findRegex: "/<UpdateVariable>([\\s\\S]*?)<\\/UpdateVariable>/gi",
        replaceString:
          `<details class="mvu-debug"><summary>变量更新</summary><pre>$1</pre></details><div data-wentian-hud-slot="1"></div>`,
      },
      {
        id: "rx_wt_4",
        name: "渲染问天玉简状态栏",
        enabled: true,
        markdownOnly: true,
        promptOnly: false,
        placement: ["ai_output"],
        minDepth: 0,
        maxDepth: 1,
        findRegex: "/<div\\s+data-wentian-hud-slot=\"1\"><\\/div>/gi",
        replaceString:
          `<style>.wt-hud{padding:10px;background:#161922;color:#f5efe4}</style><div class="wt-hud">问天玉简·体力88</div>`,
      },
    ];
    const depth0 = pipeline.prepareTavernCompatPageContent({
      rawSource: raw,
      scripts,
      statData: { hp: 88 },
      floorDepth: 0,
    });
    const depth0Widgets = [...depth0.inlineWidgets, ...depth0.statusWidgets];
    assert.ok(
      depth0Widgets.some((w) => w.html.includes("问天玉简·体力88")),
      "depth 0 must preserve downstream HUD trigger slot and render 问天玉简 HUD widget",
    );
    assert.ok(!depth0.prose.includes("<UpdateVariable>"), "raw <UpdateVariable> must not leak into prose");
    assert.ok(!depth0.prose.includes("mvu-debug"), "debug <details> wrapper must not leak into prose");
    assert.ok(
      depth0Widgets.every((w) => !w.html.includes("mvu-debug")),
      "debug <details> wrapper must be stripped before downstream HUD renders",
    );

    const depth2 = pipeline.prepareTavernCompatPageContent({
      rawSource: raw,
      scripts,
      statData: { hp: 88 },
      floorDepth: 2,
    });
    assert.equal(depth2.inlineWidgets.length, 0, "depth 2 outside downstream maxDepth=1 must strip UpdateVariable cleanly");
    assert.ok(!depth2.prose.includes("data-wentian-hud-slot"), "depth 2 must not leak unconsumed downstream slot");
  });

  // Fixture 12 (Bundle G): {{format_message_variable::...}} CBS expansion (健仁市 pattern)
  check("synthetic:format_message_variable_cbs_expansion", () => {
    const statData = {
      主角: {
        金钱: [1280, "现金（元）"],
        精力: [0, "当前精力"],
        清醒: [false, "是否清醒"],
      },
      status: {
        location: "健仁市中心",
      },
    };
    const scripts = [
      {
        id: "rx_jrs_bar",
        name: "[界面]金钱精力状态栏",
        enabled: true,
        markdownOnly: true,
        promptOnly: false,
        placement: ["ai_output"],
        findRegex: "/<StatusBar\\/>/gi",
        replaceString:
          `<div class="jrs-bar">` +
          `<span>金:{{format_message_variable::主角.金钱}}</span>` +
          `<span>精:{{format_message_variable::主角/精力}}</span>` +
          `<span>醒:{{get_message_variable::主角.清醒}}</span>` +
          `<span>地:{{getvar::status.location}}</span>` +
          `<span>缺:{{format_message_variable::主角.不存在::未知}}</span>` +
          `</div><script>window.__tpl = "{{format_message_variable::主角.金钱}}";</script>`,
      },
    ];
    const rxRes = displayRegex.runTheaterDisplayRegexScripts("<StatusBar/>", scripts, {
      widgetPolicy: "capture",
      statData,
    });
    const html = [...rxRes.inlineWidgets, ...rxRes.statusWidgets].map((w) => w.html).join("\n");
    assert.ok(html.includes("<span>金:1280</span>"), `must unwrap MVU tuple number, got: ${html}`);
    assert.ok(html.includes("<span>精:0</span>"), `must preserve falsy 0 tuple value, got: ${html}`);
    assert.ok(html.includes("<span>醒:false</span>"), `must preserve falsy false tuple value, got: ${html}`);
    assert.ok(html.includes("<span>地:健仁市中心</span>"), `must expand getvar against statData, got: ${html}`);
    assert.ok(html.includes("<span>缺:未知</span>"), `must apply fallback value for missing path, got: ${html}`);
    assert.ok(
      html.includes('window.__tpl = "{{format_message_variable::主角.金钱}}";'),
      "<script> body must NOT have CBS macros expanded",
    );
  });

  // Fixture 13 (Bundle G): hostMountRouter interactive slot cross-matching (永夜小区 / 清虚门 pattern)
  check("synthetic:host_mount_router_slot_cross_matching", () => {
    const yySlotHtml = `<span class="yy-mount" data-yy-mount="1"></span>`;
    const qxSlotHtml = `<div data-qx-schedule-loader="v3.3-r12"></div>`;
    const helperScripts = [
      {
        id: "th_schema",
        name: "MVU变量结构",
        enabled: true,
        content: `registerMvuSchema(z.object({ hp: z.number() })); const x = document.querySelector('[data-yy-mount]');`,
      },
      {
        id: "th_yy_status",
        name: "永夜状态栏",
        enabled: true,
        content: `
          const mount = document.querySelector('[data-yy-mount="1"]');
          if (mount) {
            mount.innerHTML = '<button class="yy-btn">展开小区地图</button>';
            mount.querySelector('.yy-btn').addEventListener('click', () => triggerSlash('/echo ok'));
          }
        `,
      },
      {
        id: "th_qx_pet",
        name: "清虚门悬浮桌宠前端",
        enabled: true,
        content: `
          const host = document.querySelector('[data-qx-schedule-loader]');
          if (host) {
            const btn = document.createElement('button');
            btn.addEventListener('click', () => {});
            host.appendChild(btn);
          }
        `,
      },
    ];

    const yyTokens = hostMountRouter.extractHostMountTokens(yySlotHtml);
    assert.ok(yyTokens.dataAttrs.includes("data-yy-mount"), "must extract data-yy-mount token");
    assert.ok(yyTokens.classes.includes("yy-mount"), "must extract non-generic yy-mount class");

    const yyMatches = hostMountRouter.findMatchingInteractiveMountScripts(yySlotHtml, helperScripts);
    assert.deepEqual(
      yyMatches.map((s) => s.id),
      ["th_yy_status"],
      "must match ONLY interactive 永夜状态栏 script and exclude pure registerMvuSchema + unrelated scripts",
    );

    const qxMatches = hostMountRouter.findMatchingInteractiveMountScripts(qxSlotHtml, helperScripts);
    assert.deepEqual(
      qxMatches.map((s) => s.id),
      ["th_qx_pet"],
      "must match ONLY 清虚门悬浮桌宠前端 for data-qx-schedule-loader slot",
    );

    const builtDoc = hostMountRouter.buildHostMountSlotWidgetHtml(yySlotHtml, yyMatches, {
      messageId: 3,
      title: "永夜状态栏",
    });
    assert.ok(builtDoc.includes('id="chat"') && builtDoc.includes('mesid="3"'), "built slot doc must include #chat + mesid");
    assert.ok(builtDoc.includes('data-yy-mount="1"'), "built slot doc must embed slotHtml unescaped");
    assert.ok(builtDoc.includes("展开小区地图"), "built slot doc must include matched helper script");
  });

  // Fixture 14: Floating position:fixed Bento dock + dynamic head <style> vh rewrite + Shadow DOM health
  check("synthetic:floating_fixed_bento_dock_health_and_vh_rewrite", () => {
    const dynamicCss =
      ".bento-flyout{max-height:min(62vh,580px);}" +
      ".bento-isl-body{max-height:min(54dvh,470px);}" +
      ".bento-map-stage{height:min(460px,50vh);min-height:330px;}" +
      "#bento-map-modal{height:100dvh !important;}";
    const rewritten = host.rewriteViewportHeightUnitsInCss(dynamicCss);
    assert.ok(!/\b(?:62|50)vh\b/i.test(rewritten), `must rewrite vh inside min(): ${rewritten}`);
    assert.ok(!/\b(?:54|100)dvh\b/i.test(rewritten), `must rewrite dvh inside min()/!important: ${rewritten}`);
    assert.ok(
      rewritten.includes("calc(var(--elaina-stage-vh, 620px) * 0.62)") &&
        rewritten.includes("calc(var(--elaina-stage-vh, 620px) * 0.54)") &&
        rewritten.includes("calc(var(--elaina-stage-vh, 620px) * 0.5)") &&
        rewritten.includes("var(--elaina-stage-vh, 620px) !important"),
      `unexpected rewritten vh CSS: ${rewritten}`,
    );

    // Minimal DOM stub verifying measureSandboxHealth & measureFloatingFixedShellNeededHeight
    // recognize body-appended position:fixed docks + upward absolute flyouts + open Shadow DOM
    // even when #elaina-sandbox-root itself is emptied (height 0).
    const prevWindow = globalThis.window;
    const prevDocument = globalThis.document;
    const prevHTMLElement = globalThis.HTMLElement;
    const prevElement = globalThis.Element;
    const prevNode = globalThis.Node;
    try {
      class StubNode {
        constructor() {
          this.parentElement = null;
          this.children = [];
          this.isConnected = true;
        }
        appendChild(child) {
          child.parentElement = this;
          this.children.push(child);
          return child;
        }
      }
      class StubElement extends StubNode {
        constructor(tagName, opts = {}) {
          super();
          this.tagName = tagName.toUpperCase();
          this.id = opts.id || "";
          this.hidden = Boolean(opts.hidden);
          this.attrs = { ...(opts.attrs || {}) };
          this.style = { ...(opts.inlineStyle || {}) };
          this._cs = {
            display: "block",
            visibility: "visible",
            opacity: "1",
            position: "static",
            overflowY: "visible",
            pointerEvents: "auto",
            bottom: "auto",
            top: "auto",
            paddingTop: "0px",
            paddingBottom: "0px",
            ...(opts.cs || {}),
          };
          this._rect = opts.rect || { top: 0, bottom: 0, left: 0, right: 0, width: 0, height: 0 };
          this.scrollHeight = opts.scrollHeight ?? Math.max(0, this._rect.height);
          this.clientHeight = opts.clientHeight ?? Math.max(0, this._rect.height);
          this.innerText = opts.text || "";
          this.textContent = opts.text || "";
          this.shadowRoot = opts.shadowRoot || null;
        }
        getAttribute(name) {
          return Object.prototype.hasOwnProperty.call(this.attrs, name) ? this.attrs[name] : null;
        }
        closest(sel) {
          if (sel === "[data-elaina-hydrate-stage='1']") {
            let cur = this;
            while (cur) {
              if (cur.getAttribute?.("data-elaina-hydrate-stage") === "1") return cur;
              cur = cur.parentElement;
            }
          }
          return null;
        }
        querySelector(sel) {
          const all = this.querySelectorAll(sel);
          return all[0] || null;
        }
        querySelectorAll(sel) {
          const out = [];
          const walk = (node) => {
            for (const c of node.children || []) {
              if (sel === "[data-elaina-error-banner='1']" && c.getAttribute("data-elaina-error-banner") === "1") {
                out.push(c);
              } else if (sel.includes("button") && ["BUTTON", "CANVAS", "SVG", "IMG", "INPUT"].includes(c.tagName)) {
                out.push(c);
              }
              walk(c);
            }
          };
          walk(this);
          return out;
        }
        getBoundingClientRect() {
          return this._rect;
        }
      }

      globalThis.Node = StubNode;
      globalThis.Element = StubElement;
      globalThis.HTMLElement = StubElement;

      const body = new StubElement("body", { rect: { top: 0, bottom: 0, left: 0, right: 900, width: 900, height: 0 }, scrollHeight: 0 });
      const sandboxRoot = new StubElement("div", { id: "elaina-sandbox-root", rect: { top: 0, bottom: 0, left: 0, right: 900, width: 900, height: 0 }, scrollHeight: 0 });
      const dock = new StubElement("div", {
        id: "bento-dock",
        cs: { position: "fixed", bottom: "12px", overflowY: "visible" },
        rect: { top: 116, bottom: 168, left: 20, right: 880, width: 860, height: 52 },
        text: "状态栏 地图 互动",
      });
      const mapBtn = new StubElement("button", {
        rect: { top: 124, bottom: 156, left: 30, right: 110, width: 80, height: 32 },
        text: "地图",
      });
      dock.appendChild(mapBtn);
      body.appendChild(sandboxRoot);
      body.appendChild(dock);

      globalThis.document = {
        body,
        getElementById: (id) => (id === "elaina-sandbox-root" ? sandboxRoot : null),
      };
      globalThis.window = {
        innerWidth: 900,
        innerHeight: 180,
        getComputedStyle: (el) => el._cs,
      };

      const emptyDiag = {
        getSnapshot: () => ({
          missingApis: [],
          failedUrls: [],
          scriptErrors: [],
          loadedVendors: [],
          tauriLeakDetected: false,
        }),
      };

      // 1) Collapsed fixed dock on body with emptied #elaina-sandbox-root must NOT report emptyRender!
      const collapsedHealth = host.measureSandboxHealth(sandboxRoot, emptyDiag, "settled");
      assert.equal(collapsedHealth.emptyRender, false, `Fixed dock must not trip emptyRender: ${JSON.stringify(collapsedHealth)}`);
      assert.ok(collapsedHealth.visibleElements >= 1, `Expected visibleElements>=1, got ${JSON.stringify(collapsedHealth)}`);
      assert.ok(collapsedHealth.rootHeight >= 52, `Expected rootHeight>=52, got ${JSON.stringify(collapsedHealth)}`);
      const collapsedNeeded = host.measureFloatingFixedShellNeededHeight(sandboxRoot, 0);
      assert.ok(collapsedNeeded >= 76 && collapsedNeeded <= 110, `Collapsed dock height should stay compact, got ${collapsedNeeded}`);

      // 2) Expanded upward absolute flyout (rect.top < 0 in 180px frame) must expand cleanly!
      const flyout = new StubElement("div", {
        cs: { position: "absolute", overflowY: "hidden" },
        rect: { top: -372, bottom: 108, left: 20, right: 880, width: 860, height: 480 },
        text: "2.5D 实景地图",
      });
      dock.appendChild(flyout);
      const expandedNeeded = host.measureFloatingFixedShellNeededHeight(sandboxRoot, 0);
      assert.ok(expandedNeeded >= 560 && expandedNeeded <= 590, `Expanded upward flyout must measure full span (~568px), got ${expandedNeeded}`);

      // 3) Collapsing flyout shrinks back immediately!
      dock.children = [mapBtn];
      const reCollapsedNeeded = host.measureFloatingFixedShellNeededHeight(sandboxRoot, 0);
      assert.equal(reCollapsedNeeded, collapsedNeeded, `Re-collapsed height must return to ${collapsedNeeded}, got ${reCollapsedNeeded}`);

      // 4) Shadow DOM host with empty light DOM must NOT trip emptyRender!
      body.children = [sandboxRoot];
      const shadowBtn = new StubElement("button", {
        rect: { top: 8, bottom: 44, left: 8, right: 120, width: 112, height: 36 },
        text: "Shadow Control",
      });
      const shadowRoot = { children: [shadowBtn], textContent: "Shadow Bento Status" };
      const shadowHost = new StubElement("bento-shadow-widget", {
        rect: { top: 0, bottom: 64, left: 0, right: 320, width: 320, height: 64 },
        shadowRoot,
      });
      sandboxRoot.appendChild(shadowHost);
      const shadowHealth = host.measureSandboxHealth(sandboxRoot, emptyDiag, "settled");
      assert.equal(shadowHealth.emptyRender, false, `Shadow DOM widget must not trip emptyRender: ${JSON.stringify(shadowHealth)}`);
      assert.ok(shadowHealth.visibleElements >= 1 && shadowHealth.textLen > 0, `Shadow DOM metrics missing: ${JSON.stringify(shadowHealth)}`);
    } finally {
      globalThis.window = prevWindow;
      globalThis.document = prevDocument;
      globalThis.HTMLElement = prevHTMLElement;
      globalThis.Element = prevElement;
      globalThis.Node = prevNode;
    }
  });

  return results;
}

// ── 5. Full Real-Corpus Regression Runner (All 69 Cards + 9 Presets) ──

function runRealCorpusChecks(mods, cards, presets) {
  const {
    pipeline,
    rich,
    scriptCg,
    accent,
    gallery,
    typography,
    sessionHost,
    host,
    vendorLoader,
    displayRegex,
    hostMountRouter,
  } = mods;
  const baseTypo = typography.createDefaultTypographyConfig();

  const metrics = {
    cardsScanned: cards.length,
    presetsScanned: presets.length,
    openingsScanned: 0,
    maxMatchesPerScript: 0,
    maxMatchesCard: "",
    maxMatchesRule: "",
    pipelineMatchCap: detectPipelineMatchCap(),
    failures: {
      sentinelLeaks: [],
      rawStatusOptionTagLeaks: [],
      detailsWithoutSummary: [],
      rawFenceInStaticDetails: [],
      regexMatchCapHits: [],
      unresolvedScriptCg: [],
      boldQuoteNotDialogue: [],
      darkStageDialogueContrast: [],
      runtimeErrors: [],
      sessionScriptSyntaxOrEsm: [],
      inlineScriptSyntaxOrVendor: [],
    },
    warnings: {
      authorSyntaxWarnings: [],
    },
    stats: {
      scriptCgCards: 0,
      scriptCgTagsTotal: 0,
      scriptCgTagsResolved: 0,
      boldQuoteSpansChecked: 0,
      darkAccentCardsDetected: 0,
      galleryItemsCollectedTotal: 0,
      sessionScriptsChecked: 0,
      inlineScriptsChecked: 0,
      atobWidgetsChecked: 0,
      xiamingStatusbarVendors: [],
    },
  };

  let xiamingCardPresent = false;
  let xiamingStatusbarVerified = false;

  for (const { file, data: card } of cards) {
    const cardLabel = `${file} (${card.name || "?"})`;
    if (traceCards) process.stderr.write(`[trace] card ${cardLabel}\n`);
    const openings = [];
    if (typeof card.firstMes === "string" && card.firstMes.trim()) {
      openings.push({ idx: 0, label: "firstMes", text: card.firstMes });
    }
    for (let i = 0; i < (card.alternateGreetings || []).length; i++) {
      const g = card.alternateGreetings[i];
      if (typeof g === "string" && g.trim()) {
        openings.push({ idx: i + 1, label: `alt[${i}]`, text: g });
      }
    }

    const cgIndex = scriptCg.extractScriptCgGalleryFromCard(card);
    if (cgIndex) metrics.stats.scriptCgCards += 1;

    try {
      const gItems = gallery.collectCardGalleryItems({ card, session: null, localScan: null });
      metrics.stats.galleryItemsCollectedTotal += gItems.length;
    } catch (err) {
      metrics.failures.runtimeErrors.push({ card: cardLabel, stage: "collectCardGalleryItems", error: String(err) });
    }

    const dummyStat = cardHasInitStatHint(card) ? { __probe: true } : null;
    const htmlSamplesForAccent = [];
    const isXiamingCard =
      (typeof card.name === "string" && card.name.includes("侠名成相")) ||
      card.id === "card__7f9f88954e";
    if (isXiamingCard) xiamingCardPresent = true;

    // Invariant 10: All enabled tavernHelperScripts must transform cleanly with 0 un-transformed
    // top-level ESM import/export statements and 0 JS SyntaxErrors after legacy parent DOM rewrite.
    for (const script of card.tavernHelperScripts || []) {
      if (!script?.enabled || typeof script.content !== "string" || !script.content.trim()) {
        continue;
      }
      metrics.stats.sessionScriptsChecked += 1;
      const scriptName = script.name || script.id || "unnamed";
      try {
        const transformed = sessionHost.transformSessionScriptForScopedAsync(script.content);
        if (host.hasTopLevelEsmSyntax(transformed)) {
          metrics.failures.sessionScriptSyntaxOrEsm.push({
            card: cardLabel,
            script: scriptName,
            reason: "un-transformed top-level ESM import/export statement remained",
          });
          continue;
        }
        const rewritten = host.rewriteLegacyParentDomScript(transformed);
        new vm.Script(`(async function () {\n${rewritten}\n})();`, {
          filename: `${file}::th::${scriptName}`,
        });
      } catch (err) {
        const reason = err instanceof Error ? err.message : String(err);
        let isRawAuthorSyntaxError = false;
        if (!host.hasTopLevelEsmSyntax(script.content)) {
          try {
            new vm.Script(`(async function () {\n${script.content}\n})();`, {
              filename: `${file}::th-raw::${scriptName}`,
            });
          } catch (rawErr) {
            if (rawErr instanceof SyntaxError) {
              isRawAuthorSyntaxError = true;
              metrics.warnings.authorSyntaxWarnings.push({
                card: cardLabel,
                script: scriptName,
                reason: rawErr.message,
              });
            }
          }
        }
        if (!isRawAuthorSyntaxError) {
          metrics.failures.sessionScriptSyntaxOrEsm.push({
            card: cardLabel,
            script: scriptName,
            reason,
          });
        }
      }
    }

    // Invariant 11: Run runTheaterDisplayRegexScripts + rewriteLegacyParentDomScript + vm.Script
    // on ALL emitted inline <script> tags across openings, and verify detectRequiredVendors on atob widgets.
    const seenWidgetHtmlHashes = new Set();
    const openingsForRxSyntax =
      openings.length > 0
        ? openings
        : dummyStat
          ? [{ idx: 0, label: "syntheticStatus", text: "<StatusPlaceHolderImpl/>" }]
          : [];
    for (const op of openingsForRxSyntax) {
      let rxRes;
      try {
        rxRes = displayRegex.runTheaterDisplayRegexScripts(op.text, card.regexScripts || [], {
          widgetPolicy: "capture",
          statData: dummyStat,
          charName: card.name || "角色",
          userName: "旅人",
          floorDepth: 0,
        });
      } catch (err) {
        metrics.failures.inlineScriptSyntaxOrVendor.push({
          card: cardLabel,
          where: `${op.label}:runTheaterDisplayRegexScripts`,
          reason: err instanceof Error ? err.message : String(err),
        });
        continue;
      }

      const fragments = [
        ...rxRes.inlineWidgets.map((w) => ({
          isWidget: true,
          widgetName: w.name || w.id || "widget",
          label: `${op.label}:widget:${w.name || w.id || "widget"}`,
          html: w.html || "",
        })),
        ...rxRes.statusWidgets.map((w) => ({
          isWidget: true,
          widgetName: w.name || w.id || "status",
          label: `${op.label}:status:${w.name || w.id || "status"}`,
          html: w.html || "",
        })),
      ];
      if (/<script\b/i.test(rxRes.text || "")) {
        fragments.push({
          isWidget: false,
          widgetName: "",
          label: `${op.label}:prose`,
          html: rxRes.text,
        });
      }

      for (const frag of fragments) {
        const dedupeKey = `${frag.isWidget ? frag.widgetName : "prose"}:${frag.html.length}:${frag.html.slice(0, 120)}:${frag.html.slice(-120)}`;
        if (seenWidgetHtmlHashes.has(dedupeKey)) continue;
        seenWidgetHtmlHashes.add(dedupeKey);

        const scriptTags = extractExecutableInlineScriptTags(frag.html);
        for (let si = 0; si < scriptTags.length; si += 1) {
          const { isModule, body } = scriptTags[si];
          metrics.stats.inlineScriptsChecked += 1;
          try {
            const rewritten = host.rewriteLegacyParentDomScript(body);
            if (isModule || host.hasTopLevelEsmSyntax(rewritten)) {
              const transformed = sessionHost.transformSessionScriptForScopedAsync(rewritten);
              new vm.Script(`(async function () {\n${transformed}\n})();`, {
                filename: `${file}::${frag.label}::script[${si}]`,
              });
            } else {
              new vm.Script(rewritten, {
                filename: `${file}::${frag.label}::script[${si}]`,
              });
            }
          } catch (err) {
            metrics.failures.inlineScriptSyntaxOrVendor.push({
              card: cardLabel,
              where: `${frag.label}::script[${si}]`,
              reason: err instanceof Error ? err.message : String(err),
            });
          }
        }

        if (
          frag.isWidget &&
          /atob\(\s*['"`][A-Za-z0-9+/=\s]{80,}['"`]\s*\)/.test(frag.html)
        ) {
          metrics.stats.atobWidgetsChecked += 1;
          const vendors = vendorLoader.detectRequiredVendors(
            frag.html,
            scriptTags.map((s) => s.body),
          );
          if (
            isXiamingCard &&
            (frag.widgetName.includes("状态栏") ||
              (vendors.includes("vue") && vendors.includes("jquery") && vendors.includes("lodash")))
          ) {
            metrics.stats.xiamingStatusbarVendors = vendors;
            const required = ["vue", "jquery", "lodash"];
            const missingVendors = required.filter((v) => !vendors.includes(v));
            if (missingVendors.length === 0) {
              xiamingStatusbarVerified = true;
            } else if (frag.widgetName.includes("状态栏")) {
              metrics.failures.inlineScriptSyntaxOrVendor.push({
                card: cardLabel,
                where: `${frag.label}:detectRequiredVendors`,
                reason: `missing required atob vendors [${missingVendors.join(", ")}], got [${vendors.join(", ")}]`,
              });
            }
          }
        }
      }
    }

    for (const op of openings) {
      metrics.openingsScanned += 1;

      // Measure raw regex match counts vs pipeline cap
      const matchMeasure = measureDisplayRegexMatches(op.text, card.regexScripts, 0);
      if (matchMeasure.maxMatches > metrics.maxMatchesPerScript) {
        metrics.maxMatchesPerScript = matchMeasure.maxMatches;
        metrics.maxMatchesCard = `${cardLabel} [${op.label}]`;
        metrics.maxMatchesRule = matchMeasure.maxRuleName;
      }
      for (const hit of matchMeasure.capHits) {
        metrics.failures.regexMatchCapHits.push({
          card: cardLabel,
          opening: op.label,
          ...hit,
        });
      }

      // Run actual TavernCompat pipeline
      let prepared;
      try {
        prepared = pipeline.prepareTavernCompatPageContent({
          rawSource: op.text,
          scripts: card.regexScripts || [],
          statData: dummyStat,
          charName: card.name || "角色",
          userName: "旅人",
          floorDepth: 0,
        });
      } catch (err) {
        metrics.failures.runtimeErrors.push({ card: cardLabel, opening: op.label, stage: "prepareTavernCompatPageContent", error: String(err) });
        continue;
      }

      for (const w of [...prepared.inlineWidgets, ...prepared.statusWidgets]) {
        if (w.html && htmlSamplesForAccent.length < 4) htmlSamplesForAccent.push(w.html);
      }

      // 1a. Sentinel leak check
      const sentinelHitInProse = SENTINEL_RE.test(prepared.prose);
      const sentinelHitInBlock = prepared.blocks.some((b) =>
        b.kind === "prose" ? SENTINEL_RE.test(b.text) : SENTINEL_RE.test(b.widget.html),
      );
      const sentinelHitInWidgets = [...prepared.inlineWidgets, ...prepared.statusWidgets].some((w) =>
        SENTINEL_RE.test(w.html),
      );
      if (sentinelHitInProse || sentinelHitInBlock || sentinelHitInWidgets) {
        metrics.failures.sentinelLeaks.push({
          card: cardLabel,
          opening: op.label,
          where: [
            sentinelHitInProse && "prose",
            sentinelHitInBlock && "blocks",
            sentinelHitInWidgets && "widgets",
          ].filter(Boolean),
        });
      }

      // 1b. Raw <Status_block> / <Option_List> leak check in prose
      RAW_STATUS_OPTION_TAG_RE.lastIndex = 0;
      const leakedTags = prepared.prose.match(RAW_STATUS_OPTION_TAG_RE);
      if (leakedTags && leakedTags.length > 0) {
        metrics.failures.rawStatusOptionTagLeaks.push({
          card: cardLabel,
          opening: op.label,
          tags: [...new Set(leakedTags)],
        });
      }

      // 1c. Static light HTML <details> without <summary> & raw fenced ``` inside <details>
      const staticHtmlCandidates = [];
      for (const w of prepared.inlineWidgets) {
        if (w.isStaticLightHtml) staticHtmlCandidates.push({ src: `widget:${w.name}`, html: w.html });
      }
      for (const b of prepared.blocks) {
        if (b.kind === "prose") {
          for (const seg of pipeline.splitTavernProseAndHtmlSegments(b.text)) {
            if (seg.kind === "html") staticHtmlCandidates.push({ src: "proseHtmlSeg", html: seg.text });
          }
        }
      }
      let missingSumHere = 0;
      let rawFenceHere = 0;
      for (const cand of staticHtmlCandidates) {
        const d = inspectDetailsStaticHtml(cand.html);
        missingSumHere += d.missingSummary.length;
        rawFenceHere += d.rawFenceInsideDetails.length;
      }
      if (missingSumHere > 0) {
        metrics.failures.detailsWithoutSummary.push({ card: cardLabel, opening: op.label, count: missingSumHere });
      }
      if (rawFenceHere > 0) {
        metrics.failures.rawFenceInStaticDetails.push({ card: cardLabel, opening: op.label, count: rawFenceHere });
      }

      // 2a. Unresolved [cg:...] on cards with script CG gallery
      if (cgIndex) {
        const cgRe = /\[cg:([^\]\r\n]+)\]/gi;
        let cm;
        while ((cm = cgRe.exec(op.text)) !== null) {
          metrics.stats.scriptCgTagsTotal += 1;
          const resolved = scriptCg.resolveScriptCgTag(cm[1], cgIndex);
          if (resolved && resolved.urls.length > 0) {
            metrics.stats.scriptCgTagsResolved += 1;
          } else {
            metrics.failures.unresolvedScriptCg.push({
              card: cardLabel,
              opening: op.label,
              tag: cm[0].slice(0, 80),
            });
          }
        }
      }

      // 2b. Bold-wrapped quotes **“...”** / **「...」** must classify as dialogue
      BOLD_QUOTE_RE.lastIndex = 0;
      let bm;
      while ((bm = BOLD_QUOTE_RE.exec(prepared.prose)) !== null) {
        metrics.stats.boldQuoteSpansChecked += 1;
        const snippet = bm[0];
        const innerCore = snippet.slice(3, -3).trim();
        if (!innerCore) continue;
        const runs = rich.parseTheaterInlineRuns(snippet);
        const matchedRun = runs.find((r) => r.text.includes(innerCore.slice(0, Math.min(12, innerCore.length))));
        if (!matchedRun || matchedRun.semantic !== "dialogue") {
          metrics.failures.boldQuoteNotDialogue.push({
            card: cardLabel,
            opening: op.label,
            snippet: snippet.slice(0, 60),
            gotSemantic: matchedRun?.semantic ?? "missing",
          });
        }
      }
    }

    // Also verify all [cg:...] in card lorebook/description for CG gallery cards (reporting any unresolved)
    if (cgIndex) {
      for (const entry of card.lorebook || []) {
        if (!entry?.content) continue;
        // Skip template instruction placeholders like `[cg:角色_动作|说明]`
        const cgRe = /\[cg:([^\]\r\n]+)\]/gi;
        let cm;
        while ((cm = cgRe.exec(entry.content)) !== null) {
          if (/角色|动作|说明|模式|标签|格式|例/.test(cm[1])) continue;
          metrics.stats.scriptCgTagsTotal += 1;
          const resolved = scriptCg.resolveScriptCgTag(cm[1], cgIndex);
          if (resolved && resolved.urls.length > 0) {
            metrics.stats.scriptCgTagsResolved += 1;
          } else {
            metrics.failures.unresolvedScriptCg.push({
              card: cardLabel,
              opening: `lore:${entry.name}`,
              tag: cm[0].slice(0, 80),
            });
          }
        }
      }
    }

    // 2c. Dark-stage dialogue color contrast invariant for every card
    const rawAccent = accent.extractAccentFromHtmlSync({
      cardId: card.id || file,
      htmlSamples: htmlSamplesForAccent,
    });
    const proseColors = accent.extractProseColorsFromCardScripts(card.tavernHelperScripts);
    const mergedAccent = rawAccent
      ? { ...rawAccent, ...proseColors }
      : Object.keys(proseColors).length > 0
        ? { ...accent.createNeutralCardAccentPalette(false), ...proseColors }
        : null;
    if (mergedAccent?.isDarkCard) metrics.stats.darkAccentCardsDetected += 1;

    for (const preset of typography.TYPOGRAPHY_PALETTE_PRESETS) {
      const cfg = typography.applyPalettePreset(baseTypo, preset.id);
      const stagesToCheck = mergedAccent?.isDarkCard ? ["nocturne", "adaptive"] : ["nocturne"];
      for (const stageTheme of stagesToCheck) {
        const eff = typography.resolveEffectiveTavernTypography({
          typography: cfg,
          stageTheme,
          cardAccent: mergedAccent,
        });
        const narr = eff.roles.narration.color.toLowerCase();
        const dial = eff.roles.dialogue.color.toLowerCase();
        if (dial === narr || NEUTRAL_DARK_DIALOGUE_FORBIDDEN.has(dial)) {
          metrics.failures.darkStageDialogueContrast.push({
            card: cardLabel,
            stageTheme,
            presetId: preset.id,
            narration: narr,
            dialogue: dial,
          });
          break;
        }
      }
    }
  }

  if (xiamingCardPresent && !xiamingStatusbarVerified) {
    metrics.failures.inlineScriptSyntaxOrVendor.push({
      card: "card__7f9f88954e (侠名成相)",
      where: "atob:detectRequiredVendors",
      reason: `failed to verify vue+jquery+lodash vendor detection on 侠名成相 atob widget (got [${metrics.stats.xiamingStatusbarVendors.join(", ")}])`,
    });
  }

  // 3. Static API audit across all cards + presets vs tavernBridge.ts & zodShim.ts
  const apiAudit = auditCorpusApis(cards, presets);

  return { metrics, apiAudit };
}

// ── 6. Main Execution & Scorecard Printing ──

function uniqueCards(arr) {
  return [...new Set(arr.map((x) => x.card))];
}

function printScorecard(synthetic, corpusResult, corpusPresent) {
  if (jsonOutput) {
    console.log(JSON.stringify({ corpusPresent, synthetic, corpus: corpusResult }, null, 2));
    return;
  }

  console.log("=== Elaina Theater Corpus Compatibility Scorecard ===");
  const synPass = synthetic.filter((r) => r.pass).length;
  console.log(`\n[Synthetic Fixtures] ${synPass}/${synthetic.length} passed`);
  for (const r of synthetic) {
    console.log(`  ${r.pass ? "PASS" : "FAIL"}  ${r.name}${r.error ? ` -> ${r.error}` : ""}`);
  }

  if (!corpusPresent || !corpusResult) {
    console.log(`\n[Real Corpus] SKIPPED (directory not found: ${cardsDir})`);
    return;
  }

  const { metrics: m, apiAudit } = corpusResult;
  const f = m.failures;

  console.log(
    `\n[Real Corpus] Scanned ${m.cardsScanned} cards (${m.openingsScanned} openings) + ${m.presetsScanned} presets` +
      ` | maxRegexMatches=${m.maxMatchesPerScript} (cap=${m.pipelineMatchCap}, rule="${m.maxMatchesRule}" @ ${m.maxMatchesCard})`,
  );

  const rows = [
    ["1. Sentinel leaks (@@ELAINA_TAVERN_WIDGET_)", f.sentinelLeaks.length, uniqueCards(f.sentinelLeaks)],
    ["2. Raw <Status_block>/<Option_List> leaks", f.rawStatusOptionTagLeaks.length, uniqueCards(f.rawStatusOptionTagLeaks)],
    ["3. Static light <details> missing <summary>", f.detailsWithoutSummary.length, uniqueCards(f.detailsWithoutSummary)],
    ["4. Raw ``` fence inside static <details>", f.rawFenceInStaticDetails.length, uniqueCards(f.rawFenceInStaticDetails)],
    ["5. Regex match-cap truncation hits", f.regexMatchCapHits.length, uniqueCards(f.regexMatchCapHits)],
    [
      `6. Unresolved [cg:...] tags (${m.stats.scriptCgTagsResolved}/${m.stats.scriptCgTagsTotal} across ${m.stats.scriptCgCards} CG cards)`,
      f.unresolvedScriptCg.length,
      uniqueCards(f.unresolvedScriptCg),
    ],
    [
      `7. Bold-wrapped quotes **“...”**/**「...」** != dialogue (checked ${m.stats.boldQuoteSpansChecked})`,
      f.boldQuoteNotDialogue.length,
      uniqueCards(f.boldQuoteNotDialogue),
    ],
    [
      `8. Dark-stage dialogue contrast violations (darkCards=${m.stats.darkAccentCardsDetected})`,
      f.darkStageDialogueContrast.length,
      uniqueCards(f.darkStageDialogueContrast),
    ],
    ["9. Runtime exceptions during corpus pipeline", f.runtimeErrors.length, uniqueCards(f.runtimeErrors)],
    [
      `10. Session tavernHelperScripts JS syntax / un-transformed ESM (checked ${m.stats.sessionScriptsChecked})`,
      f.sessionScriptSyntaxOrEsm.length,
      uniqueCards(f.sessionScriptSyntaxOrEsm),
    ],
    [
      `11. Display-regex inline <script> JS syntax & atob vendors (scripts=${m.stats.inlineScriptsChecked}, atob=${m.stats.atobWidgetsChecked})`,
      f.inlineScriptSyntaxOrVendor.length,
      uniqueCards(f.inlineScriptSyntaxOrVendor),
    ],
  ];

  console.log("\n--- Corpus Invariants ---");
  for (const [label, count, cardsList] of rows) {
    const status = count === 0 ? "PASS" : "FAIL";
    const detail = cardsList.length > 0 ? ` | cards(${cardsList.length}): ${cardsList.slice(0, 5).join(", ")}${cardsList.length > 5 ? " ..." : ""}` : "";
    console.log(`  [${status}] ${label}: ${count}${detail}`);
  }

  const authorSyntaxWarnings = m.warnings?.authorSyntaxWarnings || [];
  if (authorSyntaxWarnings.length > 0) {
    console.log(`\n--- Author-Side Script Syntax Warnings (non-Elaina raw source SyntaxErrors: ${authorSyntaxWarnings.length}) ---`);
    for (const w of authorSyntaxWarnings) {
      console.log(`  [WARN] ${w.card} :: ${w.script} -> ${w.reason}`);
    }
  }

  console.log(
    `\n--- Static Script API Audit vs tavernBridge.ts + zodShim.ts (covered=${apiAudit.coveredCount}, missing/warn=${apiAudit.missingCount}) ---`,
  );
  for (const item of apiAudit.missing.slice(0, 30)) {
    console.log(
      `  [WARN] ${item.api.padEnd(36)} C:${String(item.cards).padStart(2)} P:${String(item.presets).padStart(2)} | ${item.samples.slice(0, 2).join(", ")}`,
    );
  }
  if (apiAudit.missing.length > 30) {
    console.log(`  ... +${apiAudit.missing.length - 30} more (use --json for full list)`);
  }
}

const loader = createTsLoader();
try {
  const [
    pipeline,
    rich,
    scriptCg,
    accent,
    gallery,
    typography,
    sessionHost,
    host,
    vendorLoader,
    displayRegex,
    hostMountRouter,
  ] = await Promise.all([
    loader.load("UI/Theater/renderers/tavernCompatPipeline.ts"),
    loader.load("UI/Theater/theaterRichText.ts"),
    loader.load("UI/Theater/scriptCgGallery.ts"),
    loader.load("UI/Theater/cardAccentExtractor.ts"),
    loader.load("UI/Theater/cardGallery.ts"),
    loader.load("UI/Theater/theaterTypography.ts"),
    loader.load("UI/Theater/TheaterSessionScriptHost.tsx"),
    loader.load("Sandbox/host.ts"),
    loader.load("Sandbox/vendorLoader.ts"),
    loader.load("UI/Theater/renderers/theaterDisplayRegex.ts"),
    loader.load("UI/Theater/renderers/hostMountRouter.ts"),
  ]);
  const mods = {
    pipeline,
    rich,
    scriptCg,
    accent,
    gallery,
    typography,
    sessionHost,
    host,
    vendorLoader,
    displayRegex,
    hostMountRouter,
  };

  const synthetic = runSyntheticFixtures(mods);
  const corpusPresent = existsSync(cardsDir);
  let corpusResult = null;

  if (corpusPresent) {
    const cards = readdirSync(cardsDir)
      .filter((f) => f.endsWith(".json"))
      .sort()
      .map((file) => ({ file, data: JSON.parse(readFileSync(join(cardsDir, file), "utf8")) }));
    const presets = existsSync(presetsDir)
      ? readdirSync(presetsDir)
          .filter((f) => f.endsWith(".json"))
          .sort()
          .map((file) => ({ file, data: JSON.parse(readFileSync(join(presetsDir, file), "utf8")) }))
      : [];
    corpusResult = runRealCorpusChecks(mods, cards, presets);
  }

  printScorecard(synthetic, corpusResult, corpusPresent);

  const syntheticFailed = synthetic.some((r) => !r.pass);
  const corpusFailed = Boolean(
    corpusResult &&
      Object.values(corpusResult.metrics.failures).some((arr) => Array.isArray(arr) && arr.length > 0),
  );

  if (!reportOnly && (syntheticFailed || corpusFailed)) {
    process.exitCode = 1;
  }
} finally {
  loader.cleanup();
}
