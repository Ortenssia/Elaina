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
    <div className="space-y-6">
      <div className="space-y-1">
        <h2 className="text-xl font-bold text-[var(--elaina-heading)]">
          旅行者设定
        </h2>
        <p className="text-sm text-[var(--elaina-text-muted)]">
          定制您在伊蕾娜眼中的身份。这里的设定将作为她的底层常驻记忆。
        </p>
      </div>

      <div className="space-y-4">
        {/* Name */}
        <div className="space-y-2">
          <label className="block text-sm font-medium text-[var(--elaina-text-primary)]">
            您的称呼 (Name)
          </label>
          <input
            type="text"
            className="w-full bg-[var(--elaina-bg-deep)] border border-[var(--elaina-border)] rounded-md px-3 py-2 text-sm text-[var(--elaina-text-primary)] focus:outline-none focus:border-[var(--elaina-gold)]"
            value={safeTraveler.name}
            onChange={(e) => handleUpdate({ name: e.target.value })}
            placeholder="例如：旅行者、某位魔法使、或者您的名字"
          />
          <p className="text-xs text-[var(--elaina-text-muted)] mt-1">
            替代默认的“旅行者”称谓。
          </p>
        </div>

        {/* Persona */}
        <div className="space-y-2">
          <label className="block text-sm font-medium text-[var(--elaina-text-primary)]">
            核心人设与档案 (Persona)
          </label>
          <textarea
            className="w-full h-32 bg-[var(--elaina-bg-deep)] border border-[var(--elaina-border)] rounded-md px-3 py-2 text-sm text-[var(--elaina-text-primary)] focus:outline-none focus:border-[var(--elaina-gold)] resize-y"
            value={safeTraveler.persona}
            onChange={(e) => handleUpdate({ persona: e.target.value })}
            placeholder="例如：我是一个不懂魔法的普通人，性格比较随和，喜欢开玩笑..."
          />
          <p className="text-xs text-[var(--elaina-text-muted)] mt-1">
            这段文本将始终注入到伊蕾娜的记忆深处。尽量简短精炼。
          </p>
        </div>
      </div>
    </div>
  );
}
