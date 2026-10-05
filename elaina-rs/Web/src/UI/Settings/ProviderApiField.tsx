import type { ProviderApiType } from "../../Service/tts";
import { PROVIDER_API_TYPES, providerApiInfo } from "../../Service/settings/providerApiTypes";
import { Select } from "../ui/select";

export function ProviderApiField({ value, onChange, id }: { value?: ProviderApiType; onChange: (value: ProviderApiType) => void; id?: string }) {
  const info = providerApiInfo(value);
  return <label className="block min-w-0">
    <span className="mb-2 block text-xs font-semibold text-[var(--elaina-gold)]">接口类型</span>
    <Select id={id} aria-label="接口类型" value={info.value} onChange={(next) => onChange(next as ProviderApiType)}
      options={PROVIDER_API_TYPES.map((entry) => ({ value: entry.value, label: entry.label }))} />
    <span className="mt-1.5 block text-[10px] leading-relaxed text-[var(--elaina-text-muted)]">{info.hint}</span>
  </label>;
}
