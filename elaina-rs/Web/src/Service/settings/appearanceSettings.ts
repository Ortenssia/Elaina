import * as React from "react";
import { useCallback, useEffect, useRef, useState } from "react";
import {
  commandBus,
  type AvatarImportReport,
  type CharacterSummary,
} from "../commandBus";

function arrayBufferToBase64(buffer: ArrayBuffer): string {
  const bytes = new Uint8Array(buffer);
  const chunkSize = 0x8000;
  let binary = "";
  for (let i = 0; i < bytes.length; i += chunkSize) {
    binary += String.fromCharCode(...bytes.subarray(i, i + chunkSize));
  }
  return btoa(binary);
}
import type { SettingsRuntimeController, NoticeFn, RuntimeConfigSetter } from "./settingsControllerTypes";
import type { RuntimeConfig, TravelerConfig } from "../tts";
import type { WardrobeStatus } from "../../UI/Settings/SettingsTabAppearance";

/** Shape of the outfit profile returned by the backend. */
export interface OutfitProfileData {
  skin_prompt: string;
  description: string;
  voice?: {
    default_mood: string;
    speed: number;
    style_weight: number;
    rhythm_variation: number;
    voice_variation: number;
    pause_variation: number;
  } | null;
}

export type ProfileEditorStatus =
  | "idle"
  | "loading"
  | "dirty"
  | "saving"
  | "saved"
  | "error";

function cloneOutfitProfile(profile: OutfitProfileData): OutfitProfileData {
  return {
    ...profile,
    voice: profile.voice ? { ...profile.voice } : null,
  };
}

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
  runtimeConfig,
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

  const forceMood = useCallback(async (newMood: string) => {
    try {
      await commandBus.forceMood(newMood);
      setCharacterState(null, newMood);
      setMascotMood(newMood);
    } catch (err) {
      console.error("Failed to update character state:", err);
    }
  }, [setCharacterState, setMascotMood]);

  const skinSaveQueue = useRef<Promise<void>>(Promise.resolve());
  const skinSaved = useRef(true);
  // Serialize selections: each confirmed selection persists through the existing
  // governed skin command, independently of the settings debounce.
  const previewSkin = useCallback(async (skinPath: string) => {
    if (!skinPath) return;
    skinSaved.current = false;
    setWardrobeStatus("saving");
    setWardrobeStatusText("自动保存中...");
    skinSaveQueue.current = skinSaveQueue.current.catch(() => {}).then(async () => {
      try {
        await commandBus.setSkin(skinPath);
        setCurrentSkinPath(skinPath);
        setSelectedSkinPath(skinPath);
        setRuntimeConfig((current) => current ? { ...current, companion: { ...current.companion, skin: skinPath } } : current);
        setHasWardrobePreview(false);
        setWardrobePreviewToken(null);
        setWardrobePreviewRevision(null);
        setWardrobeStatus("committed");
        setWardrobeStatusText("已自动保存");
        skinSaved.current = true;
      } catch (err) {
        console.error("Failed to save skin:", err);
        skinSaved.current = false;
        setWardrobeStatus("error");
        setWardrobeStatusText("装扮保存失败，请重新选择重试。");
        showSystemNotice("装扮保存失败，请重新选择重试。", 5000);
      }
    });
    await skinSaveQueue.current;
  }, [setCurrentSkinPath, setSelectedSkinPath, setRuntimeConfig, showSystemNotice]);
  const flushWardrobeChanges = useCallback(async () => {
    await skinSaveQueue.current;
    return skinSaved.current;
  }, []);

  // Commit the current preview to durable storage
  const commitWardrobePreview = useCallback(async () => {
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
  }, [
    wardrobePreviewToken,
    wardrobePreviewRevision,
    selectedSkinPath,
    setCurrentSkinPath,
    setSelectedSkinPath,
    setRuntimeConfig,
    showSystemNotice,
  ]);

  // Cancel the current preview — restores committed skin
  const cancelWardrobePreview = useCallback(async () => {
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
  }, [hasWardrobePreview, wardrobePreviewToken, wardrobePreviewRevision]);

  // ── Outfit Profile State ─────────────────────────────────────────

  const [outfitProfile, setOutfitProfile] = useState<OutfitProfileData | null>(null);
  const [profileDraft, setProfileDraft] = useState<OutfitProfileData | null>(null);
  const [profileSkinPath, setProfileSkinPath] = useState("");
  const [profileStatus, setProfileStatus] = useState<ProfileEditorStatus>("idle");
  const [profileErrorText, setProfileErrorText] = useState("");
  const profileRequestId = useRef(0);
  const selectedSkinPathRef = useRef(selectedSkinPath);
  selectedSkinPathRef.current = selectedSkinPath;
  const currentProvider = runtimeConfig?.tts_primary.provider ?? "";

  // Load profile when selected skin changes
  useEffect(() => {
    const requestId = profileRequestId.current + 1;
    profileRequestId.current = requestId;
    setOutfitProfile(null);
    setProfileDraft(null);
    setProfileSkinPath("");
    setProfileErrorText("");
    if (!selectedSkinPath) {
      setProfileStatus("idle");
      return;
    }

    let disposed = false;
    setProfileStatus("loading");
    commandBus.getOutfitProfile(selectedSkinPath)
      .then((data) => {
        if (
          disposed
          || profileRequestId.current !== requestId
          || selectedSkinPathRef.current !== selectedSkinPath
        ) {
          return;
        }
        const profile: OutfitProfileData = {
          skin_prompt: data.skin_prompt ?? "",
          description: data.description ?? "",
          voice: data.voice ?? null,
        };
        setOutfitProfile(cloneOutfitProfile(profile));
        setProfileDraft(cloneOutfitProfile(profile));
        setProfileSkinPath(selectedSkinPath);
        setProfileStatus("idle");
        setProfileErrorText("");
      })
      .catch((err: unknown) => {
        if (
          disposed
          || profileRequestId.current !== requestId
          || selectedSkinPathRef.current !== selectedSkinPath
        ) {
          return;
        }
        setProfileStatus("error");
        setProfileErrorText(String(err));
      });
    return () => {
      disposed = true;
    };
  }, [selectedSkinPath]);

  const updateProfileDraft = useCallback((patch: Partial<OutfitProfileData>) => {
    setProfileDraft((current) => {
      if (!current) return current;
      const updated = { ...current, ...patch };
      setProfileStatus("dirty");
      setProfileErrorText("");
      return updated;
    });
  }, []);

  const updateProfileVoiceDraft = useCallback((patch: Partial<NonNullable<OutfitProfileData["voice"]>>) => {
    setProfileDraft((current) => {
      if (!current) return current;
      const updated = {
        ...current,
        voice: {
          ...(current.voice ?? {
            default_mood: "Neutral",
            speed: 1.0,
            style_weight: 1.2,
            rhythm_variation: 0.2,
            voice_variation: 0.6,
            pause_variation: 0.8,
          }),
          ...patch,
        },
      };
      setProfileStatus("dirty");
      setProfileErrorText("");
      return updated;
    });
  }, []);

  const saveOutfitProfile = useCallback(async () => {
    if (
      !selectedSkinPath
      || !profileDraft
      || profileSkinPath !== selectedSkinPath
    ) {
      return;
    }
    const skinPath = selectedSkinPath;
    const requestId = profileRequestId.current;
    const draft = cloneOutfitProfile(profileDraft);
    setProfileStatus("saving");
    setProfileErrorText("");
    try {
      await commandBus.saveOutfitProfile(skinPath, draft);
      if (
        profileRequestId.current !== requestId
        || selectedSkinPathRef.current !== skinPath
      ) {
        return;
      }
      setOutfitProfile(cloneOutfitProfile(draft));
      setProfileDraft(cloneOutfitProfile(draft));
      setProfileStatus("saved");
      showSystemNotice("服装设定已保存", 3000);
    } catch (err) {
      if (
        profileRequestId.current !== requestId
        || selectedSkinPathRef.current !== skinPath
      ) {
        return;
      }
      setProfileStatus("error");
      setProfileErrorText(String(err));
      showSystemNotice("保存服装设定失败: " + err, 5000);
    }
  }, [selectedSkinPath, profileDraft, profileSkinPath, showSystemNotice]);

  const discardProfileDraft = useCallback(() => {
    if (outfitProfile) {
      setProfileDraft(cloneOutfitProfile(outfitProfile));
    }
    setProfileStatus("idle");
    setProfileErrorText("");
  }, [outfitProfile]);

  const refreshSkinCache = useCallback(async (skinPath: string) => {
    if (!skinPath) return;
    try {
      await commandBus.wardrobeRefreshCache(skinPath);
      showSystemNotice("装扮缓存已更新", 3000);
    } catch (err) {
      showSystemNotice("更新装扮缓存失败: " + err, 5000);
      throw err;
    }
  }, [showSystemNotice]);

  const importAvatarPackage = useCallback(async (file: File): Promise<AvatarImportReport> => {
    try {
      const buffer = await file.arrayBuffer();
      const base64 = arrayBufferToBase64(buffer);
      const report = await commandBus.wardrobeImportPackage(base64, true);
      const skinsData = await commandBus.getSkins();
      setSkins(skinsData.skins);
      setSelectedSkinPath(report.skin_path);
      await previewSkin(report.skin_path);
      showSystemNotice(
        `已${report.overwritten ? "更新" : "导入"}装扮「${report.display_name}」（${report.layer_count} 图层）`,
        4000,
      );
      return report;
    } catch (err) {
      showSystemNotice("导入装扮包失败: " + err, 5000);
      throw err;
    }
  }, [setSkins, setSelectedSkinPath, previewSkin, showSystemNotice]);

  const switchCharacter = useCallback(async (characterId: string) => {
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
  }, [characters, setSkins, setCurrentSkinPath, setSelectedSkinPath, showSystemNotice]);

  const updateTraveler = useCallback((patch: Partial<TravelerConfig>) => {
    setRuntimeConfig((current) =>
      current
        ? {
            ...current,
            traveler: { ...current.traveler, ...patch },
          }
        : current,
    );
  }, [setRuntimeConfig]);

  const buildAppearanceHandle = () => ({
    characters,
    activeCharacterId,
    wardrobeStatus,
    wardrobeStatusText,
    hasWardrobePreview,
    setCharacters,
    setActiveCharacterId,
    forceMood,
    previewSkin,
    flushWardrobeChanges,
    commitWardrobePreview,
    cancelWardrobePreview,
    refreshSkinCache,
    importAvatarPackage,
    switchCharacter,
    updateTraveler,
    setWardrobeStatus,
    setWardrobeStatusText,
    setHasWardrobePreview,
    setWardrobePreviewToken,
    setWardrobePreviewRevision,
    // Outfit profile state
    outfitProfile,
    profileDraft,
    profileStatus,
    profileErrorText,
    currentProvider,
    updateProfileDraft,
    updateProfileVoiceDraft,
    saveOutfitProfile,
    discardProfileDraft,
  });

  const appearanceDeps = [
    characters,
    activeCharacterId,
    wardrobeStatus,
    wardrobeStatusText,
    hasWardrobePreview,
    forceMood,
    previewSkin,
    flushWardrobeChanges,
    commitWardrobePreview,
    cancelWardrobePreview,
    refreshSkinCache,
    importAvatarPackage,
    switchCharacter,
    updateTraveler,
    outfitProfile,
    profileDraft,
    profileStatus,
    profileErrorText,
    currentProvider,
    updateProfileDraft,
    updateProfileVoiceDraft,
    saveOutfitProfile,
    discardProfileDraft,
  ];

  // Runtime React always provides `useMemo`; minimal unit-test shims that only stub
  // useState/useRef/useEffect/useCallback fall back to constructing the handle directly.
  return typeof React.useMemo === "function"
    ? React.useMemo(buildAppearanceHandle, appearanceDeps)
    : buildAppearanceHandle();
}
