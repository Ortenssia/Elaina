import React from "react";
import { Select } from "../ui/select";
import { convertFileSrc } from "@tauri-apps/api/core";
import type { AvatarImportReport, CharacterSummary, SkinInfo } from "../../Service/commandBus";
import type { OutfitProfileData, ProfileEditorStatus } from "../../Service/settings/appearanceSettings";
import { NATIVE_TTS_PROVIDER, normalizeTtsProvider } from "../../Service/tts";

export type WardrobeStatus = "committed" | "previewing" | "saving" | "conflict" | "error";

const SUPPORTED_MOODS = ["Neutral", "Happy", "Sad", "Angry", "Scared", "Surprised", "Gentle", "Proud"];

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
  const profileEditorDisabled = profileStatus === "loading" || profileStatus === "saving";
  const isGptProvider = false;
  const usesStyleBert = normalizeTtsProvider(currentProvider ?? "") === NATIVE_TTS_PROVIDER;

  const renderVoiceSlider = (
    field: Exclude<keyof NonNullable<OutfitProfileData["voice"]>, "default_mood">,
    label: string,
    fallback: number,
    range: { min: string; max: string; step: string },
    hint?: string,
  ) => {
    const value = profileDraft?.voice?.[field] ?? fallback;
    const unsupported = field === "style_weight" && isGptProvider;
    const description = unsupported ? "当前 GPT-SoVITS 提供者不支持此参数" : hint;
    return (
      <div className="flex flex-col gap-1">
        <label className="text-[10px] text-[var(--elaina-text-muted)]">
          {label}：{value.toFixed(2)}
          {unsupported && <span className="ml-1 opacity-60">（仅 Style-Bert）</span>}
        </label>
        <input
          type="range"
          {...range}
          value={value}
          onChange={(event) => onUpdateProfileVoiceDraft?.({ [field]: parseFloat(event.target.value) })}
          disabled={profileEditorDisabled}
          className="w-full accent-[var(--elaina-gold)]"
        />
        {description && (
          <span className="text-[9px] text-[var(--elaina-text-muted)] opacity-60">{description}</span>
        )}
      </div>
    );
  };

  React.useEffect(() => {
    import("../../Service/commandBus").then(({ commandBus }) => {
      commandBus.getAvatarPath().then((path) => {
        if (path) {
          const cleanPath = path.replace(/\\/g, "/");
          const dataIdx = cleanPath.lastIndexOf('/Data/');
          if (dataIdx !== -1) {
            const projectRoot = cleanPath.substring(0, dataIdx);
            const characterFolder = activeCharacterId || "Elaina";
            setBasePath(`${projectRoot}/Characters/${characterFolder}`);
          } else {
            setBasePath(cleanPath.substring(0, cleanPath.lastIndexOf('/')));
          }
        }
      }).catch(console.error);
    });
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
    // Apply and persist immediately on selection.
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
        return {
          text: wardrobeStatusText || "状态冲突",
          className: "bg-[#A13E4C]/12 text-[#8E2F3D] border-[#A13E4C]/38",
        };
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
    <div className="flex flex-col gap-3.5 text-xs text-[var(--elaina-text-main)]">
      {characters.length > 1 && (
        <div className="flex flex-col gap-2">
          <span className="text-[var(--elaina-text-muted)] font-bold px-0.5">选择角色:</span>
          <div className="grid grid-cols-2 gap-3">
            {characters.map((char) => (
              <button
                key={char.id}
                onClick={() => onSwitchCharacter(char.id)}
                disabled={char.id === activeCharacterId}
                className={`p-3 rounded-xl border transition-all text-left ${
                  char.id === activeCharacterId
                    ? "border-[var(--elaina-primary-light)] bg-[var(--elaina-primary)]/20 shadow-[0_0_12px_rgba(124,92,191,0.25)]"
                    : "border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/45 hover:border-[var(--elaina-primary)]/50 hover:bg-[var(--elaina-bg-surface)]/50"
                }`}
              >
                <div className="font-bold text-[var(--elaina-text-main)]">{char.display_name}</div>
                <div className="text-[10px] text-[var(--elaina-text-muted)] mt-1.5">
                  {char.outfit_count} 套服装 · {char.languages.join(", ")}
                </div>
                {char.id === activeCharacterId && (
                  <div className="text-[10px] text-[var(--elaina-gold)] font-bold mt-1.5 drop-shadow-[0_0_4px_var(--elaina-gold-glow)]">当前角色</div>
                )}
              </button>
            ))}
          </div>
        </div>
      )}

      <div className="flex flex-col gap-2">
        <span className="text-[var(--elaina-text-muted)] font-bold px-0.5">选择皮肤装扮:</span>
        {skins.length === 0 ? (
          <div className="flex flex-col items-center justify-center gap-2 py-8 text-center">
            <span className="text-xl opacity-30">◇</span>
            <p className="text-xs text-[var(--elaina-text-muted)]">衣柜里还没有可用的服装</p>
            <p className="text-[11px] text-[var(--elaina-text-muted)] opacity-70">
              请确认角色资源已还原：python Tool/backup/restore_hf_assets.py --group characters
            </p>
          </div>
        ) : (
          <Select
            value={selectedSkinPath}
            onChange={(path) => handleSkinSelect(path)}
            className="w-full px-3 py-2 rounded-lg bg-[var(--elaina-bg-deep)]/60 border border-[var(--elaina-border-glass)] text-[var(--elaina-text-main)] text-xs focus:outline-none focus:ring-1 focus:ring-[var(--elaina-gold)]/50"
            options={skins.map((skin) => ({
              value: skin.path,
              label: `${skin.name}${skin.path === currentSkinPath && wardrobeStatus === "committed" ? " (当前装扮)" : ""}`,
            }))}
          />
        )}
      </div>

      {skins.length > 0 && selectedSkinPath && (
        <div className="w-full h-80 mt-1 rounded-2xl bg-[#F2EADD] border border-[#C5A265]/42 overflow-hidden relative flex items-center justify-center shadow-[inset_0_1px_0_rgba(255,253,246,0.75)] group">
          {!previewImgPath ? (
            <div className="flex flex-col items-center justify-center text-[var(--elaina-text-muted)] gap-2">
              <span className="text-2xl animate-spin">🔍</span>
              <span className="text-xs">正在读取装扮信息...</span>
            </div>
          ) : previewError ? (
            <div className="flex flex-col items-center justify-center text-[var(--elaina-text-muted)] gap-2 opacity-50 animate-pulse">
              <span className="text-2xl">🪄</span>
              <span className="text-xs">该装扮暂无立绘预览</span>
            </div>
          ) : (
            <img
              key={`${selectedSkinPath}:${previewRevision}`}
              src={`${convertFileSrc(previewImgPath)}?revision=${previewRevision}`}
              alt="Skin Preview"
              className="h-[90%] object-contain object-bottom animate-fadeInUp drop-shadow-[0_0_12px_rgba(124,92,191,0.3)] transition-transform duration-500 group-hover:scale-105"
              onError={() => setPreviewError(true)}
            />
          )}

          <div className="absolute inset-0 pointer-events-none rounded-2xl ring-1 ring-inset ring-white/5 group-hover:ring-[var(--elaina-primary)]/30 transition-all duration-300"></div>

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
              className="flex-1 rounded-xl border border-[var(--elaina-gold)]/45 bg-[var(--elaina-gold)]/12 px-3 py-2.5 text-xs font-bold text-[var(--elaina-text-main)] transition-all hover:border-[var(--elaina-gold)]/70 hover:bg-[var(--elaina-gold)]/20 disabled:cursor-not-allowed disabled:opacity-50"
            >
              {packageImporting ? "正在校验并导入..." : "导入装扮包 (.zip)"}
            </button>
          </>
        )}
        <button
          type="button"
          onClick={() => void handleRefreshCache()}
          disabled={!selectedSkinPath || cacheRefreshing}
          className="flex-1 rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/45 px-3 py-2.5 text-xs font-bold text-[var(--elaina-text-main)] transition-all hover:border-[var(--elaina-gold)]/50 hover:bg-[var(--elaina-bg-surface)]/60 disabled:cursor-not-allowed disabled:opacity-50"
        >
          {cacheRefreshing ? "正在更新缓存..." : "重新加载所选装扮"}
        </button>
      </div>
      {packageImportNotice && (
        <div className="text-[10px] text-[#4C6B3C]">{packageImportNotice}</div>
      )}
      {packageImportError && (
        <div className="text-[10px] text-[#9A3342]">装扮包导入失败：{packageImportError}</div>
      )}
      {cacheRefreshError && (
        <div className="text-[10px] text-[#9A3342]">缓存更新失败：{cacheRefreshError}</div>
      )}

      {/* ── Outfit Persona & Voice Profile Editor ───────────────────── */}
      {selectedSkinPath && profileDraft && (
        <div className="flex flex-col gap-3 bg-[var(--elaina-bg-deep)]/40 border border-[var(--elaina-border-glass)] rounded-xl p-3">
          <div className="flex items-center justify-between">
            <span className="text-[var(--elaina-text-muted)] font-bold text-xs">服装设定</span>
            <span className="text-[10px] text-[var(--elaina-text-muted)]">
              {profileStatus === "loading" && "加载中..."}
              {profileStatus === "dirty" && "🖊 已修改"}
              {profileStatus === "saving" && "保存中..."}
              {profileStatus === "saved" && "✅ 已保存"}
              {profileStatus === "error" && "❌ 保存失败"}
            </span>
          </div>

          <textarea
            value={profileDraft.skin_prompt}
            onChange={(e) => onUpdateProfileDraft?.({ skin_prompt: e.target.value })}
            disabled={profileEditorDisabled}
            placeholder="角色场景与说话风格（Prompt）"
            rows={4}
            className="w-full px-2.5 py-2 rounded-lg bg-[var(--elaina-bg-deep)]/60 border border-[var(--elaina-border-glass)] text-xs text-[var(--elaina-text-main)] placeholder:text-[var(--elaina-text-muted)]/50 focus:outline-none focus:ring-1 focus:ring-[var(--elaina-gold)]/50 resize-y"
          />

          <input
            value={profileDraft.description}
            onChange={(e) => onUpdateProfileDraft?.({ description: e.target.value })}
            disabled={profileEditorDisabled}
            placeholder="简短描述"
            className="w-full px-2.5 py-2 rounded-lg bg-[var(--elaina-bg-deep)]/60 border border-[var(--elaina-border-glass)] text-xs text-[var(--elaina-text-main)] placeholder:text-[var(--elaina-text-muted)]/50 focus:outline-none focus:ring-1 focus:ring-[var(--elaina-gold)]/50"
          />

          {/* Voice profile section */}
          <details className="group">
            <summary className="text-[11px] text-[var(--elaina-text-muted)] cursor-pointer hover:text-[var(--elaina-text-main)] transition-colors">
              语音参数 {profileDraft.voice ? "" : "（默认）"}
            </summary>
            <div className="flex flex-col gap-2.5 mt-2.5 pl-1">
              <div className="flex flex-col gap-1">
                <label className="text-[10px] text-[var(--elaina-text-muted)]">默认语音情绪</label>
                <Select
                  value={profileDraft.voice?.default_mood ?? "Neutral"}
                  onChange={(default_mood) => onUpdateProfileVoiceDraft?.({ default_mood })}
                  disabled={profileEditorDisabled}
                  className="w-full px-2 py-1.5 rounded-lg bg-[var(--elaina-bg-deep)]/60 border border-[var(--elaina-border-glass)] text-xs text-[var(--elaina-text-main)] focus:outline-none focus:ring-1 focus:ring-[var(--elaina-gold)]/50"
                  options={SUPPORTED_MOODS.map((mood) => ({ value: mood, label: mood }))}
                />
              </div>

              {renderVoiceSlider("speed", "语速", 1.0, { min: "0.75", max: "1.25", step: "0.01" })}
              {renderVoiceSlider("style_weight", "情绪风格强度", 1.2, { min: "0.0", max: "2.0", step: "0.05" })}

              {usesStyleBert && (
                <div className="flex flex-col gap-3 rounded-lg border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/35 p-2.5">
                  <div>
                    <div className="text-[10px] font-bold text-[var(--elaina-text-main)]">声音细节</div>
                    <div className="mt-0.5 text-[9px] leading-relaxed text-[var(--elaina-text-muted)] opacity-75">
                      每套衣装独立保存。数值越高，变化越明显，但声音稳定性也会降低。
                    </div>
                  </div>

                  {renderVoiceSlider(
                    "rhythm_variation", "节奏灵动度", 0.2,
                    { min: "0.0", max: "1.0", step: "0.05" },
                    "调整句子节奏的起伏；较低更稳定，较高更活泼。",
                  )}
                  {renderVoiceSlider(
                    "voice_variation", "声线变化度", 0.6,
                    { min: "0.1", max: "2.0", step: "0.05" },
                    "调整每次生成时声音细节的变化程度。",
                  )}
                  {renderVoiceSlider(
                    "pause_variation", "停顿变化度", 0.8,
                    { min: "0.1", max: "2.0", step: "0.05" },
                    "调整字词间隔和停顿的变化程度。",
                  )}
                </div>
              )}
            </div>
          </details>

          {profileErrorText && (
            <div className="text-[10px] text-red-300">{profileErrorText}</div>
          )}

          <div className="flex gap-2">
            <button
              type="button"
              onClick={() => onSaveOutfitProfile?.()}
              disabled={profileStatus !== "dirty" && profileStatus !== "error"}
              className="flex-1 rounded-xl border border-[var(--elaina-gold)]/40 bg-[var(--elaina-gold)]/10 px-3 py-2 text-xs font-bold text-[var(--elaina-text-main)] transition-all hover:bg-[var(--elaina-gold)]/20 hover:border-[var(--elaina-gold)]/60 disabled:opacity-40 disabled:cursor-not-allowed"
            >
              保存服装设定
            </button>
            <button
              type="button"
              onClick={() => onDiscardProfileDraft?.()}
              disabled={profileStatus !== "dirty"}
              className="rounded-xl border border-[var(--elaina-border-glass)] px-3 py-2 text-xs text-[var(--elaina-text-muted)] transition-all hover:bg-[var(--elaina-bg-surface)]/50 disabled:opacity-40 disabled:cursor-not-allowed"
            >
              放弃修改
            </button>
          </div>
        </div>
      )}

      <div className="text-[10px] text-[var(--elaina-text-muted)] bg-[var(--elaina-bg-deep)]/30 border border-[var(--elaina-border-glass)] p-3 rounded-xl leading-relaxed">
        💡 选择装扮后自动保存并应用。可直接导入由独立工坊导出的 .elaina-avatar.zip 装扮包，系统会自动校验结构与解剖位置并安装到当前角色衣柜。服装设定中的角色场景与语音参数独立于装扮选择，保存后即时生效。
      </div>
    </div>
  );
};
