import { ttsServiceIdForProvider, type TtsServiceStatus } from "../Service/tts";

interface StatusTabProps {
  levelDesc: string;
  currentMood: string;
  intimacy: number;
  ttsServices: TtsServiceStatus[];
  ttsServiceBusy: string | null;
  activeTtsProvider?: string;
  onRefreshTtsServices: () => void;
  onStartAllTtsServices: () => void;
  onStartTtsService: (service: string) => void;
  onForceState: (newIntimacy: number | null, newMood: string | null) => void;
  onSelectTtsProvider?: (provider: string) => void;
}

export default function StatusTab(props: StatusTabProps) {
  const {
    levelDesc,
    currentMood,
    intimacy,
    ttsServices,
    ttsServiceBusy,
    activeTtsProvider,
    onRefreshTtsServices,
    onStartAllTtsServices,
    onStartTtsService,
    onForceState,
    onSelectTtsProvider,
  } = props;

  const getProviderNameForService = (serviceId: string) => {
    if (serviceId === "style-bert-vits2-jpextra") return "Style-Bert-VITS2-JPEXTRA";
    if (serviceId === "gpt-sovits-v2proplus") return "GPT-SoVITS-V2ProPlus";
    if (serviceId === "gpt-sovits-v4") return "GPT-SoVITS-V4";
    if (serviceId === "higgs-audio-v3") return "Higgs-Audio-V3";
    return serviceId;
  };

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
            <button
              onClick={onStartAllTtsServices}
              disabled={ttsServiceBusy !== null}
              className="bg-emerald-600/90 hover:bg-emerald-500 disabled:bg-zinc-800 disabled:opacity-40 text-white px-2.5 py-1 rounded-lg text-[10px] font-bold transition-all shadow-[0_2px_8px_rgba(16,185,129,0.2)]"
            >
              {ttsServiceBusy === "all" ? "启动中..." : "启动全部"}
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
                  <button
                    onClick={() => onStartTtsService(service.service)}
                    disabled={service.online || ttsServiceBusy !== null}
                    className="bg-[var(--elaina-bg-deep)]/90 hover:bg-[var(--elaina-primary)]/40 border border-[var(--elaina-border-glass)] disabled:opacity-30 disabled:pointer-events-none text-white px-2 py-1 rounded-lg text-[10px] font-semibold transition-all"
                  >
                    {ttsServiceBusy === service.service ? "启动中..." : "启动"}
                  </button>
                  {isCurrent ? (
                    <span className="bg-[var(--elaina-bg-deep)] border border-[var(--elaina-gold)] text-[var(--elaina-gold)] px-2 py-1 rounded-lg text-[10px] font-bold shadow-[0_0_8px_var(--elaina-gold-glow)]">
                      使用中
                    </span>
                  ) : (
                    <button
                      onClick={() => onSelectTtsProvider?.(getProviderNameForService(service.service))}
                      className="bg-gradient-to-r from-[var(--elaina-primary)] to-[var(--elaina-primary-light)] hover:opacity-90 text-white px-2 py-1 rounded-lg text-[10px] font-bold transition-all shadow-[0_2px_8px_rgba(124,92,191,0.3)]"
                    >
                      设为当前
                    </button>
                  )}
                </div>
              </div>
            );
          })}
        </div>
        <div className="text-[10px] text-[var(--elaina-text-muted)] leading-relaxed px-1">
          💡 这些按钮会从 Rust 启动器直接打开对应服务窗口。预设互动语音仍然只播放本地 wav，不会进入实时合成。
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
