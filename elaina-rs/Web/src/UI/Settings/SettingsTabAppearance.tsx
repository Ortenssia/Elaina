import React from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import type { SettingsTab } from "../../Service/settingsTypes";
import type { CharacterSummary } from "../../Service/commandBus";

interface SkinOption {
  name: string;
  path: string;
}

interface SettingsTabAppearanceProps {
  settingsTab: SettingsTab;
  skins: SkinOption[];
  currentSkinPath: string;
  selectedSkinPath: string;
  onSetSelectedSkinPath: (path: string) => void;
  onSetSkin: () => void;
  characters: CharacterSummary[];
  activeCharacterId: string;
  onSwitchCharacter: (characterId: string) => void;
}

export const SettingsTabAppearance: React.FC<SettingsTabAppearanceProps> = ({
  settingsTab,
  skins,
  currentSkinPath,
  selectedSkinPath,
  onSetSelectedSkinPath,
  onSetSkin,
  characters,
  activeCharacterId,
  onSwitchCharacter,
}) => {
  const [previewError, setPreviewError] = React.useState(false);
  const [basePath, setBasePath] = React.useState("");

  React.useEffect(() => {
    import("../../Service/commandBus").then(({ commandBus }) => {
      commandBus.getAvatarPath().then((path) => {
        if (path) {
          const cleanPath = path.replace(/\\/g, "/");
          // getAvatarPath() returns <project_root>/Data/Setup.png,
          // but skin previews live under <project_root>/Characters/<id>/Clothing/...
          // Walk up from /Data/ to the project root, then into Characters/<id>.
          const dataIdx = cleanPath.lastIndexOf('/Data/');
          if (dataIdx !== -1) {
            const projectRoot = cleanPath.substring(0, dataIdx);
            const characterFolder = activeCharacterId || "Elaina";
            setBasePath(`${projectRoot}/Characters/${characterFolder}`);
          } else {
            // Fallback: strip the filename only (old behaviour)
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
    const parentFolder = match[1]; // e.g. "Clothing/春游"
    const baseName = match[2]; // e.g. "春游"
    return `${basePath}/${parentFolder}/${baseName}_cache_v3/src_img.png`;
  }, [basePath, selectedSkinPath]);

  React.useEffect(() => {
    setPreviewError(false);
  }, [selectedSkinPath]);

  if (settingsTab !== "wardrobe") {
    return null;
  }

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
            onChange={(e) => onSetSelectedSkinPath(e.target.value)}
            className="w-full px-3 py-2 rounded-lg bg-[var(--elaina-bg-deep)]/60 border border-[var(--elaina-border-glass)] text-[var(--elaina-text-main)] text-xs focus:outline-none focus:ring-1 focus:ring-[var(--elaina-gold)]/50 cursor-pointer"
          >
            {skins.map((skin) => (
              <option key={skin.path} value={skin.path} className="bg-[var(--elaina-bg-surface)] text-[var(--elaina-text-main)]">
                {skin.name} {skin.path === currentSkinPath ? "(当前装扮)" : ""}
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
              key={selectedSkinPath}
              src={convertFileSrc(previewImgPath)}
              alt="Skin Preview"
              className="h-[90%] object-contain object-bottom animate-fadeInUp drop-shadow-[0_0_12px_rgba(124,92,191,0.3)] transition-transform duration-500 group-hover:scale-105"
              onError={() => setPreviewError(true)}
            />
          )}
          
          <div className="absolute inset-0 pointer-events-none rounded-2xl ring-1 ring-inset ring-white/5 group-hover:ring-[var(--elaina-primary)]/30 transition-all duration-300"></div>
          
          {selectedSkinPath === currentSkinPath && (
            <div className="absolute top-3 right-3 px-2 py-1 bg-[var(--elaina-gold)]/20 text-[var(--elaina-gold)] border border-[var(--elaina-gold)]/30 rounded-md text-[10px] font-bold backdrop-blur-md">
              正在穿戴
            </div>
          )}
        </div>
      )}

      <button
        onClick={onSetSkin}
        disabled={selectedSkinPath === currentSkinPath}
        className="w-full py-2.5 text-xs font-bold text-white bg-[var(--elaina-primary)]/80 hover:opacity-90 disabled:opacity-40 disabled:pointer-events-none rounded-xl active:scale-[0.98] transition-all shadow-[0_4px_12px_rgba(124,92,191,0.4)]"
      >
        👘 切换装扮
      </button>

      <div className="text-[10px] text-[var(--elaina-text-muted)] bg-[var(--elaina-bg-deep)]/30 border border-[var(--elaina-border-glass)] p-3 rounded-xl leading-relaxed">
        💡 切换装扮后，客户端将自动重载 Canvas 渲染并读取新的图层数据。
      </div>
    </div>
  );
};
