import type { RuntimeConfig, TravelerConfig } from "../../Service/tts";

interface Props {
  config: RuntimeConfig;
  onUpdateTraveler: (patch: Partial<TravelerConfig>) => void;
}

export function SettingsTabTraveler({ config, onUpdateTraveler }: Props) {
  const { traveler } = config;

  // Fallback in case `traveler` is undefined (if migrating from an older settings.yaml)
  const safeTraveler = traveler || { name: "旅行者", persona: "" };

  const handleUpdate = (updates: Partial<typeof safeTraveler>) => {
    onUpdateTraveler(updates);
  };

  return (
    <div className="flex flex-col gap-3.5">
      <div className="flex flex-col gap-1">
        <h2 className="text-xl font-bold text-[var(--elaina-text-main)]">
          旅行者设定
        </h2>
        <p className="text-sm text-[var(--elaina-text-muted)]">
          定制您在伊蕾娜眼中的身份。这里的设定将作为她的底层常驻记忆。
        </p>
      </div>

      <div className="flex flex-col gap-3.5">
        {/* Name */}
        <div className="flex flex-col gap-1.5">
          <label className="text-[10px] font-bold text-[var(--elaina-text-muted)]">
            您的称呼 (Name)
          </label>
          <input
            type="text"
            className="w-full px-3 py-2 rounded-lg bg-[var(--elaina-bg-deep)]/60 border border-[var(--elaina-border-glass)] text-[var(--elaina-text-main)] text-xs focus:outline-none focus:ring-1 focus:ring-[var(--elaina-gold)]/50"
            value={safeTraveler.name}
            onChange={(e) => handleUpdate({ name: e.target.value })}
            placeholder="例如：旅行者、某位魔法使、或者您的名字"
          />
          <p className="text-xs text-[var(--elaina-text-muted)]">
            替代默认的"旅行者"称谓。
          </p>
        </div>

        {/* Persona */}
        <div className="flex flex-col gap-1.5">
          <label className="text-[10px] font-bold text-[var(--elaina-text-muted)]">
            核心人设与档案 (Persona)
          </label>
          <textarea
            className="w-full px-3 py-2 rounded-lg bg-[var(--elaina-bg-deep)]/60 border border-[var(--elaina-border-glass)] text-[var(--elaina-text-main)] text-xs focus:outline-none focus:ring-1 focus:ring-[var(--elaina-gold)]/50 resize-y"
            value={safeTraveler.persona}
            onChange={(e) => handleUpdate({ persona: e.target.value })}
            placeholder="例如：我是一个不懂魔法的普通人，性格比较随和，喜欢开玩笑..."
          />
          <p className="text-xs text-[var(--elaina-text-muted)]">
            这段文本将始终注入到伊蕾娜的记忆深处。尽量简短精炼。
          </p>
        </div>
      </div>
    </div>
  );
}
