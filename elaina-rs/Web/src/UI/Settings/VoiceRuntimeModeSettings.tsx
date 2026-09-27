import { useEffect, useId } from "react";
import type { VoiceRuntimeModeSection } from "../../Service/settings/settingsSectionTypes";
import type { VoiceRuntimeMode } from "../../Service/tts";

const modeLabels: Record<VoiceRuntimeMode, string> = { balanced: "均衡", performance: "性能" };

export function VoiceRuntimeModeSettings({ settings, serviceBusy, service = "style-bert-vits2-jpextra" }: {
  settings: VoiceRuntimeModeSection;
  serviceBusy: boolean;
  service?: string;
}) {
  const { busy, error, refresh, save, restart } = settings;
  const status = settings.status?.service === service ? settings.status : null;
  const group = useId();
  useEffect(() => { void refresh(service); }, [refresh, service]);
  const policy = status?.policy;
  const disabled = busy || serviceBusy || !status?.available || !policy || !!policy.override_mode;

  return (
    <section aria-label="语音运行模式" aria-busy={busy}
      className="rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/30 p-3">
      <div className="flex items-center justify-between gap-3">
        <h4 className="text-xs font-bold text-[var(--elaina-text-main)]">语音运行模式</h4>
        <button type="button" disabled={busy || serviceBusy} onClick={() => void refresh(service)}
          className="text-xs text-[var(--elaina-gold)] disabled:opacity-40">{busy ? "处理中…" : "刷新状态"}</button>
      </div>
      <p className="mt-1 text-[11px] text-[var(--elaina-text-muted)]">
        均衡模式节省内存，性能模式优先加快语音合成，两种模式保持相同模型精度。
      </p>
      <fieldset disabled={disabled} className="mt-3 grid gap-2 sm:grid-cols-2">
        <legend className="sr-only">选择语音运行模式，选择后自动保存</legend>
        {(["balanced", "performance"] as const).map((mode) => (
          <label key={mode} className="flex items-start gap-2 rounded-lg border border-[var(--elaina-border-glass)] p-2.5 text-xs text-[var(--elaina-text-main)] has-[:disabled]:opacity-50">
            <input type="radio" name={group} value={mode} checked={policy?.saved_mode === mode}
              disabled={mode === "performance" && !policy?.performance_available}
              onChange={() => void save(mode, service)} className="mt-0.5 accent-[var(--elaina-gold)]" />
            <span><span className="font-semibold">{modeLabels[mode]}{mode === "balanced" ? "（默认）" : ""}</span>
              <span className="mt-1 block text-[var(--elaina-text-muted)]">
                {mode === "balanced" ? "减少计算缓存占用，适合同时运行其他应用。" : "复用计算缓存，合成更快，但会占用更多内存和显存。"}
              </span>
            </span>
          </label>
        ))}
      </fieldset>
      <div aria-live="polite" className="mt-2 space-y-1 text-[11px] text-[var(--elaina-text-muted)]">
        {!status && !error && <p>正在读取运行模式…</p>}
        {status && !status.available && <p>{status.unavailable_reason}</p>}
        {policy && <>
          <p>已保存：{modeLabels[policy.saved_mode]} · 当前运行：{status?.running_mode
            ? modeLabels[status.running_mode] : status?.online ? "当前服务未报告模式" : "服务未启动"}</p>
          {policy.override_mode && <p>启动环境已固定为{modeLabels[policy.override_mode]}模式，请先移除环境覆盖后再修改。</p>}
          {!policy.performance_available && <p>性能模式暂不可用，需要先完成本机性能验证。</p>}
          {policy.saved_mode !== policy.effective_mode && !policy.override_mode
            && <p>性能验证已失效，下次启动将使用均衡模式。</p>}
          {status?.running_reason && <p>当前服务已回退到均衡模式，请刷新验证状态后重启。</p>}
          <p>选择后自动保存，正在播放的语音不受影响；下次启动语音服务时生效。</p>
          {status?.restart_required && (status.restart_available
            ? <button type="button" disabled={busy || serviceBusy} onClick={() => void restart(service)}
                className="mt-1 rounded-lg border border-[var(--elaina-gold)]/30 px-3 py-1.5 text-[var(--elaina-gold)] disabled:opacity-40">重启语音服务并应用</button>
            : <p>需要通过语音服务原来的启动方式重启，才能应用已保存的模式。</p>)}
        </>}
        {error && <p role="alert" className="text-rose-300">运行模式操作失败：{error}</p>}
      </div>
    </section>
  );
}
