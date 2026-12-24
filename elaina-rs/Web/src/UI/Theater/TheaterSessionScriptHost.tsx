import React, { useEffect, useMemo, useState } from "react";
import type {
  TheaterCharacterCard,
  TheaterPreset,
  TheaterRegexScript,
  TheaterSession,
  TheaterTavernHelperScript,
  TheaterWorldbook,
} from "../../Service/theaterApi";
import type { SandboxSeedContext } from "../../Sandbox/types";
import {
  broadcastTheaterHostEvent,
  subscribeTheaterHostEvents,
} from "../../Service/theaterBridgeHost";
import { TheaterHtmlWidget, type ExtractedCardHtmlWidget } from "./TheaterHtmlWidget";

interface TheaterSessionScriptHostProps {
  sessionId: string | null;
  scripts: TheaterTavernHelperScript[];
  seed: SandboxSeedContext;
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
  onTriggerContinue?: () => void;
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
  let h = 2166136261;
  const len = raw.length;
  const step = len > 4096 ? Math.floor(len / 1024) : 1;
  for (let i = 0; i < len; i += step) {
    h ^= raw.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return `${len}:${h >>> 0}`;
}

/**
 * Transforms SillyTavern `tavern_helper` script source containing ES module `import` / `export`
 * syntax (and optional markdown code fences) into valid code runnable inside a per-script
 * scoped async IIFE, routing imports through `window.__elainaSafeDynamicImport`.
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

  let impSeq = 0;

  // 1. Default + named: `import def, { a, b as c } from 'url';`
  code = code.replace(
    /(^|[\r\n;])[ \t]*import[ \t]+([A-Za-z_$][\w$]*)[ \t]*,[ \t]*\{([\s\S]*?)\}\s+from\s+(['"][^'"]+['"])[ \t]*;?/g,
    (_m, lead: string, defId: string, named: string, spec: string) => {
      const tmp = `__elainaImp_${impSeq++}`;
      const destruct = convertNamedImportSpecifiers(named);
      return `${lead}const ${tmp} = await __elainaSafeDynamicImport(${spec}); const ${defId} = (${tmp} && "default" in ${tmp}) ? ${tmp}.default : ${tmp}; const {${destruct}} = ${tmp} || {};`;
    },
  );

  // 2. Default + namespace: `import def, * as ns from 'url';`
  code = code.replace(
    /(^|[\r\n;])[ \t]*import[ \t]+([A-Za-z_$][\w$]*)[ \t]*,[ \t]*\*[ \t]+as[ \t]+([A-Za-z_$][\w$]*)\s+from\s+(['"][^'"]+['"])[ \t]*;?/g,
    (_m, lead: string, defId: string, nsId: string, spec: string) =>
      `${lead}const ${nsId} = await __elainaSafeDynamicImport(${spec}); const ${defId} = (${nsId} && "default" in ${nsId}) ? ${nsId}.default : ${nsId};`,
  );

  // 3. Namespace: `import * as ns from 'url';`
  code = code.replace(
    /(^|[\r\n;])[ \t]*import[ \t]*\*[ \t]+as[ \t]+([A-Za-z_$][\w$]*)\s+from\s+(['"][^'"]+['"])[ \t]*;?/g,
    (_m, lead: string, nsId: string, spec: string) =>
      `${lead}const ${nsId} = await __elainaSafeDynamicImport(${spec});`,
  );

  // 4. Named (supports multiline): `import { registerMvuSchema, a as b } from 'url';`
  code = code.replace(
    /(^|[\r\n;])[ \t]*import[ \t]*\{([\s\S]*?)\}\s+from\s+(['"][^'"]+['"])[ \t]*;?/g,
    (_m, lead: string, named: string, spec: string) => {
      const destruct = convertNamedImportSpecifiers(named);
      return `${lead}const {${destruct}} = (await __elainaSafeDynamicImport(${spec})) || {};`;
    },
  );

  // 5. Default only: `import Foo from 'url';`
  code = code.replace(
    /(^|[\r\n;])[ \t]*import[ \t]+([A-Za-z_$][\w$]*)\s+from\s+(['"][^'"]+['"])[ \t]*;?/g,
    (_m, lead: string, defId: string, spec: string) => {
      const tmp = `__elainaImp_${impSeq++}`;
      return `${lead}const ${tmp} = await __elainaSafeDynamicImport(${spec}); const ${defId} = (${tmp} && "default" in ${tmp}) ? ${tmp}.default : ${tmp};`;
    },
  );

  // 6. Side-effect only: `import 'url';`
  code = code.replace(
    /(^|[\r\n;])[ \t]*import\s+(['"][^'"]+['"])[ \t]*;?/g,
    (_m, lead: string, spec: string) => `${lead}await __elainaSafeDynamicImport(${spec});`,
  );

  // 7. Route dynamic `import(...)` expressions through `__elainaSafeDynamicImport(...)` as well
  code = code.replace(/(?<![.\w$])import\s*\(/g, "__elainaSafeDynamicImport(");

  // 8. Strip top-level ESM `export` keywords so declarations execute cleanly inside the async IIFE
  code = code
    .replace(
      /(^|[\r\n;])[ \t]*export[ \t]+default[ \t]+/g,
      (_m, lead: string) => `${lead}const __elainaDefaultExport_${impSeq++} = `,
    )
    .replace(
      /(^|[\r\n;])[ \t]*export[ \t]+(?=(?:async[ \t]+function|function|class|const|let|var)\b)/g,
      "$1",
    )
    .replace(/(^|[\r\n;])[ \t]*export[ \t]*\{[\s\S]*?\}[ \t]*;?/g, "$1");

  if (scriptTransformCache.size >= MAX_SCRIPT_TRANSFORM_CACHE) {
    const oldest = scriptTransformCache.keys().next().value;
    if (oldest !== undefined) scriptTransformCache.delete(oldest);
  }
  scriptTransformCache.set(cacheKey, code);
  return code;
}

function buildSessionScriptHostHtml(scripts: TheaterTavernHelperScript[]): string {
  const escapedBlocks = scripts
    .map((sc) => {
      const safeCode = transformSessionScriptForScopedAsync(sc.content);
      const safeId = JSON.stringify(sc.id);
      const safeName = JSON.stringify(sc.name);
      return `
        (function () {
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
          var getButtonEvent = __scoped ? __scoped.getButtonEvent : window.getButtonEvent;
          try {
            (async function () {
              ${safeCode}
            })().catch(function (e) {
              console.warn("[SessionScriptHost]", ${safeName}, e);
            });
          } catch (e) {
            console.warn("[SessionScriptHost]", ${safeName}, e);
          }
        })();
      `;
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
<script>
window.__elainaSafeDynamicImport = async function (specifier) {
  var raw = String(specifier || "").trim();
  if (!raw) return {};
  // Built-in MVU / mvu_zod compatibility shim: Elaina's native Rust mvu_engine + window.Mvu
  // already execute MVU updates, so remote CDN bundles never crash offline or trip circuit breakers.
  if (/(?:MagVarUpdate|mvu[_-]?zod)/i.test(raw)) {
    return {
      default: window.Mvu || {},
      Mvu: window.Mvu || {},
      registerMvuSchema: function (schema) {
        try {
          window.__elainaRegisteredMvuSchemas = window.__elainaRegisteredMvuSchemas || [];
          window.__elainaRegisteredMvuSchemas.push(schema);
        } catch (_) {}
        return true;
      },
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
    return {};
  }
};
${escapedBlocks}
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
    const [panelExpanded, setPanelExpanded] = useState(false);
    const [deferredMountReady, setDeferredMountReady] = useState(false);
    const [dynamicButtonsByScript, setDynamicButtonsByScript] = useState<
      Record<string, { scriptName: string; buttons: Array<{ name: string; visible: boolean }> }>
    >({});

    const enabledScriptsKey = useMemo(
      () => enabledScripts.map((s) => `${s.id}:${s.content.length}`).join("|"),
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
    }, [enabledScriptsKey, enabledScripts.length]);

    useEffect(() => {
      setDynamicButtonsByScript({});
    }, [sessionId]);

    useEffect(() => {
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
      });
    }, []);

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
        id: `session_script_host_${enabledScripts.map((s) => s.id).join("_")}`,
        name: `会话脚本宿主（${enabledScripts.length} 项）`,
        html: buildSessionScriptHostHtml(enabledScripts),
        isStatusWidget: false,
      };
    }, [deferredMountReady, enabledScripts]);

    if (!hostWidget && visibleButtons.length === 0) return null;

    return (
      <div className="mb-2.5">
        {visibleButtons.length > 0 && (
          <div className="mb-1.5 flex flex-wrap items-center gap-1.5 rounded-lg border border-[#D4C09B]/75 bg-[#FBF6EB]/85 px-2.5 py-1.5 text-[11px]">
            <span className="text-[10.5px] font-medium text-[#7A5E36]">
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
                  broadcastTheaterHostEvent(btn.buttonName, payload);
                  broadcastTheaterHostEvent(`button_clicked_${btn.buttonName}`, payload);
                }}
                className="rounded-md border border-[#C5A265]/55 bg-[#FFFDF8] px-2 py-0.5 text-[10.5px] font-medium text-[#4D3B28] hover:border-[#38487E] hover:text-[#2F3D6E] cursor-pointer transition-colors"
                title={`触发脚本「${btn.scriptName}」按钮：${btn.buttonName}`}
              >
                {btn.buttonName}
              </button>
            ))}
            {hostWidget && (
              <button
                type="button"
                onClick={() => setPanelExpanded((v) => !v)}
                className="ml-auto text-[10px] text-[#85725C] hover:text-[#3B2E24] cursor-pointer"
              >
                {panelExpanded ? "隐藏脚本视口 ▴" : "展开脚本视口 ▾"}
              </button>
            )}
          </div>
        )}
        {hostWidget && (
          <div className={panelExpanded ? "block" : "h-0 overflow-hidden opacity-0 pointer-events-none"}>
            <TheaterHtmlWidget
              sessionId={sessionId}
              widget={hostWidget}
              seed={seed}
              enablePromptReadyHook
              minHeight={panelExpanded ? 120 : 1}
              maxHeight={panelExpanded ? 1200 : 1}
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
        )}
      </div>
    );
  },
);
