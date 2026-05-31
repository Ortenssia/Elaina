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
  onUpdateRoast: (patch: Partial<CompanionConfig["roast"]>) => void;
}

interface ProviderNameInputProps {
  name: string;
  onRename: (oldName: string, newName: string) => void;
}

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
  onUpdateRoast,
}) => {
  if (settingsTab !== "models" && settingsTab !== "providers" && settingsTab !== "preferences") {
    return null;
  }

  return (
    <>
      {settingsTab === "models" && (
        <div className="grid grid-cols-[180px_1fr_1fr] gap-3 text-sm">
          <div className="text-zinc-300 font-bold">模块角色</div>
          <div className="text-zinc-300 font-bold">提供商</div>
          <div className="text-zinc-300 font-bold">模型名称</div>
          {runtimeConfig &&
            ([
              ["reason_primary", "主思考模型"],
              ["reason_backup", "备份思考模型"],
              ["vision_primary", "视觉模型"],
              ["asr_primary", "语音识别"],
              ["tts_primary", "语音合成"],
            ] as [RouteKey, string][]).map(([key, label]) => {
              const route = runtimeConfig[key];
              return (
                <div key={key} className="contents">
                  <div className="py-2 text-zinc-100">{label}</div>
                  <select
                    value={route.provider}
                    onChange={(e) => {
                      const provider = e.target.value;
                      const model = modelPresets[provider]?.[0] ?? route.model;
                      onUpdateRoute(key, { provider, model });
                    }}
                    className="px-3 py-2 rounded bg-[#101a36] border border-white/10 text-white focus:outline-none focus:ring-1 focus:ring-pink-400"
                  >
                    {onRouteProviderOptions(key).map((provider) => (
                      <option key={provider} value={provider}>
                        {provider}
                      </option>
                    ))}
                  </select>
                  <select
                    value={route.model}
                    onChange={(e) => onUpdateRoute(key, { model: e.target.value })}
                    className="px-3 py-2 rounded bg-[#101a36] border border-white/10 text-white focus:outline-none focus:ring-1 focus:ring-pink-400"
                  >
                    {onRouteModelOptions(key).map((model) => (
                      <option key={model} value={model}>
                        {model}
                      </option>
                    ))}
                  </select>
                </div>
              );
            })}
        </div>
      )}

      {settingsTab === "providers" && (
        <div className="flex flex-col gap-3 text-sm">
          <div className="flex justify-between items-center px-1">
            <div className="text-zinc-300 font-bold">配置模型与接口提供商</div>
            <button
              onClick={() => {
                const name = prompt("请输入新提供商的名称（如 CustomAPI）:");
                if (name) {
                  onAddProvider(name);
                }
              }}
              className="px-4 py-1.5 text-xs font-bold text-white bg-pink-600/90 hover:bg-pink-500 rounded-lg transition-all shadow-[0_2px_8px_rgba(219,39,119,0.3)]"
            >
              ➕ 添加提供商
            </button>
          </div>

          <div className="grid grid-cols-[140px_1fr_1fr_80px_80px_70px_160px] gap-2 px-2 text-[11px] font-bold text-zinc-400">
            <div>提供商名称</div>
            <div>接口地址 Base URL</div>
            <div>API Key / 本地密钥</div>
            <div>超时秒数</div>
            <div>最大输出</div>
            <div>温度</div>
            <div>操作</div>
          </div>
          {runtimeConfig &&
            Object.entries(runtimeConfig.providers).map(([name, provider]) => {
              const regProvider = registeredProviders.find(p => p.name === name);
              const vendor = regProvider?.vendor ?? "";
              return (
              <div
                key={name}
                className="grid grid-cols-[140px_1fr_1fr_80px_80px_70px_160px] gap-2 items-center rounded border border-white/10 bg-white/5 p-2"
              >
                <div className="flex flex-col gap-0.5 min-w-0">
                  <ProviderNameInput name={name} onRename={onRenameProvider} />
                  {vendor && (
                    <span className="text-[10px] text-purple-400/80 truncate" title={vendor}>
                      {vendor}
                    </span>
                  )}
                </div>
                <input
                  value={provider.base_url}
                  onChange={(e) => onUpdateProvider(name, { base_url: e.target.value })}
                  className="min-w-0 px-2 py-1.5 rounded bg-[#101a36] border border-white/10 text-white focus:outline-none focus:ring-1 focus:ring-pink-400"
                  placeholder="例如 https://api.deepseek.com 或 http://127.0.0.1:1234/v1"
                  title="接口地址 Base URL，例如 OpenAI-compatible 服务地址"
                />
                <input
                  value={provider.api_key}
                  onChange={(e) => onUpdateProvider(name, { api_key: e.target.value })}
                  className="min-w-0 px-2 py-1.5 rounded bg-[#101a36] border border-white/10 text-white focus:outline-none focus:ring-1 focus:ring-pink-400"
                  placeholder="例如 sk-...；本地服务可填 lm-studio"
                  title="API Key；本地服务可填占位值"
                />
                <input
                  type="number"
                  value={provider.timeout_seconds}
                  onChange={(e) => onUpdateProvider(name, { timeout_seconds: Number(e.target.value) })}
                  className="px-2 py-1.5 rounded bg-[#101a36] border border-white/10 text-white focus:outline-none focus:ring-1 focus:ring-pink-400"
                  placeholder="秒"
                  title="请求超时秒数"
                />
                <input
                  type="number"
                  value={provider.max_tokens}
                  onChange={(e) => onUpdateProvider(name, { max_tokens: Number(e.target.value) })}
                  className="px-2 py-1.5 rounded bg-[#101a36] border border-white/10 text-white focus:outline-none focus:ring-1 focus:ring-pink-400"
                  placeholder="max tokens"
                  title="模型最大输出 token 数"
                />
                <input
                  type="number"
                  step="0.05"
                  value={provider.temperature}
                  onChange={(e) => onUpdateProvider(name, { temperature: Number(e.target.value) })}
                  className="px-2 py-1.5 rounded bg-[#101a36] border border-white/10 text-white focus:outline-none focus:ring-1 focus:ring-pink-400"
                  placeholder="0.0-1.0"
                  title="采样温度，越高越发散"
                />
                <div className="flex gap-1.5">
                  <button
                    onClick={() => onFetchModels(name, provider.base_url, provider.api_key)}
                    disabled={fetchingState[name] || !provider.base_url}
                    className="px-2 py-1.5 text-[11px] font-bold text-white bg-purple-600/90 hover:bg-purple-500 disabled:opacity-50 rounded-lg transition-all"
                  >
                    {fetchingState[name] ? "获取中..." : "获取模型"}
                  </button>
                  <button
                    onClick={() => onDeleteProvider(name)}
                    className="px-2 py-1.5 text-[11px] font-bold text-white bg-red-600/90 hover:bg-red-500 rounded-lg transition-all"
                  >
                    删除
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
          <div className="text-zinc-300">主动陪伴</div>
          <label className="flex items-center gap-2 px-3 py-2 rounded bg-[#101a36] border border-white/10">
            <input
              type="checkbox"
              checked={runtimeConfig.companion.proactive_companion ?? false}
              onChange={(e) => onUpdateCompanion({ proactive_companion: e.target.checked })}
            />
            启用后 Elaina 会在空闲时主动发起对话（围观吐槽 + 空闲问候）
          </label>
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
          {(runtimeConfig.companion.proactive_companion ?? false) && (
            <>
          <div className="text-zinc-300 pt-2 border-t border-white/5">围观吐槽</div>
          <div className="flex flex-wrap gap-2">
            <input
              type="number"
              min={0}
              value={runtimeConfig.companion.roast.interval_minutes}
              onChange={(e) => onUpdateRoast({ interval_minutes: Number(e.target.value) })}
              className="w-16 px-2 py-1.5 rounded bg-[#101a36] border border-white/10 text-white focus:outline-none focus:ring-1 focus:ring-pink-400"
              title="分钟间隔"
            />
            <input
              value={runtimeConfig.companion.roast.style}
              onChange={(e) => onUpdateRoast({ style: e.target.value })}
              className="flex-1 min-w-[80px] px-2 py-1.5 rounded bg-[#101a36] border border-white/10 text-white focus:outline-none focus:ring-1 focus:ring-pink-400"
              placeholder="如 sarcastic"
              title="吐槽风格"
            />
            <select
              value={runtimeConfig.companion.roast.length}
              onChange={(e) => onUpdateRoast({ length: e.target.value })}
              className="w-24 px-2 py-1.5 rounded bg-[#101a36] border border-white/10 text-white focus:outline-none focus:ring-1 focus:ring-pink-400"
              title="长度"
            >
              <option value="short">short</option>
              <option value="medium">medium</option>
              <option value="long">long</option>
            </select>
          </div>
            </>
          )}
        </div>
      )}
    </>
  );
};
