import React from "react";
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
  if (settingsTab !== "wardrobe") {
    return null;
  }

  return (
    <div className="flex flex-col gap-4 text-xs text-[var(--elaina-text-main)]">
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
          <div className="text-[var(--elaina-text-muted)] italic text-[11px] py-2 px-0.5">正在扫描衣柜...</div>
        ) : (
          <select
            value={selectedSkinPath}
            onChange={(e) => onSetSelectedSkinPath(e.target.value)}
            className="w-full px-3 py-2 bg-[var(--elaina-bg-deep)]/80 border border-[var(--elaina-border-glass)] rounded-xl text-white focus:outline-none focus:ring-1 focus:ring-[var(--elaina-primary-light)] focus:border-[var(--elaina-primary-light)] cursor-pointer"
          >
            {skins.map((skin) => (
              <option key={skin.path} value={skin.path} className="bg-[var(--elaina-bg-surface)] text-white">
                {skin.name} {skin.path === currentSkinPath ? "(当前装扮)" : ""}
              </option>
            ))}
          </select>
        )}
      </div>

      <button
        onClick={onSetSkin}
        disabled={selectedSkinPath === currentSkinPath}
        className="w-full py-2.5 text-xs font-bold text-white bg-gradient-to-r from-[var(--elaina-primary)] to-[var(--elaina-primary-light)] hover:opacity-90 disabled:opacity-40 disabled:pointer-events-none rounded-xl active:scale-[0.98] transition-all shadow-[0_4px_12px_rgba(124,92,191,0.4)]"
      >
        👘 切换装扮
      </button>

      <div className="text-[10px] text-[var(--elaina-text-muted)] bg-[var(--elaina-bg-deep)]/30 border border-[var(--elaina-border-glass)] p-3 rounded-xl leading-relaxed">
        💡 切换装扮后，客户端将自动重载 Canvas 渲染并读取新的图层数据。
      </div>
    </div>
  );
};
