import { useState } from "react";
import {
  commandBus,
  type MemoryProfile,
} from "../commandBus";
import type { ClearScopes, NewLoreDraft } from "../settingsTypes";
import type { SettingsRuntimeController } from "./settingsControllerTypes";

export const createDefaultClearScopes = (): ClearScopes => ({
  dialogue_history: true,
  user_facts: true,
  episodic_milestones: true,
  custom_lore: true,
  reset_character_state: true,
});

export const createEmptyLoreDraft = (): NewLoreDraft => ({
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
  setCharacterState: SettingsRuntimeController["setCharacterState"];
  setLoreEntries: SettingsRuntimeController["setLoreEntries"];
  setMemoryCounts: SettingsRuntimeController["setMemoryCounts"];
  setMascotMood: (mood: string) => void;
}

export function useMemorySettings({
  setCharacterState,
  setLoreEntries,
  setMemoryCounts,
  setMascotMood,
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
    if (!confirm("这会删除所选类别的记忆，操作无法撤销。确定要清除吗？")) return;
    try {
      await commandBus.clearMemory(clearScopes);
      alert("清理成功！");
      const memoryData = await commandBus.getMemoryInfo();
      setMemoryCounts(memoryData.counts);
      if (clearScopes.reset_character_state) {
        setCharacterState(20, "Normal");
        setMascotMood("Normal");
      }
    } catch (err) {
      alert("清理出错: " + err);
    }
  };

  const saveLore = async () => {
    if (!newLore.key.trim() || !newLore.value.trim()) {
      alert("关键词和设定内容都要填。");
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
      alert("保存世界书失败: " + err);
    }
  };

  const deleteLore = async (key: string) => {
    if (!confirm(`删除世界书条目「${key}」？`)) return;
    await commandBus.deleteLoreEntry(key);
    await refreshLoreEntries();
  };

  return {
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
