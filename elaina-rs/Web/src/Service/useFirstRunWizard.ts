import { useState } from "react";
import { commandBus } from "./commandBus";

export type WizardStepId = "welcome" | "models" | "voice" | "character" | "scheduler" | "complete";

export interface WizardStep {
  id: WizardStepId;
  label: string;
  sublabel: string;
}

export const WIZARD_STEPS: WizardStep[] = [
  { id: "welcome", label: "欢迎", sublabel: "初次见面，本小姐是伊蕾娜" },
  { id: "models", label: "模型路由", sublabel: "配置对话与推理模型" },
  { id: "voice", label: "语音服务", sublabel: "选择语音合成引擎" },
  { id: "character", label: "角色选择", sublabel: "选择你的伙伴" },
  { id: "scheduler", label: "调度策略", sublabel: "自动任务与日常行为" },
  { id: "complete", label: "完成", sublabel: "一切就绪！" },
];

interface FirstRunWizardState {
  loading: boolean;
  completed: boolean;
  currentStep: WizardStepId;
  wizardData: Record<string, any>;
}

export const useFirstRunWizard = () => {
  const [state, setState] = useState<FirstRunWizardState>({
    loading: true,
    completed: false,
    currentStep: "welcome",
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
          wizardData: result.wizard_data ?? {},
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

  const updateWizardData = (patch: Record<string, any>) => {
    setState((prev) => ({
      ...prev,
      wizardData: { ...prev.wizardData, ...patch },
    }));
  };

  const completeWizard = async () => {
    try {
      await commandBus.completeFirstRun(state.wizardData);
      setState((prev) => ({ ...prev, completed: true }));
    } catch (err) {
      console.error("Failed to persist first-run completion:", err);
    }
  };

  const skipWizard = async () => {
    await completeWizard();
  };

  return {
    ...state,
    checkFirstRun,
    advanceStep,
    retreatStep,
    updateWizardData,
    completeWizard,
    skipWizard,
    currentStepIndex: WIZARD_STEPS.findIndex((s) => s.id === state.currentStep),
    totalSteps: WIZARD_STEPS.length,
  };
};
