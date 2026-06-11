import { useState } from "react";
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
  const [hasWardrobePreview, setHasWardrobePreview] = useState(false);
  const [wardrobePreviewToken, setWardrobePreviewToken] = useState<string | null>(null);
  const [wardrobePreviewRevision, setWardrobePreviewRevision] = useState<number | null>(null);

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
  const previewSkin = async (skinPath: string) => {
    if (!skinPath) return;
    try {
      setWardrobeStatus("previewing");
      setWardrobeStatusText("预览中...");
      const result = await commandBus.wardrobePreviewSkin(
        skinPath,
        wardrobePreviewToken ?? undefined,
        wardrobePreviewRevision ?? undefined,
      );
      const payload = result.payload as Record<string, unknown> | undefined;
      if (!payload || typeof payload.preview_token !== "string" || typeof payload.baseline_revision !== "number") {
        throw new Error("后端未返回有效的装扮预览会话");
      }
      // The backend emits SkinChanged { is_preview: true } which updates the canvas.
      setWardrobePreviewToken(payload.preview_token);
      setWardrobePreviewRevision(payload.baseline_revision);
      setHasWardrobePreview(true);
      setWardrobeStatus("previewing");
      setWardrobeStatusText("尚未保存");
    } catch (err) {
      setWardrobeStatus("error");
      setWardrobeStatusText("预览失败: " + err);
      showSystemNotice("装扮预览失败: " + err, 5000);
    }
  };

  // Commit the current preview to durable storage
  const commitWardrobePreview = async () => {
    if (!wardrobePreviewToken || wardrobePreviewRevision === null) {
      throw new Error("没有可提交的装扮预览会话");
    }
    try {
      setWardrobeStatus("saving");
      setWardrobeStatusText("保存中...");
      const result = await commandBus.wardrobeCommitPreview(
        wardrobePreviewToken,
        wardrobePreviewRevision,
      );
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
      setHasWardrobePreview(false);
      setWardrobePreviewToken(null);
      setWardrobePreviewRevision(null);
      showSystemNotice("装扮已保存", 3000);
      return canonicalPath;
    } catch (err) {
      setWardrobeStatus("error");
      setWardrobeStatusText("保存失败: " + err);
      showSystemNotice("保存装扮失败: " + err, 5000);
      throw err;
    }
  };

  // Cancel the current preview — restores committed skin
  const cancelWardrobePreview = async () => {
    if (!hasWardrobePreview || !wardrobePreviewToken || wardrobePreviewRevision === null) return;
    try {
      await commandBus.wardrobeCancelPreview(wardrobePreviewToken, wardrobePreviewRevision);
      setWardrobeStatus("committed");
      setWardrobeStatusText("");
      setHasWardrobePreview(false);
      setWardrobePreviewToken(null);
      setWardrobePreviewRevision(null);
      // The backend emits SkinChanged { is_preview: false } with the committed skin.
      // SettingsWindow's listener will update currentSkinPath and selectedSkinPath.
    } catch (err) {
      console.error("Failed to cancel wardrobe preview:", err);
    }
  };

  const refreshSkinCache = async (skinPath: string) => {
    if (!skinPath) return;
    try {
      setWardrobeStatus("refreshing");
      setWardrobeStatusText("正在更新缓存...");
      await commandBus.wardrobeRefreshCache(skinPath);
      setWardrobeStatus(hasWardrobePreview ? "previewing" : "committed");
      setWardrobeStatusText(hasWardrobePreview ? "尚未保存" : "");
      showSystemNotice("装扮缓存已更新", 3000);
    } catch (err) {
      setWardrobeStatus("error");
      setWardrobeStatusText("缓存更新失败: " + err);
      showSystemNotice("更新装扮缓存失败: " + err, 5000);
      throw err;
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
      setHasWardrobePreview(false);
      setWardrobePreviewToken(null);
      setWardrobePreviewRevision(null);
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
    hasWardrobePreview,
    setCharacters,
    setActiveCharacterId,
    forceState,
    previewSkin,
    commitWardrobePreview,
    cancelWardrobePreview,
    refreshSkinCache,
    switchCharacter,
    updateTraveler,
    setWardrobeStatus,
    setWardrobeStatusText,
    setHasWardrobePreview,
    setWardrobePreviewToken,
    setWardrobePreviewRevision,
  };
}
