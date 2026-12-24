import React from "react";
import type { TheaterDrawingConfig } from "../../../Service/theaterApi";
import { GrimoireButton, GrimoireCheckbox } from "../../Grimoire/GrimoireControls";
import { theaterFoley } from "../theaterFoley";

export interface CompatibleDrawingProviderItem {
  name: string;
  protocolLabel: string;
  models: Array<{ id: string; isImage: boolean }>;
}

export interface TheaterCgStudioModalProps {
  displayedPageRoman: string;
  hasExistingCg: boolean;
  drawingDraft: TheaterDrawingConfig;
  setDrawingDraft: React.Dispatch<React.SetStateAction<TheaterDrawingConfig>>;
  compatibleDrawingProviders: CompatibleDrawingProviderItem[];
  globalImagePrimary?: { provider?: string; model?: string } | null;
  cgPromptDraft: string;
  setCgPromptDraft: (v: string) => void;
  cgPromptUsedLlm: boolean;
  cgDraftingPrompt: boolean;
  cgGenerating: boolean;
  savingDrawingCfg: boolean;
  onDraftPrompt: () => Promise<void>;
  onSaveConfig: (silent?: boolean) => Promise<void>;
  onGenerateCg: (opts: {
    prompt?: string;
    force?: boolean;
    size?: string;
    quality?: string;
    provider?: string | null;
    model?: string | null;
    useCardReference?: boolean;
  }) => Promise<void>;
  onClose: () => void;
}

export const TheaterCgStudioModal: React.FC<TheaterCgStudioModalProps> = ({
  displayedPageRoman,
  hasExistingCg,
  drawingDraft,
  setDrawingDraft,
  compatibleDrawingProviders,
  globalImagePrimary,
  cgPromptDraft,
  setCgPromptDraft,
  cgPromptUsedLlm,
  cgDraftingPrompt,
  cgGenerating,
  savingDrawingCfg,
  onDraftPrompt,
  onSaveConfig,
  onGenerateCg,
  onClose,
}) => {
  return (
    <div
      onClick={() => {
        if (!cgGenerating) {
          theaterFoley.playClick("soft");
          onClose();
        }
      }}
      className="absolute inset-0 z-50 flex items-center justify-center bg-[#231B16]/52 p-4"
    >
      <div
        onClick={(e) => e.stopPropagation()}
        className="grimoire-floating-card theater-subpanel flex max-h-[88vh] w-full max-w-[660px] flex-col overflow-hidden rounded-[14px]"
      >
        <div className="flex items-center justify-between border-b border-[#D8C29B] bg-[#F4E9D6]/90 px-4 py-2.5">
          <div className="flex items-center gap-2 min-w-0">
            <span className="text-[#9E3B49] text-[12px]">✦</span>
            <span
              style={{ fontFamily: "var(--font-display)" }}
              className="text-[14px] font-semibold tracking-[0.04em] text-[#2F231A]"
            >
              本幕插画工坊
            </span>
            <span className="text-[11px] text-[#846D4E] truncate">
              CAPUT {displayedPageRoman} · 兼容 OpenAI / Gemini / Vertex AI
            </span>
          </div>
          <button
            type="button"
            disabled={cgGenerating}
            onClick={() => {
              theaterFoley.playClick("soft");
              onClose();
            }}
            className="text-[12px] text-[#7D6A50] hover:text-[#2F2418] disabled:opacity-40 cursor-pointer"
          >
            ✕
          </button>
        </div>

        <div className="flex-1 overflow-y-auto px-4 py-3.5 space-y-4 text-[12px] text-[#3B2E24]">
          <div className="space-y-2">
            <div className="grimoire-section-rule justify-between">
              <div className="flex items-center gap-2">
                <span>I</span>
                <span>绘图接口与模型（可覆盖全局魔力回路）</span>
              </div>
              <span className="text-[10.5px] font-normal text-[#7E684A]">
                {(() => {
                  const effProv = drawingDraft.provider || globalImagePrimary?.provider || "";
                  const effModel = drawingDraft.model || globalImagePrimary?.model || "";
                  const found = compatibleDrawingProviders.find((p) => p.name === effProv);
                  if (!effProv || !effModel) return "尚未指定生图模型";
                  return `${found?.protocolLabel ?? "自定义"} · ${effProv} / ${effModel}`;
                })()}
              </span>
            </div>

            <div className="grid grid-cols-2 gap-2.5">
              <div className="space-y-1">
                <label className="block text-[10.5px] text-[#7A6447]">绘图供应商</label>
                <select
                  value={drawingDraft.provider ?? ""}
                  onChange={(e) => {
                    const nextProv = e.target.value || null;
                    const match = compatibleDrawingProviders.find((p) => p.name === nextProv);
                    const firstImageModel =
                      match?.models.find((m) => m.isImage)?.id ?? match?.models[0]?.id ?? null;
                    setDrawingDraft((prev) => ({
                      ...prev,
                      provider: nextProv,
                      model: nextProv ? firstImageModel : null,
                    }));
                  }}
                  className="grimoire-ledger-input w-full !py-1.5 !text-[12px]"
                >
                  <option value="">
                    跟随全局魔力回路
                    {globalImagePrimary?.provider && globalImagePrimary?.model
                      ? `（${globalImagePrimary.provider} · ${globalImagePrimary.model}）`
                      : "（未配置）"}
                  </option>
                  {compatibleDrawingProviders.map((p) => (
                    <option key={p.name} value={p.name}>
                      {p.name} · {p.protocolLabel}
                    </option>
                  ))}
                </select>
              </div>

              <div className="space-y-1">
                <label className="block text-[10.5px] text-[#7A6447]">
                  生图模型（可下拉选择或直接填写模型 ID）
                </label>
                {drawingDraft.provider ? (
                  <div className="flex gap-1.5">
                    <input
                      type="text"
                      list="theater-drawing-model-list"
                      value={drawingDraft.model ?? ""}
                      onChange={(e) =>
                        setDrawingDraft((prev) => ({
                          ...prev,
                          model: e.target.value || null,
                        }))
                      }
                      placeholder="如 gemini-2.5-flash-image / imagen-3.0-generate-002 / gpt-image-1"
                      className="grimoire-ledger-input flex-1 !py-1.5 !text-[12px] font-mono"
                    />
                    <datalist id="theater-drawing-model-list">
                      {(
                        compatibleDrawingProviders.find((p) => p.name === drawingDraft.provider)
                          ?.models ?? []
                      ).map((m) => (
                        <option key={m.id} value={m.id}>
                          {m.isImage ? `${m.id}（推荐生图）` : m.id}
                        </option>
                      ))}
                    </datalist>
                  </div>
                ) : (
                  <div className="rounded-[7px] border border-[#DFCEA9] bg-[#F6EFE0]/80 px-2.5 py-1.5 text-[11.5px] text-[#6E5C45]">
                    {globalImagePrimary?.model
                      ? `全局模型：${globalImagePrimary.model}`
                      : "请在左侧选一个供应商，或前往「星相仪 → 魔力回路」配置全局绘图模型"}
                  </div>
                )}
              </div>
            </div>
          </div>

          <div className="space-y-2">
            <div className="grimoire-section-rule">
              <span>II</span>
              <span>画幅、参考图与风格</span>
            </div>

            <div className="grid grid-cols-2 gap-2.5">
              <div className="space-y-1">
                <label className="block text-[10.5px] text-[#7A6447]">画面尺寸 / 比例</label>
                <select
                  value={drawingDraft.size ?? "1536x1024"}
                  onChange={(e) => setDrawingDraft((prev) => ({ ...prev, size: e.target.value }))}
                  className="grimoire-ledger-input w-full !py-1.5 !text-[12px]"
                >
                  <option value="1536x1024">横幅轻小说 3:2（1536×1024 · 推荐）</option>
                  <option value="1792x1024">宽银幕 16:9（1792×1024）</option>
                  <option value="1024x1536">竖幅立绘 2:3（1024×1536）</option>
                  <option value="1024x1792">长竖幅 9:16（1024×1792）</option>
                  <option value="1024x1024">方图 1:1（1024×1024）</option>
                  <option value="auto">由模型自动决定</option>
                </select>
              </div>

              <div className="space-y-1">
                <label className="block text-[10.5px] text-[#7A6447]">
                  画质档位（OpenAI 接口生效）
                </label>
                <select
                  value={drawingDraft.quality ?? "auto"}
                  onChange={(e) =>
                    setDrawingDraft((prev) => ({ ...prev, quality: e.target.value }))
                  }
                  className="grimoire-ledger-input w-full !py-1.5 !text-[12px]"
                >
                  <option value="auto">自动（默认）</option>
                  <option value="standard">标准（standard）</option>
                  <option value="hd">高清（hd）</option>
                  <option value="high">高精细（high）</option>
                  <option value="medium">中等（medium）</option>
                </select>
              </div>
            </div>

            <div className="space-y-1">
              <label className="block text-[10.5px] text-[#7A6447]">
                固定画风前缀（可选，自动叠加在提炼提示词前）
              </label>
              <input
                type="text"
                value={drawingDraft.stylePrefix}
                onChange={(e) =>
                  setDrawingDraft((prev) => ({ ...prev, stylePrefix: e.target.value }))
                }
                placeholder="例如：anime light novel watercolor illustration, warm sunlight, soft cel shading"
                className="grimoire-ledger-input w-full !py-1.5 !text-[12px]"
              />
            </div>

            <div className="grid grid-cols-3 gap-2 pt-0.5 text-[11.5px]">
              <label className="flex items-center gap-1.5 cursor-pointer select-none">
                <GrimoireCheckbox
                  checked={drawingDraft.useCardReference}
                  onChange={(checked) =>
                    setDrawingDraft((prev) => ({ ...prev, useCardReference: checked }))
                  }
                />
                <span title="外部角色卡将携带该卡自带头像/立绘作多图参考（绝不套用伊蕾娜人设）；仅原版伊蕾娜卡使用官方设定集">
                  携带角色立绘参考
                </span>
              </label>
              <label className="flex items-center gap-1.5 cursor-pointer select-none">
                <GrimoireCheckbox
                  checked={drawingDraft.distillPromptWithLlm}
                  onChange={(checked) =>
                    setDrawingDraft((prev) => ({ ...prev, distillPromptWithLlm: checked }))
                  }
                />
                <span title="使用当前剧情 LLM 将本页正文提炼为纯净画面描述（自动剔除状态栏与思绪）">
                  AI 自动提炼画面
                </span>
              </label>
              <label className="flex items-center gap-1.5 cursor-pointer select-none">
                <GrimoireCheckbox
                  checked={drawingDraft.autoBackdrop}
                  onChange={(checked) =>
                    setDrawingDraft((prev) => ({ ...prev, autoBackdrop: checked }))
                  }
                />
                <span title="默认关闭以节省额度；开启后场景切换时才会在后台静默绘制空景背景">
                  转场自动绘背景
                </span>
              </label>
            </div>
          </div>

          <div className="space-y-1.5">
            <div className="grimoire-section-rule justify-between">
              <div className="flex items-center gap-2">
                <span>III</span>
                <span>本幕画面提示词</span>
                {cgPromptUsedLlm && (
                  <span className="rounded border border-[#C5A265]/55 bg-[#F7ECD7] px-1.5 py-0.2 text-[10px] font-normal text-[#7A5628]">
                    AI 已提炼
                  </span>
                )}
              </div>
              <GrimoireButton
                variant="parchment"
                size="xs"
                disabled={cgDraftingPrompt || cgGenerating}
                onClick={() => void onDraftPrompt()}
                className="!text-[#7A2A34]"
              >
                {cgDraftingPrompt ? "提炼中…" : "✦ 重新提炼本幕画面"}
              </GrimoireButton>
            </div>
            <textarea
              rows={5}
              value={cgPromptDraft}
              onChange={(e) => setCgPromptDraft(e.target.value)}
              placeholder={
                cgDraftingPrompt
                  ? "正在根据本页正文与角色设定提炼纯净画面提示词……"
                  : "可在此直接微调画面主体、表情、动作、构图与光影；自动剔除状态栏文本"
              }
              className="grimoire-ledger-area w-full font-serif !text-[12.5px] !leading-[1.7] resize-y"
            />
            <div className="text-[10.5px] text-[#846D4E]">
              提示：Gemini 原生生图（如 <code className="font-mono">gemini-2.5-flash-image</code>
              ）与 OpenAI <code className="font-mono">gpt-image-1</code>{" "}
              均支持携带角色立绘作参考图；Vertex / Gemini 的{" "}
              <code className="font-mono">imagen-*</code> 走纯文本生图接口。
            </div>
          </div>
        </div>

        <div className="flex items-center justify-between gap-2 border-t border-[#D8C29B] bg-[#F4E9D6]/85 px-4 py-2.5">
          <GrimoireButton
            variant="parchment"
            size="sm"
            disabled={savingDrawingCfg || cgGenerating}
            onClick={() => void onSaveConfig(false)}
          >
            {savingDrawingCfg ? "保存中…" : "仅保存配置"}
          </GrimoireButton>
          <div className="flex items-center gap-2">
            <GrimoireButton
              variant="parchment"
              size="sm"
              disabled={cgGenerating}
              onClick={() => {
                theaterFoley.playClick("soft");
                onClose();
              }}
            >
              取消
            </GrimoireButton>
            <GrimoireButton
              variant="seal"
              size="md"
              disabled={cgGenerating || cgDraftingPrompt}
              onClick={() => {
                void (async () => {
                  await onSaveConfig(true);
                  await onGenerateCg({
                    prompt: cgPromptDraft.trim() || undefined,
                    force: true,
                    size: drawingDraft.size ?? undefined,
                    quality: drawingDraft.quality ?? undefined,
                    provider: drawingDraft.provider,
                    model: drawingDraft.model,
                    useCardReference: drawingDraft.useCardReference,
                  });
                })();
              }}
            >
              {cgGenerating
                ? "绘就中…"
                : hasExistingCg
                  ? "✦ 强制重绘本幕"
                  : "✦ 落笔绘就插画"}
            </GrimoireButton>
          </div>
        </div>
      </div>
    </div>
  );
};
