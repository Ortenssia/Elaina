import { useState, useCallback, useRef } from "react";
import {
  commandBus,
  type CharacterSummary,
} from "../commandBus";
import type { SettingsRuntimeController, NoticeFn, RuntimeConfigSetter } from "./settingsControllerTypes";
import type { RuntimeConfig, TravelerConfig } from "../tts";
import type { WardrobeStatus } from "../../UI/Settings/SettingsTabAppearance";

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
  const [wardrobeStatus, setWardrobeStatus] = useState<WardrobeStatus>("committed");
  const [wardrobeStatusText, setWardrobeStatusText] = useState<string>("");
  const wardrobeStatusTimer = useRef<ReturnType<typeof setTimeout> | null>(null);

  const clearStatusTimer = useCallback(() => {
    if (wardrobeStatusTimer.current) {
      clearTimeout(wardrobeStatusTimer.current);
      wardrobeStatusTimer.current = null;
    }
  }, []);

  const setTemporaryStatus = useCallback((status: WardrobeStatus, text: string, durationMs: number = 3000) => {
    clearStatusTimer();
    setWardrobeStatus(status);
    setWardrobeStatusText(text);
    if (status !== "saving" && status !== "error") {
      wardrobeStatusTimer.current = setTimeout(() => {
        setWardrobeStatus("committed");
        setWardrobeStatusText("");
      }, durationMs);
    }
  }, [clearStatusTimer]);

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

  // Preview a skin on selection — immediate visual feedback, no persistence
  const previewSkin = async () => {
    if (!selectedSkinPath) return;
    try {
      setWardrobeStatus("previewing");
      setWardrobeStatusText("预览中...");
      await commandBus.wardrobePreviewSkin(selectedSkinPath);
      // The backend emits SkinChanged { is_preview: true } which updates the canvas.
      // selectedSkinPath stays the same (already set by the dropdown onChange).
      setTemporaryStatus("previewing", "预览中");
    } catch (err) {
      setWardrobeStatus("error");
      setWardrobeStatusText("预览失败: " + err);
      showSystemNotice("装扮预览失败: " + err, 5000);
    }
  };

  // Commit the current preview to durable storage
  const commitWardrobePreview = async () => {
    try {
      setWardrobeStatus("saving");
      setWardrobeStatusText("保存中...");
      const result = await commandBus.wardrobeCommitPreview();
      const payload = result.payload as Record<string, unknown> | undefined;
      const canonicalPath: string =
        payload && typeof payload === "object" && "skin_path" in payload
          ? String(payload.skin_path)
          : selectedSkinPath;
      setCurrentSkinPath(canonicalPath);
      setSelectedSkinPath(canonicalPath);
      setRuntimeConfig((current) =>
        current
          ? {
              ...current,
              companion: {
                ...current.companion,
                skin: canonicalPath,
              },
            }
          : current,
      );
      setWardrobeStatus("committed");
      setWardrobeStatusText("");
      showSystemNotice("装扮已保存", 3000);
    } catch (err) {
      setWardrobeStatus("error");
      setWardrobeStatusText("保存失败: " + err);
      showSystemNotice("保存装扮失败: " + err, 5000);
    }
  };

  // Cancel the current preview — restores committed skin
  const cancelWardrobePreview = async () => {
    try {
      await commandBus.wardrobeCancelPreview();
      setWardrobeStatus("committed");
      setWardrobeStatusText("");
      // The backend emits SkinChanged { is_preview: false } with the committed skin.
      // SettingsWindow's listener will update currentSkinPath and selectedSkinPath.
    } catch (err) {
      console.error("Failed to cancel wardrobe preview:", err);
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
      setWardrobeStatus("committed");
      setWardrobeStatusText("");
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
    wardrobeStatus,
    wardrobeStatusText,
    setCharacters,
    setActiveCharacterId,
    forceState,
    previewSkin,
    commitWardrobePreview,
    cancelWardrobePreview,
    switchCharacter,
    updateTraveler,
    setWardrobeStatus,
    setWardrobeStatusText,
  };
}
