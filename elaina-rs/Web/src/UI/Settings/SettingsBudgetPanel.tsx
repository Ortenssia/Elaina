import type { ReactNode } from "react";
import type { MemoryConfig, ProviderConfig, RuntimeConfig } from "../../Service/tts";
import { budgetErrors } from "../../Service/settings/budgetSettings";
import { SettingsNumberField as NumberField } from "./SettingsNumberField";

interface Props {
  config: RuntimeConfig;
  onUpdateMemory: (patch: Partial<MemoryConfig>) => void;
  onUpdateProvider: (name: string, patch: Partial<ProviderConfig>) => void;
  onUpdateAgentLimit: (limit: number) => void;
}

const Card = ({ title, children }: { title: string; children: ReactNode }) => (
  <section className="rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/25 p-4">
    <h4 className="mb-3 text-xs font-bold text-[var(--elaina-gold)]">{title}</h4>
    {children}
  </section>
);

export function SettingsBudgetPanel({ config, onUpdateMemory, onUpdateProvider, onUpdateAgentLimit }: Props) {
  const memory = config.memory;
  const errors = budgetErrors(config);
  const manualCap = memory?.requestContextWindowTokens != null;
  const recall = memory ? memory.contextWindowTokens - memory.reservedOutputTokens - memory.systemPromptTokens : 0;
  return (
    <div className="flex flex-col gap-3" data-settings-budgets>
      <div className="rounded-xl border border-[var(--elaina-gold)]/25 bg-[var(--elaina-gold)]/5 p-4">
        <h3 className="text-sm font-bold text-[var(--elaina-gold)]">对话与资源预算</h3>
        <p className="mt-1 text-[11px] leading-relaxed text-[var(--elaina-text-muted)]">调节带入多少记忆、回复多长，以及工具能调用多少次。修改后自动保存；输入不完整或数值无效时会暂停保存。</p>
      </div>
      {errors.length > 0 && <div role="alert" className="rounded-xl border border-rose-400/30 bg-rose-950/25 p-3 text-xs leading-relaxed text-rose-200">
        <p className="font-bold">请修正以下数值以恢复自动保存</p>
        <ul className="mt-1 list-inside list-disc">{errors.map((error) => <li key={error}>{error}</li>)}</ul>
      </div>}
      {memory && <>
        <Card title="上下文与记忆">
          <div className="grid gap-4 sm:grid-cols-2">
            <NumberField label="记忆选取总预算" unit="token" value={memory.contextWindowTokens} min={1}
              onChange={(contextWindowTokens) => onUpdateMemory({ contextWindowTokens })}
              hint="包含下方的输出与提示词预留，用于挑选记忆；不代表模型的完整上下文容量。" />
            <NumberField label="输出预留" unit="token" value={memory.reservedOutputTokens}
              onChange={(reservedOutputTokens) => onUpdateMemory({ reservedOutputTokens })}
              hint="从记忆选取预算中留出的回复空间。完整请求检查取此值与提供商最大输出的较大者。" />
          </div>
          <p className="mt-3 text-[11px] text-[var(--elaina-text-muted)]">扣除输出与系统提示词预留后，记忆可用约 <strong className="text-[var(--elaina-text-main)]">{Number.isFinite(recall) ? Math.max(0, recall).toLocaleString() : "—"}</strong> token。</p>
          <div className="mt-4 border-t border-[var(--elaina-border-glass)] pt-3">
            <label className="flex items-center gap-2 text-xs text-[var(--elaina-text-main)]">
              <input type="checkbox" checked={manualCap} onChange={(event) => onUpdateMemory({ requestContextWindowTokens: event.target.checked ? NaN : null })} />
              手动限制完整请求上下文
            </label>
            <p className="my-2 text-[10px] leading-relaxed text-[var(--elaina-text-muted)]">默认关闭，由提供商按实际模型容量检查。开启后按本地估算限制系统提示词、历史、工具定义和输出预留；模型别名的估算可能偏大。请按所用模型容量填写，过低会阻止对话。</p>
            {manualCap && <NumberField label="完整请求上限" unit="token" value={memory.requestContextWindowTokens!} min={1}
              onChange={(requestContextWindowTokens) => onUpdateMemory({ requestContextWindowTokens })}
              hint="应用于兼容接口请求；使用多个模型时请兼顾各自的容量。关闭开关可撤销本地上限。" />}
          </div>
          <details className="mt-4 border-t border-[var(--elaina-border-glass)] pt-3">
            <summary className="cursor-pointer text-xs text-[var(--elaina-gold)]">高级记忆分配</summary>
            <div className="mt-3 grid gap-4 sm:grid-cols-2">
              <NumberField label="系统提示词预留" unit="token" value={memory.systemPromptTokens}
                onChange={(systemPromptTokens) => onUpdateMemory({ systemPromptTokens })} hint="仅用于记忆选取时的空间预留，不截断角色设定。" />
              <NumberField label="历史对话最低预留" unit="token" value={memory.minDialogueTokens}
                onChange={(minDialogueTokens) => onUpdateMemory({ minDialogueTokens })} />
              <NumberField label="事实分配比例" unit="% · 0–60" max={60} step={0.1} value={memory.factsRatio * 100}
                onChange={(value) => onUpdateMemory({ factsRatio: value / 100 })} hint="相对扣除输出预留后的预算，是软分配上限。" />
              <NumberField label="世界书分配比例" unit="% · 0–60" max={60} step={0.1} value={memory.loreRatio * 100}
                onChange={(value) => onUpdateMemory({ loreRatio: value / 100 })} hint="与事实、历史共享总预算，未用空间可留给对话。" />
              <NumberField label="相关历史分配比例" unit="% · 0–80" max={80} step={0.1} value={memory.relevantHistoryRatio * 100}
                onChange={(value) => onUpdateMemory({ relevantHistoryRatio: value / 100 })} hint="占历史对话预算的比例，剩余部分用于最近对话。" />
              <NumberField label="世界书字符上限" unit="字符" value={memory.maxLoreChars}
                onChange={(maxLoreChars) => onUpdateMemory({ maxLoreChars })} />
              <NumberField label="世界书条目上限" unit="条" value={memory.maxLoreEntries}
                onChange={(maxLoreEntries) => onUpdateMemory({ maxLoreEntries })} />
            </div>
          </details>
        </Card>
      </>}
      <Card title="模型回应参数">
        <p className="mb-3 text-[10px] leading-relaxed text-[var(--elaina-text-muted)]">每个提供商独立保存；绑定到该提供商的模型共用这些值。模型选择与连接信息仍在「魔力回路」。</p>
        <div className="grid gap-3">
          {Object.entries(config.providers).map(([name, provider]) => <div key={name} className="rounded-lg border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/30 p-3">
            <div className="mb-3 break-all text-xs font-bold text-[var(--elaina-text-main)]">{name}
              {config.reason_primary.provider === name && <span className="ml-2 text-[10px] font-normal text-[var(--elaina-gold)]">当前主推理</span>}
            </div>
            <div className="grid gap-3 sm:grid-cols-2">
              <NumberField label={`${name} 最大输出`} unit="token" min={1} value={provider.max_tokens}
                onChange={(max_tokens) => onUpdateProvider(name, { max_tokens })} hint="实际支持的回复长度以所用模型为准。" />
              <NumberField label={`${name} 等待时间`} unit="秒" min={1} value={provider.timeout_seconds}
                onChange={(timeout_seconds) => onUpdateProvider(name, { timeout_seconds })} />
              <NumberField label={`${name} 采样温度`} unit="0–2" max={2} step={0.05} value={provider.temperature}
                onChange={(temperature) => onUpdateProvider(name, { temperature })} hint="越高越随机；具体支持范围以提供商为准。" />
            </div>
          </div>)}
          {Object.keys(config.providers).length === 0 && <p className="text-[var(--elaina-text-muted)]">先在「魔力回路」添加提供商。</p>}
        </div>
      </Card>
      {config.agent_runtime && <Card title="Agent 工具调用">
        <NumberField label="单轮工具调用上限" unit="次" value={config.agent_runtime.max_iterations}
          onChange={onUpdateAgentLimit} hint="单轮对话所有工具共用的上限，0 表示不执行工具。任务自身的权限和调用额度仍可能更低。" />
      </Card>}
    </div>
  );
}
