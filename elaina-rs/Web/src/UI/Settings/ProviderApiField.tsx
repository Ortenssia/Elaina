import type { ProviderApiType } from "../../Service/tts";
import { PROVIDER_API_TYPES, providerApiInfo } from "../../Service/settings/providerApiTypes";
import { Select } from "../ui/select";

export function ProviderApiField({ value, onChange, id }: { value?: ProviderApiType; onChange: (value: ProviderApiType) => void; id?: string }) {
  const info = providerApiInfo(value);
  return <label className="block min-w-0 mb-2.5">
    <span className="mb-1.5 block text-[11px] font-semibold tracking-[0.04em] text-[#7A5E38]">接口类型</span>
    <Select id={id} aria-label="接口类型" value={info.value} onChange={(next) => onChange(next as ProviderApiType)}
      options={PROVIDER_API_TYPES.map((entry) => ({ value: entry.value, label: entry.label }))} />
    <span className="mt-1.5 block text-[10.5px] leading-relaxed text-[#7B6D5F]">{info.hint}</span>
  </label>;
}
