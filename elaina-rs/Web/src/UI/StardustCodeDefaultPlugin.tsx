import { useEffect, useRef, useState } from "react";
import { commandBus } from "../Service/commandBus";

export default function StardustCodeDefaultPlugin({ value, disabled, className, onChange }: { value: string; disabled: boolean; className: string; onChange: (value: string) => void }) {
  const [items, setItems] = useState<{ id: string; name: string }[]>([]), [error, setError] = useState("");
  const generation = useRef(0), revision = useRef(0);
  const load = async () => {
    const captured = generation.current, request = ++revision.current;
    try {
      const [catalog, plugins] = await Promise.all([commandBus.getStardustCodeCatalog(), commandBus.getStardustCodePlugins()]);
      if (captured !== generation.current || request !== revision.current) return;
      if (!Array.isArray(catalog) || !Array.isArray(plugins) || [...catalog, ...plugins].some((item) => typeof item.id !== "string" || typeof item.name !== "string")) throw new Error("插件目录无效。");
      setItems([...new Map([...catalog, ...plugins].map((item) => [item.id, { id: item.id, name: item.name }])).values()]); setError("");
    } catch (reason) { if (captured === generation.current && request === revision.current) setError(`编码插件目录读取失败：${String(reason)}`); }
  };
  useEffect(() => { ++generation.current; void load(); return () => { ++generation.current; }; }, []);
  return <div className="space-y-2"><label className="block space-y-1"><span className="text-xs">默认编码插件</span><select aria-label="默认编码插件" disabled={disabled} className={className} value={value} onChange={(event) => onChange(event.target.value)}><option value="">准备会话时选择插件</option>{items.map((item) => <option key={item.id} value={item.id}>{item.name}</option>)}{value && !items.some((item) => item.id === value) && <option value={value} disabled>已保存的插件暂未出现在目录中</option>}</select></label>
    <button type="button" disabled={disabled} onClick={() => void load()} className="text-xs text-violet-300">刷新编码插件目录</button>{error && <p className="text-xs text-rose-300">{error}</p>}
  </div>;
}
