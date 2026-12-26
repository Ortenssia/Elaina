import React from "react";
import { Select } from "../ui/select";
import { convertFileSrc } from "@tauri-apps/api/core";
import {
  commandBus,
  type AvatarImportReport,
  type CharacterSummary,
  type SkinInfo,
} from "../../Service/commandBus";
import type { OutfitProfileData, ProfileEditorStatus } from "../../Service/settings/appearanceSettings";
import {
  NATIVE_TTS_PROVIDER,
  normalizeTtsProvider,
  ttsServiceIdForProvider,
  type CompanionConfig,
  type RuntimeConfig,
  type TtsServiceStatus,
} from "../../Service/tts";

export type WardrobeStatus = "committed" | "previewing" | "saving" | "conflict" | "error";

const KOKORO_ZH_TTS_PROVIDER = "kokoro-zh-native";
const INDEXTTS25_TTS_PROVIDER = "indextts25-native";

type LocalNativeTtsKind =
  | typeof NATIVE_TTS_PROVIDER
  | typeof KOKORO_ZH_TTS_PROVIDER
  | typeof INDEXTTS25_TTS_PROVIDER;

function resolveLocalNativeTtsKind(provider: string): LocalNativeTtsKind | null {
  const normalized = normalizeTtsProvider(provider).trim().toLowerCase().replace(/_/g, "-");
  if (normalized === NATIVE_TTS_PROVIDER) {
    return NATIVE_TTS_PROVIDER;
  }
  if (normalized === "kokoro-zh-native" || normalized === "kokoro-zh" || normalized === "kokoro") {
    return KOKORO_ZH_TTS_PROVIDER;
  }
  if (
    normalized === "indextts25-native" ||
    normalized === "indextts25" ||
    normalized === "indextts-2.5" ||
    normalized === "index-tts-2.5" ||
    normalized === "index-tts-25"
  ) {
    return INDEXTTS25_TTS_PROVIDER;
  }
  return null;
}

const LOCAL_NATIVE_TTS_DESCRIPTIONS: Record<LocalNativeTtsKind, string> = {
  [NATIVE_TTS_PROVIDER]:
    "本地 Rust ONNX 引擎（Style-Bert-VITS2）。语音包目录：%APPDATA%\\com.elaina.rust\\Voice\\Engines\\ElainaNative\\",
  [KOKORO_ZH_TTS_PROVIDER]:
    "本地 Rust ONNX 引擎（Kokoro-82M-v1.1-zh）。语音包目录：%APPDATA%\\com.elaina.rust\\Voice\\Engines\\KokoroZh\\",
  [INDEXTTS25_TTS_PROVIDER]:
    "本地 Rust ONNX 引擎（IndexTTS-2.5）。语音包目录：%APPDATA%\\com.elaina.rust\\Voice\\Engines\\IndexTts25\\",
};

const SUPPORTED_MOODS = ["Neutral", "Happy", "Sad", "Angry", "Scared", "Surprised", "Gentle", "Proud"];

const VOICE_LANGUAGE_OPTIONS = [
  { value: "ja", label: "日语（原声推荐）" },
  { value: "zh", label: "中文" },
  { value: "en", label: "英语" },
];

const AUDITION_SAMPLE_TEXT: Record<string, string> = {
  ja: "旅人さん、準備はいいですか？今日も良い旅にしましょう。",
  zh: "旅人，准备好了吗？今天也一起出发吧。",
  en: "Ready for our journey today, traveler?",
};

interface SettingsTabAppearanceProps {
  skins: SkinInfo[];
  currentSkinPath: string;
  selectedSkinPath: string;
  onSetSelectedSkinPath: (path: string) => void;
  onSetSkin: (path: string) => void;
  onRefreshSkinCache: (path: string) => Promise<void>;
  onImportAvatarPackage?: (file: File) => Promise<AvatarImportReport>;
  characters: CharacterSummary[];
  activeCharacterId: string;
  onSwitchCharacter: (characterId: string) => void;
  wardrobeStatus?: WardrobeStatus;
  wardrobeStatusText?: string;
  // Outfit profile props
  profileDraft?: OutfitProfileData | null;
  profileStatus?: ProfileEditorStatus;
  profileErrorText?: string;
  currentProvider?: string;
  onUpdateProfileDraft?: (patch: Partial<OutfitProfileData>) => void;
  onUpdateProfileVoiceDraft?: (patch: Partial<NonNullable<OutfitProfileData["voice"]>>) => void;
  onSaveOutfitProfile?: () => void;
  onDiscardProfileDraft?: () => void;
  // Unified voice audition props
  runtimeConfig?: RuntimeConfig | null;
  ttsServices?: TtsServiceStatus[];
  onRefreshTtsServices?: () => void;
  onUpdateCompanion?: (patch: Partial<CompanionConfig>) => void;
  onGoToModels?: () => void;
}

export const SettingsTabAppearance: React.FC<SettingsTabAppearanceProps> = ({
  skins,
  currentSkinPath,
  selectedSkinPath,
  onSetSelectedSkinPath,
  onSetSkin,
  onRefreshSkinCache,
  onImportAvatarPackage,
  characters,
  activeCharacterId,
  onSwitchCharacter,
  wardrobeStatus = "committed",
  wardrobeStatusText,
  profileDraft,
  profileStatus = "idle",
  profileErrorText,
  currentProvider,
  onUpdateProfileDraft,
  onUpdateProfileVoiceDraft,
  onSaveOutfitProfile,
  onDiscardProfileDraft,
  runtimeConfig,
  ttsServices = [],
  onRefreshTtsServices,
  onUpdateCompanion,
  onGoToModels,
}) => {
  const [previewError, setPreviewError] = React.useState(false);
  const [previewRevision, setPreviewRevision] = React.useState(0);
  const [cacheRefreshing, setCacheRefreshing] = React.useState(false);
  const [cacheRefreshError, setCacheRefreshError] = React.useState("");
  const [packageImporting, setPackageImporting] = React.useState(false);
  const [packageImportError, setPackageImportError] = React.useState("");
  const [packageImportNotice, setPackageImportNotice] = React.useState("");
  const packageInputRef = React.useRef<HTMLInputElement | null>(null);
  const [basePath, setBasePath] = React.useState("");
  const [auditionState, setAuditionState] = React.useState<"idle" | "synthesizing" | "playing" | "error">("idle");
  const [auditionMessage, setAuditionMessage] = React.useState("");
  const auditionAudioRef = React.useRef<HTMLAudioElement | null>(null);
  const mountedRef = React.useRef(true);
  const auditionSeqRef = React.useRef(0);

  const profileEditorDisabled = profileStatus === "loading" || profileStatus === "saving";
  const activeTtsProvider = (runtimeConfig?.tts_primary?.provider ?? currentProvider ?? "").trim();
  const localNativeTtsKind = resolveLocalNativeTtsKind(activeTtsProvider);
  const isLocalNativeTts = localNativeTtsKind !== null;
  const usesStyleBert = localNativeTtsKind === NATIVE_TTS_PROVIDER;
  const activeVoiceLanguage = runtimeConfig?.companion?.tts_speech_language || "ja";
  const matchedServiceId = localNativeTtsKind ?? ttsServiceIdForProvider(activeTtsProvider);
  const matchedService = ttsServices.find(
    (service) => service.service === matchedServiceId,
  );

  React.useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
      auditionSeqRef.current += 1;
      if (auditionAudioRef.current) {
        auditionAudioRef.current.onended = null;
        auditionAudioRef.current.onerror = null;
        auditionAudioRef.current.pause();
        auditionAudioRef.current = null;
      }
    };
  }, []);

  const handleAuditionVoice = async () => {
    if (!activeTtsProvider) {
      setAuditionState("error");
      setAuditionMessage("当前为纯文字模式，请先在「魔力回路」中选择本地 ONNX 或远程语音引擎。");
      return;
    }
    const seq = ++auditionSeqRef.current;
    if (auditionAudioRef.current) {
      auditionAudioRef.current.onended = null;
      auditionAudioRef.current.onerror = null;
      auditionAudioRef.current.pause();
      auditionAudioRef.current = null;
    }
    setAuditionState("synthesizing");
    setAuditionMessage("正在合成试听音频…");
    try {
      const lang = activeVoiceLanguage in AUDITION_SAMPLE_TEXT ? activeVoiceLanguage : "ja";
      const sampleText = AUDITION_SAMPLE_TEXT[lang];
      const mood = profileDraft?.voice?.default_mood || "Neutral";
      const result = await commandBus.prepareCachedSpeech(sampleText, mood, lang);
      if (!mountedRef.current || seq !== auditionSeqRef.current) {
        return;
      }
      if (!result?.wav_path) {
        throw new Error("未返回可播放的音频路径");
      }
      const audio = new Audio(convertFileSrc(result.wav_path));
      auditionAudioRef.current = audio;
      audio.onended = () => {
        if (!mountedRef.current || seq !== auditionSeqRef.current) return;
        if (auditionAudioRef.current === audio) auditionAudioRef.current = null;
        setAuditionState("idle");
        setAuditionMessage("试听完成");
      };
      audio.onerror = () => {
        if (!mountedRef.current || seq !== auditionSeqRef.current) return;
        if (auditionAudioRef.current === audio) auditionAudioRef.current = null;
        setAuditionState("error");
        setAuditionMessage("音频解码或播放失败");
      };
      setAuditionState("playing");
      setAuditionMessage("正在播放试听…");
      await audio.play();
      if (!mountedRef.current || seq !== auditionSeqRef.current) {
        audio.onended = null;
        audio.onerror = null;
        audio.pause();
        if (auditionAudioRef.current === audio) auditionAudioRef.current = null;
      }
    } catch (err) {
      if (!mountedRef.current || seq !== auditionSeqRef.current) return;
      setAuditionState("error");
      setAuditionMessage(`试听失败：${err instanceof Error ? err.message : String(err)}`);
    }
  };

  const renderVoiceSlider = (
    field: Exclude<keyof NonNullable<OutfitProfileData["voice"]>, "default_mood">,
    label: string,
    fallback: number,
    range: { min: string; max: string; step: string },
    hint?: string,
  ) => {
    const value = profileDraft?.voice?.[field] ?? fallback;
    return (
      <div className="flex flex-col gap-1">
        <label className="text-[10px] text-[var(--elaina-text-muted)]">
          {label}：{value.toFixed(2)}
        </label>
        <input
          type="range"
          {...range}
          value={value}
          onChange={(event) => onUpdateProfileVoiceDraft?.({ [field]: parseFloat(event.target.value) })}
          disabled={profileEditorDisabled}
          className="w-full accent-[var(--elaina-gold)]"
        />
        {hint && (
          <span className="text-[9px] text-[var(--elaina-text-muted)] opacity-65">{hint}</span>
        )}
      </div>
    );
  };

  React.useEffect(() => {
    let cancelled = false;
    commandBus.getAvatarPath().then((path) => {
      if (cancelled) return;
      if (path) {
        const cleanPath = path.replace(/\\/g, "/");
        const dataIdx = cleanPath.lastIndexOf("/Data/");
        if (dataIdx !== -1) {
          const projectRoot = cleanPath.substring(0, dataIdx);
          const characterFolder = activeCharacterId || "Elaina";
          setBasePath(`${projectRoot}/Characters/${characterFolder}`);
        } else {
          setBasePath(cleanPath.substring(0, cleanPath.lastIndexOf("/")));
        }
      }
    }).catch((err) => {
      if (!cancelled) console.error(err);
    });
    return () => {
      cancelled = true;
    };
  }, [activeCharacterId]);

  const previewImgPath = React.useMemo(() => {
    if (!basePath || !selectedSkinPath) return "";
    const cleanSkinPath = selectedSkinPath.replace(/\\/g, "/").replace(/^\/+|\/+$/g, "");
    const avatarMatch = cleanSkinPath.match(/^Avatars\/([^/]+)(?:\/manifest\.json)?$/i);
    if (avatarMatch) {
      return `${basePath}/Avatars/${avatarMatch[1]}/assets/preview.png`;
    }
    return "";
  }, [basePath, selectedSkinPath]);

  React.useEffect(() => {
    setPreviewError(false);
  }, [selectedSkinPath]);

  const handleSkinSelect = (path: string) => {
    onSetSelectedSkinPath(path);
    if (path !== currentSkinPath) {
      onSetSkin(path);
    }
  };

  const handleRefreshCache = async () => {
    setCacheRefreshing(true);
    setCacheRefreshError("");
    try {
      await onRefreshSkinCache(selectedSkinPath);
      setPreviewError(false);
      setPreviewRevision((revision) => revision + 1);
    } catch (err) {
      setCacheRefreshError(String(err));
    } finally {
      setCacheRefreshing(false);
    }
  };

  const handleImportPackageFile = async (event: React.ChangeEvent<HTMLInputElement>) => {
    const file = event.target.files?.[0];
    event.target.value = "";
    if (!file || !onImportAvatarPackage) return;
    setPackageImporting(true);
    setPackageImportError("");
    setPackageImportNotice("");
    try {
      const report = await onImportAvatarPackage(file);
      setPreviewError(false);
      setPreviewRevision((revision) => revision + 1);
      setPackageImportNotice(
        `已${report.overwritten ? "更新" : "导入"}「${report.display_name}」(${report.layer_count} 图层)`,
      );
    } catch (err) {
      setPackageImportError(String(err));
    } finally {
      setPackageImporting(false);
    }
  };

  const getStatusBadge = () => {
    switch (wardrobeStatus) {
      case "previewing":
        return {
          text: wardrobeStatusText || "预览中",
          className: "bg-[#38487E]/12 text-[#2B3766] border-[#38487E]/34",
        };
      case "saving":
        return {
          text: "保存中...",
          className: "bg-[#C5A265]/16 text-[#7A5926] border-[#B08A4E]/44",
        };
      case "conflict":
      case "error":
        return {
          text: wardrobeStatusText || "切换失败",
          className: "bg-[#A13E4C]/12 text-[#8E2F3D] border-[#A13E4C]/38",
        };
      default:
        return selectedSkinPath === currentSkinPath
          ? {
              text: "正在穿戴",
              className: "bg-[var(--elaina-gold)]/20 text-[var(--elaina-gold)] border-[var(--elaina-gold)]/30",
            }
          : null;
    }
  };

  const statusBadge = getStatusBadge();

  return (
    <div className="flex flex-col gap-4 text-xs text-[var(--elaina-text-main)]">
      {characters.length > 1 && (
        <div className="flex flex-col gap-2">
          <span className="text-[var(--elaina-text-muted)] font-bold px-0.5">选择角色</span>
          <div className="grid grid-cols-2 gap-3">
            {characters.map((char) => (
              <button
                key={char.id}
                onClick={() => onSwitchCharacter(char.id)}
                disabled={char.id === activeCharacterId}
                className={`p-3 rounded-xl border transition-all text-left cursor-pointer ${
                  char.id === activeCharacterId
                    ? "border-[#38487E]/65 bg-[#38487E]/08"
                    : "border-[#C5A265]/36 bg-[#FDFBF6]/80 hover:border-[#B08A4E]/62"
                }`}
              >
                <div className="font-bold text-[#2F2722]">{char.display_name}</div>
                <div className="text-[10px] text-[#6F6256] mt-1">
                  {char.outfit_count} 套服装 · {char.languages.join(", ")}
                </div>
              </button>
            ))}
          </div>
        </div>
      )}

      {/* Outfit switcher + preview */}
      <section className="parchment-card rounded-2xl p-4 flex flex-col gap-3">
        <div className="flex items-center justify-between gap-2">
          <h3 className="font-bold text-[#7A5E38]">当前装扮</h3>
          <span className="text-[10.5px] text-[#7D6E5F]">选择后立即换装并保存</span>
        </div>

        {skins.length === 0 ? (
          <div className="flex flex-col items-center justify-center gap-2 py-8 text-center">
            <span className="text-xl opacity-30">◇</span>
            <p className="text-xs text-[var(--elaina-text-muted)]">衣柜里还没有可用的服装</p>
          </div>
        ) : (
          <Select
            value={selectedSkinPath}
            onChange={(path) => handleSkinSelect(path)}
            className="w-full px-3 py-2 rounded-lg bg-[#FDFBF6] border border-[#C5A265]/46 text-[#2F2722] text-xs focus:outline-none focus:ring-1 focus:ring-[#38487E]/28"
            options={skins.map((skin) => ({
              value: skin.path,
              label: `${skin.name}${skin.path === currentSkinPath && wardrobeStatus === "committed" ? " (当前穿戴)" : ""}`,
            }))}
          />
        )}

        {skins.length > 0 && selectedSkinPath && (
          <div className="w-full h-72 rounded-2xl bg-[#F2EADD] border border-[#C5A265]/42 overflow-hidden relative flex items-center justify-center shadow-[inset_0_1px_0_rgba(255,253,246,0.75)] group">
            {!previewImgPath ? (
              <div className="flex flex-col items-center justify-center text-[var(--elaina-text-muted)] gap-2">
                <span className="text-xs">正在读取装扮信息...</span>
              </div>
            ) : previewError ? (
              <div className="flex flex-col items-center justify-center text-[var(--elaina-text-muted)] gap-2 opacity-60">
                <span className="text-xs">该装扮暂无立绘预览</span>
              </div>
            ) : (
              <img
                key={`${selectedSkinPath}:${previewRevision}`}
                src={`${convertFileSrc(previewImgPath)}?revision=${previewRevision}`}
                alt="Skin Preview"
                className="h-[92%] object-contain object-bottom animate-fadeInUp drop-shadow-[0_0_12px_rgba(44,57,102,0.18)] transition-transform duration-500 group-hover:scale-105"
                onError={() => setPreviewError(true)}
              />
            )}

            {statusBadge && (
              <div className={`absolute top-3 right-3 px-2.5 py-0.5 border rounded-full text-[10px] font-semibold ${statusBadge.className}`}>
                {statusBadge.text}
              </div>
            )}
          </div>
        )}

        <div className="flex gap-2">
          {onImportAvatarPackage && (
            <>
              <input
                ref={packageInputRef}
                type="file"
                accept=".zip"
                onChange={(event) => void handleImportPackageFile(event)}
                className="hidden"
              />
              <button
                type="button"
                onClick={() => packageInputRef.current?.click()}
                disabled={packageImporting}
                className="flex-1 rounded-xl border border-[#2C3966] bg-[#38487E] px-3 py-2 text-xs font-semibold text-[#FBF7EE] transition-all hover:bg-[#2F3D6E] disabled:cursor-not-allowed disabled:opacity-50 cursor-pointer"
              >
                {packageImporting ? "正在校验并导入..." : "导入工坊装扮包 (.zip)"}
              </button>
            </>
          )}
          <button
            type="button"
            onClick={() => void handleRefreshCache()}
            disabled={!selectedSkinPath || cacheRefreshing}
            className="rounded-xl border border-[#C5A265]/46 bg-[#FDFBF6] px-3.5 py-2 text-xs font-semibold text-[#463B32] transition-all hover:bg-[#EFE7D6] disabled:cursor-not-allowed disabled:opacity-50 cursor-pointer"
          >
            {cacheRefreshing ? "刷新中..." : "刷新立绘"}
          </button>
        </div>

        {packageImportNotice && <div className="text-[10.5px] text-[#2E5E46]">{packageImportNotice}</div>}
        {packageImportError && <div className="text-[10.5px] text-[#9A3342]">导入失败：{packageImportError}</div>}
        {cacheRefreshError && <div className="text-[10.5px] text-[#9A3342]">刷新失败：{cacheRefreshError}</div>}
      </section>

      {/* Unified Voice Status & Live Audition Card */}
      <section className="parchment-card rounded-2xl p-4 flex flex-col gap-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <h3 className="font-bold text-[#7A5E38]">声线与实时试听</h3>
            <p className="mt-0.5 text-[11px] text-[#6F6256]">
              {!activeTtsProvider
                ? "当前为纯文字模式（不发声）。如需语音，可放入本地 ONNX 语音包或配置远程 TTS。"
                : localNativeTtsKind
                  ? LOCAL_NATIVE_TTS_DESCRIPTIONS[localNativeTtsKind]
                  : `当前使用远程语音接口：${activeTtsProvider}`}
            </p>
          </div>
          <span
            className={`shrink-0 rounded-full border px-2.5 py-0.5 text-[10.5px] font-semibold ${
              !activeTtsProvider
                ? "border-[#C5A265]/42 bg-[#EFE7D6] text-[#6F6256]"
                : matchedService?.online || !isLocalNativeTts
                  ? "border-[#4A8064]/38 bg-[#4A8064]/10 text-[#2E5E46]"
                  : "border-[#B08A4E]/44 bg-[#C5A265]/15 text-[#7A5926]"
            }`}
          >
            {!activeTtsProvider
              ? "纯文字模式"
              : isLocalNativeTts
                ? matchedService?.model_status === "ready"
                  ? "本地语音就绪"
                  : matchedService?.online
                    ? "本地引擎在线"
                    : "待加载语音包"
                : activeTtsProvider}
          </span>
        </div>

        <div className="grid gap-2.5 sm:grid-cols-[minmax(0,1fr)_auto_auto] items-center">
          <Select
            value={activeVoiceLanguage}
            onChange={(tts_speech_language) => onUpdateCompanion?.({ tts_speech_language })}
            className="w-full px-3 py-2 rounded-lg bg-[#FDFBF6] border border-[#C5A265]/46 text-[#2F2722] text-xs"
            options={VOICE_LANGUAGE_OPTIONS}
          />
          <button
            type="button"
            onClick={() => void handleAuditionVoice()}
            disabled={auditionState === "synthesizing"}
            className="rounded-lg border border-[#2C3966] bg-[#38487E] px-4 py-2 text-xs font-semibold text-[#FBF7EE] hover:bg-[#2F3D6E] disabled:opacity-50 transition-colors cursor-pointer"
          >
            {auditionState === "synthesizing"
              ? "合成中…"
              : auditionState === "playing"
                ? "正在播放…"
                : "试听一句"}
          </button>
          <div className="flex gap-1.5">
            {onRefreshTtsServices && isLocalNativeTts && (
              <button
                type="button"
                onClick={onRefreshTtsServices}
                className="rounded-lg border border-[#C5A265]/46 bg-[#FDFBF6] px-3 py-2 text-xs font-medium text-[#463B32] hover:bg-[#EFE7D6] cursor-pointer"
              >
                检测状态
              </button>
            )}
            {onGoToModels && (
              <button
                type="button"
                onClick={onGoToModels}
                className="rounded-lg border border-[#C5A265]/46 bg-[#FDFBF6] px-3 py-2 text-xs font-medium text-[#38487E] hover:bg-[#EFE7D6] cursor-pointer"
              >
                配置引擎
              </button>
            )}
          </div>
        </div>

        {auditionMessage && (
          <div
            className={`text-[11px] leading-relaxed ${
              auditionState === "error" ? "text-[#9A3342]" : "text-[#5C4E42]"
            }`}
          >
            {auditionMessage}
          </div>
        )}
      </section>

      {/* Collapsible Outfit Persona & Per-Outfit Voice Tuning */}
      {selectedSkinPath && profileDraft && (
        <details className="parchment-card rounded-2xl p-4">
          <summary className="flex cursor-pointer list-none items-center justify-between gap-2 font-bold text-[#7A5E38]">
            <span>这套服装的专属人设与语调微调</span>
            <span className="text-[10.5px] font-normal text-[#7D6E5F]">
              {profileStatus === "loading" && "加载中..."}
              {profileStatus === "dirty" && "有未保存修改"}
              {profileStatus === "saving" && "保存中..."}
              {profileStatus === "saved" && "已保存"}
              {profileStatus === "error" && "保存失败"}
              {profileStatus === "idle" && "点击展开"}
            </span>
          </summary>

          <div className="mt-3 flex flex-col gap-3">
            <textarea
              value={profileDraft.skin_prompt}
              onChange={(e) => onUpdateProfileDraft?.({ skin_prompt: e.target.value })}
              disabled={profileEditorDisabled}
              placeholder="穿这套衣服时的外观描写与说话氛围（Prompt）"
              rows={3}
              className="w-full px-2.5 py-2 rounded-lg bg-[#FDFBF6] border border-[#C5A265]/46 text-xs text-[#2F2722] focus:outline-none focus:ring-1 focus:ring-[#38487E]/28 resize-y"
            />
            <input
              value={profileDraft.description}
              onChange={(e) => onUpdateProfileDraft?.({ description: e.target.value })}
              disabled={profileEditorDisabled}
              placeholder="简短描述"
              className="w-full px-2.5 py-2 rounded-lg bg-[#FDFBF6] border border-[#C5A265]/46 text-xs text-[#2F2722] focus:outline-none focus:ring-1 focus:ring-[#38487E]/28"
            />

            <div className="flex flex-col gap-2.5 rounded-xl border border-[#C5A265]/32 bg-[#F4ECE0]/60 p-3">
              <div className="flex flex-col gap-1">
                <label className="text-[10px] text-[#6F6256]">默认语音情绪</label>
                <Select
                  value={profileDraft.voice?.default_mood ?? "Neutral"}
                  onChange={(default_mood) => onUpdateProfileVoiceDraft?.({ default_mood })}
                  disabled={profileEditorDisabled}
                  className="w-full px-2 py-1.5 rounded-lg bg-[#FDFBF6] border border-[#C5A265]/46 text-xs text-[#2F2722]"
                  options={SUPPORTED_MOODS.map((mood) => ({ value: mood, label: mood }))}
                />
              </div>

              {renderVoiceSlider("speed", "语速", 1.0, { min: "0.75", max: "1.25", step: "0.01" })}
              {renderVoiceSlider("style_weight", "情绪风格强度", 1.2, { min: "0.0", max: "2.0", step: "0.05" })}

              {usesStyleBert && (
                <div className="grid gap-2.5 border-t border-[#C5A265]/26 pt-2.5 sm:grid-cols-3">
                  {renderVoiceSlider("rhythm_variation", "节奏灵动", 0.4, { min: "0.0", max: "1.0", step: "0.05" })}
                  {renderVoiceSlider("voice_variation", "声线变化", 0.6, { min: "0.1", max: "2.0", step: "0.05" })}
                  {renderVoiceSlider("pause_variation", "停顿变化", 0.8, { min: "0.1", max: "2.0", step: "0.05" })}
                </div>
              )}
            </div>

            {profileErrorText && <div className="text-[10.5px] text-[#9A3342]">{profileErrorText}</div>}

            <div className="flex gap-2">
              <button
                type="button"
                onClick={() => onSaveOutfitProfile?.()}
                disabled={profileStatus !== "dirty" && profileStatus !== "error"}
                className="flex-1 rounded-xl border border-[#2C3966] bg-[#38487E] px-3 py-2 text-xs font-semibold text-[#FBF7EE] hover:bg-[#2F3D6E] disabled:opacity-40 disabled:cursor-not-allowed cursor-pointer"
              >
                保存服装设定
              </button>
              <button
                type="button"
                onClick={() => onDiscardProfileDraft?.()}
                disabled={profileStatus !== "dirty"}
                className="rounded-xl border border-[#C5A265]/46 bg-[#FDFBF6] px-3 py-2 text-xs text-[#5C4E42] hover:bg-[#EFE7D6] disabled:opacity-40 disabled:cursor-not-allowed cursor-pointer"
              >
                放弃修改
              </button>
            </div>
          </div>
        </details>
      )}
    </div>
  );
};
