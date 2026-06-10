import { useState } from "react";
import {
  commandBus,
  type CharacterSummary,
} from "../commandBus";
import type { SettingsRuntimeController, NoticeFn, RuntimeConfigSetter } from "./settingsControllerTypes";
import type { RuntimeConfig, TravelerConfig } from "../tts";

interface UseAppearanceSettingsParams {
  selectedSkinPath: string;
  runtimeConfig: RuntimeConfig | null;
  setCharacterState: SettingsRuntimeController["setCharacterState"];
  setRuntimeConfig: RuntimeConfigSetter;
  setCurrentSkinPath: SettingsRuntimeController["setCurrentSkinPath"];
  setSelectedSkinPath: SettingsRuntimeController["setSelectedSkinPath"];
  setSkins: SettingsRuntimeController["setSkins"];
  setMascotMood: (mood: string) => void;
  showSystemNotice: NoticeFn;
}

export function useAppearanceSettings({
  selectedSkinPath,
  setCharacterState,
  setRuntimeConfig,
  setCurrentSkinPath,
  setSelectedSkinPath,
  setSkins,
  setMascotMood,
  showSystemNotice,
}: UseAppearanceSettingsParams) {
  const [characters, setCharacters] = useState<CharacterSummary[]>([]);
  const [activeCharacterId, setActiveCharacterId] = useState<string>("");

  const forceState = async (newIntimacy: number | null, newMood: string | null) => {
    try {
      await commandBus.forceState(newIntimacy, newMood);
      setCharacterState(newIntimacy, newMood);
      if (newMood !== null) {
        setMascotMood(newMood);
      }
    } catch (err) {
      console.error("Failed to update character state:", err);
    }
  };

  const setSkin = async () => {
    if (!selectedSkinPath) return;
    try {
      await commandBus.setSkin(selectedSkinPath);
      setCurrentSkinPath(selectedSkinPath);
      setSelectedSkinPath(selectedSkinPath);
      showSystemNotice("装扮已切换", 3000);
    } catch (err) {
      showSystemNotice("更换皮肤出错: " + err, 5000);
    }
  };

  const switchCharacter = async (characterId: string) => {
    try {
      await commandBus.switchCharacter(characterId);
      setActiveCharacterId(characterId);
      showSystemNotice(`已切换到角色「${characters.find((character) => character.id === characterId)?.display_name ?? characterId}」`, 3000);
      const skinsData = await commandBus.getSkins();
      setSkins(skinsData.skins);
      setCurrentSkinPath(skinsData.current_skin);
      setSelectedSkinPath(skinsData.current_skin);
    } catch (err) {
      showSystemNotice(`切换角色失败: ${err}`, 3000);
    }
  };

  const updateTraveler = (patch: Partial<TravelerConfig>) => {
    setRuntimeConfig((current) =>
      current
        ? {
            ...current,
            traveler: { ...current.traveler, ...patch },
          }
        : current,
    );
  };

  return {
    characters,
    activeCharacterId,
    setCharacters,
    setActiveCharacterId,
    forceState,
    setSkin,
    switchCharacter,
    updateTraveler,
  };
}
