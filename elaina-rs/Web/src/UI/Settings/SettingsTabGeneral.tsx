import React from "react";
import type { RuntimeConfig, ModelRoute, ProviderConfig, CompanionConfig } from "../../Service/tts";
import type { RouteKey, SettingsTab } from "../../Service/settingsTypes";
import type { ProviderDescriptor, CapabilityDescriptor } from "../../Service/commandBus";

interface SettingsTabGeneralProps {
  settingsTab: SettingsTab;
  runtimeConfig: RuntimeConfig | null;
  modelPresets: Record<string, string[]>;
  registeredProviders: ProviderDescriptor[];
  registeredCapabilities: CapabilityDescriptor[];
  fetchingState: Record<string, boolean>;
  onUpdateRoute: (key: RouteKey, patch: Partial<ModelRoute>) => void;
  onRouteProviderOptions: (key: RouteKey) => string[];
  onRouteModelOptions: (key: RouteKey) => string[];
  onUpdateProvider: (name: string, patch: Partial<ProviderConfig>) => void;
  onAddProvider: (name: string) => void;
  onDeleteProvider: (name: string) => void;
  onRenameProvider: (oldName: string, newName: string) => void;
  onFetchModels: (name: string, baseUrl: string, apiKey: string) => void;
  onUpdateCompanion: (patch: Partial<CompanionConfig>) => void;
}

interface ProviderNameInputProps {
  name: string;
  onRename: (oldName: string, newName: string) => void;
}

const routeGroups: {
  title: string;
  subtitle: string;
  accent: string;
  routes: [RouteKey, string, string][];
}[] = [
  {
    title: "思考回路",
    subtitle: "决定 Elaina 怎样理解、推理与回应。",
    accent: "from-amber-300/22 to-purple-400/10",
    routes: [
      ["reason_primary", "主思考核心", "日常对话、角色回应和主要推理都会先经过这里。"],
      ["reason_backup", "备用思考核心", "主模型失败或需要更稳妥输出时接管。"],
    ],
  },
  {
    title: "感知回路",
    subtitle: "把外部世界转成可被理解的上下文。",
    accent: "from-cyan-300/20 to-blue-500/10",
    routes: [
      ["vision_primary", "视觉观测", "桌面、相机和图片理解使用的多模态模型。"],
      ["asr_primary", "语音听写", "把你的声音转写成可进入对话的文本。"],
    ],
  },
  {
    title: "声音炼成",
    subtitle: "决定 Elaina 用哪一种声音回应你。",
    accent: "from-pink-300/20 to-violet-500/10",
    routes: [["tts_primary", "语音合成", "把日语或双语文本炼成角色语音。"]],
  },
];

const modelInputClass =
  "min-w-0 w-full px-3 py-2.5 rounded-xl bg-[#0d1730]/90 border border-white/10 text-white shadow-[inset_0_1px_0_rgba(255,255,255,0.04)] focus:outline-none focus:ring-1 focus:ring-[var(--elaina-gold)]";

const routeStatusLabel = (route?: ModelRoute) => {
  if (!route?.provider || !route?.model) return "未绑定";
  return "契约已绑定";
};

const routeStatusClass = (route?: ModelRoute) => {
  if (!route?.provider || !route?.model) return "border-red-300/25 bg-red-400/10 text-red-100";
  return "border-emerald-300/25 bg-emerald-400/10 text-emerald-100";
};

const ProviderNameInput: React.FC<ProviderNameInputProps> = ({ name, onRename }) => {
  const [val, setVal] = React.useState(name);
  
  React.useEffect(() => {
    setVal(name);
  }, [name]);
  
  const handleBlur = () => {
    if (val.trim() && val !== name) {
      onRename(name, val.trim());
    } else {
      setVal(name);
    }
  };
  
  const handleKeyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (e.key === "Enter") {
      (e.target as HTMLInputElement).blur();
    } else if (e.key === "Escape") {
      setVal(name);
      (e.target as HTMLInputElement).blur();
    }
  };
  
  return (
    <input
      value={val}
      onChange={(e) => setVal(e.target.value)}
      onBlur={handleBlur}
      onKeyDown={handleKeyDown}
      className="min-w-0 font-bold text-white px-2 py-1.5 rounded bg-[#101a36] border border-white/10 focus:outline-none focus:ring-1 focus:ring-pink-400"
    />
  );
};

interface RouteCardProps {
  routeKey: RouteKey;
  label: string;
  description: string;
  route: ModelRoute;
  providerOptions: string[];
  modelOptions: string[];
  modelPresets: Record<string, string[]>;
  onUpdateRoute: (key: RouteKey, patch: Partial<ModelRoute>) => void;
}

const RouteCard: React.FC<RouteCardProps> = ({
  routeKey,
  label,
  description,
  route,
  providerOptions,
  modelOptions,
  modelPresets,
  onUpdateRoute,
}) => (
  <article className="rounded-2xl border border-white/10 bg-[#11172d]/72 p-4 shadow-[0_10px_24px_rgba(0,0,0,0.24)]">
    <div className="mb-3 flex items-start justify-between gap-3">
      <div className="min-w-0">
        <div className="text-base font-bold text-white">{label}</div>
        <div className="mt-1 text-xs leading-5 text-zinc-300/80">{description}</div>
      </div>
      <span className={`flex-shrink-0 rounded-full border px-2.5 py-1 text-[11px] font-bold ${routeStatusClass(route)}`}>
        {routeStatusLabel(route)}
      </span>
    </div>
    <div className="grid grid-cols-[minmax(0,0.92fr)_minmax(0,1.08fr)] gap-3">
      <label className="min-w-0">
        <span className="mb-1.5 block text-[11px] font-bold tracking-[0.12em] text-[var(--elaina-gold)]/80">
          契约源
        </span>
        <select
          value={route.provider}
          onChange={(e) => {
            const provider = e.target.value;
            const model = modelPresets[provider]?.[0] ?? route.model;
            onUpdateRoute(routeKey, { provider, model });
          }}
          className={modelInputClass}
        >
          {providerOptions.map((provider) => (
            <option key={provider} value={provider}>
              {provider}
            </option>
          ))}
        </select>
      </label>
      <label className="min-w-0">
        <span className="mb-1.5 block text-[11px] font-bold tracking-[0.12em] text-[var(--elaina-gold)]/80">
          模型真名
        </span>
        <select
          value={route.model}
          onChange={(e) => onUpdateRoute(routeKey, { model: e.target.value })}
          className={modelInputClass}
        >
          {modelOptions.map((model) => (
            <option key={model} value={model}>
              {model}
            </option>
          ))}
        </select>
      </label>
    </div>
  </article>
);

export const SettingsTabGeneral: React.FC<SettingsTabGeneralProps> = ({
  settingsTab,
  runtimeConfig,
  modelPresets,
  registeredProviders,
  registeredCapabilities,
  fetchingState,
  onUpdateRoute,
  onRouteProviderOptions,
  onRouteModelOptions,
  onUpdateProvider,
  onAddProvider,
  onDeleteProvider,
  onRenameProvider,
  onFetchModels,
  onUpdateCompanion,
}) => {
  const [showAddProviderForm, setShowAddProviderForm] = React.useState(false);
  const [newProviderName, setNewProviderName] = React.useState("");

  if (settingsTab !== "models" && settingsTab !== "providers" && settingsTab !== "preferences") {
    return null;
  }

  return (
    <>
      {settingsTab === "models" && (
        <div className="flex flex-col gap-4 text-sm">
          {runtimeConfig ? (
            <>
              <div className="grid grid-cols-3 gap-3">
                <div className="rounded-2xl border border-[var(--elaina-gold)]/20 bg-[var(--elaina-gold)]/10 px-4 py-3">
                  <div className="text-[11px] font-bold tracking-[0.14em] text-[var(--elaina-gold)]/80">主契约</div>
                  <div className="mt-1 truncate text-base font-bold text-white">
                    {runtimeConfig.reason_primary.provider || "未选择"}
                  </div>
                  <div className="truncate text-xs text-zinc-300">{runtimeConfig.reason_primary.model || "未绑定模型"}</div>
                </div>
                <div className="rounded-2xl border border-cyan-300/20 bg-cyan-400/10 px-4 py-3">
                  <div className="text-[11px] font-bold tracking-[0.14em] text-cyan-100/80">感知</div>
                  <div className="mt-1 truncate text-base font-bold text-white">
                    {runtimeConfig.vision_primary.provider || "未选择"}
                  </div>
                  <div className="truncate text-xs text-zinc-300">{runtimeConfig.vision_primary.model || "未绑定模型"}</div>
                </div>
                <div className="rounded-2xl border border-pink-300/20 bg-pink-400/10 px-4 py-3">
                  <div className="text-[11px] font-bold tracking-[0.14em] text-pink-100/80">声音</div>
                  <div className="mt-1 truncate text-base font-bold text-white">
                    {runtimeConfig.tts_primary.provider || "未选择"}
                  </div>
                  <div className="truncate text-xs text-zinc-300">{runtimeConfig.tts_primary.model || "未绑定模型"}</div>
                </div>
              </div>

              {routeGroups.map((group) => (
                <section key={group.title} className="overflow-hidden rounded-2xl border border-white/10 bg-black/10">
                  <div className={`border-b border-white/10 bg-gradient-to-r ${group.accent} px-4 py-3`}>
                    <div className="text-base font-bold text-white">{group.title}</div>
                    <div className="mt-1 text-xs leading-5 text-zinc-300">{group.subtitle}</div>
                  </div>
                  <div className="grid gap-3 p-3">
                    {group.routes.map(([key, label, description]) => (
                      <RouteCard
                        key={key}
                        routeKey={key}
                        label={label}
                        description={description}
                        route={runtimeConfig[key]}
                        providerOptions={onRouteProviderOptions(key)}
                        modelOptions={onRouteModelOptions(key)}
                        modelPresets={modelPresets}
                        onUpdateRoute={onUpdateRoute}
                      />
                    ))}
                  </div>
                </section>
              ))}
            </>
          ) : (
            <div className="rounded-2xl border border-white/10 bg-white/5 px-4 py-8 text-center text-zinc-300">
              设定书还没有载入运行时配置。
            </div>
          )}
        </div>
      )}

      {settingsTab === "providers" && (
        <div className="flex flex-col gap-4 text-sm">
          <div className="flex justify-between items-center rounded-2xl border border-white/10 bg-white/[0.04] px-4 py-3">
            <div>
              <div className="text-base font-bold text-white">接口契约簿</div>
              <div className="mt-1 text-xs text-zinc-400">先登记契约源，再把它们绑定到魔力源流。</div>
            </div>
            {!showAddProviderForm && (
              <button
                onClick={() => {
                  setNewProviderName("");
                  setShowAddProviderForm(true);
                }}
                className="px-4 py-1.5 text-xs font-bold text-white bg-pink-600/90 hover:bg-pink-500 rounded-lg transition-all shadow-[0_2px_8px_rgba(219,39,119,0.3)]"
              >
                添加契约源
              </button>
            )}
            {showAddProviderForm && (
              <div className="flex items-center gap-2">
                <input
                  value={newProviderName}
                  onChange={(e) => setNewProviderName(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" && newProviderName.trim()) {
                      onAddProvider(newProviderName.trim());
                      setShowAddProviderForm(false);
                      setNewProviderName("");
                    } else if (e.key === "Escape") {
                      setShowAddProviderForm(false);
                      setNewProviderName("");
                    }
                  }}
                  placeholder="例如 CustomAPI"
                  autoFocus
                  className="px-3 py-1.5 text-xs rounded-lg bg-[#0d1730]/90 border border-white/15 text-white w-40 focus:outline-none focus:ring-1 focus:ring-pink-400"
                />
                <button
                  onClick={() => {
                    if (newProviderName.trim()) {
                      onAddProvider(newProviderName.trim());
                      setShowAddProviderForm(false);
                      setNewProviderName("");
                    }
                  }}
                  disabled={!newProviderName.trim()}
                  className="px-3 py-1.5 text-xs font-bold text-white bg-emerald-600/90 hover:bg-emerald-500 disabled:opacity-50 rounded-lg transition-all"
                >
                  确认
                </button>
                <button
                  onClick={() => {
                    setShowAddProviderForm(false);
                    setNewProviderName("");
                  }}
                  className="px-3 py-1.5 text-xs font-bold text-[var(--elaina-text-muted)] bg-white/5 hover:bg-white/10 rounded-lg transition-all"
                >
                  取消
                </button>
              </div>
            )}
          </div>

          {runtimeConfig &&
            Object.entries(runtimeConfig.providers).map(([name, provider]) => {
              const regProvider = registeredProviders.find(p => p.name === name);
              const vendor = regProvider?.vendor ?? "";
              return (
              <div
                key={name}
                className="rounded-2xl border border-white/10 bg-[#11172d]/70 p-4 shadow-[0_10px_24px_rgba(0,0,0,0.2)]"
              >
                <div className="mb-3 flex items-start justify-between gap-3">
                  <div className="flex min-w-0 flex-col gap-1">
                    <ProviderNameInput name={name} onRename={onRenameProvider} />
                    {vendor && (
                      <span className="text-[10px] text-purple-300/80 truncate" title={vendor}>
                        {vendor}
                      </span>
                    )}
                  </div>
                  <span className="rounded-full border border-blue-300/25 bg-blue-400/10 px-2.5 py-1 text-[11px] font-bold text-blue-100">
                    OpenAI-compatible
                  </span>
                </div>

                <div className="grid grid-cols-2 gap-3">
                  <label className="min-w-0">
                    <span className="mb-1.5 block text-[11px] font-bold tracking-[0.12em] text-[var(--elaina-gold)]/80">
                      接口地址
                    </span>
                    <input
                      value={provider.base_url}
                      onChange={(e) => onUpdateProvider(name, { base_url: e.target.value })}
                      className={modelInputClass}
                      placeholder="例如 https://api.deepseek.com 或 http://127.0.0.1:1234/v1"
                      title="接口地址 Base URL，例如 OpenAI-compatible 服务地址"
                    />
                  </label>
                  <label className="min-w-0">
                    <span className="mb-1.5 block text-[11px] font-bold tracking-[0.12em] text-[var(--elaina-gold)]/80">
                      密钥
                    </span>
                    <input
                      value={provider.api_key}
                      onChange={(e) => onUpdateProvider(name, { api_key: e.target.value })}
                      className={modelInputClass}
                      placeholder="例如 sk-...；本地服务可填 lm-studio"
                      title="API Key；本地服务可填占位值"
                    />
                  </label>
                  <label>
                    <span className="mb-1.5 block text-[11px] font-bold tracking-[0.12em] text-zinc-300/80">
                      超时秒数
                    </span>
                    <input
                      type="number"
                      value={provider.timeout_seconds}
                      onChange={(e) => onUpdateProvider(name, { timeout_seconds: Number(e.target.value) })}
                      className={modelInputClass}
                      placeholder="秒"
                      title="请求超时秒数"
                    />
                  </label>
                  <label>
                    <span className="mb-1.5 block text-[11px] font-bold tracking-[0.12em] text-zinc-300/80">
                      最大输出
                    </span>
                    <input
                      type="number"
                      value={provider.max_tokens}
                      onChange={(e) => onUpdateProvider(name, { max_tokens: Number(e.target.value) })}
                      className={modelInputClass}
                      placeholder="max tokens"
                      title="模型最大输出 token 数"
                    />
                  </label>
                  <label>
                    <span className="mb-1.5 block text-[11px] font-bold tracking-[0.12em] text-zinc-300/80">
                      温度
                    </span>
                    <input
                      type="number"
                      step="0.05"
                      value={provider.temperature}
                      onChange={(e) => onUpdateProvider(name, { temperature: Number(e.target.value) })}
                      className={modelInputClass}
                      placeholder="0.0-1.0"
                      title="采样温度，越高越发散"
                    />
                  </label>
                </div>

                <div className="mt-3 flex gap-2">
                  <button
                    onClick={() => onFetchModels(name, provider.base_url, provider.api_key)}
                    disabled={fetchingState[name] || !provider.base_url}
                    className="px-3 py-2 text-[11px] font-bold text-white bg-purple-600/90 hover:bg-purple-500 disabled:opacity-50 rounded-lg transition-all"
                  >
                    {fetchingState[name] ? "观测中..." : "观测模型清单"}
                  </button>
                  <button
                    onClick={() => onDeleteProvider(name)}
                    className="px-3 py-2 text-[11px] font-bold text-white bg-red-600/90 hover:bg-red-500 rounded-lg transition-all"
                  >
                    解除契约
                  </button>
                </div>
              </div>
            );
          })}
          <div className="rounded-xl border border-cyan-300/20 bg-cyan-500/10 px-3 py-2 text-[11px] leading-relaxed text-cyan-50">
            Base URL 是兼容 OpenAI 的接口根地址；API Key 是对应服务密钥；超时秒数控制等待多久；最大输出控制回复长度上限；温度越高，回复越随机。
          </div>

          {registeredCapabilities.length > 0 && (
            <div className="mt-4 border-t border-white/10 pt-4">
              <div className="text-zinc-300 font-bold mb-2">系统运行中能力 (Capabilities)</div>
              <div className="flex flex-wrap gap-1.5">
                {registeredCapabilities.map((cap) => (
                  <span
                    key={cap.id}
                    className="px-2 py-0.5 rounded-md bg-purple-500/20 border border-purple-500/30 text-purple-200 text-xs font-mono"
                    title={cap.description}
                  >
                    {cap.name || cap.id} ({cap.kind})
                  </span>
                ))}
              </div>
            </div>
          )}

          {registeredProviders.length > 0 && (
            <div className="mt-4 border-t border-white/10 pt-4">
              <div className="text-zinc-300 font-bold mb-2">已加载插件与接口提供商 (Registry Providers)</div>
              <div className="grid grid-cols-2 gap-2">
                {registeredProviders.map((prov) => (
                  <div
                    key={prov.id}
                    className="p-2.5 rounded-xl bg-zinc-800/40 border border-white/5 flex flex-col gap-1 text-xs"
                  >
                    <div className="flex justify-between items-center gap-2">
                      <span className="text-zinc-100 font-bold font-mono truncate">{prov.name}</span>
                      <span className="flex-shrink-0 px-1.5 py-0.5 rounded bg-blue-500/25 text-blue-200 text-[10px] uppercase font-mono tracking-wider">
                        {prov.kind}
                      </span>
                    </div>
                    <span className="text-zinc-400 text-[11px] leading-snug">{prov.description}</span>
                  </div>
                ))}
              </div>
            </div>
          )}
        </div>
      )}

      {settingsTab === "preferences" && runtimeConfig && (
        <div className="grid grid-cols-[110px_1fr] gap-3 text-[13px] items-center">
          <div className="text-zinc-300">麦克风模式</div>
          <select
            value={runtimeConfig.companion.mic_mode}
            onChange={(e) => onUpdateCompanion({ mic_mode: e.target.value })}
            className="px-3 py-2 rounded bg-[#101a36] border border-white/10 text-white focus:outline-none focus:ring-1 focus:ring-pink-400"
          >
            <option value="quick">quick</option>
            <option value="push_to_talk">push_to_talk</option>
            <option value="continuous">continuous</option>
          </select>
          <div className="text-zinc-300">TTS 语言模式</div>
          <select
            value={runtimeConfig.companion.tts_speech_mode}
            onChange={(e) => onUpdateCompanion({ tts_speech_mode: e.target.value })}
            className="px-3 py-2 rounded bg-[#101a36] border border-white/10 text-white focus:outline-none focus:ring-1 focus:ring-pink-400"
          >
            <option value="ja_only">ja_only</option>
            <option value="zh_only">zh_only</option>
            <option value="bilingual">bilingual</option>
          </select>
          <div className="text-zinc-300">交互语言</div>
          <select
            value={runtimeConfig.companion.interaction_language}
            onChange={(e) => onUpdateCompanion({ interaction_language: e.target.value })}
            className="px-3 py-2 rounded bg-[#101a36] border border-white/10 text-white focus:outline-none focus:ring-1 focus:ring-pink-400"
            title="控制气泡优先显示中文、日语或中日双语"
          >
            <option value="zh">中文</option>
            <option value="ja">日语</option>
            <option value="bilingual">中日双语</option>
          </select>
          <div className="text-zinc-300">当前皮肤</div>
          <input
            value={runtimeConfig.companion.skin}
            onChange={(e) => onUpdateCompanion({ skin: e.target.value })}
            className="px-3 py-2 rounded bg-[#101a36] border border-white/10 text-white focus:outline-none focus:ring-1 focus:ring-pink-400"
            placeholder="例如 Clothing/私服/私服.psd"
            title="当前使用的 PSD 皮肤相对路径"
          />
          <div className="text-zinc-300">闹钟铃声</div>
          <input
            value={runtimeConfig.companion.alarm_sound}
            onChange={(e) => onUpdateCompanion({ alarm_sound: e.target.value })}
            className="px-3 py-2 rounded bg-[#101a36] border border-white/10 text-white focus:outline-none focus:ring-1 focus:ring-pink-400"
            placeholder="例如 小自恋的得意之声.wav"
            title="闹钟/提醒使用的音效文件名"
          />
          <div className="text-zinc-300">会话 ID</div>
          <input
            value={runtimeConfig.companion.session_id}
            onChange={(e) => onUpdateCompanion({ session_id: e.target.value })}
            className="px-3 py-2 rounded bg-[#101a36] border border-white/10 text-white focus:outline-none focus:ring-1 focus:ring-pink-400"
            placeholder="例如 default"
            title="记忆会话 ID，不同 ID 会分开保存对话上下文"
          />
          <div className="text-zinc-300">语音化内心</div>
          <label className="flex items-center gap-2 px-3 py-2 rounded bg-[#101a36] border border-white/10">
            <input
              type="checkbox"
              checked={runtimeConfig.companion.voice_thoughts}
              onChange={(e) => onUpdateCompanion({ voice_thoughts: e.target.checked })}
            />
            播放内心/括号内容
          </label>
          <div className="text-zinc-300">窗口置顶</div>
          <label className="flex items-center gap-2 px-3 py-2 rounded bg-[#101a36] border border-white/10">
            <input
              type="checkbox"
              checked={runtimeConfig.companion.always_on_top ?? true}
              onChange={(e) => onUpdateCompanion({ always_on_top: e.target.checked })}
            />
            窗口保持最上层 (非小游戏模式)
          </label>
          <div className="text-zinc-300">主窗口尺寸</div>
          <select
            value={runtimeConfig.companion.window_size || "850x650"}
            onChange={(e) => onUpdateCompanion({ window_size: e.target.value })}
            className="px-3 py-2 rounded bg-[#101a36] border border-white/10 text-white focus:outline-none focus:ring-1 focus:ring-pink-400"
          >
            <option value="desktop_overlay">桌面画布 (随整块桌面自由摆放)</option>
            <option value="850x650">默认尺寸 (850 x 650)</option>
            <option value="800x600">小尺寸 (800 x 600)</option>
            <option value="900x675">中尺寸 (900 x 675)</option>
            <option value="1000x750">大尺寸 (1000 x 750)</option>
          </select>
          <div className="text-zinc-300">Linux 窗口模式</div>
          <select
            value={runtimeConfig.companion.linux_window_mode || "desktop_overlay"}
            onChange={(e) => onUpdateCompanion({ linux_window_mode: e.target.value })}
            className="px-3 py-2 rounded bg-[#101a36] border border-white/10 text-white focus:outline-none focus:ring-1 focus:ring-pink-400"
          >
            <option value="desktop_overlay">桌面画布模式 (desktop_overlay)</option>
            <option value="normal_window">普通窗口模式 (normal_window)</option>
            <option value="diagnostic_safe">安全诊断模式 (diagnostic_safe)</option>
          </select>
        </div>
      )}
    </>
  );
};
