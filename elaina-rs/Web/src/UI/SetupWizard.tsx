import React, { useEffect, useState } from "react";
import { commandBus, type CharacterCatalog, type CharacterSummary } from "../Service/commandBus";
import { normalizeRuntimeConfig, type TtsServiceStatus } from "../Service/tts";
import { WIZARD_STEPS, type WizardStepId } from "../Service/useFirstRunWizard";
import InteractiveSurface from "../Renderer/InteractiveSurface";

interface SetupWizardProps {
  currentStep: WizardStepId;
  currentStepIndex: number;
  totalSteps: number;
  wizardData: Record<string, any>;
  onAdvance: () => void;
  onRetreat: () => void;
  onUpdateData: (patch: Record<string, any>) => void;
  onComplete: () => void;
  onSkip: () => void;
}

const SetupWizard: React.FC<SetupWizardProps> = ({
  currentStep,
  currentStepIndex,
  totalSteps,
  wizardData,
  onAdvance,
  onRetreat,
  onUpdateData,
  onComplete,
  onSkip,
}) => {
  return (
    // No backdrop: the companion window is transparent and full-screen, so
    // only the card registers a native hit region and the desktop stays usable.
    <div className="pointer-events-none fixed inset-0 z-50 flex items-center justify-center">
      <InteractiveSurface regionId="setup_wizard" className="w-full max-w-lg rounded-2xl border border-white/10 bg-gray-900/95 p-8 shadow-2xl">
        <div className="mb-6">
          <div className="mb-2 flex items-center justify-between text-xs text-gray-400">
            <span>
              {currentStepIndex + 1} / {totalSteps}
            </span>
            <button
              onClick={onSkip}
              className="rounded px-2 py-1 text-gray-500 transition hover:bg-white/5 hover:text-gray-300"
            >
              跳过向导
            </button>
          </div>
          <div className="h-1 w-full overflow-hidden rounded-full bg-gray-800">
            <div
              className="h-full rounded-full bg-gradient-to-r from-purple-500 to-blue-500 transition-all duration-300"
              style={{ width: `${((currentStepIndex + 1) / totalSteps) * 100}%` }}
            />
          </div>
        </div>

        <div className="mb-2 text-lg font-semibold text-white">
          {WIZARD_STEPS.find((s: { id: WizardStepId }) => s.id === currentStep)?.label}
        </div>
        <div className="mb-6 text-sm text-gray-400">
          {WIZARD_STEPS.find((s: { id: WizardStepId }) => s.id === currentStep)?.sublabel}
        </div>

        <div className="mb-8 min-h-[240px]">
          {currentStep === "welcome" && <WelcomeStep />}
          {currentStep === "models" && (
            <ModelsStep wizardData={wizardData} onUpdateData={onUpdateData} />
          )}
          {currentStep === "voice" && (
            <VoiceStep wizardData={wizardData} onUpdateData={onUpdateData} />
          )}
          {currentStep === "character" && (
            <CharacterStep wizardData={wizardData} onUpdateData={onUpdateData} />
          )}
          {currentStep === "scheduler" && (
            <SchedulerStep wizardData={wizardData} onUpdateData={onUpdateData} />
          )}
          {currentStep === "complete" && <CompleteStep onComplete={onComplete} />}
        </div>

        <div className="flex items-center justify-between">
          <button
            onClick={onRetreat}
            disabled={currentStepIndex === 0}
            className="rounded-lg px-4 py-2 text-sm text-gray-400 transition hover:bg-white/5 hover:text-white disabled:opacity-30 disabled:hover:bg-transparent"
          >
            上一步
          </button>
          {currentStep !== "complete" && (
            <button
              onClick={onAdvance}
              className="rounded-lg bg-gradient-to-r from-purple-600 to-blue-600 px-6 py-2 text-sm font-medium text-white transition hover:from-purple-500 hover:to-blue-500"
            >
              {currentStep === "welcome" ? "开始配置" : "下一步"}
            </button>
          )}
        </div>
      </InteractiveSurface>
    </div>
  );
};

const WelcomeStep: React.FC = () => (
  <div className="flex flex-col items-center justify-center text-center">
    <div className="mb-4 text-5xl">🧙‍♀️</div>
    <p className="mb-2 text-base text-gray-200">
      你好，我是伊蕾娜——那位可爱的魔女旅行者。
    </p>
    <p className="text-sm text-gray-400">
      接下来我会帮你完成初始配置，让一切顺利运转。
    </p>
    <p className="mt-4 text-xs text-gray-500">
      你可以随时跳过，稍后在设置中调整。
    </p>
  </div>
);

interface StepProps {
  wizardData: Record<string, any>;
  onUpdateData: (patch: Record<string, any>) => void;
}

const ModelsStep: React.FC<StepProps> = ({ wizardData, onUpdateData }) => {
  const [providers, setProviders] = useState<string[]>([]);
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    const load = async () => {
      try {
        const config = await commandBus.getRuntimeConfig();
        const normalized = normalizeRuntimeConfig(config);
        setProviders(Object.keys(normalized.providers));
        if (!wizardData.reason_provider) {
          onUpdateData({
            reason_provider: normalized.reason_primary.provider,
            reason_model: normalized.reason_primary.model,
            vision_provider: normalized.vision_primary.provider,
            vision_model: normalized.vision_primary.model,
          });
        }
      } catch (err) {
        console.warn("Failed to load config for wizard:", err);
      } finally {
        setLoading(false);
      }
    };
    void load();
  }, []);

  if (loading) {
    return <div className="py-8 text-center text-gray-400">加载配置中...</div>;
  }

  return (
    <div className="space-y-4">
      <p className="text-xs text-gray-500">
        当前配置的模型路由。如需修改，请前往设置面板的「模型路由」标签页。
      </p>
      <div className="space-y-2">
        <FieldRow label="对话推理">
          <span className="text-sm text-gray-200">
            {wizardData.reason_provider ?? "—"} / {wizardData.reason_model ?? "—"}
          </span>
        </FieldRow>
        <FieldRow label="视觉分析">
          <span className="text-sm text-gray-200">
            {wizardData.vision_provider ?? "—"} / {wizardData.vision_model ?? "—"}
          </span>
        </FieldRow>
        <FieldRow label="可用提供商">
          <span className="text-sm text-gray-200">
            {providers.length > 0 ? providers.join(", ") : "无"}
          </span>
        </FieldRow>
      </div>
      <p className="text-xs text-gray-500">
        向导完成后可以在设置中随时调整。
      </p>
    </div>
  );
};

const VoiceStep: React.FC<StepProps> = ({ wizardData, onUpdateData }) => {
  const [services, setServices] = useState<TtsServiceStatus[]>([]);
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    const load = async () => {
      try {
        const status = await commandBus.getTtsServiceStatus();
        setServices(status);
        if (!wizardData.tts_provider && status.length > 0) {
          const online = status.find((s: TtsServiceStatus) => s.online);
          onUpdateData({ tts_provider: online?.service ?? status[0].service });
        }
      } catch (err) {
        console.warn("Failed to load TTS services:", err);
      } finally {
        setLoading(false);
      }
    };
    void load();
  }, []);

  if (loading) {
    return <div className="py-8 text-center text-gray-400">检测语音服务中...</div>;
  }

  return (
    <div className="space-y-4">
      <p className="text-xs text-gray-500">
        选择你希望使用的语音合成服务。
      </p>
      <div className="space-y-2">
        {services.map((svc) => (
          <button
            key={svc.service}
            onClick={() => onUpdateData({ tts_provider: svc.service })}
            className={`flex w-full items-center justify-between rounded-lg border px-4 py-3 text-left transition ${
              wizardData.tts_provider === svc.service
                ? "border-purple-500 bg-purple-500/10"
                : "border-white/10 bg-white/5 hover:border-white/20"
            }`}
          >
            <div>
              <div className="text-sm font-medium text-white">{svc.label}</div>
              <div className="text-xs text-gray-400">端口 {svc.port}</div>
            </div>
            <div
              className={`h-2 w-2 rounded-full ${svc.online ? "bg-green-400" : "bg-gray-600"}`}
            />
          </button>
        ))}
        {services.length === 0 && (
          <p className="py-4 text-center text-sm text-gray-500">
            未检测到可用的语音服务。请稍后在设置中配置。
          </p>
        )}
      </div>
    </div>
  );
};

const CharacterStep: React.FC<StepProps> = ({ wizardData, onUpdateData }) => {
  const [catalog, setCatalog] = useState<CharacterCatalog | null>(null);
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    const load = async () => {
      try {
        const result = await commandBus.listCharacters();
        setCatalog(result);
        if (!wizardData.character_id && result.characters.length > 0) {
          onUpdateData({
            character_id: result.active_character_id || result.characters[0].id,
          });
        }
      } catch (err) {
        console.warn("Failed to load characters:", err);
      } finally {
        setLoading(false);
      }
    };
    void load();
  }, []);

  if (loading) {
    return <div className="py-8 text-center text-gray-400">扫描角色中...</div>;
  }

  return (
    <div className="space-y-4">
      <p className="text-xs text-gray-500">选择你的伙伴角色。</p>
      <div className="space-y-2">
        {catalog?.characters.map((char: CharacterSummary) => (
          <button
            key={char.id}
            onClick={() => onUpdateData({ character_id: char.id })}
            className={`flex w-full items-center justify-between rounded-lg border px-4 py-3 text-left transition ${
              wizardData.character_id === char.id
                ? "border-purple-500 bg-purple-500/10"
                : "border-white/10 bg-white/5 hover:border-white/20"
            }`}
          >
            <div>
              <div className="text-sm font-medium text-white">{char.display_name}</div>
              <div className="text-xs text-gray-400">
                {char.outfit_count} 套服装 · {char.languages.join(", ")}
              </div>
            </div>
            <span
              className={`text-xs ${
                char.health?.status === "Ready"
                  ? "text-green-400"
                  : char.health?.status === "Degraded"
                    ? "text-yellow-400"
                    : "text-red-400"
              }`}
            >
              {char.health?.status ?? "Unknown"}
            </span>
          </button>
        ))}
        {(!catalog || catalog.characters.length === 0) && (
          <p className="py-4 text-center text-sm text-gray-500">
            未发现可用角色。请检查 Characters/ 目录。
          </p>
        )}
      </div>
    </div>
  );
};

const SchedulerStep: React.FC<StepProps> = ({ wizardData, onUpdateData }) => {
  const [jobs, setJobs] = useState<any[]>([]);
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    const load = async () => {
      try {
        const result = await commandBus.listSchedulerJobs();
        setJobs(result);
        if (!wizardData.scheduler_enabled) {
          onUpdateData({ scheduler_enabled: true });
        }
      } catch (err) {
        console.warn("Failed to load scheduler jobs:", err);
      } finally {
        setLoading(false);
      }
    };
    void load();
  }, []);

  if (loading) {
    return <div className="py-8 text-center text-gray-400">加载调度策略中...</div>;
  }

  return (
    <div className="space-y-4">
      <p className="text-xs text-gray-500">
        自动调度器会在后台运行定期任务，如记忆整合和主动问候。
      </p>
      <label className="flex items-center gap-3 rounded-lg border border-white/10 bg-white/5 px-4 py-3">
        <input
          type="checkbox"
          checked={wizardData.scheduler_enabled ?? true}
          onChange={(e) => onUpdateData({ scheduler_enabled: e.target.checked })}
          className="h-4 w-4 rounded border-gray-600 bg-gray-800 text-purple-500 focus:ring-purple-500"
        />
        <div>
          <div className="text-sm font-medium text-white">启用自动调度</div>
          <div className="text-xs text-gray-400">
            启动自检、每日记忆整合、空闲问候
          </div>
        </div>
      </label>
      <div className="space-y-1">
        {jobs.map((job) => (
          <div
            key={job.id}
            className="flex items-center justify-between rounded px-3 py-2 text-xs text-gray-400"
          >
            <span>{job.title}</span>
            <span
              className={
                job.status === "enabled" ? "text-green-400" : "text-gray-600"
              }
            >
              {job.status}
            </span>
          </div>
        ))}
      </div>
    </div>
  );
};

const CompleteStep: React.FC<{ onComplete: () => void }> = ({ onComplete }) => {
  const [done, setDone] = useState(false);

  const handleComplete = async () => {
    setDone(true);
    await onComplete();
  };

  return (
    <div className="flex flex-col items-center justify-center text-center">
      <div className="mb-4 text-5xl">✨</div>
      <p className="mb-2 text-base text-gray-200">一切就绪！</p>
      <p className="mb-6 text-sm text-gray-400">
        配置已保存。伊蕾娜已经准备好陪伴你了。
      </p>
      {!done && (
        <button
          onClick={handleComplete}
          className="rounded-lg bg-gradient-to-r from-purple-600 to-blue-600 px-8 py-3 text-sm font-medium text-white transition hover:from-purple-500 hover:to-blue-500"
        >
          开始旅程
        </button>
      )}
      {done && (
        <p className="text-sm text-green-400">正在进入主界面...</p>
      )}
    </div>
  );
};

const FieldRow: React.FC<{ label: string; children: React.ReactNode }> = ({
  label,
  children,
}) => (
  <div className="flex items-center justify-between rounded-lg border border-white/10 bg-white/5 px-4 py-2">
    <span className="text-xs text-gray-400">{label}</span>
    {children}
  </div>
);

export default SetupWizard;
