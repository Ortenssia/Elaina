import React from "react";
import type { CapabilityDescriptor, ProviderDescriptor, SecurityGrant } from "../../Service/commandBus";
import { commandBus } from "../../Service/commandBus";
import type { SettingsTab } from "../../Service/settingsTypes";

interface AgentProfile {
  id: string;
  label: string;
  modelRoute: string;
  allowedCapabilities: string[];
}

interface McpEndpoint {
  id: string;
  label: string;
  command: string;
  enabled: boolean;
}

interface SettingsTabExtensionsProps {
  settingsTab: SettingsTab;
  providers: ProviderDescriptor[];
  capabilities: CapabilityDescriptor[];
  grants: SecurityGrant[];
  onGrant: (source: string, target: string, reason: string) => void;
  onRevoke: (source: string, target: string) => void;
}

const loadJson = <T,>(key: string, fallback: T): T => {
  try {
    const raw = localStorage.getItem(key);
    return raw ? JSON.parse(raw) as T : fallback;
  } catch {
    return fallback;
  }
};

const saveJson = (key: string, value: unknown) => {
  localStorage.setItem(key, JSON.stringify(value));
};

const pluginSourceFor = (capability: CapabilityDescriptor) => {
  const source = capability.extra?.plugin?.source_id ?? capability.extra?.plugin?.id;
  if (!source) return "";
  return String(source).startsWith("plugin.") ? String(source) : `plugin.${source}`;
};

export const SettingsTabExtensions: React.FC<SettingsTabExtensionsProps> = ({
  settingsTab,
  providers,
  capabilities,
  grants,
  onGrant,
  onRevoke,
}) => {
  const [agents, setAgents] = React.useState<AgentProfile[]>(() =>
    loadJson("elaina_agent_profiles", [
      {
        id: "agent.elaina.default",
        label: "默认 Elaina Agent",
        modelRoute: "reason_primary",
        allowedCapabilities: ["capability.world_book_search", "capability.speech_synthesis"],
      },
    ]),
  );
  const [mcpEndpoints, setMcpEndpoints] = React.useState<McpEndpoint[]>(() =>
    loadJson("elaina_mcp_endpoints", []),
  );
  const [browserUrl, setBrowserUrl] = React.useState("https://search.brave.com/");
  const [browserCacheStatus, setBrowserCacheStatus] = React.useState("");

  if (settingsTab !== "extensions") return null;

  const pluginCapabilities = capabilities.filter((capability) => pluginSourceFor(capability));
  const providerCount = providers.length;

  const updateAgents = (next: AgentProfile[]) => {
    setAgents(next);
    saveJson("elaina_agent_profiles", next);
  };
  const updateMcpEndpoints = (next: McpEndpoint[]) => {
    setMcpEndpoints(next);
    saveJson("elaina_mcp_endpoints", next);
  };

  return (
    <div className="flex flex-col gap-4 text-sm">
      <section className="rounded-xl border border-amber-300/20 bg-amber-400/10 p-3">
        <div className="flex items-center justify-between gap-3 mb-3">
          <div>
            <div className="text-zinc-100 font-bold">Elaina 观测镜</div>
            <div className="text-[11px] text-zinc-300/80">
              使用独立 WebView profile 打开网页，和你的主浏览器数据隔离。
            </div>
          </div>
          <span className="rounded-full border border-amber-200/25 bg-black/20 px-2 py-1 text-[10px] font-bold text-amber-100">
            Browser Service
          </span>
        </div>
        <div className="grid grid-cols-[1fr_84px_84px_84px] gap-2">
          <input
            value={browserUrl}
            onChange={(event) => setBrowserUrl(event.target.value)}
            className="min-w-0 px-3 py-2 rounded-lg bg-[#101a36]/80 border border-white/10 text-white"
            placeholder="https://example.com"
          />
          <button
            onClick={() => void commandBus.openElainaBrowser({ url: browserUrl, title: "Elaina 观测镜" })}
            className="px-3 py-2 rounded-lg bg-amber-600/90 hover:bg-amber-500 text-white text-xs font-bold"
          >
            打开
          </button>
          <button
            onClick={() => void commandBus.closeElainaBrowser()}
            className="px-3 py-2 rounded-lg bg-zinc-700/90 hover:bg-zinc-600 text-white text-xs font-bold"
          >
            关闭
          </button>
          <button
            onClick={async () => {
              const result = await commandBus.clearBrowserPageCache();
              setBrowserCacheStatus(`已清理 ${result.removed_files} 个页面缓存`);
            }}
            className="px-3 py-2 rounded-lg bg-zinc-700/90 hover:bg-zinc-600 text-white text-xs font-bold"
          >
            清缓存
          </button>
        </div>
        {browserCacheStatus && (
          <div className="mt-2 text-[11px] text-amber-100/80">{browserCacheStatus}</div>
        )}
      </section>

      <section className="rounded-xl border border-white/10 bg-white/5 p-3">
        <div className="flex items-center justify-between gap-3 mb-3">
          <div>
            <div className="text-zinc-100 font-bold">Agent 编排</div>
            <div className="text-[11px] text-zinc-400">统一管理 Agent 名称、模型路由和允许调用的能力。</div>
          </div>
          <button
            onClick={() => updateAgents([...agents, {
              id: `agent.custom.${agents.length + 1}`,
              label: "自定义 Agent",
              modelRoute: "reason_primary",
              allowedCapabilities: [],
            }])}
            className="px-3 py-1.5 rounded-lg bg-purple-600/90 hover:bg-purple-500 text-white text-xs font-bold"
          >
            添加 Agent
          </button>
        </div>
        <div className="grid gap-2">
          {agents.map((agent, index) => (
            <div key={agent.id} className="grid grid-cols-[1fr_130px_1.5fr_64px] gap-2 items-center rounded-lg bg-[#101a36]/80 border border-white/10 p-2">
              <input
                value={agent.label}
                onChange={(event) => {
                  const next = agents.slice();
                  next[index] = { ...agent, label: event.target.value };
                  updateAgents(next);
                }}
                className="min-w-0 px-2 py-1.5 rounded bg-black/25 border border-white/10 text-white"
              />
              <select
                value={agent.modelRoute}
                onChange={(event) => {
                  const next = agents.slice();
                  next[index] = { ...agent, modelRoute: event.target.value };
                  updateAgents(next);
                }}
                className="min-w-0 px-2 py-1.5 rounded bg-black/25 border border-white/10 text-white"
              >
                <option value="reason_primary">主思考</option>
                <option value="reason_backup">备份思考</option>
                <option value="vision_primary">视觉</option>
              </select>
              <input
                value={agent.allowedCapabilities.join(", ")}
                onChange={(event) => {
                  const next = agents.slice();
                  next[index] = {
                    ...agent,
                    allowedCapabilities: event.target.value.split(",").map((item) => item.trim()).filter(Boolean),
                  };
                  updateAgents(next);
                }}
                className="min-w-0 px-2 py-1.5 rounded bg-black/25 border border-white/10 text-white font-mono text-xs"
                placeholder="capability.world_book_search, capability..."
              />
              <button
                onClick={() => updateAgents(agents.filter((_, itemIndex) => itemIndex !== index))}
                className="px-2 py-1.5 rounded bg-red-600/80 hover:bg-red-500 text-white text-xs font-bold"
              >
                删除
              </button>
            </div>
          ))}
        </div>
      </section>

      <section className="rounded-xl border border-white/10 bg-white/5 p-3">
        <div className="flex items-center justify-between gap-3 mb-3">
          <div>
            <div className="text-zinc-100 font-bold">MCP 能力入口</div>
            <div className="text-[11px] text-zinc-400">先登记本地 MCP 连接配置，后续由 runtime adapter 接管启动与授权。</div>
          </div>
          <button
            onClick={() => updateMcpEndpoints([...mcpEndpoints, {
              id: `mcp.custom.${mcpEndpoints.length + 1}`,
              label: "自定义 MCP",
              command: "",
              enabled: false,
            }])}
            className="px-3 py-1.5 rounded-lg bg-cyan-600/90 hover:bg-cyan-500 text-white text-xs font-bold"
          >
            添加 MCP
          </button>
        </div>
        <div className="grid gap-2">
          {mcpEndpoints.length === 0 && (
            <div className="rounded-lg border border-dashed border-white/10 px-3 py-4 text-center text-xs text-zinc-400">
              还没有登记 MCP 入口。
            </div>
          )}
          {mcpEndpoints.map((endpoint, index) => (
            <div key={endpoint.id} className="grid grid-cols-[120px_1fr_76px_64px] gap-2 items-center rounded-lg bg-[#101a36]/80 border border-white/10 p-2">
              <input
                value={endpoint.label}
                onChange={(event) => {
                  const next = mcpEndpoints.slice();
                  next[index] = { ...endpoint, label: event.target.value };
                  updateMcpEndpoints(next);
                }}
                className="min-w-0 px-2 py-1.5 rounded bg-black/25 border border-white/10 text-white"
              />
              <input
                value={endpoint.command}
                onChange={(event) => {
                  const next = mcpEndpoints.slice();
                  next[index] = { ...endpoint, command: event.target.value };
                  updateMcpEndpoints(next);
                }}
                className="min-w-0 px-2 py-1.5 rounded bg-black/25 border border-white/10 text-white font-mono text-xs"
                placeholder="例如 npx -y @modelcontextprotocol/server-filesystem ..."
              />
              <label className="flex items-center gap-1.5 text-xs text-zinc-200">
                <input
                  type="checkbox"
                  checked={endpoint.enabled}
                  onChange={(event) => {
                    const next = mcpEndpoints.slice();
                    next[index] = { ...endpoint, enabled: event.target.checked };
                    updateMcpEndpoints(next);
                  }}
                />
                启用
              </label>
              <button
                onClick={() => updateMcpEndpoints(mcpEndpoints.filter((_, itemIndex) => itemIndex !== index))}
                className="px-2 py-1.5 rounded bg-red-600/80 hover:bg-red-500 text-white text-xs font-bold"
              >
                删除
              </button>
            </div>
          ))}
        </div>
      </section>

      <section className="rounded-xl border border-white/10 bg-white/5 p-3">
        <div className="flex items-center justify-between mb-3">
          <div>
            <div className="text-zinc-100 font-bold">第三方插件与能力</div>
            <div className="text-[11px] text-zinc-400">
              已加载 {providerCount} 个 provider，{pluginCapabilities.length} 个插件能力。授权会写入安全账本。
            </div>
          </div>
        </div>
        <div className="grid gap-2">
          {pluginCapabilities.length === 0 && (
            <div className="rounded-lg border border-dashed border-white/10 px-3 py-4 text-center text-xs text-zinc-400">
              暂无 runtime 插件能力。将 manifest 放入 Plugins 目录并声明 runtime_impl 后会出现在这里。
            </div>
          )}
          {pluginCapabilities.map((capability) => {
            const source = pluginSourceFor(capability);
            const grant = grants.find((item) => item.source === source && item.target === capability.id && item.allowed);
            return (
              <div key={`${source}:${capability.id}`} className="flex items-center justify-between gap-3 rounded-lg bg-[#101a36]/80 border border-white/10 p-2">
                <div className="min-w-0">
                  <div className="flex items-center gap-2">
                    <span className="font-mono text-xs text-purple-200 truncate">{capability.id}</span>
                    <span className="px-1.5 py-0.5 rounded bg-purple-500/20 text-purple-100 text-[10px]">{source}</span>
                  </div>
                  <div className="text-[11px] text-zinc-400 truncate">{capability.description || capability.name}</div>
                </div>
                {grant ? (
                  <button
                    onClick={() => onRevoke(source, capability.id)}
                    className="px-3 py-1.5 rounded-lg bg-red-600/80 hover:bg-red-500 text-white text-xs font-bold"
                  >
                    撤销授权
                  </button>
                ) : (
                  <button
                    onClick={() => onGrant(source, capability.id, "User approved plugin capability from extensions panel")}
                    className="px-3 py-1.5 rounded-lg bg-emerald-600/80 hover:bg-emerald-500 text-white text-xs font-bold"
                  >
                    授权调用
                  </button>
                )}
              </div>
            );
          })}
        </div>
      </section>
    </div>
  );
};
