import { ttsServiceIdForProvider, type TtsServiceStatus } from "../Service/tts";

interface StatusTabProps {
  levelDesc: string;
  currentMood: string;
  intimacy: number;
  ttsServices: TtsServiceStatus[];
  activeTtsProvider?: string;
  onRefreshTtsServices: () => void;
  onForceState: (newIntimacy: number | null, newMood: string | null) => void;
}

export default function StatusTab(props: StatusTabProps) {
  const {
    levelDesc,
    currentMood,
    intimacy,
    ttsServices,
    activeTtsProvider,
    onRefreshTtsServices,
    onForceState,
  } = props;

  return (
    <div className="flex flex-col gap-3.5 text-xs text-[var(--elaina-text-main)] bg-[var(--elaina-bg-deep)]/30 border border-[var(--elaina-border-glass)] rounded-2xl p-4 backdrop-blur-xl">
      <div className="flex justify-between items-center bg-[var(--elaina-bg-surface)]/40 border border-[var(--elaina-border-glass)] px-3.5 py-2.5 rounded-xl">
        <span className="text-[var(--elaina-text-muted)] font-medium">关系档位:</span>
        <span className="font-bold text-[var(--elaina-gold)] drop-shadow-[0_0_6px_var(--elaina-gold-glow)]">
          {levelDesc || "正常的毒舌吐槽、冷静旁观的旅行者"}
        </span>
      </div>
      <div className="flex justify-between items-center bg-[var(--elaina-bg-surface)]/40 border border-[var(--elaina-border-glass)] px-3.5 py-2.5 rounded-xl">
        <span className="text-[var(--elaina-text-muted)] font-medium">当前情绪:</span>
        <span className="font-bold text-purple-300 drop-shadow-[0_0_6px_rgba(196,168,245,0.4)]">{currentMood}</span>
      </div>

      <div className="flex flex-col gap-2.5 border-t border-[var(--elaina-border-glass)] pt-3.5">
        <div className="flex items-center justify-between gap-2 px-1">
          <span className="text-[var(--elaina-text-muted)] font-bold">语音合成服务:</span>
          <div className="flex gap-1.5">
            <button onClick={onRefreshTtsServices} className="bg-[var(--elaina-bg-deep)]/60 hover:bg-[var(--elaina-primary)]/30 border border-[var(--elaina-border-glass)] text-[var(--elaina-text-main)] px-2.5 py-1 rounded-lg text-[10px] transition-all font-semibold">
              刷新状态
            </button>
          </div>
        </div>
        <div className="grid grid-cols-1 gap-2">
          {ttsServices.map((service) => {
            const isCurrent = service.service === ttsServiceIdForProvider(activeTtsProvider ?? "");
            return (
              <div key={service.service} className="flex items-center justify-between gap-3 bg-[var(--elaina-bg-surface)]/30 border border-[var(--elaina-border-glass)] rounded-xl px-3 py-2 hover:bg-[var(--elaina-bg-surface)]/50 transition-all">
                <div className="flex flex-col">
                  <span className="font-bold text-[var(--elaina-text-main)]">{service.label}</span>
                  <span className="text-[10px] text-[var(--elaina-text-muted)] mt-0.5">127.0.0.1:{service.port}</span>
                </div>
                <div className="flex items-center gap-2">
                  <div className="flex flex-col items-end">
                    <span className={`text-[10px] font-bold tracking-wider ${service.online ? "text-emerald-400 drop-shadow-[0_0_4px_rgba(52,211,153,0.3)]" : "text-rose-400/90"}`}>{service.online ? "● 运行中" : "○ 未监听"}</span>
                    {service.model_status && service.model_status !== "unloaded" && (
                      <span className={`text-[9px] ${
                        service.model_status === "ready" ? "text-emerald-400/70" :
                        service.model_status === "failed" ? "text-rose-400/70" :
                        service.model_status === "loading" ? "text-amber-400/70" :
                        "text-[var(--elaina-text-muted)]/60"
                      }`}>
                        {service.model_status === "ready" ? "模型就绪" :
                         service.model_status === "failed" ? "模型失败" :
                         service.model_status === "loading" ? "加载中..." :
                         "模型状态未知"}
                      </span>
                    )}
                  </div>
                  {isCurrent ? (
                    <span className="bg-[var(--elaina-bg-deep)] border border-[var(--elaina-gold)] text-[var(--elaina-gold)] px-2 py-1 rounded-lg text-[10px] font-bold shadow-[0_0_8px_var(--elaina-gold-glow)]">
                      使用中
                    </span>
                  ) : (
                    <span className="rounded-lg border border-[var(--elaina-border-glass)] px-2 py-1 text-[10px] text-[var(--elaina-text-muted)]">
                      诊断
                    </span>
                  )}
                </div>
              </div>
            );
          })}
        </div>
        <div className="text-[10px] text-[var(--elaina-text-muted)] leading-relaxed px-1">
          引擎选择、启动、模型加载与语音验证统一在“模型与语音合成”设置中完成；这里仅显示诊断状态。
        </div>
      </div>

      <div className="flex flex-col gap-2 border-t border-[var(--elaina-border-glass)] pt-3.5">
        <span className="text-[var(--elaina-text-muted)] font-bold mb-0.5 px-1">设定亲密度 ({intimacy.toFixed(1)}):</span>
        <div className="grid grid-cols-2 gap-2">
          <button onClick={() => onForceState(10.0, null)} className="bg-[var(--elaina-bg-deep)]/60 hover:bg-[var(--elaina-primary)]/20 border border-[var(--elaina-border-glass)] text-[var(--elaina-text-main)] py-1.5 rounded-lg text-[10px] transition-all font-semibold">
            10 (冷淡疏离)
          </button>
          <button onClick={() => onForceState(35.0, null)} className="bg-[var(--elaina-bg-deep)]/60 hover:bg-[var(--elaina-primary)]/20 border border-[var(--elaina-border-glass)] text-[var(--elaina-text-main)] py-1.5 rounded-lg text-[10px] transition-all font-semibold">
            35 (日常毒舌)
          </button>
          <button onClick={() => onForceState(65.0, null)} className="bg-[var(--elaina-bg-deep)]/60 hover:bg-[var(--elaina-primary)]/20 border border-[var(--elaina-border-glass)] text-[var(--elaina-text-main)] py-1.5 rounded-lg text-[10px] transition-all font-semibold">
            65 (温柔同伴)
          </button>
          <button onClick={() => onForceState(90.0, null)} className="bg-[var(--elaina-bg-deep)]/60 hover:bg-[var(--elaina-primary)]/20 border border-[var(--elaina-border-glass)] text-[var(--elaina-text-main)] py-1.5 rounded-lg text-[10px] transition-all font-semibold">
            90 (甜度拉满)
          </button>
        </div>
      </div>

      <div className="flex flex-col gap-2 border-t border-[var(--elaina-border-glass)] pt-3.5">
        <span className="text-[var(--elaina-text-muted)] font-bold mb-0.5 px-1">设定心情:</span>
        <div className="flex flex-wrap gap-1.5 px-1">
          {["Normal", "Happy", "Teasing", "Sulking", "Proud"].map((m) => (
            <button
              key={m}
              onClick={() => onForceState(null, m)}
              className={`px-3 py-1 rounded-lg text-[10px] transition-all ${
                currentMood === m
                  ? "bg-gradient-to-r from-[var(--elaina-primary)] to-[var(--elaina-primary-light)] border border-[var(--elaina-primary-light)]/20 text-white font-bold shadow-[0_0_8px_rgba(124,92,191,0.4)]"
                  : "bg-[var(--elaina-bg-deep)]/60 hover:bg-[var(--elaina-primary)]/20 border border-[var(--elaina-border-glass)] text-[var(--elaina-text-main)] font-semibold"
              }`}
            >
              {m}
            </button>
          ))}
        </div>
      </div>
    </div>
  );
}
