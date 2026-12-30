import React, { useState } from "react";
import type { ApiKeyRotationStrategy, ProviderApiType } from "../../Service/tts";

interface ProviderKeyPoolEditorProps {
  apiType?: ProviderApiType;
  primaryKey: string;
  extraKeys?: string[];
  strategy?: ApiKeyRotationStrategy;
  autoPruneExhausted?: boolean;
  inputClassName: string;
  variant?: "parchment" | "dark";
  onChangePrimaryKey?: (next: string) => void;
  onChangeExtraKeys: (next: string[]) => void;
  onChangeStrategy: (next: ApiKeyRotationStrategy) => void;
  onChangeAutoPruneExhausted?: (next: boolean) => void;
}

export const ProviderKeyPoolEditor: React.FC<ProviderKeyPoolEditorProps> = ({
  apiType,
  primaryKey,
  extraKeys = [],
  strategy = "failover",
  autoPruneExhausted = false,
  inputClassName,
  variant = "parchment",
  onChangePrimaryKey,
  onChangeExtraKeys,
  onChangeStrategy,
  onChangeAutoPruneExhausted,
}) => {
  const [revealedIdx, setRevealedIdx] = useState<Record<number, boolean>>({});
  const [batchOpen, setBatchOpen] = useState(false);
  const [batchDraft, setBatchDraft] = useState("");

  const isDark = variant === "dark";
  const effectiveCount =
    (primaryKey.trim() ? 1 : 0) +
    extraKeys.filter((k) => k.trim().length > 0).length;
  const hasPool = extraKeys.length > 0 || effectiveCount >= 2;

  const handleAddSlot = () => {
    onChangeExtraKeys([...extraKeys, ""]);
  };

  const handleUpdateSlot = (index: number, value: string) => {
    const next = [...extraKeys];
    next[index] = value;
    onChangeExtraKeys(next);
  };

  const handleRemoveSlot = (index: number) => {
    const next = extraKeys.filter((_, i) => i !== index);
    onChangeExtraKeys(next);
    setRevealedIdx({});
  };

  const handleApplyBatch = () => {
    const lines = batchDraft
      .split(/\r?\n/)
      .map((line) => line.trim())
      .filter((line) => line.length > 0 && !line.startsWith("#"));
    if (lines.length === 0) {
      setBatchOpen(false);
      return;
    }
    const existing = new Set<string>();
    if (primaryKey.trim()) existing.add(primaryKey.trim());
    const nextExtras = extraKeys.filter((k) => k.trim().length > 0);
    for (const k of nextExtras) existing.add(k.trim());

    let nextPrimary = primaryKey.trim();
    for (const key of lines) {
      if (existing.has(key)) continue;
      existing.add(key);
      if (!nextPrimary && onChangePrimaryKey) {
        nextPrimary = key;
        onChangePrimaryKey(key);
      } else {
        nextExtras.push(key);
      }
    }
    onChangeExtraKeys(nextExtras);
    setBatchDraft("");
    setBatchOpen(false);
  };

  const pillBtn = isDark
    ? "rounded-md border border-[var(--elaina-border-glass)] px-2 py-0.5 text-[10.5px] text-[var(--elaina-gold)] hover:bg-white/5 cursor-pointer transition-colors"
    : "rounded-md border border-[#C5A265]/45 bg-[#FBF7EE] px-2 py-0.5 text-[10.5px] font-medium text-[#6B502C] hover:bg-[#F3E8D0] cursor-pointer transition-colors";

  const activeStratBtn = isDark
    ? "bg-[var(--elaina-primary)] text-white border-transparent"
    : "bg-[#38487E] text-[#FBF7EE] border-[#2C3966]";
  const idleStratBtn = isDark
    ? "bg-transparent text-[var(--elaina-text-muted)] border-[var(--elaina-border-glass)] hover:bg-white/5"
    : "bg-[#FBF7EE] text-[#6E5C49] border-[#D5C2A0] hover:bg-[#F2E7CF]";

  return (
    <div className="mt-2.5 space-y-2">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex flex-wrap items-center gap-1.5">
          <button
            type="button"
            onClick={handleAddSlot}
            className={pillBtn}
            title="给同一接口地址追加备用 API 密钥，限流或失效时自动切换"
          >
            + 备用密钥
          </button>
          <button
            type="button"
            onClick={() => setBatchOpen((v) => !v)}
            className={pillBtn}
            title="按行批量粘贴多条 API 密钥（自动去重）"
          >
            {batchOpen ? "收起批量导入" : "批量粘贴"}
          </button>
          {effectiveCount >= 2 && (
            <span
              className={
                isDark
                  ? "rounded border border-emerald-400/30 bg-emerald-500/10 px-1.5 py-0.5 text-[10px] text-emerald-200"
                  : "rounded border border-[#4D7B63]/35 bg-[#4D7B63]/10 px-1.5 py-0.5 text-[10px] font-medium text-[#2F5B44]"
              }
            >
              密钥池 · {effectiveCount} 条
            </span>
          )}
          {onChangeAutoPruneExhausted && (
            <button
              type="button"
              onClick={() => onChangeAutoPruneExhausted(!autoPruneExhausted)}
              className={`rounded-md border px-2 py-0.5 text-[10.5px] cursor-pointer transition-colors ${
                autoPruneExhausted
                  ? isDark
                    ? "border-amber-400/60 bg-amber-500/20 text-amber-200 font-medium"
                    : "border-[#9E3B49]/55 bg-[#F8E7E2] text-[#7A2A34] font-medium"
                  : idleStratBtn
              }`}
              title="适用于一次性有限额度密钥池（如 Ortensia）：同一密钥连续 3 次返回额度耗尽（token quota is not enough 等）时，自动从配置中移除并顺位切换下一条；可充值主密钥请勿开启"
            >
              {autoPruneExhausted ? "● 耗尽自动移除" : "○ 耗尽自动移除"}
            </button>
          )}
        </div>

        {hasPool && (
          <div
            className="inline-flex items-center gap-1 text-[10.5px]"
            role="group"
            aria-label="多密钥调度策略"
          >
            <span className={isDark ? "text-[var(--elaina-text-muted)]" : "text-[#85725C]"}>
              调度：
            </span>
            <button
              type="button"
              onClick={() => onChangeStrategy("failover")}
              className={`rounded-md border px-2 py-0.5 cursor-pointer transition-colors ${
                strategy === "failover" ? activeStratBtn : idleStratBtn
              }`}
              title="优先使用主密钥；遇到 429 限流或 401/402/403 失效时自动冷却并切换下一条"
            >
              顺位容灾
            </button>
            <button
              type="button"
              onClick={() => onChangeStrategy("round_robin")}
              className={`rounded-md border px-2 py-0.5 cursor-pointer transition-colors ${
                strategy === "round_robin" ? activeStratBtn : idleStratBtn
              }`}
              title="每次请求在健康密钥间轮换分摊限额；异常密钥同样自动冷却跳过"
            >
              轮询分流
            </button>
          </div>
        )}
      </div>

      {batchOpen && (
        <div
          className={
            isDark
              ? "rounded-lg border border-[var(--elaina-border-glass)] bg-black/20 p-2.5 space-y-2"
              : "rounded-lg border border-[#D4C09B]/80 bg-[#FBF7EE]/90 p-2.5 space-y-2"
          }
        >
          <textarea
            rows={4}
            value={batchDraft}
            onChange={(e) => setBatchDraft(e.target.value)}
            placeholder="每行一条 API Key，例如：\nsk-xxxx...\nsk-yyyy...\n（会自动去除空白与重复项；Service Account 多行 JSON 请逐条粘贴）"
            spellCheck={false}
            className={`${inputClassName} font-mono text-[11px] leading-relaxed`}
          />
          <div className="flex items-center justify-end gap-2">
            <button
              type="button"
              onClick={() => {
                setBatchDraft("");
                setBatchOpen(false);
              }}
              className={pillBtn}
            >
              取消
            </button>
            <button
              type="button"
              onClick={handleApplyBatch}
              className={
                isDark
                  ? "rounded-md bg-[var(--elaina-primary)] px-2.5 py-1 text-[11px] font-semibold text-white cursor-pointer"
                  : "rounded-md bg-[#38487E] px-2.5 py-1 text-[11px] font-semibold text-[#FBF7EE] hover:bg-[#2F3D6E] cursor-pointer"
              }
            >
              导入密钥池
            </button>
          </div>
        </div>
      )}

      {extraKeys.length > 0 && (
        <div className="space-y-1.5">
          {extraKeys.map((keyVal, idx) => {
            const shown = Boolean(revealedIdx[idx]);
            return (
              <div key={idx} className="flex items-center gap-1.5">
                <span
                  className={
                    isDark
                      ? "w-12 shrink-0 text-[10.5px] text-[var(--elaina-text-muted)]"
                      : "w-12 shrink-0 text-[10.5px] font-medium text-[#7A5E38]"
                  }
                >
                  备用 #{idx + 2}
                </span>
                <input
                  type={shown ? "text" : "password"}
                  autoComplete="off"
                  spellCheck={false}
                  value={keyVal}
                  onChange={(e) => handleUpdateSlot(idx, e.target.value)}
                  placeholder={
                    apiType === "vertex_ai"
                      ? "备用 AQ.… / ya29.… / Service Account JSON 或路径"
                      : `输入备用密钥 #${idx + 2}`
                  }
                  className={inputClassName}
                />
                <button
                  type="button"
                  onClick={() =>
                    setRevealedIdx((prev) => ({ ...prev, [idx]: !prev[idx] }))
                  }
                  className={pillBtn}
                  title={shown ? "隐藏密钥" : "显示密钥"}
                >
                  {shown ? "隐" : "显"}
                </button>
                <button
                  type="button"
                  onClick={() => handleRemoveSlot(idx)}
                  className={
                    isDark
                      ? "rounded-md border border-rose-400/30 px-2 py-0.5 text-[11px] text-rose-200 hover:bg-rose-500/15 cursor-pointer"
                      : "rounded-md border border-[#A13E4C]/35 bg-[#A13E4C]/08 px-2 py-0.5 text-[11px] text-[#9A3342] hover:bg-[#A13E4C]/16 cursor-pointer"
                  }
                  title="移除此备用密钥"
                >
                  ×
                </button>
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
};
