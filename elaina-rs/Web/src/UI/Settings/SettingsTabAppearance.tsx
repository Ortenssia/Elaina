import React from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import type { CharacterSummary } from "../../Service/commandBus";
import type { OutfitProfileData, ProfileEditorStatus } from "../../Service/settings/appearanceSettings";
import { isGptSovitsProvider, isStyleBertProvider } from "../../Service/tts";

interface SkinOption {
  name: string;
  path: string;
}

export type WardrobeStatus = "committed" | "previewing" | "saving" | "conflict" | "error";

const SUPPORTED_MOODS = ["Neutral", "Happy", "Sad", "Angry", "Scared", "Surprised", "Gentle", "Proud"];

interface SettingsTabAppearanceProps {
  skins: SkinOption[];
  currentSkinPath: string;
  selectedSkinPath: string;
  onSetSelectedSkinPath: (path: string) => void;
  onSetSkin: (path: string) => void;
  onRefreshSkinCache: (path: string) => Promise<void>;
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
  const [basePath, setBasePath] = React.useState("");
  const profileEditorDisabled = profileStatus === "loading" || profileStatus === "saving";
  const isGptProvider = isGptSovitsProvider(currentProvider);
  const usesStyleBert = isStyleBertProvider(currentProvider);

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
    const cleanSkinPath = selectedSkinPath.replace(/\\/g, "/");
    const match = cleanSkinPath.match(/(.*)\/([^/]+)\.psd$/i);
    if (!match) return "";
    const parentFolder = match[1];
    const baseName = match[2];
    return `${basePath}/${parentFolder}/${baseName}_cache_v3/src_img.png`;
  }, [basePath, selectedSkinPath]);

  React.useEffect(() => {
    setPreviewError(false);
  }, [selectedSkinPath]);

  const handleSkinSelect = (path: string) => {
    onSetSelectedSkinPath(path);
    // Trigger preview immediately on selection — no separate switch button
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

  const getStatusBadge = () => {
    switch (wardrobeStatus) {
      case "previewing":
        return {
          text: wardrobeStatusText || "预览中",
          className: "bg-blue-500/20 text-blue-300 border-blue-500/30",
        };
      case "saving":
        return {
          text: "保存中...",
          className: "bg-yellow-500/20 text-yellow-300 border-yellow-500/30",
        };
      case "conflict":
        return {
          text: wardrobeStatusText || "状态冲突",
          className: "bg-red-500/20 text-red-300 border-red-500/30",
        };
      case "error":
        return {
          text: wardrobeStatusText || "切换失败",
          className: "bg-red-500/20 text-red-300 border-red-500/30",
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
            <p className="text-xs text-[var(--elaina-text-muted)]">正在扫描衣柜...</p>
          </div>
        ) : (
          <select
            value={selectedSkinPath}
            onChange={(e) => handleSkinSelect(e.target.value)}
            className="w-full px-3 py-2 rounded-lg bg-[var(--elaina-bg-deep)]/60 border border-[var(--elaina-border-glass)] text-[var(--elaina-text-main)] text-xs focus:outline-none focus:ring-1 focus:ring-[var(--elaina-gold)]/50 cursor-pointer"
          >
            {skins.map((skin) => (
              <option key={skin.path} value={skin.path} className="bg-[var(--elaina-bg-surface)] text-[var(--elaina-text-main)]">
                {skin.name} {skin.path === currentSkinPath && wardrobeStatus === "committed" ? "(当前装扮)" : ""}
              </option>
            ))}
          </select>
        )}
      </div>

      {skins.length > 0 && selectedSkinPath && (
        <div className="w-full h-64 mt-1 rounded-2xl bg-white/[0.02] backdrop-blur-sm border border-[var(--elaina-border-glass)] overflow-hidden relative flex items-center justify-center shadow-[inset_0_1px_1px_rgba(255,255,255,0.05),0_8px_20px_rgba(0,0,0,0.15)] group">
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
            <div className={`absolute top-3 right-3 px-2 py-1 border rounded-md text-[10px] font-bold backdrop-blur-md ${statusBadge.className}`}>
              {statusBadge.text}
            </div>
          )}
        </div>
      )}

      <button
        type="button"
        onClick={() => void handleRefreshCache()}
        disabled={!selectedSkinPath || cacheRefreshing}
        className="w-full rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/45 px-3 py-2.5 text-xs font-bold text-[var(--elaina-text-main)] transition-all hover:border-[var(--elaina-gold)]/50 hover:bg-[var(--elaina-bg-surface)]/60 disabled:cursor-not-allowed disabled:opacity-50"
      >
        {cacheRefreshing ? "正在更新缓存..." : "更新所选装扮缓存"}
      </button>
      {cacheRefreshError && (
        <div className="text-[10px] text-red-300">缓存更新失败：{cacheRefreshError}</div>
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
                <select
                  value={profileDraft.voice?.default_mood ?? "Neutral"}
                  onChange={(e) => onUpdateProfileVoiceDraft?.({ default_mood: e.target.value })}
                  disabled={profileEditorDisabled}
                  className="w-full px-2 py-1.5 rounded-lg bg-[var(--elaina-bg-deep)]/60 border border-[var(--elaina-border-glass)] text-xs text-[var(--elaina-text-main)] focus:outline-none focus:ring-1 focus:ring-[var(--elaina-gold)]/50 cursor-pointer"
                >
                  {SUPPORTED_MOODS.map((mood) => (
                    <option key={mood} value={mood} className="bg-[var(--elaina-bg-surface)] text-[var(--elaina-text-main)]">
                      {mood}
                    </option>
                  ))}
                </select>
              </div>

              <div className="flex flex-col gap-1">
                <label className="text-[10px] text-[var(--elaina-text-muted)]">
                  语速：{profileDraft.voice?.speed?.toFixed(2) ?? "1.00"}
                </label>
                <input
                  type="range"
                  min="0.75"
                  max="1.25"
                  step="0.01"
                  value={profileDraft.voice?.speed ?? 1.0}
                  onChange={(e) => onUpdateProfileVoiceDraft?.({ speed: parseFloat(e.target.value) })}
                  disabled={profileEditorDisabled}
                  className="w-full accent-[var(--elaina-gold)]"
                />
              </div>

              <div className="flex flex-col gap-1">
                <label className="text-[10px] text-[var(--elaina-text-muted)]">
                  情绪风格强度：{profileDraft.voice?.style_weight?.toFixed(2) ?? "1.20"}
                  {isGptProvider && (
                    <span className="ml-1 opacity-60">（仅 Style-Bert）</span>
                  )}
                </label>
                <input
                  type="range"
                  min="0.0"
                  max="2.0"
                  step="0.05"
                  value={profileDraft.voice?.style_weight ?? 1.2}
                  onChange={(e) => onUpdateProfileVoiceDraft?.({ style_weight: parseFloat(e.target.value) })}
                  disabled={profileEditorDisabled}
                  className="w-full accent-[var(--elaina-gold)]"
                />
                {isGptProvider && (
                  <span className="text-[9px] text-[var(--elaina-text-muted)] opacity-60">
                    当前 GPT-SoVITS 提供者不支持此参数
                  </span>
                )}
              </div>

              {usesStyleBert && (
                <div className="flex flex-col gap-3 rounded-lg border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/35 p-2.5">
                  <div>
                    <div className="text-[10px] font-bold text-[var(--elaina-text-main)]">声音细节</div>
                    <div className="mt-0.5 text-[9px] leading-relaxed text-[var(--elaina-text-muted)] opacity-75">
                      每套衣装独立保存。数值越高，变化越明显，但声音稳定性也会降低。
                    </div>
                  </div>

                  <div className="flex flex-col gap-1">
                    <label className="text-[10px] text-[var(--elaina-text-muted)]">
                      节奏灵动度：{profileDraft.voice?.rhythm_variation?.toFixed(2) ?? "0.20"}
                    </label>
                    <input
                      type="range"
                      min="0.0"
                      max="1.0"
                      step="0.05"
                      value={profileDraft.voice?.rhythm_variation ?? 0.2}
                      onChange={(e) => onUpdateProfileVoiceDraft?.({ rhythm_variation: parseFloat(e.target.value) })}
                      disabled={profileEditorDisabled}
                      className="w-full accent-[var(--elaina-gold)]"
                    />
                    <span className="text-[9px] text-[var(--elaina-text-muted)] opacity-60">
                      调整句子节奏的起伏；较低更稳定，较高更活泼。
                    </span>
                  </div>

                  <div className="flex flex-col gap-1">
                    <label className="text-[10px] text-[var(--elaina-text-muted)]">
                      声线变化度：{profileDraft.voice?.voice_variation?.toFixed(2) ?? "0.60"}
                    </label>
                    <input
                      type="range"
                      min="0.1"
                      max="2.0"
                      step="0.05"
                      value={profileDraft.voice?.voice_variation ?? 0.6}
                      onChange={(e) => onUpdateProfileVoiceDraft?.({ voice_variation: parseFloat(e.target.value) })}
                      disabled={profileEditorDisabled}
                      className="w-full accent-[var(--elaina-gold)]"
                    />
                    <span className="text-[9px] text-[var(--elaina-text-muted)] opacity-60">
                      调整每次生成时声音细节的变化程度。
                    </span>
                  </div>

                  <div className="flex flex-col gap-1">
                    <label className="text-[10px] text-[var(--elaina-text-muted)]">
                      停顿变化度：{profileDraft.voice?.pause_variation?.toFixed(2) ?? "0.80"}
                    </label>
                    <input
                      type="range"
                      min="0.1"
                      max="2.0"
                      step="0.05"
                      value={profileDraft.voice?.pause_variation ?? 0.8}
                      onChange={(e) => onUpdateProfileVoiceDraft?.({ pause_variation: parseFloat(e.target.value) })}
                      disabled={profileEditorDisabled}
                      className="w-full accent-[var(--elaina-gold)]"
                    />
                    <span className="text-[9px] text-[var(--elaina-text-muted)] opacity-60">
                      调整字词间隔和停顿的变化程度。
                    </span>
                  </div>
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
        💡 选择装扮后立即预览。保存设置后将确认此装扮。PSD 更新后可手动更新所选装扮缓存；关闭窗口或按 Escape 可还原为上次保存的装扮。服装设定中的角色场景与语音参数独立于装扮选择，保存后即时生效。
      </div>
    </div>
  );
};
