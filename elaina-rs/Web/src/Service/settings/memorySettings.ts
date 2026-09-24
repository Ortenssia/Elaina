import { useState } from "react";
import {
  commandBus,
  type MemoryProfile,
} from "../commandBus";
import type { MemoryConfig } from "../tts";
import type { ClearScopes, NewLoreDraft } from "../settingsTypes";
import type { SettingsRuntimeController } from "./settingsControllerTypes";

const createDefaultClearScopes = (): ClearScopes => ({
  dialogue_history: true,
  user_facts: true,
  episodic_milestones: true,
  custom_lore: true,
  reset_character_state: true,
});

const createEmptyLoreDraft = (): NewLoreDraft => ({
  key: "",
  value: "",
  secondary_keys: "",
  priority: 100,
  is_active: true,
  insertion_position: "in_context",
  scan_depth: 5,
  scope: "global",
  match_mode: "substring",
  case_sensitive: false,
});

interface UseMemorySettingsParams {
  setRuntimeConfig: SettingsRuntimeController["setRuntimeConfig"];
  setCharacterState: SettingsRuntimeController["setCharacterState"];
  setLoreEntries: SettingsRuntimeController["setLoreEntries"];
  setMemoryCounts: SettingsRuntimeController["setMemoryCounts"];
  setMascotMood: (mood: string) => void;
  showSystemNotice: (text: string, durationMs?: number) => void;
  confirmAction: (message: string, options?: { confirmLabel?: string; danger?: boolean }) => Promise<boolean>;
}

export function useMemorySettings({
  setRuntimeConfig,
  setCharacterState,
  setLoreEntries,
  setMemoryCounts,
  setMascotMood,
  showSystemNotice,
  confirmAction,
}: UseMemorySettingsParams) {
  const [clearScopes, setClearScopes] = useState(createDefaultClearScopes);
  const [newLore, setNewLore] = useState(createEmptyLoreDraft);
  const [memoryProfile, setMemoryProfile] = useState<MemoryProfile | null>(null);

  const refreshLoreEntries = async () => {
    const loreData = await commandBus.getLoreEntries();
    setLoreEntries(loreData);
  };

  const loadMemorySlice = async () => {
    const [memoryProfileData, loreData] = await Promise.all([
      commandBus.getMemoryProfile(),
      commandBus.getLoreEntries(),
    ]);
    setMemoryProfile(memoryProfileData);
    setLoreEntries(loreData);
  };

  const clearMemory = async () => {
    const approved = await confirmAction("这会删除所选类别的记忆，操作无法撤销。确定要清除吗？", { confirmLabel: "清除", danger: true });
    if (!approved) return;
    try {
      await commandBus.clearMemory(clearScopes);
      showSystemNotice("清理成功！", 3000);
      const memoryData = await commandBus.getMemoryInfo();
      setMemoryCounts(memoryData.counts);
      if (clearScopes.reset_character_state) {
        setCharacterState(20, "Normal");
        setMascotMood("Normal");
      }
    } catch (err) {
      showSystemNotice("清理出错: " + err, 5000);
    }
  };

  const saveLore = async () => {
    if (!newLore.key.trim() || !newLore.value.trim()) {
      showSystemNotice("关键词和设定内容都要填。", 3000);
      return;
    }
    try {
      await commandBus.upsertLoreEntry({
        ...newLore,
        source: "manual",
      });
      setNewLore(createEmptyLoreDraft());
      await refreshLoreEntries();
      const memoryData = await commandBus.getMemoryInfo();
      setMemoryCounts(memoryData.counts);
    } catch (err) {
      showSystemNotice("保存世界书失败: " + err, 5000);
    }
  };

  const deleteLore = async (key: string) => {
    const approved = await confirmAction(`删除世界书条目「${key}」？`, { confirmLabel: "删除", danger: true });
    if (!approved) return;
    await commandBus.deleteLoreEntry(key);
    await refreshLoreEntries();
  };

  const updateBudget = (patch: Partial<MemoryConfig>) => {
    setRuntimeConfig((current) => current?.memory
      ? { ...current, memory: { ...current.memory, ...patch } } : current);
  };
  const updateAgentLimit = (max_iterations: number) => {
    setRuntimeConfig((current) => current?.agent_runtime
      ? { ...current, agent_runtime: { ...current.agent_runtime, max_iterations } } : current);
  };

  return {
    updateBudget,
    updateAgentLimit,
    clearScopes,
    newLore,
    memoryProfile,
    setClearScopes,
    setNewLore,
    setMemoryProfile,
    loadMemorySlice,
    clearMemory,
    saveLore,
    deleteLore,
  };
}
