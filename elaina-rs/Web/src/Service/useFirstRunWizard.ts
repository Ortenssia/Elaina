import { useState } from "react";
import { commandBus } from "./commandBus";

export type WizardStepId = "model" | "voice" | "ready";
export type WizardVoiceMode = "text_only" | "native_onnx" | "remote_tts";

export interface WizardStep {
  id: WizardStepId;
  label: string;
  sublabel: string;
}

export const WIZARD_STEPS: WizardStep[] = [
  { id: "model", label: "连接大模型", sublabel: "选择模型服务商并填写密钥，无需手动编辑 .env" },
  { id: "voice", label: "语音与环境", sublabel: "选择纯文字或语音合成方式，确认运行状态" },
  { id: "ready", label: "启程准备", sublabel: "保存配置，即刻开始陪伴或进入剧场" },
];

export interface WizardDraftData {
  provider_name?: string;
  provider_api_type?: string;
  provider_base_url?: string;
  provider_api_key?: string;
  reason_model?: string;
  skip_model?: boolean;
  voice_mode?: WizardVoiceMode;
  remote_tts_base_url?: string;
  remote_tts_api_key?: string;
  remote_tts_model?: string;
  [key: string]: unknown;
}

interface FirstRunWizardState {
  loading: boolean;
  completed: boolean;
  currentStep: WizardStepId;
  wizardData: WizardDraftData;
}

export const useFirstRunWizard = () => {
  const [state, setState] = useState<FirstRunWizardState>({
    loading: true,
    completed: false,
    currentStep: "model",
    wizardData: {},
  });

  const checkFirstRun = async () => {
    // Retry in case the Rust backend is still bootstrapping (same race as getStatus).
    const maxRetries = 10;
    const retryDelayMs = 1500;
    for (let attempt = 0; attempt < maxRetries; attempt++) {
      try {
        const result = await commandBus.getFirstRunState();
        setState((prev) => ({
          ...prev,
          loading: false,
          completed: result.completed,
          wizardData: (result.wizard_data as WizardDraftData) ?? {},
        }));
        return;
      } catch (err) {
        if (attempt < maxRetries - 1) {
          await new Promise((r) => window.setTimeout(r, retryDelayMs));
        } else {
          console.warn("Failed to check first-run state after retries:", err);
          setState((prev) => ({ ...prev, loading: false, completed: true }));
        }
      }
    }
  };

  const advanceStep = () => {
    setState((prev) => {
      const idx = WIZARD_STEPS.findIndex((s) => s.id === prev.currentStep);
      const next = WIZARD_STEPS[idx + 1];
      if (!next) return prev;
      return { ...prev, currentStep: next.id };
    });
  };

  const retreatStep = () => {
    setState((prev) => {
      const idx = WIZARD_STEPS.findIndex((s) => s.id === prev.currentStep);
      const back = WIZARD_STEPS[idx - 1];
      if (!back) return prev;
      return { ...prev, currentStep: back.id };
    });
  };

  const updateWizardData = (patch: WizardDraftData) => {
    setState((prev) => ({
      ...prev,
      wizardData: { ...prev.wizardData, ...patch },
    }));
  };

  const completeWizard = async (extra?: WizardDraftData) => {
    const payload = extra ? { ...state.wizardData, ...extra } : state.wizardData;
    try {
      await commandBus.completeFirstRun(payload);
      setState((prev) => ({ ...prev, wizardData: payload, completed: true }));
    } catch (err) {
      console.error("Failed to persist first-run completion:", err);
    }
  };

  const skipWizard = async () => {
    await completeWizard({ skipped: true });
  };

  const currentStepIndex = Math.max(
    0,
    WIZARD_STEPS.findIndex((s) => s.id === state.currentStep),
  );

  return {
    ...state,
    currentStepIndex,
    totalSteps: WIZARD_STEPS.length,
    checkFirstRun,
    advanceStep,
    retreatStep,
    updateWizardData,
    completeWizard,
    skipWizard,
  };
};
