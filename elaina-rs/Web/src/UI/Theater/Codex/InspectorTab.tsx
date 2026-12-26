import { useEffect, useState } from "react";
import {
  THEATER_LOREBOOK_POSITION_LABELS,
  theaterApi,
  type TheaterPromptAssemblyTrace,
  type TheaterSession,
} from "../../../Service/theaterApi";
import {
  theaterPresetRuntimeHost,
  type SPresetPrepareResult,
} from "../../../Service/theaterPresetRuntimeHost";
import type { CodexSharedTabProps } from "./codexTypes";

export interface InspectorTabProps extends CodexSharedTabProps {
  activeSession: TheaterSession;
}

export default function InspectorTab({
  ui,
  busy,
  setBusy,
  showFlash,
  activeSession,
}: InspectorTabProps) {
  const { cardBg, inputCls, btnPrimary } = ui;
  const [previewInput, setPreviewInput] = useState("");
  const [previewTrace, setPreviewTrace] = useState<TheaterPromptAssemblyTrace | null>(
    () => activeSession.lastPromptTrace ?? null,
  );
  const [expandedTraceMsgIdx, setExpandedTraceMsgIdx] = useState<number | null>(null);
  const [previewSPresetResult, setPreviewSPresetResult] = useState<SPresetPrepareResult | null>(
    null,
  );
  const [previewPreparedMeta, setPreviewPreparedMeta] = useState<{
    source: string;
    model: string;
  } | null>(null);
  const [inspectorView, setInspectorView] = useState<"raw" | "spreset">("raw");
  const [expandedSpresetMsgIdx, setExpandedSpresetMsgIdx] = useState<number | null>(null);
  const [expandedSpresetTools, setExpandedSpresetTools] = useState(false);

  useEffect(() => {
    if (activeSession.lastPromptTrace && !previewTrace) {
      setPreviewTrace(activeSession.lastPromptTrace);
    }
  }, [activeSession.id, activeSession.lastPromptTrace]);

  const handleRunPromptPreview = async () => {
    setBusy(true);
    try {
      const sampleText = previewInput.trim() || "（预览当前上下文拼装）";
      const prep = await theaterApi.prepareTurn({
        sessionId: activeSession.id,
        mode: "normal",
        text: sampleText,
      });
      setPreviewTrace(prep.trace);
      setPreviewPreparedMeta({
        source: String(prep.request?.chat_completion_source ?? ""),
        model: String(prep.request?.model ?? ""),
      });
      setExpandedTraceMsgIdx(null);
      setExpandedSpresetMsgIdx(null);

      const sp = prep.spreset;
      const shouldRunSPreset = Boolean(
        prep.spresetEnabled &&
          sp &&
          ((sp.finalRequestProcessing?.enabled && sp.finalRequestProcessing.script?.trim()) ||
            sp.chatSquash?.enabled ||
            Object.values(sp.toolBindings ?? {}).some((t) => t.enabled)),
      );
      if (shouldRunSPreset && sp) {
        try {
          const spRes = await theaterPresetRuntimeHost.prepareRequest({
            spreset: sp,
            request: prep.request,
            storage: prep.storage ?? {},
            context: prep.context,
          });
          setPreviewSPresetResult(spRes);
          setInspectorView("spreset");
        } catch (err) {
          setPreviewSPresetResult(null);
          setInspectorView("raw");
          showFlash(`SPreset 沙盒预览失败（已回退原始视图）：${String(err)}`);
        }
      } else {
        setPreviewSPresetResult(null);
        setInspectorView("raw");
      }
    } catch (err) {
      showFlash(`拼装预览失败：${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-3 overflow-hidden p-3.5">
      <div className="flex items-center gap-2">
        <input
          className={inputCls}
          placeholder="输入模拟的下一句玩家台词，预览最终发给模型的完整消息栈与命中的世界书……"
          value={previewInput}
          onChange={(e) => setPreviewInput(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter") void handleRunPromptPreview();
          }}
        />
        <button
          type="button"
          onClick={() => void handleRunPromptPreview()}
          disabled={busy}
          className={`${btnPrimary} shrink-0`}
        >
          实时拼装预览
        </button>
      </div>

      {previewTrace ? (
        <div className="grid min-h-0 flex-1 grid-cols-1 gap-3 overflow-y-auto lg:overflow-hidden lg:grid-cols-[300px_minmax(0,1fr)]">
          {/* Left: summary + lorebook hits */}
          <div className={`${cardBg} flex min-h-0 flex-col gap-3 overflow-y-auto p-3.5`}>
            <div className="space-y-1 text-[12.5px]">
              <div className="font-medium text-[#2E2317]">预设：{previewTrace.presetName}</div>
              <div className="text-[#6F5C43]">
                模式：{previewTrace.outputMode === "direct_narrative" ? "叙事直出" : "导演 NDJSON"} ·
                {typeof previewTrace.estimatedTokens === "number" && previewTrace.estimatedTokens > 0
                  ? ` ${previewTrace.estimatedTokens}${previewTrace.contextBudgetTokens ? ` / ${previewTrace.contextBudgetTokens}` : ""} tok ·`
                  : ""}{" "}
                总字符 {previewTrace.totalChars} · 历史 {previewTrace.historyTurnsIncluded} 轮
              </div>
              {previewTrace.appliedRegexNames.length > 0 && (
                <div className="text-[12px] text-[#5B4631]">
                  生效正则：{previewTrace.appliedRegexNames.join("、")}
                </div>
              )}
              {previewTrace.warnings.map((w, i) => (
                <div
                  key={i}
                  className="rounded border border-[#DFB5AE] bg-[#FAF0EE] px-2.5 py-1 text-[12px] text-[#9A3535]"
                >
                  {w}
                </div>
              ))}
            </div>

            <div>
              <div className="mb-1.5 text-[13px] font-medium text-[#3A2C1D]">
                命中世界书词条（{previewTrace.lorebookHits.length}）
              </div>
              <div className="space-y-1.5">
                {previewTrace.lorebookHits.map((hit, i) => (
                  <div
                    key={`${hit.entryId}_${i}`}
                    className="rounded-[7px] border border-[#E6D7BC] bg-[#FFFDF8] p-2.5 text-[12.5px]"
                  >
                    <div className="flex items-center justify-between gap-1 font-medium text-[#2F2418]">
                      <span className="truncate">{hit.entryName}</span>
                      <span className="shrink-0 rounded bg-[#F5E1DC] px-2 py-0.5 text-[11.5px] text-[#8A3030]">
                        {hit.reason}
                      </span>
                    </div>
                    <div className="mt-1 text-[12px] text-[#836F54]">
                      {hit.worldbookName} ·{" "}
                      {THEATER_LOREBOOK_POSITION_LABELS[hit.position] ?? hit.position}
                      {hit.position === "at_depth"
                        ? `(${hit.depth})`
                        : hit.position === "outlet" && hit.outletName?.trim()
                          ? `(${hit.outletName.trim()})`
                          : ""}{" "}
                      · {hit.chars} 字
                    </div>
                  </div>
                ))}
                {previewTrace.lorebookHits.length === 0 && (
                  <div className="text-[12.5px] text-[#8D785B]">本轮未命中任何世界书词条。</div>
                )}
              </div>
            </div>
          </div>

          {/* Right: assembled messages[] stack (Dual View: Raw Slot Assembly vs SPreset Final Request) */}
          <div className={`${cardBg} min-h-0 flex flex-col gap-2.5 overflow-hidden p-3.5`}>
            {(() => {
              const spReq = previewSPresetResult?.request as Record<string, unknown> | undefined;
              const spMessages = Array.isArray(spReq?.messages)
                ? (spReq.messages as Array<Record<string, unknown>>)
                : [];
              const spTools = Array.isArray(spReq?.tools)
                ? (spReq.tools as Array<Record<string, unknown>>)
                : [];
              const showingSPreset = inspectorView === "spreset" && Boolean(previewSPresetResult);
              return (
                <>
                  <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[#E4D5B8] pb-2">
                    <div className="inline-flex items-center rounded-full border border-[#C5A265]/45 bg-[#F4E9D6]/85 p-0.5 text-[12.5px]">
                      <button
                        type="button"
                        onClick={() => setInspectorView("raw")}
                        className={`rounded-full px-3 py-0.5 transition-colors cursor-pointer ${
                          !showingSPreset
                            ? "bg-[#8E3535] text-[#FDF8EE] font-medium"
                            : "text-[#6D5B47] hover:text-[#2B231E]"
                        }`}
                      >
                        原始槽位装配 ({previewTrace.messages.length} 条)
                      </button>
                      {previewSPresetResult && (
                        <button
                          type="button"
                          onClick={() => setInspectorView("spreset")}
                          className={`rounded-full px-3 py-0.5 transition-colors cursor-pointer ${
                            showingSPreset
                              ? "bg-[#38487E] text-[#FDF8EE] font-medium"
                              : "text-[#6D5B47] hover:text-[#2B231E]"
                          }`}
                        >
                          ✦ SPreset 最终发包 ({spMessages.length} 条
                          {spTools.length > 0 ? ` · 工具 ${spTools.length}` : ""})
                        </button>
                      )}
                    </div>
                    {previewPreparedMeta?.source && (
                      <span className="font-mono text-[12px] text-[#7D684A]">
                        source={previewPreparedMeta.source}
                        {previewPreparedMeta.model ? ` · ${previewPreparedMeta.model}` : ""}
                      </span>
                    )}
                  </div>

                  <div className="min-h-0 flex-1 space-y-2 overflow-y-auto pr-0.5">
                    {showingSPreset && previewSPresetResult ? (
                      <>
                        {/* SPreset Request Metadata Strip */}
                        <div className="flex flex-wrap items-center gap-1.5 rounded-[8px] border border-[#D8C5A0] bg-[#FAF4E8] px-3 py-2 text-[12px] text-[#4E3D2A]">
                          <span className="rounded bg-[#EEF1FA] px-2 py-0.5 font-mono text-[11.5px] text-[#38487E]">
                            messages: {spMessages.length}
                          </span>
                          <span className="rounded bg-[#EEF1FA] px-2 py-0.5 font-mono text-[11.5px] text-[#38487E]">
                            tools: {spTools.length}
                          </span>
                          {spReq?.tool_choice !== undefined && (
                            <span className="rounded bg-[#F2E6D2] px-2 py-0.5 font-mono text-[11.5px]">
                              tool_choice: {JSON.stringify(spReq.tool_choice)}
                            </span>
                          )}
                          {spReq?.toolConfig !== undefined && (
                            <span className="rounded bg-[#F2E6D2] px-2 py-0.5 font-mono text-[11.5px]">
                              toolConfig: {JSON.stringify(spReq.toolConfig)}
                            </span>
                          )}
                          {spReq?.reasoning_effort !== undefined && (
                            <span className="rounded bg-[#F2E6D2] px-2 py-0.5 font-mono text-[11.5px]">
                              reasoning_effort: {String(spReq.reasoning_effort)}
                            </span>
                          )}
                        </div>

                        {previewSPresetResult.warnings.length > 0 && (
                          <div className="space-y-1">
                            {previewSPresetResult.warnings.map((w, wi) => (
                              <div
                                key={wi}
                                className="rounded border border-[#DFB5AE] bg-[#FAF0EE] px-2.5 py-1 text-[12px] text-[#9A3535]"
                              >
                                SPreset 提示：{w}
                              </div>
                            ))}
                          </div>
                        )}

                        {spTools.length > 0 && (
                          <div className="rounded-[8px] border border-[#D0D7EE] bg-[#F7F9FE]">
                            <button
                              type="button"
                              onClick={() => setExpandedSpresetTools((v) => !v)}
                              className="flex w-full items-center justify-between gap-2 px-3 py-2 text-left text-[12.5px] text-[#38487E] cursor-pointer"
                            >
                              <span className="font-medium">
                                已注入工具声明 ({spTools.length})：
                                {spTools
                                  .map((t) => {
                                    const fn = t.function as Record<string, unknown> | undefined;
                                    return String(fn?.name ?? t.name ?? "tool");
                                  })
                                  .join(", ")}
                              </span>
                              <span className="text-[12px]">
                                {expandedSpresetTools ? "▲" : "▼"}
                              </span>
                            </button>
                            {expandedSpresetTools && (
                              <pre className="max-h-60 overflow-auto whitespace-pre-wrap border-t border-[#DDE3F4] bg-[#FBFCFF] p-3 font-mono text-[12px] leading-relaxed text-[#2C3658]">
                                {JSON.stringify(spTools, null, 2)}
                              </pre>
                            )}
                          </div>
                        )}

                        {spMessages.map((msg, idx) => {
                          const open = expandedSpresetMsgIdx === idx;
                          const role = String(msg.role ?? "user");
                          const contentStr =
                            typeof msg.content === "string"
                              ? msg.content
                              : msg.content != null
                                ? JSON.stringify(msg.content, null, 2)
                                : "";
                          const hasToolCalls =
                            Array.isArray(msg.tool_calls) && msg.tool_calls.length > 0;
                          const hasThoughtSig = Boolean(msg.thoughtSignature);
                          const label =
                            typeof msg.name === "string" && msg.name
                              ? `${msg.name}`
                              : hasToolCalls
                                ? `tool_calls × ${(msg.tool_calls as unknown[]).length}`
                                : `msg #${idx + 1}`;
                          return (
                            <div
                              key={idx}
                              className="rounded-[8px] border border-[#E4D5B8] bg-[#FFFDF8]"
                            >
                              <button
                                type="button"
                                onClick={() => setExpandedSpresetMsgIdx(open ? null : idx)}
                                className="flex w-full items-center justify-between gap-2 px-3 py-2 text-left text-[12.5px] cursor-pointer"
                              >
                                <div className="flex min-w-0 items-center gap-1.5">
                                  <span className="rounded bg-[#EAE0CE] px-2 py-0.5 font-mono text-[11.5px] uppercase text-[#4B3926]">
                                    {role}
                                  </span>
                                  <span className="truncate font-medium text-[#2F2418]">
                                    {label}
                                  </span>
                                  {hasToolCalls && (
                                    <span className="shrink-0 rounded bg-[#EEF1FA] px-2 py-0.5 font-mono text-[11.5px] text-[#38487E]">
                                      tool_calls
                                    </span>
                                  )}
                                  {hasThoughtSig && (
                                    <span className="shrink-0 rounded bg-[#F8E9E4] px-2 py-0.5 font-mono text-[11.5px] text-[#862D3A]">
                                      thoughtSig
                                    </span>
                                  )}
                                </div>
                                <span className="shrink-0 text-[12px] text-[#8A7557]">
                                  {contentStr.length} 字 {open ? "▲" : "▼"}
                                </span>
                              </button>
                              {open && (
                                <div className="border-t border-[#ECE0C8] bg-[#FAF5EA] p-3 space-y-2">
                                  {contentStr && (
                                    <pre className="max-h-72 overflow-auto whitespace-pre-wrap font-mono text-[12px] leading-relaxed text-[#3A2D1F]">
                                      {contentStr}
                                    </pre>
                                  )}
                                  {Boolean(hasToolCalls || hasThoughtSig || msg.tool_call_id) && (
                                    <pre className="max-h-52 overflow-auto whitespace-pre-wrap rounded border border-[#E2D4B7] bg-[#FFFDF8] p-2.5 font-mono text-[12px] leading-relaxed text-[#38487E]">
                                      {JSON.stringify(
                                        {
                                          ...(msg.tool_calls ? { tool_calls: msg.tool_calls } : {}),
                                          ...(msg.tool_call_id
                                            ? { tool_call_id: msg.tool_call_id }
                                            : {}),
                                          ...(msg.thoughtSignature
                                            ? { thoughtSignature: msg.thoughtSignature }
                                            : {}),
                                        },
                                        null,
                                        2,
                                      )}
                                    </pre>
                                  )}
                                </div>
                              )}
                            </div>
                          );
                        })}
                      </>
                    ) : (
                      previewTrace.messages.map((msg, idx) => {
                        const open = expandedTraceMsgIdx === idx;
                        return (
                          <div
                            key={idx}
                            className="rounded-[8px] border border-[#E4D5B8] bg-[#FFFDF8]"
                          >
                            <button
                              type="button"
                              onClick={() => setExpandedTraceMsgIdx(open ? null : idx)}
                              className="flex w-full items-center justify-between gap-2 px-3 py-2 text-left text-[12.5px] cursor-pointer"
                            >
                              <div className="flex min-w-0 items-center gap-2">
                                <span className="rounded bg-[#EAE0CE] px-2 py-0.5 font-mono text-[11.5px] uppercase text-[#4B3926]">
                                  {msg.role}
                                </span>
                                <span className="truncate font-medium text-[#2F2418]">
                                  {msg.source}
                                </span>
                              </div>
                              <span className="shrink-0 text-[12px] text-[#8A7557]">
                                {msg.content.length} 字 {open ? "▲" : "▼"}
                              </span>
                            </button>
                            {open && (
                              <pre className="max-h-72 overflow-auto whitespace-pre-wrap border-t border-[#ECE0C8] bg-[#FAF5EA] p-3 font-mono text-[12px] leading-relaxed text-[#3A2D1F]">
                                {msg.content}
                              </pre>
                            )}
                          </div>
                        );
                      })
                    )}
                  </div>
                </>
              );
            })()}
          </div>
        </div>
      ) : (
        <div className={`${cardBg} flex flex-1 items-center justify-center text-[13px] text-[#7D6A50]`}>
          点击「实时拼装预览」或发送一轮对话后，可在此检视实际发送的 Prompt 栈与世界书命中记录。
        </div>
      )}
    </div>
  );
}
