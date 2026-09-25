import type { ProviderApiType } from "../../Service/tts";
import { PROVIDER_API_TYPES, providerApiInfo } from "../../Service/settings/providerApiTypes";
import { settingsInput } from "./SettingsComponents";

export function ProviderApiField({ value, onChange, id }: { value?: ProviderApiType; onChange: (value: ProviderApiType) => void; id?: string }) {
  const info = providerApiInfo(value);
  return <label className="block min-w-0">
    <span className="mb-2 block text-xs font-semibold text-[var(--elaina-gold)]">接口类型</span>
    <select id={id} aria-label="接口类型" className={settingsInput} value={info.value} onChange={(event) => onChange(event.target.value as ProviderApiType)}>
      {PROVIDER_API_TYPES.map((entry) => <option key={entry.value} value={entry.value}>{entry.label}</option>)}
    </select>
    <span className="mt-1.5 block text-[10px] leading-relaxed text-[var(--elaina-text-muted)]">{info.hint}</span>
  </label>;
}
