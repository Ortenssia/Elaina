import { ttsServiceIdForProvider, type TtsServiceStatus } from "../Service/tts";

interface StatusTabProps {
  levelDesc: string;
  currentMood: string;
  intimacy: number;
  ttsServices: TtsServiceStatus[];
  activeTtsProvider?: string;
  onRefreshTtsServices: () => void;
  onForceMood: (newMood: string) => void;
}

export default function StatusTab(props: StatusTabProps) {
  const {
    levelDesc,
    currentMood,
    intimacy,
    ttsServices,
    activeTtsProvider,
    onRefreshTtsServices,
    onForceMood,
  } = props;

  return (
    <div className="parchment-card flex flex-col gap-3.5 text-xs text-[#2F2722] rounded-xl p-4">
      <div className="flex justify-between items-center bg-[#F4ECE0]/72 border border-[#C5A265]/32 px-3.5 py-2.5 rounded-xl">
        <span className="text-[var(--elaina-text-muted)] font-medium">关系档位:</span>
        <span className="font-bold text-[#7A5E38]">
          {levelDesc || "已有基本熟悉感的同行者"}
        </span>
      </div>
      <div className="flex justify-between items-center bg-[#F4ECE0]/72 border border-[#C5A265]/32 px-3.5 py-2.5 rounded-xl">
        <span className="text-[var(--elaina-text-muted)] font-medium">当前情绪:</span>
        <span className="font-bold text-[#38487E]">{currentMood}</span>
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
                    <span className={`text-[10px] font-semibold tracking-wider ${service.online ? "text-[#2E6248]" : "text-[#9A3342]"}`}>{service.online ? "● 运行中" : "○ 未监听"}</span>
                    {service.model_status && service.model_status !== "unloaded" && (
                      <span className={`text-[9px] ${
                        service.model_status === "ready" ? "text-[#2E6248]" :
                        service.model_status === "failed" ? "text-[#9A3342]" :
                        service.model_status === "loading" ? "text-[#7A5926]" :
                        "text-[#7D6E5F]"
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

      <div className="flex flex-col gap-1.5 border-t border-[var(--elaina-border-glass)] pt-3.5 px-1">
        <span className="text-[var(--elaina-text-muted)] font-bold">亲密度：{intimacy.toFixed(1)}</span>
        <span className="text-[10px] leading-relaxed text-[var(--elaina-text-muted)]/80">
          关系状态由长期对话、共同经历与受管互动自然变化，不能手动选择档位。
        </span>
      </div>

      <div className="flex flex-col gap-2 border-t border-[var(--elaina-border-glass)] pt-3.5">
        <span className="text-[var(--elaina-text-muted)] font-bold mb-0.5 px-1">设定心情:</span>
        <div className="flex flex-wrap gap-1.5 px-1">
          {["Normal", "Happy", "Teasing", "Sulking", "Proud"].map((m) => (
            <button
              key={m}
              onClick={() => onForceMood(m)}
              className={`px-3 py-1 rounded-lg text-[10px] transition-all cursor-pointer ${
                currentMood === m
                  ? "bg-[#38487E] border border-[#2C3966] text-[#FBF7EE] font-semibold"
                  : "bg-[#FDFBF6] hover:bg-[#EFE7D6] border border-[#C5A265]/42 text-[#463B32] font-medium"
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
