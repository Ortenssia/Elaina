import React from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import type { SettingsTab } from "../../Service/settingsTypes";
import type { CharacterSummary } from "../../Service/commandBus";

interface SkinOption {
  name: string;
  path: string;
}

export type WardrobeStatus = "committed" | "previewing" | "saving" | "conflict" | "error";

interface SettingsTabAppearanceProps {
  settingsTab: SettingsTab;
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
}

export const SettingsTabAppearance: React.FC<SettingsTabAppearanceProps> = ({
  settingsTab,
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
}) => {
  const [previewError, setPreviewError] = React.useState(false);
  const [previewRevision, setPreviewRevision] = React.useState(0);
  const [cacheRefreshing, setCacheRefreshing] = React.useState(false);
  const [cacheRefreshError, setCacheRefreshError] = React.useState("");
  const [basePath, setBasePath] = React.useState("");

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

  if (settingsTab !== "wardrobe") {
    return null;
  }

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

      <div className="text-[10px] text-[var(--elaina-text-muted)] bg-[var(--elaina-bg-deep)]/30 border border-[var(--elaina-border-glass)] p-3 rounded-xl leading-relaxed">
        💡 选择装扮后立即预览。保存设置后将确认此装扮。PSD 更新后可手动更新所选装扮缓存；关闭窗口或按 Escape 可还原为上次保存的装扮。
      </div>
    </div>
  );
};
